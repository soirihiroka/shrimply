mod inspector;
mod transport;
pub(crate) use transport::PlaybackControls;

use super::*;
use crate::editor::{Editor, layout::BUTTON};
use nori_signals::ReadSignal;
use nori_ui::{Layer, Mount, View};
use shrimply_cross_ui_core::editor::{EditorTitle, project_menu};
use shrimply_editor_state::preferences::SharedPreferences;
use shrimply_preview_render_core::playback::toolbar;
use shrimply_timeline_nori::{TimelineTools, ToolState, tools};
use std::{rc::Rc, sync::Arc};

macro_rules! ptr_eq {
    ($name:ident, $ptr:ident) => {
        pub(super) struct $name<T: ?Sized>(pub $ptr<T>);
        impl<T: ?Sized> Clone for $name<T> {
            fn clone(&self) -> Self {
                Self($ptr::clone(&self.0))
            }
        }
        impl<T: ?Sized> PartialEq for $name<T> {
            fn eq(&self, other: &Self) -> bool {
                $ptr::ptr_eq(&self.0, &other.0)
            }
        }
    };
}
ptr_eq!(PtrRc, Rc);
ptr_eq!(PtrArc, Arc);

#[derive(Clone, PartialEq)]
pub(crate) struct PreviewOverlayKey {
    pub revision: u64,
    pub position: shrimply_project_document::project::Time,
    pub selected: Option<shrimply_project_document::project::ItemAddress>,
    pub guides_visible: bool,
    pub fullscreen: bool,
    pub caption_font_size: u32,
    pub caption_bg: [u32; 4],
    pub content_rect: [u32; 4],
    pub clip_rect: [u32; 4],
}

pub(crate) type PreviewOverlayLayer = Layer<Action, PreviewOverlayKey>;
type WaveformLayer = Layer<Action, (PtrArc<[u8]>, shrimply_inspector_core::preview::WaveformClip)>;
type HeaderProps = (PtrRc<EditorTitle>, [bool; 3], (f32, f32), Option<u64>);
pub(crate) struct Layers {
    header: Layer<Action, HeaderProps>,
    tools: View<Action, Theme>,
    meter: Layer<Action, u64>,
    tracks: Layer<Action, ()>,
    timeline_overlay: Layer<Action, [u64; 10]>,
    pub(crate) preview_overlay: PreviewOverlayLayer,
    waveform: WaveformLayer,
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
            timeline_overlay: mount.layer(),
            preview_overlay: mount.layer(),
            inspector_header: mount.layer(),
            waveform: mount.layer(),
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
    let layout = editor.layout(ctx.size, ui.theme.header_style().height);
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
            let overlay_pending = timeline.overlay_pending();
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
            let overlay_key = timeline.overlay_key();
            if overlay_pending || timeline.overlay_pending() {
                editor.layers.timeline_overlay.invalidate();
            }
            editor
                .layers
                .timeline_overlay
                .draw_local(ui, tracks, &overlay_key, |ui, _| {
                    timeline.draw_overlay(ui.painter.canvas(), ui.theme.colors.accent_bg);
                });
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
    let bounds = Rect::from_xywh(0.0, 0.0, ctx.size.x, ui.theme.header_style().height);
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
    editor.layers.header.draw(ui, bounds, &props, |ui, bounds| {
        let start = if leading <= 10.0 { 6.0 } else { leading + 6.0 };
        let end = ctx.size.x - trailing - 6.0;
        let left = start + 120.0 + BUTTON;
        let right = end - 80.0 - BUTTON;
        let title_width = (right - left).clamp(
            0.0,
            168.0_f32.max(FontId::label().semibold().width(&editor.title.name) + 24.0),
        );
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
        let radius = ui.action_group(group.outset(vec2(2., 2.)));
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
        if editor.title.saving {
            ui.draw(
                nori_ui::Spinner::default(),
                Rect::from_center_size(square(title.left() - BUTTON).center(), Vec2::splat(16.0)),
            );
        } else if editor.title.save_error.is_some() {
            ui.draw(
                Button::new("Save failed", Action::SaveError)
                    .style(ButtonStyle::TEXT)
                    .child(Icon::new("dialog-error-symbolic")),
                square(title.left() - BUTTON),
            );
        }
        for (x, action, name, label, style) in [
            (
                title.right(),
                Action::ProjectSettings,
                "sliders-symbolic",
                "Project Settings",
                ButtonStyle::TEXT,
            ),
            (
                end - 74.0,
                Action::Export,
                "share-symbolic",
                "Export",
                ButtonStyle::ACTION,
            ),
            (
                end - BUTTON,
                Action::ProjectMenu,
                project_menu::ICON,
                project_menu::LABEL,
                ButtonStyle::ACTION,
            ),
        ] {
            ui.draw(
                Button::new(&shrimply_i18n::text(label), action)
                    .style(style)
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
    });
}
