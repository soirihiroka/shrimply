mod inspector;
mod transport;
pub(crate) use transport::PlaybackControls;

use super::*;
use crate::cross_ui::editor::{EditorTitle, project_menu};
use crate::editor::{Editor, layout::BUTTON};
use nori_signals::ReadSignal;
use nori_ui::{Layer, Mount, View};
use shrimply_editor_state::preferences::SharedPreferences;
use shrimply_preview_render_core::playback::toolbar;
use shrimply_timeline_nori::{TimelineTools, ToolState, tools};
use std::{rc::Rc, sync::Arc};

pub(super) struct PtrRc<T: ?Sized>(pub Rc<T>);
impl<T: ?Sized> Clone for PtrRc<T> {
    fn clone(&self) -> Self {
        Self(Rc::clone(&self.0))
    }
}
impl<T: ?Sized> PartialEq for PtrRc<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

pub(crate) type PreviewOverlayLayer = Layer<Action, ()>;
type HeaderProps = (PtrRc<EditorTitle>, [bool; 3], (f32, f32), Option<u64>);
pub(crate) struct Layers {
    header: Layer<Action, HeaderProps>,
    tools: View<Action, Theme>,
    meter: Layer<Action, u64>,
    tracks: Layer<Action, ()>,
    pub(crate) preview_overlay: PreviewOverlayLayer,
    inspector_header: Layer<Action, inspector::Header>,
    pub(crate) inspector: Layer<Action, (usize, f32, Option<u64>)>,
    pub(crate) media_bin: nori_ui::RecycledList<Action, (usize, bool, u64)>,
    pub(crate) playback: PlaybackControls,
}

impl Layers {
    pub fn new(
        runtime: &nori_signals::Runtime,
        window: Arc<winit::window::Window>,
        prefs: SharedPreferences,
        state: ReadSignal<ToolState>,
        guides: ReadSignal<bool>,
    ) -> Self {
        let mount = Mount::new(runtime, move || window.request_redraw());
        Self {
            header: mount.layer(),
            meter: mount.layer(),
            tracks: mount.layer(),
            preview_overlay: mount.layer(),
            inspector_header: mount.layer(),
            inspector: mount.layer(),
            media_bin: nori_ui::RecycledList::default(),
            tools: tools::toolbar(
                &mount,
                TimelineTools::new(prefs.clone()),
                state,
                Action::Tool,
            ),
            playback: PlaybackControls::new(&mount, prefs, guides),
        }
    }
}

pub(super) struct Context<'a> {
    pub size: Vec2,
    pub scale: f32,
    pub header_height: f32,
    pub chrome: (f32, f32),
    pub gpu: &'a mut Gpu,
    pub nodes: &'a mut Nodes,
    pub status: &'a mut String,
    pub expression_expanded: bool,
    pub inspector_tab: &'a mut usize,
    pub inspector_scroll: &'a mut nori::virtual_list::VirtualList,
}

pub(super) fn draw(editor: &mut Editor, ui: &mut Ui<'_>, mut ctx: Context<'_>) {
    ui.controls.animating |= editor.panels.advance(editor.view, editor.scopes_visible);
    let layout = editor.layout(ctx.size, ctx.header_height);
    if !editor.fullscreen {
        header(editor, ui, &mut ctx);
    }
    let prefs = editor.render_prefs.clone();
    if let Err(error) =
        editor
            .preview()
            .draw_preview(&prefs.borrow(), ui, ctx.gpu, layout.preview, ctx.scale)
        && *ctx.status != error
    {
        tracing::warn!(%error,"Nori preview could not draw");
        *ctx.status = error;
    }
    ctx.nodes.push(("preview", "canvas", layout.preview));
    if !ctx.status.is_empty() {
        ui.painter
            .with_clip_rect(layout.preview)
            .system_text_ellipsized(
                Rect::from_xywh(
                    layout.preview.left() + 12.0,
                    layout.preview.top() + 12.0,
                    (layout.preview.width() - 24.0).max(0.0),
                    30.0,
                ),
                ctx.status.as_str(),
                FontId::body(),
                ui.theme.colors.window_fg,
            );
    }
    let covered = layout.preview_covered();
    if let Some(split) = &layout.scopes {
        if let Err(error) = editor.draw_scope(
            ctx.gpu,
            ui.painter.canvas(),
            split.trailing,
            ctx.scale,
            ui.theme.colors.dark,
        ) {
            *ctx.status = error;
        }
        ctx.nodes.push(("scopes", "canvas", split.trailing));
    }
    if !covered && let Some(split) = &layout.scopes {
        if let Some(list) = editor.scope.measure_elements(split.trailing.height()) {
            nori_ui::ScrollView::new(split.trailing).overlay(ui, list);
        }
    } else if let Some(list) = editor.scope.element_list() {
        list.detach();
    }
    let mut transport = |ui: &mut Ui<'_>| transport::draw(editor, ui, &layout);
    if covered {
        ui.without_input(transport);
        editor.layers.playback.scroll.detach();
    } else {
        transport(ui);
    }

    if let Some(panes) = &layout.inspector {
        panes.paint(ui, ui.colors().background);
        let bounds = panes.split.leading;
        ui.with_clip(bounds, |ui| inspector::draw(editor, ui, &mut ctx, bounds));

        ctx.nodes.push(("inspector", "panel", panes.split.leading));
    } else {
        ctx.inspector_scroll.detach();
    }
    if layout.timeline.is_some() {
        if let Some(bounds) = layout.track_toolbar {
            editor.layers.tools.draw(ui, bounds, &());
        }
        if let Some(bounds) = layout.meter {
            ctx.nodes.push(("audio-meter", "meter", bounds));
            editor
                .layers
                .meter
                .draw_local(ui, bounds, &editor.meter_revision, |ui, local| {
                    editor
                        .meter
                        .draw(ui.painter.canvas(), local.width(), local.height());
                });
        }
        if let Some(tracks) = layout.tracks {
            ctx.nodes.push(("timeline", "canvas", tracks));
            let timeline = &mut editor.timeline;
            if timeline.tracks_changed() {
                editor.layers.tracks.invalidate();
            }
            editor
                .layers
                .tracks
                .draw_local(ui, tracks, &(), |ui, local| {
                    timeline.set_theme(ui.theme);
                    nori_signals::untrack(|| {
                        timeline.draw_tracks(ui.painter.canvas(), local.size())
                    });
                });
            let canvas = ui.painter.canvas();
            canvas.save();
            canvas.clip_rect(ika_rect(tracks), ika::draw::Corners::Round(0.0));
            canvas.transform(Affine2::from_translation(tracks.min));
            timeline.draw_overlay(canvas, ui.theme.colors.accent_bg);
            canvas.restore();
            if let Some(at) = timeline.next_redraw() {
                ui.controls.redraw_at(at);
            }
        }
    }
    use crate::editor::Panel;
    for (panel, id) in [
        (Panel::Inspector, "inspector-divider"),
        (Panel::Scopes, "scopes-divider"),
        (Panel::Timeline, "timeline-divider"),
    ] {
        if let Some(split) = layout.handle(panel)
            && !(layout.overlay && panel == Panel::Scopes)
        {
            ctx.nodes
                .push((id, "separator", ui.resize_handle(split, false)));
        }
    }
}

fn header(editor: &mut Editor, ui: &mut Ui<'_>, ctx: &mut Context<'_>) {
    let (leading, trailing) = ctx.chrome;
    let bounds = Rect::from_xywh(0.0, 0.0, ctx.size.x, ctx.header_height);
    let toggles = [
        editor.view.inspector_visible,
        editor.view.timeline_visible,
        editor.scopes_visible,
    ];
    let props = (
        PtrRc(editor.title.clone()),
        toggles,
        ctx.chrome,
        editor
            .rename
            .as_ref()
            .map(nori_ui::text_entry::TextEntry::revision),
    );
    let mut paint = |ui: &mut Ui<'_>, bounds: Rect| {
        let start = if leading <= 10.0 { 6.0 } else { leading + 6.0 };
        let end = ctx.size.x - trailing - 6.0;
        let has_status = editor.title.saving || editor.title.save_error.is_some();
        let middle_left = start + 120.0;
        let middle_right = end - 80.0;
        let left = middle_left + if has_status { BUTTON } else { 0.0 };
        let right = middle_right - BUTTON;
        let raw_title = right - left;
        let title_width = if raw_title >= 48.0 {
            raw_title
                .min(168.0_f32.max(FontId::label().semibold().width(&editor.title.name) + 24.0))
        } else {
            0.0
        };
        let center = (ctx.size.x * 0.5).clamp(
            left + title_width / 2.0,
            (right - title_width / 2.0).max(left + title_width / 2.0),
        );
        let title =
            Rect::from_center_size(vec2(center, bounds.center().y), vec2(title_width, BUTTON));
        ui.painter
            .rect_filled(bounds, 0.0, ui.theme.colors.window_bg);
        let square = |x| Rect::from_xywh(x, bounds.center().y - BUTTON * 0.5, BUTTON, BUTTON);
        let group = Rect::from_min_max(square(start).min, square(start + 80.).max);
        ui.action_group(group.outset(vec2(2., 2.)), |ui, radius| {
            for (i, (action, name, label)) in [
                (
                    Action::Inspector,
                    "sidebar-show-symbolic",
                    "Toggle Inspector",
                ),
                (Action::Timeline, "panel-bottom-symbolic", "Toggle Timeline"),
                (
                    Action::Scopes,
                    "sidebar-show-right-symbolic",
                    "Toggle Scopes",
                ),
            ]
            .into_iter()
            .enumerate()
            {
                ui.draw(
                    Button::new(&shrimply_i18n::text(label), action)
                        .style(ButtonStyle::TEXT)
                        .radius(radius)
                        .selected(toggles[i])
                        .child(Icon::new(name)),
                    square(start + i as f32 * 40.0),
                );
            }
        });
        let middle = middle_right - middle_left;
        let (status_x, settings_x) = if title_width > 0.0 {
            (Some(title.left() - BUTTON), Some(title.right()))
        } else if has_status && middle >= BUTTON * 2.0 {
            let x = middle_left + (middle - BUTTON * 2.0) * 0.5;
            (Some(x), Some(x + BUTTON))
        } else if middle >= BUTTON {
            let x = middle_left + (middle - BUTTON) * 0.5;
            if editor.title.save_error.is_some() {
                (Some(x), None)
            } else {
                (None, Some(x))
            }
        } else {
            (None, None)
        };
        if let Some(status_x) = status_x {
            if editor.title.saving {
                ui.draw(
                    nori_ui::Spinner::default(),
                    Rect::from_center_size(square(status_x).center(), Vec2::splat(16.0)),
                );
            } else if editor.title.save_error.is_some() {
                ui.draw(
                    Button::new("Save failed", Action::SaveError)
                        .style(ButtonStyle::TEXT)
                        .child(Icon::new("dialog-error-symbolic")),
                    square(status_x),
                );
            }
        }
        if let Some(settings_x) = settings_x {
            ui.draw(
                Button::new(
                    &shrimply_i18n::text("Project Settings"),
                    Action::ProjectSettings,
                )
                .style(ButtonStyle::TEXT)
                .child(Icon::new("sliders-symbolic")),
                square(settings_x),
            );
        }
        for (x, action, name, label) in [
            (end - 74.0, Action::Export, "share-symbolic", "Export"),
            (
                end - BUTTON,
                Action::ProjectMenu,
                project_menu::ICON,
                project_menu::LABEL,
            ),
        ] {
            ui.draw(
                Button::new(&shrimply_i18n::text(label), action)
                    .style(ButtonStyle::ACTION)
                    .child(Icon::new(name)),
                square(x),
            );
        }
        if title_width > 0. {
            ui.draw(
                nori_ui::EditableLabel::new(&editor.title.name, Action::Rename)
                    .draft(editor.rename.as_mut(), Action::Entry, "Project name")
                    .font(FontId::label().semibold())
                    .centered(true),
                title,
            );
        }
    };
    if ui.theme.header_style().glass_actions {
        paint(ui, bounds);
    } else {
        editor.layers.header.draw(ui, bounds, &props, paint);
    }
}
