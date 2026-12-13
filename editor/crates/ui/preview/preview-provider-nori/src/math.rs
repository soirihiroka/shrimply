use panko::{IVec2, UVec2, Vec2, vec2};

use crate::Rect;

pub const MIN_PREVIEW_ZOOM: f32 = 1.0;
pub const MAX_PREVIEW_ZOOM: f32 = 8.0;
pub const PREVIEW_ZOOM_PER_STEP: f32 = 1.2;
pub const PREVIEW_DRAG_THRESHOLD: f32 = 3.0;

pub fn padded_preview_rect(surface: Vec2, padding: u32) -> Rect {
    let size = (surface - Vec2::splat(padding as f32 * 2.0)).max(Vec2::ONE);
    Rect::from_min_size((surface - size) * 0.5, size)
}

pub fn video_content_rect(surface: IVec2, canvas: UVec2, padding_px: u32) -> Rect {
    let bounds = padded_preview_rect(surface.max(IVec2::ONE).as_vec2(), padding_px);
    let available = bounds.size();
    let canvas_aspect = canvas.x.max(1) as f32 / canvas.y.max(1) as f32;
    let size = if available.x / available.y > canvas_aspect {
        vec2(available.y * canvas_aspect, available.y)
    } else {
        vec2(available.x, available.x / canvas_aspect)
    };
    Rect::from_min_size(bounds.center() - size * 0.5, size)
}

pub fn zoomed_preview_rect(fit: Rect, bounds: Rect, zoom: f32, center: Vec2) -> Rect {
    let size = fit.size() * zoom;
    let overflow = (size - bounds.size()).max(Vec2::ZERO) * 0.5;
    let base = bounds.center() - size * 0.5;
    let min = (bounds.center() - center * size).clamp(base - overflow, base + overflow);
    Rect::from_min_size(min, size)
}

pub fn preview_center(rect: Rect, bounds: Rect) -> Vec2 {
    (bounds.center() - rect.min) / rect.size()
}

pub fn preview_dragged(origin: Vec2, position: Vec2) -> bool {
    origin.distance_squared(position) >= PREVIEW_DRAG_THRESHOLD * PREVIEW_DRAG_THRESHOLD
}

pub fn preview_zoom(zoom: f32, steps: f32) -> f32 {
    (zoom * PREVIEW_ZOOM_PER_STEP.powf(-steps)).clamp(MIN_PREVIEW_ZOOM, MAX_PREVIEW_ZOOM)
}

pub fn preview_pinch_zoom(zoom: f32, scale: f32) -> f32 {
    (zoom * scale).clamp(MIN_PREVIEW_ZOOM, MAX_PREVIEW_ZOOM)
}

pub fn cursor_zoom_rect(rect: Rect, previous_zoom: f32, zoom: f32, cursor: Vec2) -> Rect {
    let ratio = zoom / previous_zoom;
    Rect::from_min_size(cursor + (rect.min - cursor) * ratio, rect.size() * ratio)
}

/// Keep desktop caption metrics while fitting the same overlay into compact previews.
pub fn caption_preview_scale(size: Vec2) -> f32 {
    (size / vec2(640.0, 360.0)).min_element().clamp(0.0, 1.0)
}
