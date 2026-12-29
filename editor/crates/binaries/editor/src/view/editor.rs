mod inspector;
mod scopes;
mod transport;
pub(crate) use transport::PlaybackControls;

use super::*;
use crate::app::session::{EditorTitle, project_menu};
use crate::editor::{Editor, Layout, layout::BUTTON};
use nori_signals::Memo;
use nori_ui::{Layer, Mount, ToolRail, View, WindowHeader};
use shrimply_editor_state::app_settings::SharedSettings;
use shrimply_preview_render::playback::toolbar;
use shrimply_timeline::{ToolState, tools};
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
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) preview_drawn: bool,
    preview_error: Option<String>,
    scope_error: Option<String>,
    console: Layer<Action, (u64, f32)>,
    header: Layer<Action, HeaderProps>,
    tools: View<Action, Theme>,
    pub(crate) meter: Layer<Action, ()>,
    tracks: Layer<Action, f64>,
    inspector_header: Layer<Action, inspector::Header>,
    pub(crate) inspector: Layer<Action, ((usize, Option<u64>), f32)>,
    pub(crate) media_bin: nori_ui::RecycledList<Action, (usize, bool, u64)>,
    pub(crate) playback: PlaybackControls,
}

impl Layers {
    pub fn new(
        runtime: &nori_signals::Runtime,
        window: Arc<winit::window::Window>,
        prefs: SharedSettings,
        state: Memo<ToolState>,
        guides: Memo<bool>,
    ) -> Self {
        let mount = Mount::new(runtime, move || window.request_redraw());
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            preview_drawn: false,
            preview_error: None,
            scope_error: None,
            console: mount.layer(),
            header: mount.layer(),
            meter: mount.layer(),
            tracks: mount.layer(),
            inspector_header: mount.layer(),
            inspector: mount.layer(),
            media_bin: nori_ui::RecycledList::default(),
            tools: tools::toolbar(&mount, prefs.clone(), state, Action::Tool),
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
    pub toasts: &'a mut nori_ui::ToastOverlay,
    pub expression_expanded: bool,
    pub drop_clip: Option<&'a shrimply_project_document::project::ItemAddress>,
    pub inspector_tab: &'a mut usize,
    pub inspector_scroll: &'a mut nori::virtual_list::VirtualList,
}

// A failed paint may repeat every frame. Notify once until the surface recovers.
fn report_draw_error(
    toasts: &mut nori_ui::ToastOverlay,
    previous: &mut Option<String>,
    error: Option<String>,
) {
    if *previous != error {
        if let Some(message) = &error {
            tracing::warn!(%message, "Nori draw");
            toasts.push(message.as_str());
        }
        *previous = error;
    }
}

pub(super) fn draw(editor: &mut Editor, ui: &mut Ui<'_>, layout: &Layout, mut ctx: Context<'_>) {
    if !editor.fullscreen {
        header(editor, ui, &mut ctx);
    }
    let prefs = editor.render_prefs.clone();
    let preview = prefs.with(|p| {
        editor
            .preview()
            .draw_preview(p, ui, ctx.gpu, layout.preview, ctx.scale)
    });
    let covered = layout.preview_covered();
    #[cfg(not(target_arch = "wasm32"))]
    {
        editor.layers.preview_drawn =
            !covered && preview.is_ok() && layout.preview.size().min_element() > 0.0;
    }
    report_draw_error(ctx.toasts, &mut editor.layers.preview_error, preview.err());
    ctx.nodes.push(("preview", "canvas", layout.preview));
    if let Some(split) = &layout.scopes {
        let bounds = split.trailing;
        let mut draw = |ui: &mut Ui<'_>| scopes::draw(editor, ui, layout, &mut ctx, bounds);
        if covered {
            ui.without_input(draw);
        } else {
            draw(ui);
        }
        ctx.nodes.push(("scopes", "canvas", bounds));
    }
    editor.sync_scope_target();
    if covered || layout.scopes.is_none() {
        editor.scope.tree.detach();
        editor.console_scroll.detach();
    }
    let mut transport = |ui: &mut Ui<'_>| transport::draw(editor, ui, layout);
    if covered {
        ui.without_input(transport);
        editor.layers.playback.scroll.detach();
    } else {
        transport(ui);
    }

    if let Some(panes) = &layout.inspector {
        panes.paint(ui, ui.colors().background);
        let bounds = panes.split.leading;
        ui.with_clip(bounds, |ui| {
            inspector::draw(editor, ui, &mut ctx, bounds, layout.inspection.as_ref())
        });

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
                .draw_local(ui, bounds, &(), |ui, local| {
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
            let controls = layout.track_controls_progress;
            editor
                .layers
                .tracks
                .draw_local(ui, tracks, &controls, |ui, local| {
                    timeline.draw_tracks(&ui.painter, local.size(), &ui.theme, controls);
                });
            let canvas = ui.painter.canvas();
            canvas.save();
            canvas.clip_rect(ika_rect(tracks), ika::draw::Corners::Round(0.0));
            canvas.transform(Affine2::from_translation(tracks.min));
            timeline.draw_overlay(&ui.painter, &ui.theme, ctx.drop_clip);
            canvas.restore();
            let project = editor.session.project.borrow();
            if timeline.in_roll() || project.active_sequence().is_some() {
                let rail = Rect::from_min_size(tracks.min, Vec2::splat(ToolRail::WIDTH));
                ui.draw(
                    ToolRail::button(
                        &shrimply_i18n::text("Back to parent sequence"),
                        Action::SequenceBack,
                    )
                    .child(Icon::new("go-previous-symbolic")),
                    ToolRail::new(rail).slot(),
                );
                let width = timeline.track_label_width() - rail.width();
                #[cfg(not(target_arch = "wasm32"))]
                let width = if timeline.in_roll() {
                    let button = Rect::from_xywh(
                        rail.right() + width - rail.width(),
                        rail.top(),
                        rail.width(),
                        rail.height(),
                    );
                    let (icon, label) = if timeline.recording_notes() {
                        ("media-playback-stop-symbolic", "Stop recording notes")
                    } else {
                        ("media-record-symbolic", "Record notes")
                    };
                    ui.draw(
                        ToolRail::button(&shrimply_i18n::text(label), Action::RecordNotes)
                            .child(Icon::new(icon)),
                        ToolRail::new(button).slot(),
                    );
                    width - rail.width()
                } else {
                    width
                };
                let title = if timeline.in_roll() {
                    timeline
                        .roll_title(&project)
                        .map(std::borrow::Cow::Borrowed)
                } else {
                    project
                        .active_sequence()
                        .and_then(|id| project.sequence_name(id))
                };
                if width > 0.
                    && let Some(name) = title
                {
                    ui.label(
                        Rect::from_xywh(rail.right(), rail.top(), width, rail.height()),
                        &name,
                        12.,
                    );
                }
            }
            ui.controls.animating |= timeline.tracks_animating();
            if let Some(at) = timeline.next_redraw() {
                ui.controls.redraw_at(at);
            }
        }
    }
    use crate::editor::Panel;
    for (panel, id) in [
        (Panel::Inspector, "inspector-divider"),
        (Panel::Inspection, "inspection-divider"),
        (Panel::Scopes, "scopes-divider"),
        (Panel::Elements, "elements-divider"),
        (Panel::Timeline, "timeline-divider"),
    ] {
        if let Some(split) = layout.handle(panel) {
            ctx.nodes
                .push((id, "separator", ui.resize_handle(split, false)));
        }
    }
}

fn header(editor: &mut Editor, ui: &mut Ui<'_>, ctx: &mut Context<'_>) {
    let (leading, trailing) = ctx.chrome;
    let bounds = Rect::from_xywh(0.0, 0.0, ctx.size.x, ctx.header_height);
    let layout = editor.panel_layout.get();
    let toggles = [
        layout.inspector_visible,
        layout.timeline_visible,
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
                    "Toggle Video Scopes",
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
                    Button::new(&shrimply_i18n::text("Save failed"), Action::SaveError)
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
