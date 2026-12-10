use crate::{
    app::{Action, App, InspectorTab, Pane, Property, Screen},
    editor::{DesktopInspector, Layout},
    gpu::Gpu,
};
use ika::{draw::Corners, gpu::canvas::Canvas};
use nori::split::Axis;
use panko::{Affine2, Color, Vec2, vec2};
use shrimply_components_nori::{
    Rect,
    canvas::{Align2, FontId, Stroke, StrokeKind, TimelinePainter as Painter, ika_rect},
    desktop::{Control, Frame, Role},
    theme::Theme,
};
use shrimply_editor_state::player_state;
use shrimply_inspector_core::ControlKind;
use shrimply_inspector_ffi::{InspectorHost, InspectorListItem};
use shrimply_project_document::time_format;
use shrimply_timeline_nori::{TimelineTool, TimelineTools};

pub const HEADER: f32 = 48.0;
pub const MARGIN: f32 = 12.0;
const CONTROL_HEIGHT: f32 = 32.0;
const BUTTON_GAP: f32 = 4.0;
const WINDOW_BUTTON: f32 = 44.0;
pub const PROJECT_ROW: f32 = 44.0;

type Ui<'a> = Frame<'a, Action>;

pub fn title_drag_bounds(size: Vec2, editing: bool) -> Rect {
    let left = if editing { 316.0 } else { 0.0 };
    let right = size.x - WINDOW_BUTTON * 3.0 - if editing { 96.0 } else { 0.0 };
    Rect::from_xywh(left, 0.0, (right - left).max(0.0), HEADER)
}

pub fn launcher_list(size: Vec2) -> Rect {
    let body = body(size);
    Rect::from_xywh(
        body.left(),
        body.top() + 86.0,
        body.width(),
        (body.height() - 86.0).max(0.0),
    )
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
) -> Canvas {
    let canvas = Canvas::new(physical_size);
    canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
    let size = vec2(
        physical_size[0] as f32 / scale,
        physical_size[1] as f32 / scale,
    );
    let editing = matches!(app.screen, Screen::Editor(_));
    let maximized = app.maximized();
    let divider_axis = app.divider_axis();
    app.controls.begin();
    app.nodes.clear();
    app.properties.clear();
    app.inspector_limit = 0;
    let mut ui = Frame {
        painter: Painter::new(&canvas),
        theme,
        pointer: if app.dialog.is_some() {
            Default::default()
        } else {
            app.pointer
        },
        controls: &mut app.controls,
    };
    ui.painter.rect_filled(
        Rect::from_min_size(Vec2::ZERO, size),
        0.0,
        theme.colors.window_bg,
    );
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
    let title_bounds = title_drag_bounds(size, editing);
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
    for (index, (label, action, role)) in [
        ("−", Action::Minimize, Role::Flat),
        (
            if maximized { "❐" } else { "□" },
            Action::Maximize,
            Role::Flat,
        ),
        ("×", Action::Close, Role::Close),
    ]
    .into_iter()
    .enumerate()
    {
        let x = size.x - WINDOW_BUTTON * (3 - index) as f32;
        button(
            &mut ui,
            Rect::from_xywh(x + 1.0, 2.0, WINDOW_BUTTON - 2.0, HEADER - 4.0),
            label,
            action,
            role,
            false,
        );
    }

    let body = body(size);
    match &mut app.screen {
        Screen::Launcher(launcher) => {
            let height = 38.0;
            let y = body.top();
            let x = body.left();
            for (left, width, label, action, role) in [
                (x, 128.0, "New project", Action::NewProject, Role::Accent),
                (
                    x + 136.0,
                    128.0,
                    "Open project…",
                    Action::OpenProject,
                    Role::Raised,
                ),
                (
                    body.right() - 104.0,
                    104.0,
                    "Appearance",
                    Action::Appearance,
                    Role::Flat,
                ),
            ] {
                button(
                    &mut ui,
                    Rect::from_xywh(left, y, width, height),
                    label,
                    action,
                    role,
                    false,
                );
            }
            let list = launcher_list(size);
            ui.label(
                Rect::from_xywh(x + 2.0, y + 46.0, 168.0, 40.0),
                "Recent projects",
                17.0,
            );
            button(
                &mut ui,
                Rect::from_xywh(x + 176.0, y + 50.0, 76.0, CONTROL_HEIGHT),
                "Search…",
                Action::Search,
                Role::Flat,
                false,
            );
            button(
                &mut ui,
                Rect::from_xywh(body.right() - 82.0, y + 50.0, 82.0, CONTROL_HEIGHT),
                if app.refreshing_catalog {
                    "Refreshing…"
                } else {
                    "Refresh"
                },
                Action::Refresh,
                Role::Flat,
                false,
            );
            ui.panel(list);
            let list = Rect::from_xywh(
                list.left(),
                list.top() + 6.0,
                list.width(),
                (list.height() - 12.0).max(0.0),
            );
            let rows =
                app.launcher_list
                    .visible(launcher.project_count(), PROJECT_ROW, list.height());
            let pull = app.launcher_list.pull_progress();
            let pull_space = 40.0 * pull;
            if pull > 0.0 {
                ui.label(
                    Rect::from_xywh(x + 16.0, list.top(), list.width() - 32.0, pull_space),
                    if pull >= 1.0 {
                        "Release to refresh"
                    } else {
                        "Pull to refresh"
                    },
                    13.0,
                );
            } else if launcher.project_count() == 0 {
                ui.label(
                    Rect::from_xywh(x + 16.0, list.top() + 6.0, list.width() - 32.0, 42.0),
                    "No projects found",
                    14.0,
                );
            }
            app.nodes.push(("projects", "list", list));
            canvas.save();
            canvas.clip_rect(ika_rect(list), Corners::Round(0.0));
            for index in rows {
                let entry = launcher.project(index).expect("visible project");
                let top = list.top() + index as f32 * PROJECT_ROW - app.launcher_list.offset()
                    + pull_space;
                let start = top.max(list.top());
                let end = (top + PROJECT_ROW - 2.0).min(list.bottom());
                if end > start {
                    let bounds = Rect::from_xywh(x + 8.0, start, list.width() - 16.0, end - start);
                    button(
                        &mut ui,
                        bounds,
                        &entry.name,
                        Action::Project(index),
                        Role::Flat,
                        false,
                    );
                }
            }
            canvas.restore();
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
        Screen::Editor(editor) => {
            let layout = Layout::new(body, editor.view, editor.fullscreen);
            let panel_rows = [
                (
                    12.0,
                    88.0,
                    "Project",
                    Action::ProjectMenu,
                    Role::Flat,
                    false,
                ),
                (
                    104.0,
                    96.0,
                    "Inspector",
                    Action::Inspector,
                    Role::Flat,
                    editor.view.inspector_visible,
                ),
                (
                    204.0,
                    98.0,
                    "Timeline",
                    Action::Timeline,
                    Role::Flat,
                    editor.view.timeline_visible,
                ),
                (
                    size.x - WINDOW_BUTTON * 3.0 - 92.0,
                    84.0,
                    "Export…",
                    Action::Export,
                    Role::Accent,
                    false,
                ),
            ];
            for (x, width, label, action, role, selected) in panel_rows {
                button(
                    &mut ui,
                    Rect::from_xywh(x, 8.0, width, CONTROL_HEIGHT),
                    label,
                    action,
                    role,
                    selected,
                );
            }
            ui.panel(layout.viewer);
            if let Err(error) = editor.draw_preview(&canvas, gpu, layout.preview, scale) {
                if app.status != error {
                    tracing::warn!(%error, "Nori preview could not draw");
                    app.status = error;
                }
            }
            app.nodes.push(("preview", "canvas", layout.preview));
            focus_ring(&ui, layout.viewer, app.pane_focus == Some(Pane::Preview));
            let transport = layout.transport;
            let player = player_state::snapshot(&editor.session.player_state);
            let left = transport.left() + 8.0;
            let y = transport.center().y - CONTROL_HEIGHT * 0.5;
            for (offset, width, label, action, role) in [
                (0.0, 38.0, "‹", Action::Previous, Role::Flat),
                (
                    42.0,
                    63.0,
                    if player.playing { "Pause" } else { "Play" },
                    Action::Play,
                    Role::Raised,
                ),
                (109.0, 38.0, "›", Action::Next, Role::Flat),
            ] {
                button(
                    &mut ui,
                    Rect::from_xywh(left + offset, y, width, CONTROL_HEIGHT),
                    label,
                    action,
                    role,
                    false,
                );
            }
            ui.label(
                Rect::from_xywh(
                    left + 160.0,
                    y,
                    (transport.width() - 280.0).max(0.0),
                    CONTROL_HEIGHT,
                ),
                &time_format::playback_readout(player.position, player.duration, true),
                13.0,
            );
            button(
                &mut ui,
                Rect::from_xywh(transport.right() - 92.0, y, 82.0, CONTROL_HEIGHT),
                if editor.fullscreen {
                    "Restore"
                } else {
                    "Expand"
                },
                Action::Fullscreen,
                Role::Flat,
                editor.fullscreen,
            );
            if !app.status.is_empty() {
                ui.painter
                    .with_clip_rect(layout.preview)
                    .system_text_ellipsized(
                        Rect::from_xywh(
                            layout.preview.left() + 12.0,
                            layout.preview.top() + 12.0,
                            (layout.preview.width() - 24.0).max(0.0),
                            30.0,
                        ),
                        &app.status,
                        FontId::proportional(13.0),
                        Color::WHITE,
                    );
            }

            if let Some(split) = &layout.inspector {
                ui.panel(split.leading);
                focus_ring(&ui, split.leading, app.pane_focus == Some(Pane::Inspector));
                ui.divider(split.divider, divider_axis == Some(Axis::Horizontal));
                app.nodes
                    .push(("inspector-divider", "separator", split.divider));
                app.nodes.push(("inspector", "panel", split.leading));
                let bounds = split.leading;
                let x = bounds.left() + 10.0;
                let y = bounds.top() + 8.0;
                let width = (bounds.width() - 20.0) / 3.0;
                for (index, (label, tab)) in [
                    ("Inspect", InspectorTab::Inspect),
                    ("Files", InspectorTab::Files),
                    ("Settings", InspectorTab::Settings),
                ]
                .into_iter()
                .enumerate()
                {
                    button(
                        &mut ui,
                        Rect::from_xywh(
                            x + index as f32 * width,
                            y,
                            width - BUTTON_GAP,
                            CONTROL_HEIGHT,
                        ),
                        label,
                        Action::InspectorTab(tab),
                        Role::Flat,
                        app.inspector_tab == tab,
                    );
                }
                let content = Rect::from_xywh(
                    x,
                    y + 44.0,
                    bounds.width() - 20.0,
                    (bounds.height() - 58.0).max(0.0),
                );
                let painter = ui.painter.with_clip_rect(content);
                let mut rows = Vec::new();
                match app.inspector_tab {
                    InspectorTab::Inspect => {
                        let document = DesktopInspector::inspector_document(&editor.inspector);
                        let target = document.target;
                        let mut rows = vec![(document.title, None)];
                        if !matches!(target, shrimply_inspector_core::InspectorTarget::MediaBin) {
                            for category in document.categories {
                                for item in category.items {
                                    let section = match item {
                                        InspectorListItem::Item(item) => {
                                            rows.push((item.presentation.title.clone(), None));
                                            item.section
                                        }
                                        InspectorListItem::Flat(section) => section,
                                    };
                                    for control in section
                                        .controls
                                        .into_iter()
                                        .filter(|control| control.visible)
                                    {
                                        if matches!(
                                            control.kind,
                                            ControlKind::InfoArtwork | ControlKind::Action
                                        ) {
                                            continue;
                                        }
                                        let editable = control.sensitive
                                            && control.editable
                                            && matches!(
                                                control.kind,
                                                ControlKind::Boolean
                                                    | ControlKind::Number
                                                    | ControlKind::Fraction
                                                    | ControlKind::Text
                                                    | ControlKind::Selector
                                                    | ControlKind::OptionalSelector
                                                    | ControlKind::LayeredNumber
                                                    | ControlKind::LayeredBoolean
                                                    | ControlKind::LayeredSelector,
                                            );
                                        let text = format!("{}  {}", control.label, control.value);
                                        if editable {
                                            let index = app.properties.len();
                                            app.properties.push(Property {
                                                target: target.clone(),
                                                control,
                                            });
                                            rows.push((text, Some(index)));
                                        } else {
                                            rows.push((text, None));
                                        }
                                    }
                                }
                            }
                        }
                        let visible = (content.height() / 32.0).floor() as usize;
                        app.inspector_limit = rows.len().saturating_sub(visible);
                        app.inspector_scroll = app.inspector_scroll.min(app.inspector_limit);
                        for (index, (text, property)) in rows
                            .into_iter()
                            .skip(app.inspector_scroll)
                            .take(visible)
                            .enumerate()
                        {
                            let row = Rect::from_xywh(
                                content.left(),
                                content.top() + index as f32 * 32.0,
                                content.width(),
                                30.0,
                            );
                            if let Some(property) = property {
                                button(
                                    &mut ui,
                                    row,
                                    &text,
                                    Action::Property(property),
                                    Role::Raised,
                                    false,
                                );
                            } else {
                                ui.label(row, &text, if index == 0 { 16.0 } else { 13.0 });
                            }
                        }
                    }
                    InspectorTab::Files => {
                        button(
                            &mut ui,
                            Rect::from_xywh(content.left(), content.top(), 98.0, CONTROL_HEIGHT),
                            "Add files…",
                            Action::ImportBin,
                            Role::Raised,
                            false,
                        );
                        rows.push((String::new(), 13.0));
                        let project = editor.session.project.borrow();
                        let mut names = project
                            .asset_files
                            .values()
                            .map(|asset| asset.path().display().to_string())
                            .collect::<Vec<_>>();
                        names.sort_unstable();
                        app.inspector_limit = names
                            .len()
                            .saturating_sub((content.height() / 28.0).floor() as usize);
                        rows.extend(names.into_iter().map(|name| (name, 13.0)));
                    }
                    InspectorTab::Settings => {
                        let project = shrimply_inspector_core::project::presentation(
                            &editor.session.project.borrow(),
                        );
                        rows.push((project.name.clone(), 16.0));
                        for detail in project.details() {
                            rows.push((
                                format!("{}  {}", shrimply_i18n::text(detail.label), detail.value),
                                13.0,
                            ));
                        }
                        let y = content.top() + rows.len() as f32 * 28.0;
                        button(
                            &mut ui,
                            Rect::from_xywh(content.left(), y, 152.0, CONTROL_HEIGHT),
                            "Project settings…",
                            Action::ProjectSettings,
                            Role::Raised,
                            false,
                        );
                    }
                }
                for (index, (text, font)) in rows.into_iter().enumerate() {
                    let y = content.top() + (index as f32 - app.inspector_scroll as f32) * 28.0;
                    painter.system_text_ellipsized(
                        Rect::from_xywh(content.left(), y, content.width(), 28.0),
                        text,
                        FontId::proportional(font),
                        theme.colors.window_fg,
                    );
                }
            }
            if let Some(split) = &layout.timeline {
                ui.panel(split.trailing);
                ui.divider(split.divider, divider_axis == Some(Axis::Vertical));
                app.nodes
                    .push(("timeline-divider", "separator", split.divider));
            }
            if let Some(toolbar) = layout.track_toolbar {
                let tools = TimelineTools::new(editor.session.preferences.clone());
                let state = tools.state();
                let x = toolbar.left() + 8.0;
                let y = toolbar.center().y - CONTROL_HEIGHT * 0.5;
                button(
                    &mut ui,
                    Rect::from_xywh(x, y, 94.0, CONTROL_HEIGHT),
                    "Add track",
                    Action::AddTrack,
                    Role::Raised,
                    false,
                );
                for (index, tool) in TimelineTool::ALL.into_iter().enumerate() {
                    let label = match tool {
                        TimelineTool::Overwrite => "Insert",
                        _ => tool.description().label,
                    };
                    let bounds =
                        Rect::from_xywh(x + 102.0 + index as f32 * 76.0, y, 72.0, CONTROL_HEIGHT);
                    button(
                        &mut ui,
                        bounds,
                        label,
                        Action::Tool(index),
                        Role::Flat,
                        tool.active(state),
                    );
                }
            }
            if let Some(tracks) = layout.tracks {
                app.nodes.push(("timeline", "canvas", tracks));
                editor.draw_tracks(&canvas, tracks, theme.colors.accent_bg);
                if let Some(split) = &layout.timeline {
                    focus_ring(&ui, split.trailing, app.pane_focus == Some(Pane::Timeline));
                }
            }
        }
    }

    if let Some(dialog) = &mut app.dialog {
        ui.controls.modal();
        ui.pointer = app.pointer;
        canvas.rect(
            ika_rect(body),
            Corners::Round(0.0),
            Color::BLACK.alpha_multiply(0.38),
        );
        let width = body.width().min(620.0);
        let lines = wrap(&dialog.message, width - 40.0, 13.0);
        let height = dialog.height(body.height(), lines.len());
        let panel = Rect::from_xywh(
            body.center().x - width * 0.5,
            body.center().y - height * 0.5,
            width,
            height,
        );
        ui.painter
            .rect_filled(panel, theme.radius, theme.colors.dialog_bg);
        let x = panel.left() + 20.0;
        let inner = panel.width() - 40.0;
        let mut y = panel.top() + 12.0;
        ui.label(Rect::from_xywh(x, y, inner, 32.0), &dialog.title, 19.0);
        y += 36.0;
        if !lines.is_empty() {
            let reserved = 58.0
                + if dialog.input.is_some() { 44.0 } else { 0.0 }
                + 36.0 * dialog.choices.len().min(3) as f32;
            let capacity = (((panel.bottom() - y - reserved) / 22.0).floor() as usize)
                .max(1)
                .min(lines.len());
            dialog.hidden_message_lines = lines.len() - capacity;
            dialog.message_offset = dialog.message_offset.min(dialog.hidden_message_lines);
            let message = Rect::from_xywh(x, y, inner, capacity as f32 * 22.0);
            app.nodes.push(("dialog.message", "document", message));
            for (index, line) in lines
                .iter()
                .skip(dialog.message_offset)
                .take(capacity)
                .enumerate()
            {
                let row = Rect::from_xywh(x, y + index as f32 * 22.0, inner, 22.0);
                ui.label(row, line, 13.0);
            }
            y += message.height() + 4.0;
            if dialog.hidden_message_lines > 0 {
                let rail =
                    Rect::from_xywh(message.right() - 2.0, message.top(), 2.0, message.height());
                let fraction = capacity as f32 / lines.len() as f32;
                let grip = rail.height() * fraction;
                let offset = (rail.height() - grip) * dialog.message_offset as f32
                    / dialog.hidden_message_lines as f32;
                ui.painter.rect_filled(
                    Rect::from_xywh(rail.left(), rail.top() + offset, rail.width(), grip),
                    1.0,
                    theme.colors.accent_bg,
                );
            }
        }
        if let Some(input) = &dialog.input {
            let bounds = Rect::from_xywh(x, y, inner, 38.0);
            ui.painter.rect_filled(bounds, 8.0, theme.colors.view_bg);
            ui.painter.rect_stroke(
                bounds,
                8.0,
                Stroke::new(1.0, theme.colors.accent_bg),
                StrokeKind::Inside,
            );
            let text = format!(
                "{}│{}",
                &input.text[..input.cursor],
                &input.text[input.cursor..]
            );
            ui.label(Rect::from_xywh(x + 8.0, y, inner - 16.0, 38.0), &text, 14.0);
            app.nodes.push(("dialog.input", "textbox", bounds));
            y += 44.0;
        }
        let footer = panel.bottom() - 48.0;
        let capacity = ((footer - y).max(0.0) / 36.0) as usize;
        let offset = dialog
            .offset
            .min(dialog.choices.len().saturating_sub(capacity));
        for (row, choice) in dialog
            .choices
            .iter()
            .enumerate()
            .skip(offset)
            .take(capacity)
        {
            button(
                &mut ui,
                Rect::from_xywh(x, y, inner, CONTROL_HEIGHT),
                &choice.label,
                Action::Choice(row),
                if choice.primary {
                    Role::Accent
                } else {
                    Role::Raised
                },
                choice.selected,
            );
            y += 36.0;
        }
        button(
            &mut ui,
            Rect::from_xywh(panel.right() - 114.0, footer, 94.0, CONTROL_HEIGHT),
            dialog.dismiss_label(),
            Action::Dismiss,
            Role::Flat,
            false,
        );
    }
    ui.controls.finish();
    canvas
}

fn button(ui: &mut Ui<'_>, bounds: Rect, label: &str, action: Action, role: Role, selected: bool) {
    ui.button(Control {
        bounds,
        label,
        action,
        role,
        selected,
    });
}

fn focus_ring(ui: &Ui<'_>, bounds: Rect, focused: bool) {
    if focused {
        ui.painter.rect_stroke(
            bounds,
            ui.theme.radius,
            Stroke::new(1.5, ui.theme.colors.accent_bg),
            StrokeKind::Inside,
        );
    }
}

fn wrap(text: &str, width: f32, font: f32) -> Vec<String> {
    let font = FontId::proportional(font);
    let space = font.width(" ");
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        let mut length = 0.0;
        for word in paragraph.split_whitespace() {
            let word_width = font.width(word);
            if !line.is_empty() && length + space + word_width > width {
                lines.push(std::mem::take(&mut line));
                length = 0.0;
            }
            if !line.is_empty() {
                line.push(' ');
                length += space;
            }
            line.push_str(word);
            length += word_width;
        }
        lines.push(line);
    }
    lines
}
