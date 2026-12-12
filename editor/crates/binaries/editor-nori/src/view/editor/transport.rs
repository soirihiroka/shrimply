use super::*;
use crate::editor::{Layout, Player, layout::GAP};
use shrimply_components_core::layout::transport_stacked;
use shrimply_preview_interaction_nori::surface::{paint_toolbar, selected_paint};
use toolbar::{RailSlot, SideRail};

pub(crate) struct PlaybackControls {
    rail: View<Action, Theme, Rail>,
    viewport: Option<Rect>,
    scroll: nori::virtual_list::VirtualList,
    limit: f32,
    transport: View<Action, Theme, Transport>,
}

impl PlaybackControls {
    pub(crate) fn new(mount: &Mount, prefs: SharedPreferences, guides: ReadSignal<bool>) -> Self {
        Self {
            rail: rail(mount, prefs, guides),
            viewport: None,
            scroll: Default::default(),
            limit: 0.,
            transport: mount.component(|_| playback),
        }
    }

    fn draw_rail(&mut self, ui: &mut Ui<'_>, bounds: Rect, mut props: Rail) {
        self.viewport = Some(bounds);
        self.limit = (props.height() - bounds.height()).max(0.);
        self.scroll.scroll(0., self.limit, false);
        props.offset = self.scroll.offset();
        ui.with_vertical_scroll(bounds, |ui| self.rail.draw(ui, bounds, &props));
    }

    pub(crate) fn scrollable_at(&self, position: Vec2) -> bool {
        self.limit > 0. && self.viewport.is_some_and(|rect| rect.contains(position))
    }

    pub(crate) fn scroll_at(&mut self, position: Vec2, delta: f32) -> bool {
        if !self.viewport.is_some_and(|rect| rect.contains(position)) {
            return false;
        }
        self.scroll.scroll(delta, self.limit, false);
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn revision(
        &mut self,
        ui: &mut Ui<'_>,
        bounds: Rect,
        appearance: Appearance,
        playback: &crate::editor::inspect::Playback,
        visible: bool,
    ) -> Rect {
        let skin = (appearance, ui.theme.colors.headerbar_bg);
        let transport = crate::editor::layout::transport_bounds(bounds);
        let player = player_state::snapshot(&playback.state);
        self.transport.draw(ui, transport, &(skin, player, None));
        let mut preview = bounds;
        preview.max.y = transport.top();
        if visible {
            let rail = crate::editor::layout::rail_bounds(preview);
            let props = Rail::new(skin, playback.video.media.toolbar());
            self.draw_rail(ui, rail, props);
            preview.min.x = rail.right();
        } else {
            self.viewport = None;
        }
        preview
    }
}

pub(super) fn draw(editor: &mut Editor, ui: &mut Ui<'_>, layout: &Layout, skin: Skin) {
    let player = player_state::snapshot(&editor.session.player_state);
    if let Some(bounds) = layout.rail {
        #[cfg(not(target_arch = "wasm32"))]
        let bar = editor.media.toolbar();
        #[cfg(not(target_arch = "wasm32"))]
        let ocr = editor.media.text_selection_toolbar();
        #[cfg(target_arch = "wasm32")]
        let bar = toolbar::Presentation::idle(player.playback_speed);
        #[cfg(target_arch = "wasm32")]
        let ocr = toolbar::TextSelection::default();
        let performance = editor.session.performance_inspector_active();
        editor.paint = selected_paint(
            &editor.session.project.borrow(),
            editor.timeline.focused_video_address(),
            player.position,
        )
        .map(|(_, paint, time)| editor.surface.paint_toolbar(paint, time));
        let props = Rail {
            paint: editor.paint.clone(),
            ocr,
            performance: Some(performance),
            ..Rail::new(skin, bar)
        };
        editor.layers.playback.draw_rail(ui, bounds, props);
    } else {
        editor.layers.playback.viewport = None;
        editor.paint = None;
    }
    if editor.fullscreen && editor.fullscreen_until.is_none() {
        return;
    }
    editor.layers.playback.transport.draw(
        ui,
        layout.transport,
        &(skin, player, Some(editor.fullscreen)),
    );
}

#[derive(Clone, PartialEq)]
struct Rail {
    skin: Skin,
    loading: bool,
    frame_rate: String,
    speed: String,
    guides: String,
    ocr: toolbar::TextSelection,
    performance: Option<bool>,
    paint: Option<Rc<paint_toolbar::Presentation>>,
    offset: f32,
}

enum Slot<'a> {
    Main(RailSlot),
    Paint(&'a paint_toolbar::Button),
    Divider,
}

impl Rail {
    fn new(skin: Skin, bar: toolbar::Presentation) -> Self {
        Self {
            skin,
            loading: bar.loading,
            frame_rate: bar.frame_rate,
            speed: bar.speed,
            guides: bar.guides,
            ocr: Default::default(),
            performance: None,
            paint: None,
            offset: 0.,
        }
    }

    fn slots(&self) -> impl Iterator<Item = (Slot<'_>, f32)> {
        let metrics = SideRail::GTK;
        let main = metrics.slots.into_iter().filter_map(|slot| match slot {
            RailSlot::TextSelection if !self.ocr.available => None,
            RailSlot::FrameRate if self.performance.is_none() => None,
            RailSlot::Divider => Some(Slot::Divider),
            _ => Some(Slot::Main(slot)),
        });
        let paint = self
            .paint
            .iter()
            .flat_map(|model| &model.buttons)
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

    fn height(&self) -> f32 {
        let metrics = SideRail::GTK;
        (2 * metrics.padding - metrics.spacing) as f32
            + self
                .slots()
                .map(|(_, height)| height + metrics.spacing as f32)
                .sum::<f32>()
    }
}

fn rail(
    mount: &Mount,
    prefs: SharedPreferences,
    guides: ReadSignal<bool>,
) -> View<Action, Theme, Rail> {
    mount.component(move |_| {
        let started = web_time::Instant::now();
        move |ui: &mut Ui<'_>, bounds: Rect, props: &Rail| {
            let ocr = props.ocr;
            let metrics = SideRail::GTK;
            let side = metrics.slot_size as f32;
            let mut y = bounds.top() + metrics.padding as f32 - props.offset;
            for (slot, height) in props.slots() {
                let rect = Rect::from_xywh(bounds.center().x - side / 2.0, y, side, height);
                y += height + metrics.spacing as f32;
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
                    RailSlot::FrameRate => Button::new("Performance", Action::Performance)
                        .style(ButtonStyle::TEXT)
                        .selected(props.performance == Some(true))
                        .draw_with(ui, rect, |p, r, color| {
                            p.text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                &props.frame_rate,
                                FontId::proportional(metrics.fps_font_size as f32).semibold(),
                                color,
                            )
                        }),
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

type Transport = (Skin, player_state::Snapshot, Option<bool>);
fn playback(ui: &mut Ui<'_>, bounds: Rect, &(_, player, fullscreen): &Transport) {
    let original = ui.theme;
    if fullscreen == Some(true) {
        // preview-gtk/fullscreen.rs wraps the playbar in an .osd with
        // 8px outer margins, 4px/8px padding and circular buttons.
        let mut overlay = Theme::new(original.style, true);
        overlay.colors.window_fg = Color::<f32>::WHITE.alpha_multiply(0.9);
        overlay.colors.accent_bg = original.colors.accent_bg;
        ui.theme = overlay;
        ui.painter.rect_filled(
            bounds.outset(Vec2::splat(-GAP)),
            22.,
            Color::<f32>::BLACK.alpha_multiply(0.7),
        );
    }
    controls(ui, bounds, player, Player::Main, None, fullscreen);
    ui.theme = original;
}

pub(super) fn controls(
    ui: &mut Ui<'_>,
    bounds: Rect,
    player: player_state::Snapshot,
    source: Player,
    range: Option<[panko_core::Time; 2]>,
    fullscreen: Option<bool>,
) {
    let inspect = source == Player::Inspect;
    let stacked = inspect || transport_stacked(bounds.width());
    let overlay = fullscreen == Some(true);
    let row = bounds.outset(if overlay {
        vec2(-GAP - 8., -GAP - 4.)
    } else {
        Vec2::splat(-GAP)
    });
    let y = row.bottom() - BUTTON;
    let square = |x, y| Rect::from_xywh(x, y, BUTTON, BUTTON);
    let start = row.left() + 3.0 * (BUTTON + GAP);
    let radius = if overlay {
        nori_ui::button::Radius::Full
    } else {
        nori_ui::button::Radius::Style
    };
    let play = if player.playing {
        ("Pause", toolbar::PAUSE_ICON)
    } else {
        ("Play", toolbar::PLAY_ICON)
    };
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
        ui.draw(
            Button::new(&shrimply_i18n::text(label), action)
                .radius(radius)
                .style(ButtonStyle::ACTION)
                .child(Icon::new(name)),
            square(row.left() + i as f32 * (BUTTON + GAP), y),
        );
    }
    let end = if fullscreen.is_some() {
        row.right() - BUTTON - GAP
    } else {
        row.right()
    };
    let font = FontId::monospace();
    let columns = 34.0 * font.width("0");
    let width = if stacked {
        row.right() - start
    } else {
        columns.min(end - start - 40.0)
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
    let (position, duration) = shrimply_preview_render_core::playback::visible_times(player, range);
    let fraction = position.as_nonnegative_nanos() as f32
        / duration.max(position).as_nonnegative_nanos().max(1) as f32;
    ui.draw(
        nori_ui::scale::Scale {
            label: "Playback",
            axis: Axis::Horizontal,
            action: Action::Seek(source),
            fraction,
        },
        seek,
    );
    let readout = time_format::playback_readout(position, duration, stacked);
    let tw = font.width(&readout).min(time.width());
    ui.painter.system_text_ellipsized(
        Rect::from_xywh(
            if stacked {
                time.right() - tw
            } else {
                time.center().x - tw / 2.0
            },
            y,
            tw.ceil() + 1.0,
            BUTTON,
        ),
        &readout,
        font,
        ui.theme.colors.window_fg,
    );
    let Some(fullscreen) = fullscreen else {
        return;
    };
    let end_button = if inspect {
        Button::new("Info", Action::InspectInfo)
            .style(ButtonStyle::ACTION)
            .child(Icon::new("info-outline-symbolic"))
    } else {
        Button::new("Fullscreen preview", Action::Fullscreen)
            .radius(radius)
            .style(ButtonStyle::ACTION)
            .child(Icon::new(if fullscreen {
                toolbar::RESTORE_ICON
            } else {
                toolbar::FULLSCREEN_ICON
            }))
    };
    ui.draw(end_button, square(row.right() - BUTTON, row.top()));
}
