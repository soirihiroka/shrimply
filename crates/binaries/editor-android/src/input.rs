//! JNI translates native events; all interaction semantics live in the shared Scene.
use shrimply_components_nori::{
    canvas::vec2,
    input::{TouchChange, TouchPhase},
};
use shrimply_preferences_core::{
    SharedPreferences,
    shortcuts::{self, Chord, Command, Modifiers, Platform, Scope},
};
use shrimply_timeline_nori::{
    scene::{Event, KeyAction, PointerButton, TimelineModifiers},
    view::{TimelineScrollEvent, TimelineScrollInput},
};
use std::time::Instant;

pub const INPUT_STRIDE: usize = 6;
pub const MAX_CONTACTS: usize = 32;
pub const MAX_INPUT_VALUES: usize = INPUT_STRIDE * MAX_CONTACTS;
const MAX_PENDING_EVENTS: usize = 256;

pub enum GraphInput {
    Touch(Vec<TouchChange>),
    Pointer {
        kind: u8,
        point: panko::Vec2,
        detail: f32,
        flags: u32,
        extra: f32,
    },
}

pub enum Input {
    Graph(usize, GraphInput),
    Scene(Event),
    Key(KeyAction),
    Shortcut(Chord),
    Playback(Command),
    History {
        redo: bool,
    },
    PreviewTouch {
        changes: Vec<TouchChange>,
        size: panko::Vec2,
    },
    PreviewContext {
        point: panko::Vec2,
        touch: bool,
    },
    PreviewKey {
        event: shrimply_preview_interaction_nori::surface::KeyboardEvent,
        chord: Option<Chord>,
    },
    PreviewPen {
        phase: u8,
        flags: u32,
        size: panko::Vec2,
        samples: Vec<shrimply_preview_interaction_nori::surface::PointerSample>,
    },
    PreviewScroll {
        position: panko::Vec2,
        delta: panko::Vec2,
        flags: u32,
    },
    Preview {
        flags: u32,
        phase: u8,
        position: panko::Vec2,
        size: panko::Vec2,
    },
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub density: f32,
    pub visible: bool,
}

#[derive(Default)]
pub struct Queue {
    pub external_drag: Option<(
        Option<shrimply_timeline_nori::external_content::ExternalDrop>,
        panko::Vec2,
    )>,
    pub events: Vec<Input>,
    pub at: Option<Instant>,
    pub overflow: bool,
    pub timeline_surface_changed: bool,
    pub preview_surface_changed: bool,
    pub graph_surfaces_changed: bool,
    pub viewport: Viewport,
    pub graph_viewports: std::collections::BTreeMap<usize, Viewport>,
    pub preview_viewport: Viewport,
}
impl Queue {
    pub fn push(&mut self, input: Input) {
        if self.overflow {
            return;
        }
        if let Input::Preview {
            phase: 1,
            position,
            size,
            flags,
        } = &input
            && let Some(Input::Preview {
                phase: 1,
                position: previous,
                size: previous_size,
                flags: previous_flags,
            }) = self.events.last_mut()
        {
            *previous = *position;
            *previous_size = *size;
            *previous_flags = *flags;
            return;
        }
        // Only complete consecutive motion snapshots may be replaced. Begin/end
        // boundaries and separate contacts must retain their original ordering.
        let touches = match (&input, self.events.last_mut()) {
            (
                Input::Graph(surface, GraphInput::Touch(next)),
                Some(Input::Graph(previous_surface, GraphInput::Touch(previous))),
            ) if surface == previous_surface => Some((next, previous)),
            (Input::Scene(Event::Touch(next)), Some(Input::Scene(Event::Touch(previous)))) => {
                Some((next, previous))
            }
            (
                Input::PreviewTouch {
                    changes: next,
                    size,
                },
                Some(Input::PreviewTouch {
                    changes: previous,
                    size: previous_size,
                }),
            ) if size == previous_size => Some((next, previous)),
            _ => None,
        };
        if let Some((next, previous)) = touches
            && next.iter().all(|change| change.phase == TouchPhase::Move)
            && previous.len() == next.len()
            && previous
                .iter()
                .zip(next)
                .all(|(a, b)| a.id == b.id && a.phase == TouchPhase::Move)
        {
            previous.clone_from(next);
            return;
        }
        if self.events.len() == MAX_PENDING_EVENTS {
            self.events.clear();
            self.events.push(Input::Scene(Event::Cancel));
            self.events.push(Input::Preview {
                flags: 0,
                phase: 3,
                position: panko::Vec2::ZERO,
                size: panko::Vec2::ZERO,
            });
            self.overflow = true;
            return;
        }
        self.events.push(input);
    }
}

pub fn decode(values: &[f32], surface: usize) -> Option<Input> {
    assert!(!values.is_empty() && values.len().is_multiple_of(INPUT_STRIDE));
    assert!(
        values.iter().all(|value| value.is_finite()),
        "nonfinite native input"
    );
    if (36.0..=41.0).contains(&values[0]) {
        assert!(
            values.len().is_multiple_of(INPUT_STRIDE * 2),
            "invalid pen sample packet"
        );
        let mut samples = Vec::with_capacity(values.len() / (INPUT_STRIDE * 2));
        let mut phase = 0;
        let mut flags = 0;
        let mut size = panko::Vec2::ZERO;
        for record in values.as_chunks::<{ INPUT_STRIDE * 2 }>().0 {
            let [
                kind,
                x,
                y,
                pressure,
                tilt,
                orientation,
                width,
                height,
                buttons,
                time_low,
                time_high,
                reserved,
            ] = *record;
            assert!(
                (36.0..=41.0).contains(&kind) && kind.fract() == 0.0 && reserved == 0.0,
                "invalid pen event"
            );
            phase = (kind - 36.0) as u8;
            flags = buttons as u32;
            size = vec2(width, height);
            samples.push(shrimply_preview_interaction_nori::surface::PointerSample {
                position: vec2(x, y),
                pressure: Some(pressure),
                tilt: Some(shrimply_preview_interaction_nori::surface::pen_tilt(
                    tilt,
                    orientation,
                )),
                time_millis: (time_low as u32) | ((time_high as u32) << 16),
            });
        }
        return Some(Input::PreviewPen {
            phase,
            flags,
            size,
            samples,
        });
    }
    if (20.0..=23.0).contains(&values[0]) {
        return Some(Input::Graph(
            surface,
            GraphInput::Touch(touch_changes(values, 20.0)),
        ));
    }
    if (24.0..=30.0).contains(&values[0]) {
        let [kind, x, y, detail, flags, extra] = *values else {
            panic!("invalid graph pointer event")
        };
        assert_eq!(kind.fract(), 0.0, "invalid graph pointer phase");
        return Some(Input::Graph(
            surface,
            GraphInput::Pointer {
                kind: kind as u8,
                point: vec2(x, y),
                detail,
                flags: flags as u32,
                extra,
            },
        ));
    }
    if values[0] == 3.0 {
        return Some(Input::Scene(Event::Cancel));
    }
    if values[0] < 4.0 {
        return Some(Input::Scene(Event::Touch(touch_changes(values, 0.0))));
    }
    if (15.0..=18.0).contains(&values[0]) {
        return Some(Input::PreviewTouch {
            changes: touch_changes(values, 15.0),
            size: vec2(values[4], values[5]),
        });
    }
    let [kind, x, y, detail, flags, extra] = *values else {
        panic!("invalid native pointer event")
    };
    let point = vec2(x, y);
    if kind == 42.0 {
        use shrimply_preview_interaction_nori::surface::{Key, KeyState, KeyboardEvent};
        // Android KEYCODE_* values are native metadata, not editor shortcuts.
        const BACKSPACE: i32 = 67;
        const DELETE: i32 = 112;
        const ESCAPE: i32 = 111;
        const ENTER: i32 = 66;
        const SPACE: i32 = 62;
        const TAB: i32 = 61;
        const CONTROL_LEFT: i32 = 113;
        const CONTROL_RIGHT: i32 = 114;
        const SHIFT_LEFT: i32 = 59;
        const SHIFT_RIGHT: i32 = 60;
        const ALT_LEFT: i32 = 57;
        const ALT_RIGHT: i32 = 58;
        let character = char::from_u32(y as u32).filter(|character| *character != '\0');
        let key = match x as i32 {
            BACKSPACE => Key::Backspace,
            DELETE => Key::Delete,
            ESCAPE => Key::Escape,
            ENTER => Key::Enter,
            SPACE => Key::Space,
            TAB => Key::Tab,
            CONTROL_LEFT | CONTROL_RIGHT => Key::Control,
            SHIFT_LEFT | SHIFT_RIGHT => Key::Shift,
            ALT_LEFT | ALT_RIGHT => Key::Alt,
            _ => character.map_or(Key::Unknown, Key::Character),
        };
        let modifiers = preview_modifiers(detail as u32);
        return Some(Input::PreviewKey {
            event: KeyboardEvent {
                key,
                state: if flags == 0.0 {
                    KeyState::Pressed
                } else {
                    KeyState::Released
                },
                repeat: extra != 0.0,
                modifiers,
            },
            chord: android_chord(x as i32, y as u32, detail as u32),
        });
    }
    if kind == 19.0 {
        return Some(Input::PreviewContext {
            point,
            touch: extra as u32 & 1 != 0,
        });
    }
    if kind == 31.0 {
        return Some(Input::PreviewScroll {
            position: point,
            delta: vec2(detail, flags),
            flags: extra as u32,
        });
    }
    if (11.0..=14.0).contains(&kind) || kind == 32.0 || kind == 33.0 {
        assert_eq!(kind.fract(), 0.0, "invalid preview input phase");
        return Some(Input::Preview {
            flags: extra as u32,
            phase: if kind == 32.0 {
                4
            } else if kind == 33.0 {
                5
            } else {
                (kind - 11.0) as u8
            },
            position: point,
            size: vec2(detail, flags),
        });
    }
    let modifiers = TimelineModifiers {
        ctrl: flags as u32 & 1 != 0,
        shift: flags as u32 & 2 != 0,
    };
    Some(Input::Scene(match kind {
        4.0 => Event::Motion { point, modifiers },
        5.0 => Event::Press {
            point,
            button: if detail == 1.0 {
                PointerButton::Middle
            } else {
                PointerButton::Primary
            },
            double: detail == 2.0,
            modifiers,
        },
        6.0 => Event::Release {
            point,
            button: if detail == 1.0 {
                PointerButton::Middle
            } else {
                PointerButton::Primary
            },
            modifiers,
        },
        7.0 => {
            let input = if flags as u32 & 4 != 0 {
                TimelineScrollInput::Surface
            } else {
                TimelineScrollInput::Wheel
            };
            let scale = if input == TimelineScrollInput::Wheel {
                shrimply_timeline_nori::metrics::SCROLL_PIXELS_PER_STEP as f32
            } else {
                1.0
            };
            Event::Scroll(TimelineScrollEvent {
                delta: vec2(detail, extra) * scale,
                ctrl: input == TimelineScrollInput::Wheel && modifiers.ctrl,
                pointer: Some(point),
                input,
            })
        }
        8.0 => {
            if x as i32 == 111 {
                // KEYCODE_ESCAPE
                return Some(Input::Key(KeyAction::Cancel));
            }
            return android_chord(x as i32, detail as u32, flags as u32).map(Input::Shortcut);
        }
        9.0 => Event::Leave,
        10.0 => Event::ContextMenu {
            point,
            touch: false,
        },
        _ => panic!("unknown native input kind"),
    }))
}

pub fn preview_modifiers(flags: u32) -> shrimply_preview_interaction_nori::surface::Modifiers {
    use shrimply_preview_interaction_nori::surface::Modifiers;
    let mut modifiers = Modifiers::NONE;
    for (flag, modifier) in [
        (4, Modifiers::SHIFT),
        (8, Modifiers::CONTROL),
        (16, Modifiers::ALT),
        (32, Modifiers::META),
    ] {
        if flags & flag != 0 {
            modifiers |= modifier;
        }
    }
    modifiers
}

pub fn android_chord(key_code: i32, character: u32, flags: u32) -> Option<Chord> {
    let key = match key_code {
        19 => shortcuts::UP, // KEYCODE_DPAD_UP
        20 => shortcuts::DOWN,
        21 => shortcuts::LEFT,
        22 => shortcuts::RIGHT,
        62 => ' ',     // KEYCODE_SPACE
        67 => '\u{8}', // KEYCODE_DEL
        92 => shortcuts::PAGE_UP,
        93 => shortcuts::PAGE_DOWN,
        112 => '\u{7f}', // KEYCODE_FORWARD_DEL
        122 => shortcuts::HOME,
        123 => shortcuts::END,
        131..=142 => char::from_u32(shortcuts::F1 as u32 + (key_code - 131) as u32)?,
        _ => char::from_u32(character)?,
    };
    use shrimply_preview_interaction_nori::surface::Modifiers as NativeModifiers;
    let modifiers = preview_modifiers(flags);
    Chord::new(
        key,
        Modifiers {
            primary: modifiers.contains(NativeModifiers::CONTROL),
            secondary: modifiers.contains(NativeModifiers::META),
            alt: modifiers.contains(NativeModifiers::ALT),
            shift: modifiers.contains(NativeModifiers::SHIFT),
        },
    )
}

pub fn resolve_shortcut(
    preferences: &SharedPreferences,
    chord: Chord,
    scope: Scope,
) -> Option<Command> {
    shortcuts::resolve(preferences, scope, Platform::Android, chord)
}

pub fn key_input(preferences: &SharedPreferences, chord: Chord, scope: Scope) -> Option<Input> {
    let command = resolve_shortcut(preferences, chord, scope)?;
    Some(match scope {
        Scope::Editor => Input::History {
            redo: command == Command::Redo,
        },
        Scope::Playback => Input::Playback(command),
        Scope::Timeline => Input::Key(KeyAction::from_shortcut(command)),
        Scope::Preview => unreachable!("preview shortcuts write to native clipboard"),
    })
}

fn touch_changes(values: &[f32], offset: f32) -> Vec<TouchChange> {
    values
        .as_chunks::<INPUT_STRIDE>()
        .0
        .iter()
        .map(|value| {
            let phase = match value[0] - offset {
                0.0 => TouchPhase::Begin,
                1.0 => TouchPhase::Move,
                2.0 => TouchPhase::End,
                3.0 => TouchPhase::Cancel,
                _ => panic!("invalid native touch phase"),
            };
            assert!(value[3] >= 0.0 && value[3] < MAX_CONTACTS as f32 && value[3].fract() == 0.0);
            TouchChange {
                id: value[3] as u64,
                point: vec2(value[1], value[2]),
                phase,
            }
        })
        .collect()
}
