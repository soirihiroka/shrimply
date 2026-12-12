mod inspector;
mod transport;
pub(crate) use transport::PlaybackControls;

use super::*;
use crate::{
    app::Appearance,
    editor::{Editor, layout::BUTTON},
};
use nori_signals::ReadSignal;
use nori_ui::{Layer, Mount, View};
use shrimply_components_nori::spinner;
use shrimply_cross_ui_core::editor::{EditorTitle, project_menu};
use shrimply_editor_state::preferences::SharedPreferences;
use shrimply_preview_render_core::playback::toolbar;
use shrimply_timeline_nori::{TimelineTools, ToolState, tools};
use std::{rc::Rc, sync::Arc};

type Skin = (Appearance, Color);
type Component<K> = Layer<Action, (Skin, K)>;
type HeaderProps = (Rc<EditorTitle>, [bool; 3], (f32, f32), Option<u64>);
pub(crate) struct Layers {
    header: Component<HeaderProps>,
    tools: View<Action, Theme, Skin>,
    meter: Component<u64>,
    tracks: Layer<Action, Skin>,
    media_toolbar: Component<u64>,
    pub(crate) inspector: Component<(usize, f32, Option<u64>, Option<player_state::Snapshot>)>,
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
            media_toolbar: mount.layer(),
            inspector: mount.layer(),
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
    pub appearance: Appearance,
    pub scale: f32,
    pub chrome: (f32, f32),
    pub gpu: &'a mut Gpu,
    pub nodes: &'a mut Nodes,
    pub status: &'a mut String,
    pub expression_expanded: bool,
    pub inspector_tab: &'a mut usize,
    pub inspector_scroll: &'a mut nori::virtual_list::VirtualList,
    pub inspector_bar: &'a mut nori_ui::ScrollOverlay,
    pub inspector_limit: &'a mut f32,
}

pub(super) fn draw(editor: &mut Editor, ui: &mut Ui<'_>, mut ctx: Context<'_>) {
    let skin = (ctx.appearance, ui.theme.colors.headerbar_bg);
    let canvas = ui.painter.canvas();
    ui.controls.animating |= editor.panels.advance(editor.view, editor.scopes_visible);
    let layout = editor.layout(ctx.size, ui.theme.header_style().height);
    if !editor.fullscreen {
        header(editor, ui, &mut ctx, skin);
    }
    let prefs = editor.render_prefs.clone();
    if let Err(error) = editor.preview().draw_preview(
        &prefs.borrow(),
        canvas,
        ctx.gpu,
        layout.preview,
        ctx.scale,
        ui.theme.colors.window_bg,
    ) && *ctx.status != error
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
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(split) = &layout.scopes {
        if let Err(error) = editor.draw_scope(
            ctx.gpu,
            canvas,
            split.trailing,
            ctx.scale,
            ctx.appearance.dark(),
        ) {
            *ctx.status = error;
        }
        ctx.nodes.push(("scopes", "canvas", split.trailing));
    }
    let mut transport = |ui: &mut Ui<'_>| transport::draw(editor, ui, &layout, skin);
    if layout.overlay && layout.inspector.is_some() {
        ui.without_input(transport);
    } else {
        transport(ui);
    }

    if let Some(panes) = &layout.inspector {
        panes.paint(ui, ui.colors().background);
        let bounds = panes.split.leading;
        ui.with_clip(bounds, |ui| {
            inspector::draw(editor, ui, &mut ctx, bounds, skin)
        });

        ctx.nodes.push(("inspector", "panel", panes.split.leading));
    } else {
        *ctx.inspector_bar = Default::default();
    }
    if layout.timeline.is_some() {
        if let Some(bounds) = layout.track_toolbar {
            editor.layers.tools.draw(ui, bounds, &skin);
        }
        if let Some(bounds) = layout.meter {
            ctx.nodes.push(("audio-meter", "meter", bounds));
            editor
                .layers
                .meter
                .draw(ui, bounds, (skin, editor.meter_revision), |ui, bounds| {
                    let canvas = ui.painter.canvas();
                    canvas.translate(bounds.min);
                    editor.meter.draw(canvas, bounds.width(), bounds.height());
                });
        }
        if let Some(tracks) = layout.tracks {
            ctx.nodes.push(("timeline", "canvas", tracks));
            let timeline = &mut editor.timeline;
            if timeline.tracks_changed() {
                editor.layers.tracks.invalidate();
            }
            editor.layers.tracks.draw(ui, tracks, skin, |ui, bounds| {
                let canvas = ui.painter.canvas();
                canvas.translate(bounds.min);
                use shrimply_timeline_nori::scene::RulerBackdrop;
                timeline.set_ruler_backdrop(
                    if ui.theme.style == shrimply_components_nori::theme::Style::LiquidGlass {
                        RulerBackdrop::GaussianBlur
                    } else {
                        RulerBackdrop::ScrollShadow
                    },
                );
                nori_signals::untrack(|| timeline.draw_tracks(canvas, bounds.size()));
            });
            canvas.save();
            canvas.clip_rect(ika_rect(tracks), ika::draw::Corners::Round(0.0));
            canvas.translate(tracks.min);
            timeline.draw_overlay(canvas, ui.theme.colors.accent_bg);
            canvas.restore();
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

fn header(editor: &mut Editor, ui: &mut Ui<'_>, ctx: &mut Context<'_>, skin: Skin) {
    let (leading, trailing) = ctx.chrome;
    let bounds = Rect::from_xywh(0.0, 0.0, ctx.size.x, ui.theme.header_style().height);
    let toggles = [
        editor.view.inspector_visible,
        editor.view.timeline_visible,
        editor.scopes_visible,
    ];
    let props = (
        editor.title.clone(),
        toggles,
        ctx.chrome,
        editor
            .rename
            .as_ref()
            .map(nori_ui::text_entry::TextEntry::revision),
    );
    editor
        .layers
        .header
        .draw(ui, bounds, (skin, props), |ui, bounds| {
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
            let radius = ui.action_group(Rect::from_min_max(
                square(start).min,
                square(start + 80.).max,
            ));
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
                spinner::draw(
                    ui.painter.canvas(),
                    Rect::from_center_size(
                        square(title.left() - BUTTON).center(),
                        Vec2::splat(16.0),
                    ),
                    ui.theme.colors.window_fg,
                    editor.started.elapsed(),
                );
                ui.controls.animating = true;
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
