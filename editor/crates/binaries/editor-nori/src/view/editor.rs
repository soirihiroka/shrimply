mod inspector;
mod transport;
pub(crate) use transport::PlaybackControls;

use super::*;
use crate::cross_ui::editor::{EditorTitle, project_menu};
use crate::editor::{Editor, layout::BUTTON};
use nori_signals::ReadSignal;
use nori_ui::{Layer, Mount, View, WindowHeader};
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

type HeaderProps = (PtrRc<EditorTitle>, [bool; 3], (f32, f32), Option<u64>);
pub(crate) struct Layers {
    header: Layer<Action, HeaderProps>,
    tools: View<Action, Theme>,
    meter: Layer<Action, u64>,
    tracks: Layer<Action, ()>,
    inspector_header: Layer<Action, inspector::Header>,
    pub(crate) inspector: Layer<Action, (usize, [f32; 2], Option<u64>)>,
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
        ui.painter.with_clip_rect(layout.preview).text_ellipsized(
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
        if let Err(error) = editor.draw_scope(ctx.gpu, ui, split.trailing, ctx.scale) {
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
                        .draw(&ui.painter, local.size(), &ui.theme.colors);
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
                    nori_signals::untrack(|| {
                        timeline.draw_tracks(&ui.painter, local.size(), &ui.theme)
                    });
                });
            let canvas = ui.painter.canvas();
            canvas.save();
            canvas.clip_rect(ika_rect(tracks), ika::draw::Corners::Round(0.0));
            canvas.transform(Affine2::from_translation(tracks.min));
            timeline.draw_overlay(&ui.painter, &ui.theme);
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
    let header = ui.theme.header_style();
    let mut paint = |ui: &mut Ui<'_>, bounds: Rect| {
        let (start, end, button, stride, inset) = if header.glass_actions {
            let button = WindowHeader::ACTION_SIZE;
            let edge = (bounds.height() - button) * 0.5;
            // Ika paints the interactive glass contour outside the face.
            let rim = match ui.theme.action_surface() {
                nori_ui::theme::ButtonSurface::Glass(_) => 0.5,
                _ => 0.,
            };
            (
                leading + edge,
                bounds.right() - trailing - edge,
                button,
                WindowHeader::ACTION_STRIDE,
                WindowHeader::ACTION_INSET + Vec2::splat(rim),
            )
        } else {
            (
                if leading <= 10. { 6. } else { leading + 6. },
                bounds.right() - trailing - 6.,
                BUTTON,
                40.,
                Vec2::ZERO,
            )
        };
        let has_status = editor.title.saving || editor.title.save_error.is_some();
        let middle_left = start + toggles.len() as f32 * stride;
        let middle_right = end - 2. * stride;
        let left = middle_left + if has_status { button } else { 0.0 };
        let right = middle_right - button;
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
            Rect::from_center_size(vec2(center, bounds.center().y), vec2(title_width, button));
        ui.painter
            .rect_filled(bounds, 0.0, ui.theme.colors.window_bg);
        let square = |x| Rect::from_xywh(x, bounds.center().y - button * 0.5, button, button);
        let group = Rect::from_min_max(square(start).min, square(middle_left - stride).max);
        ui.action_group(group, |ui, radius| {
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
                    square(start + i as f32 * stride),
                );
            }
        });
        let middle = middle_right - middle_left;
        let (status_x, settings_x) = if title_width > 0.0 {
            (Some(title.left() - button), Some(title.right()))
        } else if has_status && middle >= button * 2.0 {
            let x = middle_left + (middle - button * 2.0) * 0.5;
            (Some(x), Some(x + button))
        } else if middle >= button {
            let x = middle_left + (middle - button) * 0.5;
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
            (
                end - button - stride,
                Action::Export,
                "share-symbolic",
                "Export",
            ),
            (
                end - button,
                Action::ProjectMenu,
                project_menu::ICON,
                project_menu::LABEL,
            ),
        ] {
            ui.draw(
                Button::new(&shrimply_i18n::text(label), action)
                    .style(ButtonStyle::ACTION)
                    .inset(inset)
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
    if header.glass_actions {
        paint(ui, bounds);
    } else {
        editor.layers.header.draw(ui, bounds, &props, paint);
    }
}
