use super::*;
pub(super) fn timeline_gtk(
    scene: &mut shrimply_timeline_nori::scene::Scene,
    painter: &TimelinePainter,
    width: f64,
    height: f64,
    accent_color: Color,
) {
    scene.draw_frame(
        painter.canvas(),
        vec2(width as f32, height as f32),
        accent_color,
    );
}
