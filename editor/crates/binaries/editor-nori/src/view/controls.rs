use super::*;

pub(super) fn icon(painter: &Painter<'_>, name: &str, position: Vec2, size: f32, color: Color) {
    nori_ui::icon(
        painter,
        name,
        Rect::from_center_size(position, Vec2::splat(size)),
        color,
    );
}

pub(super) fn proportion_lock(
    ui: &mut Ui<'_>,
    bounds: Rect,
    action: Action,
    locked: bool,
    enabled: bool,
) {
    ui.draw(
        Button::new("Lock proportions", action)
            .role(nori_ui::Role::CheckBox)
            .selected(locked)
            .tooltip("Lock proportions")
            .disabled(!enabled)
            .style(ButtonStyle::TEXT)
            .child(Icon::new(if locked {
                "changes-prevent-symbolic"
            } else {
                "changes-allow-symbolic"
            })),
        bounds,
    );
}
