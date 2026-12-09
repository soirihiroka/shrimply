use panko::{IVec2, vec2};

use crate::Rect;

pub fn fullscreen_pointer_positions_close(a: panko::Vec2, b: panko::Vec2) -> bool {
    const REVEAL_POINTER_THRESHOLD: f32 = 1.0;
    (a.x - b.x).abs() <= REVEAL_POINTER_THRESHOLD && (a.y - b.y).abs() <= REVEAL_POINTER_THRESHOLD
}

pub fn video_content_rect(surface: IVec2, canvas: panko::UVec2, padding_px: u32) -> Rect {
    let surface_width = surface.x.max(1) as f32;
    let surface_height = surface.y.max(1) as f32;
    let padding = padding_px as f32;
    let available_width = (surface_width - padding * 2.0).max(1.0);
    let available_height = (surface_height - padding * 2.0).max(1.0);
    let available_aspect = available_width / available_height;
    let canvas_aspect = canvas.x.max(1) as f32 / canvas.y.max(1) as f32;
    let (width, height) = if available_aspect > canvas_aspect {
        (available_height * canvas_aspect, available_height)
    } else {
        (available_width, available_width / canvas_aspect)
    };
    Rect::from_min_size(
        vec2(
            (surface_width - width) * 0.5,
            (surface_height - height) * 0.5,
        ),
        vec2(width, height),
    )
}

pub const MIN_PREVIEW_ZOOM: f32 = 1.0;
pub const MAX_PREVIEW_ZOOM: f32 = 8.0;
pub const PREVIEW_ZOOM_PER_STEP: f32 = 1.2;
pub const PREVIEW_DRAG_THRESHOLD: f32 = 3.0;
pub const SCROLL_PIXELS_PER_STEP: f32 = 120.0;

/// Convert surface-pixel scrolling into the same wheel steps on each host.
pub fn preview_scroll_delta(
    delta: panko::Vec2,
    surface: bool,
    navigation_enabled: bool,
) -> panko::Vec2 {
    if surface && navigation_enabled {
        delta / SCROLL_PIXELS_PER_STEP
    } else {
        delta
    }
}

/// Angular stylus tilt: azimuth is clockwise from screen-up; output uses the
/// normalized X/Y axis tilts supplied by desktop tablet devices.
pub fn pen_tilt(tilt: f32, azimuth: f32) -> panko::Vec2 {
    let (inclination, normal) = tilt.clamp(0.0, std::f32::consts::FRAC_PI_2).sin_cos();
    let direction = panko::vec2(azimuth.sin(), -azimuth.cos()) * inclination;
    (panko::vec2(direction.x.atan2(normal), direction.y.atan2(normal))
        / std::f32::consts::FRAC_PI_2)
        .clamp(panko::Vec2::NEG_ONE, panko::Vec2::ONE)
}

pub fn padded_preview_rect(surface: panko::Vec2, padding: u32) -> Rect {
    let size = (surface - panko::Vec2::splat(padding as f32 * 2.0)).max(panko::Vec2::ONE);
    Rect::from_min_size((surface - size) * 0.5, size)
}

pub fn zoomed_preview_rect(fit: Rect, bounds: Rect, zoom: f32, center: panko::Vec2) -> Rect {
    let size = fit.size() * zoom;
    let overflow = (size - bounds.size()).max(panko::Vec2::ZERO) * 0.5;
    let min = (bounds.center() - center * size).clamp(
        bounds.center() - size * 0.5 - overflow,
        bounds.center() - size * 0.5 + overflow,
    );
    Rect::from_min_size(min, size)
}

pub fn preview_center(rect: Rect, bounds: Rect) -> panko::Vec2 {
    (bounds.center() - rect.min) / rect.size()
}

pub fn preview_dragged(origin: panko::Vec2, position: panko::Vec2) -> bool {
    origin.distance_squared(position) >= PREVIEW_DRAG_THRESHOLD * PREVIEW_DRAG_THRESHOLD
}

pub fn preview_zoom(zoom: f32, steps: f32) -> f32 {
    (zoom * PREVIEW_ZOOM_PER_STEP.powf(-steps)).clamp(MIN_PREVIEW_ZOOM, MAX_PREVIEW_ZOOM)
}

pub fn preview_pinch_zoom(zoom: f32, scale: f32) -> f32 {
    (zoom * scale).clamp(MIN_PREVIEW_ZOOM, MAX_PREVIEW_ZOOM)
}

pub fn cursor_zoom_rect(rect: Rect, previous_zoom: f32, zoom: f32, cursor: panko::Vec2) -> Rect {
    let ratio = zoom / previous_zoom;
    Rect::from_min_size(cursor + (rect.min - cursor) * ratio, rect.size() * ratio)
}

/// Keep desktop caption metrics while fitting the same overlay into compact previews.
pub fn caption_preview_scale(size: panko::Vec2) -> f32 {
    const REFERENCE_PREVIEW_SIZE: panko::Vec2 = panko::Vec2::new(640.0, 360.0);
    (size / REFERENCE_PREVIEW_SIZE)
        .min_element()
        .clamp(0.0, 1.0)
}
