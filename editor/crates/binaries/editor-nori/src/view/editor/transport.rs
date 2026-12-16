use super::*;
use crate::editor::{Layout, Player, layout::GAP};
use nori_ui::ToolRail;
use shrimply_preview_interaction_nori::surface::{paint_toolbar, selected_paint};
use toolbar::{RAIL_SLOTS, RailSlot};

pub(crate) struct PlaybackControls {
    pub(super) inspect: Playbar,
    rail: View<Action, Theme, Rail>,
    pub(crate) scroll: nori_ui::VirtualList,
    transport: Playbar,
}

impl PlaybackControls {
    pub(crate) fn new(mount: &Mount, prefs: SharedPreferences, guides: ReadSignal<bool>) -> Self {
        Self {
            rail: rail(mount, prefs, guides),
            scroll: Default::default(),
            transport: Playbar::new(mount),
            inspect: Playbar::new(mount),
        }
    }

    fn draw_rail(
        &mut self,
        ui: &mut Ui<'_>,
        bounds: Rect,
        bar: toolbar::Presentation,
        tools: Option<Tools>,
    ) {
        let props = Rail {
            loading: bar.loading,
            speed: bar.speed,
            guides: bar.guides,
            tools,
        };
        let (height, fps_y) = props.metrics();
        nori_ui::ScrollView::new(bounds).show(
            ui,
            &mut self.scroll,
            height,
            |ui, bounds, offset| {
                let area =
                    Rect::from_xywh(bounds.left(), bounds.top() - offset, bounds.width(), height);
                // The live FPS changes on almost every rendered frame.
                if let (Some(tools), Some(y)) = (&props.tools, fps_y) {
                    frame_rate(
                        ui,
                        ToolRail::slot_at(area, y),
                        &bar.frame_rate,
                        tools.performance,
                    );
                }
                self.rail.draw(ui, area, &props);
            },
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn revision(
        &mut self,
        ui: &mut Ui<'_>,
        bounds: Rect,
        playback: &crate::editor::inspect::Playback,
        visible: bool,
    ) -> Rect {
        let transport = crate::editor::layout::transport_bounds(bounds);
        let player = player_state::snapshot(&playback.state);
        self.transport.draw(ui, transport, player, Mode::Revision);
        let mut preview = bounds;
        preview.max.y = transport.top();
        if visible {
            let rail = crate::editor::layout::rail_bounds(preview);
            self.draw_rail(ui, rail, playback.video.media.toolbar(), None);
            preview.min.x = rail.right();
        } else {
            self.scroll.detach();
        }
        preview
    }
}

pub(super) fn draw(editor: &mut Editor, ui: &mut Ui<'_>, layout: &Layout) {
    let player = player_state::snapshot(&editor.session.player_state);
    if let Some(bounds) = layout.rail {
        #[cfg(not(target_arch = "wasm32"))]
        let bar = editor.media.toolbar();
        #[cfg(not(target_arch = "wasm32"))]
        let ocr = editor.media.text_selection_toolbar();
        #[cfg(target_arch = "wasm32")]
        let bar = editor
            .media
            .video
            .toolbar
            .presentation(player.playback_speed);
        #[cfg(target_arch = "wasm32")]
        let ocr = toolbar::TextSelection::default();
        let performance = editor.session.performance_inspector_active();
        let next_paint = selected_paint(
            &editor.session.project.borrow(),
            editor.timeline.focused_video_address(),
            player.position,
        )
        .map(|(_, paint, time)| editor.surface.paint_toolbar(paint, time));
        if !matches!((&editor.paint, &next_paint), (Some(a), Some(b)) if Rc::ptr_eq(a, b)) {
            editor.paint = next_paint;
        }
        let tools = Tools {
            paint: editor.paint.clone().map(PtrRc),
            ocr,
            performance,
        };
        editor
            .layers
            .playback
            .draw_rail(ui, bounds, bar, Some(tools));
    } else {
        editor.layers.playback.scroll.detach();
        editor.paint = None;
    }
    if editor.fullscreen && editor.fullscreen_until.is_none() {
        return;
    }
    editor.layers.playback.transport.draw(
        ui,
        layout.transport,
        player,
        Mode::Editor {
            fullscreen: editor.fullscreen,
        },
    );
}

#[derive(Clone, PartialEq)]
struct Rail {
    loading: bool,
    speed: String,
    guides: String,
    tools: Option<Tools>,
}

#[derive(Clone, PartialEq)]
struct Tools {
    ocr: toolbar::TextSelection,
    performance: bool,
    paint: Option<PtrRc<paint_toolbar::Presentation>>,
}

enum Slot<'a> {
    Main(RailSlot),
    Paint(&'a paint_toolbar::Button),
    Divider,
}

impl Rail {
    fn slots(&self) -> impl Iterator<Item = Slot<'_>> {
        let main = RAIL_SLOTS.into_iter().filter_map(|slot| match slot {
            RailSlot::TextSelection if !self.tools.as_ref().is_some_and(|t| t.ocr.available) => {
                None
            }
            RailSlot::FrameRate if self.tools.is_none() => None,
            RailSlot::Divider => Some(Slot::Divider),
            _ => Some(Slot::Main(slot)),
        });
        let paint = self
            .tools
            .as_ref()
            .and_then(|t| t.paint.as_ref())
            .into_iter()
            .flat_map(|model| &model.0.buttons)
            .flat_map(|button| {
                button
                    .separator
                    .then_some(Slot::Divider)
                    .into_iter()
                    .chain([Slot::Paint(button)])
            });
        main.chain(paint)
    }

    fn metrics(&self) -> (f32, Option<f32>) {
        let mut rail = ToolRail::new(Rect::default());
        let mut fps_y = None;
        for slot in self.slots() {
            match slot {
                Slot::Divider => {
                    rail.divider_rect();
                }
                Slot::Main(RailSlot::FrameRate) => fps_y = Some(rail.slot().top()),
                _ => {
                    rail.slot();
                }
            }
        }
        (rail.height(), fps_y)
    }
}

fn frame_rate(ui: &mut Ui<'_>, rect: Rect, rate: &str, selected: bool) {
    ToolRail::button("Performance", Action::Performance)
        .selected(selected)
        .draw_with(ui, rect, |p, r, color| {
            p.text(
                r.center(),
                TextAnchor::Center,
                rate,
                FontId::proportional(10.).semibold(),
                color,
            )
        });
}

fn rail(
    mount: &Mount,
    prefs: SharedPreferences,
    guides: ReadSignal<bool>,
) -> View<Action, Theme, Rail> {
    mount.component(move |_| {
        move |ui: &mut Ui<'_>, bounds: Rect, props: &Rail| {
            let ocr = props.tools.as_ref().map(|t| t.ocr).unwrap_or_default();
            let mut rail = ToolRail::new(bounds);
            for slot in props.slots() {
                let slot = match slot {
                    Slot::Divider => {
                        rail.divider(ui);
                        continue;
                    }
                    Slot::Paint(tool) => {
                        let rect = rail.slot();
                        let button = ToolRail::button(&tool.label, Action::Paint(tool.action));
                        let button = if tool.action == paint_toolbar::Action::Size {
                            button
                        } else {
                            button.selected(tool.active)
                        };
                        if let Some(name) = tool.icon {
                            ui.draw(button.child(Icon::new(name)), rect);
                        } else {
                            button.draw_with(ui, rect, |p, r, fg| {
                                if let Some(color) = tool.color {
                                    p.circle_filled(
                                        r.center(),
                                        (ToolRail::BUTTON - 8.) * 0.5,
                                        color.into(),
                                    );
                                } else if let Some(text) = &tool.text {
                                    p.text(
                                        r.center(),
                                        TextAnchor::Center,
                                        text,
                                        FontId::label(),
                                        fg,
                                    );
                                }
                            });
                        }
                        continue;
                    }
                    Slot::Main(slot) => slot,
                };
                let rect = rail.slot();
                let foreground = ui.theme.colors.window_fg;
                let busy = |ui: &mut Ui<'_>| {
                    ui.draw(
                        nori_ui::Spinner::default(),
                        Rect::from_center_size(rect.center(), Vec2::splat(Icon::SIZE)),
                    );
                };
                match slot {
                    RailSlot::Status if props.loading => busy(ui),
                    RailSlot::Status => nori_ui::icon(
                        &ui.painter,
                        toolbar::READY_ICON,
                        Rect::from_center_size(rect.center(), Vec2::splat(Icon::SIZE)),
                        foreground,
                    ),
                    RailSlot::FrameRate => continue,
                    RailSlot::Speed => ui.painter.text(
                        rect.center(),
                        TextAnchor::Center,
                        &props.speed,
                        FontId::label().semibold(),
                        foreground.alpha_multiply(0.55),
                    ),
                    RailSlot::Divider => unreachable!(),
                    RailSlot::Guides => {
                        let prefs = prefs.clone();
                        let enabled = guides.get();
                        let toggle = ToolRail::button(&props.guides, Action::Guides)
                            .selected(enabled)
                            .on_click(move || {
                                shrimply_editor_state::preferences::set_preview_guides_visible(
                                    &prefs, !enabled,
                                )
                            });
                        ui.draw(toggle.child(Icon::new(toolbar::GUIDE_ICON)), rect);
                    }
                    RailSlot::TextSelection => {
                        let button =
                            ToolRail::button(toolbar::TEXT_SELECTION_LABEL, Action::TextSelection)
                                .selected(ocr.enabled);
                        if ocr.recognizing {
                            ui.draw(
                                button.disabled(true).child(|ui: &mut Ui<'_>, _| busy(ui)),
                                rect,
                            );
                        } else {
                            ui.draw(button.child(Icon::new(toolbar::TEXT_SELECTION_ICON)), rect);
                        }
                    }
                }
            }
        }
    })
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Editor {
        fullscreen: bool,
    },
    Inspect(Option<[panko_core::Time; 2]>),
    #[cfg(not(target_arch = "wasm32"))]
    Revision,
}

pub(super) struct Playbar {
    steps: Layer<Action, (Player, bool, bool, bool)>,
    trailing: Layer<Action, (ActionIcon, bool)>,
    playback_label: std::borrow::Cow<'static, str>,
    mono_cell: Option<((ika::fonts::FontEpoch, nori_ui::Style, u32), f32)>,
    readout: Option<((panko_core::Time, panko_core::Time, bool, u32), String)>,
}

// A lens samples the actual scene underneath the button. An isolated
// transparent texture cannot supply that backdrop.
fn actions<K: Copy + PartialEq>(
    layer: &mut Layer<Action, K>,
    ui: &mut Ui<'_>,
    bounds: Rect,
    key: K,
    draw: impl FnOnce(&mut Ui<'_>, Rect),
) {
    if ui.theme.header_style().glass_actions {
        draw(ui, bounds);
    } else {
        let pad = Vec2::splat(GAP / 2.);
        layer.draw_local(ui, bounds.outset(pad), &key, |ui, local| {
            draw(ui, local.outset(-pad))
        });
    }
}

type ActionIcon = (Action, &'static str, &'static str);
const INFO: ActionIcon = (Action::InspectInfo, "Info", "info-outline-symbolic");

fn action_button(
    ui: &mut Ui<'_>,
    rect: Rect,
    (action, label, name): ActionIcon,
    overlay: bool,
    disabled: bool,
) {
    use nori_ui::button::Radius;
    icon_button(
        ui,
        rect,
        (action, label, name),
        ButtonStyle::ACTION,
        if overlay { Radius::Full } else { Radius::Style },
        disabled,
    );
}

fn icon_button(
    ui: &mut Ui<'_>,
    rect: Rect,
    (action, label, name): ActionIcon,
    style: ButtonStyle,
    radius: nori_ui::button::Radius,
    disabled: bool,
) {
    let label = shrimply_i18n::text(label);
    ui.draw(
        Button::new(&label, action)
            .tooltip(&label)
            .disabled(disabled)
            .radius(radius)
            .style(style)
            .child(Icon::new(name)),
        rect,
    );
}

impl Playbar {
    pub(super) fn info(&mut self, ui: &mut Ui<'_>, rect: Rect) {
        Self::trailing(&mut self.trailing, ui, rect, INFO, false);
    }

    fn trailing(
        layer: &mut Layer<Action, (ActionIcon, bool)>,
        ui: &mut Ui<'_>,
        rect: Rect,
        icon: ActionIcon,
        overlay: bool,
    ) {
        actions(layer, ui, rect, (icon, overlay), |ui, rect| {
            action_button(ui, rect, icon, overlay, false)
        });
    }

    fn new(mount: &Mount) -> Self {
        Self {
            steps: mount.layer(),
            trailing: mount.layer(),
            playback_label: shrimply_i18n::text("Playback"),
            mono_cell: None,
            readout: None,
        }
    }

    fn mono_cell_width(
        cache: &mut Option<((ika::fonts::FontEpoch, nori_ui::Style, u32), f32)>,
        style: nori_ui::Style,
    ) -> f32 {
        let key = (
            ika::fonts::portable::epoch(),
            style,
            nori_ui::canvas::sp(1.0).to_bits(),
        );
        if let Some((cached, width)) = *cache
            && cached == key
        {
            return width;
        }
        let width = FontId::monospace().width("0");
        *cache = Some((key, width));
        width
    }

    pub(super) fn draw(
        &mut self,
        ui: &mut Ui<'_>,
        bounds: Rect,
        player: player_state::Snapshot,
        mode: Mode,
    ) {
        if matches!(mode, Mode::Editor { fullscreen: true }) {
            let overlay = ui.theme.on_screen_display();
            ui.with_theme(overlay, |ui| {
                ui.overlay_surface(
                    bounds.outset(Vec2::splat(-GAP)),
                    22.,
                    overlay.colors.window_bg,
                );
                self.controls(ui, bounds, player, mode);
            });
        } else {
            self.controls(ui, bounds, player, mode);
        }
    }

    fn controls(
        &mut self,
        ui: &mut Ui<'_>,
        bounds: Rect,
        player: player_state::Snapshot,
        mode: Mode,
    ) {
        let (source, range, trailing) = match mode {
            Mode::Editor { fullscreen: false } => (
                Player::Main,
                None,
                Some((
                    Action::Fullscreen,
                    "Fullscreen preview",
                    toolbar::FULLSCREEN_ICON,
                )),
            ),
            Mode::Editor { fullscreen: true } => (
                Player::Main,
                None,
                Some((Action::Fullscreen, "Restore preview", toolbar::RESTORE_ICON)),
            ),
            Mode::Inspect(range) => (Player::Inspect, range, Some(INFO)),
            #[cfg(not(target_arch = "wasm32"))]
            Mode::Revision => (Player::Main, None, None),
        };
        let disabled = matches!(mode, Mode::Inspect(None));
        let overlay = matches!(mode, Mode::Editor { fullscreen: true });
        let stacked = crate::editor::layout::stacked_transport(bounds.width());
        let row = bounds.outset(if overlay {
            vec2(-GAP - 8., -GAP - 4.)
        } else {
            Vec2::splat(-GAP)
        });
        let y = row.bottom() - BUTTON;
        let (group_size, stride) = if ui.theme.header_style().glass_actions {
            (
                WindowHeader::action_group_size(3),
                WindowHeader::ACTION_STRIDE,
            )
        } else {
            (vec2(3. * BUTTON + 2. * GAP, BUTTON), BUTTON + GAP)
        };
        let offset = (BUTTON - group_size.y) * 0.5;
        let buttons = Rect::from_min_size(vec2(row.left(), y + offset), group_size);
        let start = buttons.right() + GAP;
        let mut steps = |ui: &mut Ui<'_>| {
            let key = (source, player.playing, overlay, disabled);
            actions(&mut self.steps, ui, buttons, key, |ui, local| {
                let play = if player.playing {
                    ("Pause", toolbar::PAUSE_ICON)
                } else {
                    ("Play", toolbar::PLAY_ICON)
                };
                ui.action_group(local, |ui, group_radius| {
                    for (i, (action, label, name)) in [
                        (
                            Action::Previous(source),
                            "Step back one frame",
                            toolbar::STEP_BACK_ICON,
                        ),
                        (Action::Play(source), play.0, play.1),
                        (
                            Action::Next(source),
                            "Step forward one frame",
                            toolbar::STEP_FORWARD_ICON,
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let rect = Rect::from_xywh(
                            local.left() + i as f32 * stride,
                            local.top(),
                            local.height(),
                            local.height(),
                        );
                        icon_button(
                            ui,
                            rect,
                            (action, label, name),
                            ButtonStyle::ACTION,
                            if overlay {
                                nori_ui::button::Radius::Full
                            } else {
                                group_radius
                            },
                            disabled,
                        );
                    }
                });
            })
        };
        if !stacked {
            steps(ui);
        }
        let end = if trailing.is_some() {
            row.right() - group_size.y - GAP
        } else {
            row.right()
        };
        let (position, duration) = if disabled {
            (panko_core::Time::ZERO, panko_core::Time::ZERO)
        } else {
            shrimply_preview_render_core::playback::visible_times(player, range)
        };
        let (max_width, cell) = if stacked {
            (row.right() - start, 0.0)
        } else {
            // Keep one button of travel on each side of the midpoint, even
            // when text scaling consumes the time label's spare columns.
            let min_seek = 2. * (BUTTON + ui.theme.scale_style(0., 0.).inset);
            let cell = Self::mono_cell_width(&mut self.mono_cell, ui.theme.style);
            ((end - start - GAP - min_seek).max(0.0), cell)
        };
        let readout_key = (position, duration, stacked, max_width.to_bits());
        if self
            .readout
            .as_ref()
            .is_none_or(|(cached, _)| *cached != readout_key)
        {
            let mut text = time_format::playback_readout(position, duration, stacked);
            if !stacked && text.len() as f32 * cell > max_width {
                text = time_format::playback_readout(position, duration, true);
            }
            self.readout = Some((readout_key, text));
        }
        let readout = self.readout.as_ref().unwrap().1.as_str();
        let width = if stacked {
            max_width
        } else {
            (readout.len() as f32 * cell).ceil().min(max_width)
        };
        let time = Rect::from_xywh(if stacked { start } else { end - width }, y, width, BUTTON);
        let seek_start = if stacked { row.left() } else { start };
        let seek_end = if stacked { end } else { time.left() - GAP };
        let seek = Rect::from_xywh(
            seek_start,
            row.top(),
            (seek_end - seek_start).max(0.0),
            BUTTON,
        );
        let fraction = panko_core::time_ratio_f64(position, duration.max(position)) as f32;
        ui.draw(
            nori_ui::scale::Scale::new(&self.playback_label, Action::Seek(source), fraction)
                .disabled(disabled),
            seek,
        );
        ui.draw(
            nori_ui::Readout {
                text: readout,
                trailing: stacked,
            },
            time,
        );
        if let Some(trailing) = trailing {
            let rect = Rect::from_min_size(
                vec2(row.right() - group_size.y, row.top() + offset),
                Vec2::splat(group_size.y),
            );
            Self::trailing(&mut self.trailing, ui, rect, trailing, overlay);
        }
        if stacked {
            steps(ui);
        }
    }
}
