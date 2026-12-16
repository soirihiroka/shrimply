use panko::{IVec2, Mat3, UVec2, Vec2, vec2};

use crate::{Rect, ResolvedTransform2D};

pub const MIN_PREVIEW_ZOOM: f32 = 1.0;
pub const MAX_PREVIEW_ZOOM: f32 = 8.0;
pub const PREVIEW_ZOOM_PER_STEP: f32 = 1.2;
pub const PREVIEW_DRAG_THRESHOLD: f32 = 3.0;

pub const MIN_SCALE: f32 = 0.001;

/// Match the renderer's rotation × scale × shear order. Remove rotation
/// from the pointer displacement and shear the span before solving for scale.
pub fn resize_scale(start: ResolvedTransform2D, axes: Vec2, span: Vec2, delta: Vec2) -> Vec2 {
    let target = Vec2::from_angle(-start.rotation_degrees.to_radians()).rotate(delta);
    let span = ResolvedTransform2D {
        shear: start.shear,
        ..ResolvedTransform2D::IDENTITY
    }
    .matrix()
    .transform_vector2(span);
    let mut scale = start.scale;
    for i in 0..2 {
        if axes[i] != 0. && span[i].abs() > f32::EPSILON {
            scale[i] = (target[i] / span[i]).max(MIN_SCALE);
        }
    }
    scale
}

pub fn uniform_factor(start: Vec2, proposed: Vec2, axes: Vec2) -> f32 {
    [
        (axes.x != 0.0, start.x, proposed.x),
        (axes.y != 0.0, start.y, proposed.y),
    ]
    .into_iter()
    .filter(|&(active, s, p)| active && s.abs() > f32::EPSILON && p.is_finite())
    .map(|(_, s, p)| p / s)
    .max_by(|a, b| (a - 1.0).abs().total_cmp(&(b - 1.0).abs()))
    .unwrap_or(1.0)
    .max(MIN_SCALE)
}

pub fn inverse_point(map: Mat3, point: Vec2) -> Option<Vec2> {
    let local = panko_geometry::try_inverse(map)?.transform_point2(point);
    local.is_finite().then_some(local)
}

pub fn angle_delta_degrees(center: Vec2, start: Vec2, current: Vec2) -> f32 {
    let a = start - center;
    let b = current - center;
    (b.y.atan2(b.x) - a.y.atan2(a.x)).to_degrees()
}

pub fn padded_preview_rect(surface: Vec2, padding: f32) -> Rect {
    let size = (surface - Vec2::splat(padding * 2.0)).max(Vec2::ONE);
    Rect::from_min_size((surface - size) * 0.5, size)
}

pub fn video_content_rect(surface: IVec2, canvas: UVec2, padding_px: f32) -> Rect {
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
