use super::*;
use crate::editor::{Layout, Player, layout::GAP};
use shrimply_components_core::layout::TRANSPORT_TIME_COLUMNS;
use shrimply_preview_interaction_nori::surface::{paint_toolbar, selected_paint};
use toolbar::{RailSlot, SideRail};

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
                    let side = SideRail::GTK.slot_size as f32;
                    let rect =
                        Rect::from_xywh(area.center().x - side / 2., area.top() + y, side, side);
                    frame_rate(ui, rect, &bar.frame_rate, tools.performance);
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
    fn layout(&self, bounds: Rect) -> impl Iterator<Item = (Slot<'_>, Rect)> {
        let metrics = SideRail::GTK;
        let side = metrics.slot_size as f32;
        let mut y = bounds.top() + metrics.padding as f32;
        self.slots().map(move |(slot, height)| {
            let rect = Rect::from_xywh(bounds.center().x - side / 2., y, side, height);
            y += height + metrics.spacing as f32;
            (slot, rect)
        })
    }

    fn slots(&self) -> impl Iterator<Item = (Slot<'_>, f32)> {
        let metrics = SideRail::GTK;
        let main = metrics.slots.into_iter().filter_map(|slot| match slot {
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
        main.chain(paint).map(move |slot| {
            let height = if matches!(slot, Slot::Divider) {
                1.
            } else {
                metrics.slot_size as f32
            };
            (slot, height)
        })
    }

    fn metrics(&self) -> (f32, Option<f32>) {
        let metrics = SideRail::GTK;
        let mut y = metrics.padding as f32;
        let mut fps_y = None;
        for (slot, height) in self.slots() {
            if matches!(slot, Slot::Main(RailSlot::FrameRate)) {
                fps_y = Some(y);
            }
            y += height + metrics.spacing as f32;
        }
        (y + (metrics.padding - metrics.spacing) as f32, fps_y)
    }
}

fn frame_rate(ui: &mut Ui<'_>, rect: Rect, rate: &str, selected: bool) {
    Button::new("Performance", Action::Performance)
        .style(ButtonStyle::TEXT)
        .selected(selected)
        .draw_with(ui, rect, |p, r, color| {
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                rate,
                FontId::proportional(SideRail::GTK.fps_font_size as f32).semibold(),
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
        let started = web_time::Instant::now();
        move |ui: &mut Ui<'_>, bounds: Rect, props: &Rail| {
            let ocr = props.tools.as_ref().map(|t| t.ocr).unwrap_or_default();
            let metrics = SideRail::GTK;
            for (slot, rect) in props.layout(bounds) {
                let foreground = ui.theme.colors.window_fg;
                let busy = |ui: &mut Ui<'_>| {
                    spinner::draw(
                        ui.painter.canvas(),
                        Rect::from_center_size(
                            rect.center(),
                            Vec2::splat(metrics.spinner_size as f32),
                        ),
                        foreground,
                        started.elapsed(),
                    );
                    ui.controls.animating = true;
                };
                let slot = match slot {
                    Slot::Paint(tool) => {
                        let button = Button::new(&tool.label, Action::Paint(tool.action))
                            .tooltip(&tool.label)
                            .style(ButtonStyle::TEXT);
                        let button = if tool.action == paint_toolbar::Action::Size {
                            button
                        } else {
                            button.selected(tool.active)
                        };
                        if let Some(name) = tool.icon {
                            ui.draw(
                                button.child(Icon::new(name).size(metrics.icon_size as f32)),
                                rect,
                            );
                        } else {
                            button.draw_with(ui, rect, |p, r, fg| {
                                if let Some(color) = tool.color {
                                    p.circle_filled(
                                        r.center(),
                                        metrics.content_size() as f32 * 0.5,
                                        color.into(),
                                    );
                                } else if let Some(text) = &tool.text {
                                    p.text(
                                        r.center(),
                                        Align2::CENTER_CENTER,
                                        text,
                                        FontId::label(),
                                        fg,
                                    );
                                }
                            });
                        }
                        continue;
                    }
                    Slot::Divider => RailSlot::Divider,
                    Slot::Main(slot) => slot,
                };
                match slot {
                    RailSlot::Status if props.loading => busy(ui),
                    RailSlot::Status => icon(
                        &ui.painter,
                        toolbar::READY_ICON,
                        rect.center(),
                        metrics.icon_size as f32,
                        foreground,
                    ),
                    RailSlot::FrameRate => continue,
                    RailSlot::Speed => ui.painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        &props.speed,
                        FontId::label().semibold(),
                        foreground.alpha_multiply(0.55),
                    ),
                    RailSlot::Divider => {
                        ui.painter
                            .rect_filled(rect, 0.0, foreground.alpha_multiply(0.15))
                    }
                    RailSlot::Guides => {
                        let prefs = prefs.clone();
                        let enabled = guides.get();
                        let toggle = Button::new(&props.guides, Action::Guides)
                            .tooltip(&props.guides)
                            .style(ButtonStyle::TEXT)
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
                            Button::new(toolbar::TEXT_SELECTION_LABEL, Action::TextSelection)
                                .tooltip(toolbar::TEXT_SELECTION_LABEL)
                                .style(ButtonStyle::TEXT)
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
    draw: impl FnOnce(&mut Ui<'_>),
) {
    if ui.theme.header_style().glass_actions {
        draw(ui);
    } else {
        layer.draw(ui, bounds.outset(Vec2::splat(GAP / 2.)), &key, |ui, _| {
            draw(ui)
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
    let label = shrimply_i18n::text(label);
    ui.draw(
        Button::new(&label, action)
            .tooltip(&label)
            .disabled(disabled)
            .radius(if overlay { Radius::Full } else { Radius::Style })
            .style(ButtonStyle::ACTION)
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
        actions(layer, ui, rect, (icon, overlay), |ui| {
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
            // preview-gtk/fullscreen.rs wraps the playbar in an .osd.
            let overlay = ui.theme.on_screen_display();
            ui.painter.rect_filled(
                bounds.outset(Vec2::splat(-GAP)),
                22.,
                overlay.colors.window_bg,
            );
            ui.with_theme(overlay, |ui| self.controls(ui, bounds, player, mode));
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
        let start = row.left() + 3. * (BUTTON + GAP);
        let buttons = Rect::from_xywh(row.left(), y, start - row.left() - GAP, BUTTON);
        let mut steps = |ui: &mut Ui<'_>| {
            let key = (source, player.playing, overlay, disabled);
            actions(&mut self.steps, ui, buttons, key, |ui| {
                let play = if player.playing {
                    ("Pause", toolbar::PAUSE_ICON)
                } else {
                    ("Play", toolbar::PLAY_ICON)
                };
                for (i, spec) in [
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
                    let rect =
                        Rect::from_xywh(row.left() + i as f32 * (BUTTON + GAP), y, BUTTON, BUTTON);
                    action_button(ui, rect, spec, overlay, disabled);
                }
            })
        };
        // Register targets in GTK reading order in both orientations.
        if !stacked {
            steps(ui);
        }
        let end = if trailing.is_some() {
            row.right() - BUTTON - GAP
        } else {
            row.right()
        };
        let (position, duration) = if disabled {
            (panko_core::Time::ZERO, panko_core::Time::ZERO)
        } else {
            shrimply_preview_render_core::playback::visible_times(player, range)
        };
        let (width, cell) = if stacked {
            (row.right() - start, 0.0)
        } else {
            // Keep one button of travel on each side of the midpoint, even
            // when text scaling consumes the time label's spare columns.
            let min_seek = 2. * (BUTTON + ui.theme.scale_style(0., 0.).inset);
            let cell = Self::mono_cell_width(&mut self.mono_cell, ui.theme.style);
            let width = (TRANSPORT_TIME_COLUMNS as f32 * cell).min(end - start - GAP - min_seek);
            (width, cell)
        };
        let readout_key = (position, duration, stacked, width.to_bits());
        if self
            .readout
            .as_ref()
            .is_none_or(|(cached, _)| *cached != readout_key)
        {
            let mut text = time_format::playback_readout(position, duration, stacked);
            if !stacked && text.len() as f32 * cell > width {
                text = time_format::playback_readout(position, duration, true);
            }
            self.readout = Some((readout_key, text));
        }
        let readout = self.readout.as_ref().unwrap().1.as_str();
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
            let rect = Rect::from_xywh(row.right() - BUTTON, row.top(), BUTTON, BUTTON);
            Self::trailing(&mut self.trailing, ui, rect, trailing, overlay);
        }
        if stacked {
            steps(ui);
        }
    }
}
