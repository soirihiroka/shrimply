use super::*;

pub(super) fn icon(painter: &Painter<'_>, name: &str, position: Vec2, size: f32, color: Color) {
    nori_ui::icon(
        painter,
        name,
        Rect::from_center_size(position, Vec2::splat(size)),
        color,
    );
}
