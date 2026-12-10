mod controls;
mod dialog;
mod editor;
mod launcher;
mod settings;

pub(crate) use controls::icon_button;
use controls::{button, focus_ring, icon};

pub use launcher::{Layout as LauncherLayout, PROJECT_ROW, SOURCE_ROW};

use crate::{
    app::{Action, App, InspectorTab, Pane, Property, Screen},
    gpu::Gpu,
    window::Header,
};
use ika::{draw::Corners, gpu::canvas::Canvas};
use nori::split::Axis;
use nori_ui::{Button, ButtonStyle, Frame, IconButton, frame::FrameScratch};
use panko::{Affine2, Color, Vec2, vec2};
use shrimply_components_nori::{
    Rect,
    canvas::{Align2, FontId, Stroke, StrokeKind, TimelinePainter as Painter, ika_rect},
    theme::Theme,
};
use shrimply_editor_state::player_state;
use shrimply_inspector_core::ControlKind;
use shrimply_inspector_ffi::{InspectorHost, InspectorListItem};
use shrimply_project_document::time_format;
use shrimply_timeline_nori::{TimelineTool, TimelineTools};

pub use crate::window::HEADER;
pub const MARGIN: f32 = 12.0;
const CONTROL_HEIGHT: f32 = 32.0;
const BUTTON_GAP: f32 = 4.0;
const ICON_SIZE: f32 = 16.0;

pub(crate) type Ui<'a> = Frame<'a, Action, Theme>;
type Nodes = Vec<(&'static str, &'static str, Rect)>;

#[derive(Clone, Copy)]
pub(crate) struct InputGeometry {
    pub bounds: Rect,
    pub content: Rect,
    pub transform: Affine2,
}

pub fn body(size: Vec2) -> Rect {
    Rect::from_xywh(
        MARGIN,
        HEADER + MARGIN,
        (size.x - MARGIN * 2.0).max(0.0),
        (size.y - HEADER - MARGIN * 2.0).max(0.0),
    )
}

pub fn draw(
    app: &mut App,
    gpu: &mut Gpu,
    physical_size: [u32; 2],
    scale: f32,
    theme: Theme,
    scratch: FrameScratch<'_>,
) -> Canvas {
    let canvas = Canvas::new(physical_size);
    let window = app.window_host();
    let inset = window.inset();
    let size = window.content_size(vec2(
        physical_size[0] as f32 / scale,
        physical_size[1] as f32 / scale,
    ));
    canvas.save();
    canvas.transform(Affine2::from_scale_angle_translation(
        Vec2::splat(scale),
        0.0,
        Vec2::splat(inset * scale),
    ));
    let content_bounds = Rect::from_min_size(Vec2::ZERO, size);
    if gpu.transparent_surface
        && !window.native().is_maximized()
        && window.native().fullscreen().is_none()
    {
        canvas.clip_rect(
            ika_rect(content_bounds),
            Corners::Round(theme.window_radius),
        );
    }
    let editing = matches!(app.screen, Screen::Editor(_));
    let launcher_layout =
        matches!(app.screen, Screen::Launcher(_)).then(|| app.launcher_layout(size));
    let maximized = app.maximized();
    let buttons = app
        .desktop_preferences
        .as_ref()
        .expect("active Nori preferences")
        .buttons(theme.style);
    let header_controls = Header::new(size, buttons, theme.style, window.native_caption_inset());
    let (leading, trailing) = header_controls.insets();
    let divider_axis = app.divider_axis();
    app.controls.begin();
    app.nodes.clear();
    app.properties.clear();
    app.inspector_limit = 0;
    let appearance = app.appearance();
    let mut ui = Frame {
        painter: Painter::new(&canvas),
        scratch,
        theme,
        pointer: if app.dialog.is_some() {
            Default::default()
        } else {
            app.pointer
        },
        controls: &mut app.controls,
    };
    ui.painter
        .rect_filled(content_bounds, 0.0, theme.colors.window_bg);
    let (leading_reserved, trailing_reserved) = if editing { (316.0, 96.0) } else { (0.0, 0.0) };
    let title_bounds = header_controls.title_bounds(
        launcher_layout.map_or(0.0, |layout| layout.sidebar.right()),
        leading_reserved,
        trailing_reserved,
    );
    app.nodes
        .push(("window.title", "drag-region", title_bounds));
    if !matches!(app.screen, Screen::Launcher(_)) {
        let header = Rect::from_xywh(0.0, 0.0, size.x, HEADER);
        ui.painter
            .rect_filled(header, 0.0, theme.colors.headerbar_bg);
        ui.painter.line_segment(
            [vec2(0.0, HEADER), vec2(size.x, HEADER)],
            Stroke::new(1.0, theme.colors.headerbar_border),
        );
        let title = if let Screen::Editor(editor) = &app.screen {
            editor.session.title().text
        } else {
            "Shrimply".into()
        };
        ui.label(
            Rect::from_xywh(
                title_bounds.left() + MARGIN,
                0.0,
                (title_bounds.width() - MARGIN * 2.0).max(0.0),
                HEADER,
            ),
            &title,
            15.0,
        );
    }

    let body = body(size);
    match &mut app.screen {
        Screen::Launcher(model) => {
            let launcher_layout = launcher_layout.expect("launcher has layout");
            launcher::draw(
                &mut ui,
                model,
                launcher::Context {
                    layout: launcher_layout,
                    title: title_bounds.outset(vec2(-MARGIN, 0.0)),
                },
            );
            app.nodes
                .push(("projects", "list", launcher_layout.projects));
        }
        Screen::Loading(_) => {
            let bounds = Rect::from_xywh(body.left(), body.center().y - 24.0, body.width(), 48.0);
            ui.painter.text(
                bounds.center(),
                Align2::CENTER_CENTER,
                &app.status,
                FontId::proportional(16.0),
                theme.colors.window_fg,
            );
        }
        Screen::Editor(editor) => editor::draw(
            editor,
            &mut ui,
            editor::Context {
                size,
                body,
                scale,
                chrome: (leading, trailing),
                gpu,
                nodes: &mut app.nodes,
                status: &mut app.status,
                pane_focus: app.pane_focus,
                divider_axis,
                inspector_tab: app.inspector_tab,
                inspector_scroll: &mut app.inspector_scroll,
                inspector_limit: &mut app.inspector_limit,
                properties: &mut app.properties,
            },
        ),
    }

    header_controls.draw(&mut ui, maximized);
    if let Some(dialog) = &mut app.dialog {
        for parent in &mut app.modal_parents {
            if parent.panel.is_some() {
                settings::draw(
                    parent,
                    &mut ui,
                    content_bounds,
                    Default::default(),
                    appearance,
                );
            } else {
                let mut parent_nodes = Vec::new();
                dialog::draw(
                    parent,
                    &mut ui,
                    content_bounds,
                    Default::default(),
                    &mut parent_nodes,
                    appearance,
                );
            }
        }
        if dialog.panel.is_some() {
            settings::draw(dialog, &mut ui, content_bounds, app.pointer, appearance);
            if let Some(geometry) = dialog.input_geometry {
                app.nodes.push((
                    "dialog.input",
                    "textbox",
                    Rect::from_min_max(
                        geometry.transform.transform_point2(geometry.bounds.min),
                        geometry.transform.transform_point2(geometry.bounds.max),
                    ),
                ));
            }
        } else {
            dialog::draw(
                dialog,
                &mut ui,
                content_bounds,
                app.pointer,
                &mut app.nodes,
                appearance,
            );
        }
    }
    if let Some(dialog) = &mut app.exiting_dialog {
        if dialog.closed_at.is_some_and(|closed| {
            closed.elapsed() < nori_ui::Theme::modal_style(&theme).exit.duration
        }) {
            ui.without_input(|ui| {
                if dialog.panel.is_some() {
                    settings::draw(dialog, ui, content_bounds, Default::default(), appearance);
                } else {
                    dialog::draw(
                        dialog,
                        ui,
                        content_bounds,
                        Default::default(),
                        &mut Vec::new(),
                        appearance,
                    );
                }
            });
        } else {
            app.exiting_dialog = None;
        }
    }
    let mut popup_focus = None;
    if let Some(popup) = &mut app.dropdown {
        if let Some(anchor) = ui
            .controls
            .targets()
            .iter()
            .find(|target| target.action == popup.anchor)
            .map(|target| target.bounds)
            && popup.closed.is_none_or(|closed| {
                closed.elapsed() < nori_ui::Theme::dropdown_style(&theme).exit.duration
            })
        {
            let mut choices = ui.scratch.vec();
            for (index, choice) in popup.choices.iter().enumerate() {
                choices.push(nori_ui::DropdownOption {
                    action: Action::DropdownOption(index),
                    label: &choice.label,
                    selected: choice.is_selected(appearance),
                    disabled: !choice.enabled,
                });
            }
            let (trigger, arrow) = ui
                .controls
                .dropdown_anchor(popup.anchor)
                .unwrap_or((anchor, anchor));
            nori_ui::Dropdown::new(&choices, trigger)
                .arrow_anchor(arrow)
                .opening_elapsed(popup.opened.elapsed())
                .exit_elapsed(popup.closed.map(|closed| closed.elapsed()))
                .show(&mut ui, content_bounds, &mut popup.state);
            if popup.closed.is_none() {
                popup_focus = popup.state.highlighted.map(Action::DropdownOption);
            }
        } else {
            app.dropdown = None;
        }
    }
    ui.controls.finish();
    if let Some(action) = app.restore_dropdown_focus.take().or(popup_focus) {
        ui.controls.focus(Some(action));
    }
    if let Some(scroll) = &app.auto_scroll {
        let center = scroll.origin();
        let colors = nori_ui::Theme::palette(&theme);
        let marker = Rect::from_center_size(center, Vec2::splat(28.0));
        ui.painter.rect_filled(marker, 14.0, colors.dialog);
        ui.painter.rect_stroke(
            marker.outset(Vec2::splat(-0.5)),
            14.0,
            Stroke::new(1.0, colors.border),
            StrokeKind::Inside,
        );
        for (symbol, y) in [("pan-up-symbolic", -5.0), ("pan-down-symbolic", 5.0)] {
            nori_ui::desktop::icon(
                &ui.painter,
                symbol,
                Rect::from_center_size(center + vec2(0.0, y), Vec2::splat(10.0)),
                colors.foreground,
            );
        }
    }
    drop(ui);
    canvas.restore();
    canvas
}
