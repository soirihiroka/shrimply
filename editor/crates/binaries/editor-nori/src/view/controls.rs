use super::*;

pub(super) fn button(
    ui: &mut Ui<'_>,
    bounds: Rect,
    label: &str,
    action: Action,
    style: ButtonStyle,
    selected: bool,
) {
    let button = Button::new(label, action).style(style).selected(selected);
    let name = match action {
        Action::ProjectMenu => "open-menu-symbolic",
        Action::Inspector | Action::InspectorTab(InspectorTab::Inspect) => "sidebar-show-symbolic",
        Action::Timeline => "view-list-symbolic",
        Action::Export => "document-send-symbolic",
        Action::Previous => "media-skip-backward-symbolic",
        Action::Play if label == "Pause" => "media-playback-pause-symbolic",
        Action::Play => "media-playback-start-symbolic",
        Action::Next => "media-skip-forward-symbolic",
        Action::Fullscreen if selected => "view-restore-symbolic",
        Action::Fullscreen => "view-fullscreen-symbolic",
        Action::InspectorTab(InspectorTab::Files) => "folder-symbolic",
        Action::Settings
        | Action::ProjectSettings
        | Action::InspectorTab(InspectorTab::Settings) => "applications-system-symbolic",
        Action::NewProject | Action::ImportBin | Action::AddTrack => "list-add-symbolic",
        Action::OpenProject => "document-open-symbolic",
        Action::Tool(index) => TimelineTool::ALL[index].description().icon,
        Action::Choice(_) if selected => "object-select-symbolic",
        _ => {
            ui.draw(button, bounds);
            return;
        }
    };
    if matches!(
        action,
        Action::Previous | Action::Play | Action::Next | Action::Fullscreen | Action::Tool(_)
    ) {
        ui.draw(IconButton::new(name, button), bounds);
    } else {
        ui.draw(button.start_icon(name), bounds);
    }
}

pub(super) fn icon(painter: &Painter<'_>, name: &str, position: Vec2, size: f32, color: Color) {
    nori_ui::desktop::icon(
        painter,
        name,
        Rect::from_center_size(position, Vec2::splat(size)),
        color,
    );
}

pub(crate) fn icon_button(
    ui: &mut Ui<'_>,
    bounds: Rect,
    label: &str,
    name: &str,
    action: Action,
    style: ButtonStyle,
) {
    ui.draw(
        IconButton::new(name, Button::new(label, action).style(style)),
        bounds,
    );
}

pub(super) fn focus_ring(ui: &Ui<'_>, bounds: Rect, focused: bool) {
    if focused {
        ui.painter.rect_stroke(
            bounds,
            ui.theme.radius,
            Stroke::new(1.5, ui.theme.colors.accent_bg),
            StrokeKind::Inside,
        );
    }
}
