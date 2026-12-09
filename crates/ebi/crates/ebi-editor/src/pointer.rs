use super::EditorBuffer;
use serde::Deserialize;
use std::time::Duration;

const TOUCH_SLOP: f32 = 8.0;
const TOUCH_HOLD: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Modifiers {
    pub control: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
pub struct Pointer {
    pub id: i32,
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub touch: bool,
    #[serde(default)]
    pub time: f64,
    #[serde(flatten)]
    pub modifiers: Modifiers,
    #[serde(default)]
    pub offset: usize,
    #[serde(default)]
    pub glyph_offset: Option<usize>,
    /// The viewport moved while the pointer extended a selection.
    #[serde(default)]
    pub autoscroll: bool,
}

impl Pointer {
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    pub fn time(self) -> Duration {
        Duration::try_from_secs_f64(self.time / 1000.0).unwrap_or_default()
    }

    fn position(self) -> [f32; 2] {
        [self.x, self.y]
    }
}

pub enum PointerMove {
    Ignored,
    Pending,
    Selection,
    Scroll { dx: f32, dy: f32 },
}

pub(super) struct Touch {
    down: Pointer,
    last: [f32; 2],
    scrolling: bool,
}

impl Touch {
    fn moved(&self, pointer: Pointer) -> bool {
        (pointer.x - self.down.x).hypot(pointer.y - self.down.y) >= TOUCH_SLOP
    }

    fn can_select(&self, pointer: Pointer) -> bool {
        self.down.id == pointer.id && !self.scrolling && !self.moved(pointer)
    }

    fn held(&self, pointer: Pointer) -> bool {
        pointer.time().saturating_sub(self.down.time()) >= TOUCH_HOLD
    }
}

impl EditorBuffer {
    pub fn pointer_down(&mut self, pointer: Pointer) -> bool {
        if pointer.touch {
            self.press = None;
            self.touch = Some(Touch {
                down: pointer,
                last: pointer.position(),
                scrolling: false,
            });
            return false;
        }
        if pointer.modifiers.control
            && let Some(offset) = pointer.glyph_offset
            && let Some(definition) = self.definition_at_glyph(offset)
        {
            // A jump must reveal a declaration hidden inside a folded region.
            let target = crate::byte_at_utf16(self.source(), definition);
            let before = self.folds.len();
            self.folds.retain(|fold| !fold.contains(&target));
            if self.folds.len() != before {
                self.display = None;
                self.revision += 1;
            }
            self.mouse = None;
            self.press = None;
            self.move_utf16(definition, false);
            return true;
        }
        self.mouse = Some(pointer.id);
        self.pointer_press(
            pointer.offset,
            pointer.position(),
            pointer.time(),
            pointer.modifiers.shift,
        );
        true
    }

    pub fn pointer_move(&mut self, pointer: Pointer) -> PointerMove {
        if !pointer.touch {
            if self.mouse != Some(pointer.id) {
                return PointerMove::Ignored;
            }
            if pointer.autoscroll
                && let Some(press) = &mut self.press
            {
                press.dragged = true;
            }
            self.pointer_drag(pointer.offset, pointer.position());
            return PointerMove::Selection;
        }
        let Some(touch) = self
            .touch
            .as_mut()
            .filter(|touch| touch.down.id == pointer.id)
        else {
            return PointerMove::Ignored;
        };
        touch.scrolling |= touch.moved(pointer);
        if !touch.scrolling {
            return PointerMove::Pending;
        }
        let [x, y] = std::mem::replace(&mut touch.last, pointer.position());
        PointerMove::Scroll {
            dx: x - pointer.x,
            dy: y - pointer.y,
        }
    }

    pub fn pointer_up(&mut self, pointer: Pointer) -> bool {
        if !pointer.touch {
            if self.mouse == Some(pointer.id) {
                self.mouse = None;
            }
            return false;
        }
        let Some(touch) = self.take_touch(pointer.id) else {
            return false;
        };
        if !touch.can_select(pointer) {
            return false;
        }
        if touch.held(pointer) {
            self.pointer_hold(pointer.offset);
        } else {
            self.move_utf16(pointer.offset, false);
        }
        true
    }

    pub fn pointer_is_tap(&self, pointer: Pointer) -> bool {
        pointer.touch
            && self
                .touch
                .as_ref()
                .is_some_and(|touch| touch.can_select(pointer) && !touch.held(pointer))
    }

    pub fn pointer_cancel(&mut self, pointer: Pointer) {
        if pointer.touch {
            self.take_touch(pointer.id);
        } else if self.mouse == Some(pointer.id) {
            self.mouse = None;
            self.press = None;
        }
    }

    pub fn pointer_long_press(&mut self, pointer: Pointer) -> bool {
        if !self
            .touch
            .as_ref()
            .is_some_and(|touch| touch.can_select(pointer))
        {
            return false;
        }
        self.touch = None;
        self.pointer_hold(pointer.offset);
        true
    }

    fn take_touch(&mut self, id: i32) -> Option<Touch> {
        self.touch.as_ref().filter(|touch| touch.down.id == id)?;
        self.touch.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touch_distinguishes_taps_holds_and_swipes() {
        let mut editor = EditorBuffer::script("first second".into());
        editor.move_utf16(2, false);
        let touch = Pointer {
            id: 1,
            touch: true,
            offset: 8,
            ..Pointer::default()
        };
        assert!(!editor.pointer_down(touch));
        assert_eq!(editor.caret_utf16(), 2);
        let swipe = Pointer { y: -30.0, ..touch };
        assert!(matches!(
            editor.pointer_move(swipe),
            PointerMove::Scroll { dx: 0.0, dy: 30.0 }
        ));
        assert!(!editor.pointer_up(swipe));
        assert_eq!(editor.caret_utf16(), 2);

        editor.pointer_down(touch);
        assert!(editor.pointer_up(touch));
        assert_eq!(editor.caret_utf16(), 8);

        editor.pointer_down(touch);
        assert!(editor.pointer_up(Pointer {
            time: 550.0,
            ..touch
        }));
        assert_eq!(editor.anchor_utf16()..editor.caret_utf16(), 6..12);

        editor.pointer_down(touch);
        editor.pointer_cancel(touch);
        assert!(!editor.pointer_up(touch));
        assert_eq!(editor.anchor_utf16()..editor.caret_utf16(), 6..12);
    }
    #[test]
    fn forwards_all_modifiers_and_control_click_jumps_without_starting_selection() {
        let source = "let total = 1\nlet result = total + 1";
        let mut editor = EditorBuffer::script(source.into());
        let occurrence = source.rfind("total").unwrap();
        let glyph = editor.display().offset(occurrence, true);
        assert_eq!(
            editor.definition_link(glyph),
            Some(glyph..glyph + "total".len())
        );
        let inlay = editor
            .display()
            .offset(source.find("total").unwrap() + "total".len(), false);
        assert!(editor.definition_link(inlay).is_none());
        let pointer = Pointer::from_json(&format!(
            r#"{{"id":1,"x":0,"y":0,"offset":{occurrence},"glyph_offset":{glyph},"control":true,"alt":true,"shift":true,"meta":true}}"#,
        )).unwrap();
        assert!(
            pointer.modifiers.control
                && pointer.modifiers.alt
                && pointer.modifiers.shift
                && pointer.modifiers.meta
        );
        assert!(editor.pointer_down(pointer));
        assert_eq!(editor.caret_utf16(), source.find("total").unwrap());
        assert!(editor.selection_utf16().is_empty());
        assert!(matches!(editor.pointer_move(pointer), PointerMove::Ignored));
    }
}
