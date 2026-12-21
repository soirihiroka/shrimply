use super::{HorizontalAlign, Style, VerticalAlign};
use panko::{Vec2, vec2};
use panko_geometry::Size2D;

pub const PADDING: Vec2 = vec2(8., 3.);

/// Size the overlay in project pixels, then scale it along with the preview.
pub fn caption_preview_scale(canvas: crate::CanvasSize, viewport: Vec2) -> f32 {
    let size = canvas.size_2d();
    caption_scale(size) * (viewport / size).min_element()
}

pub fn caption_scale(size: Vec2) -> f32 {
    (size / vec2(640.0, 360.0)).min_element().clamp(0.0, 1.0)
}

pub fn font_size(style: Style, base: f32, scale: f32) -> f32 {
    base * scale * f32::from(style.font_scale) / 100.
}

pub fn auto_bottom(style: Style) -> bool {
    style.h_align == HorizontalAlign::Center
        && style.v_align == VerticalAlign::Bottom
        && style.pos == (50, 90)
}

pub fn anchor(style: Style, size: Vec2, scale: f32) -> Vec2 {
    const BOTTOM_PADDING: f32 = 24.;
    let mut point = size * vec2(f32::from(style.pos.0), f32::from(style.pos.1)) / 100.;
    if auto_bottom(style) {
        point.y = size.y - (BOTTOM_PADDING + PADDING.y) * scale;
    }
    point
}
