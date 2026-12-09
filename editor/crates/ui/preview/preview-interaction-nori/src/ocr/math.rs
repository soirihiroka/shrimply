use panko::Vec2;
use panko_geometry::{Rect, distance_to_segment};
use shrimply_preview_provider_nori::PreviewViewport;

pub(super) fn usable_quad(quad: [[f32; 2]; 4]) -> bool {
    let [tl, tr, _, bl] = quad.map(Vec2::from);
    quad.iter()
        .flatten()
        .all(|value| (0.0..=1.0).contains(value))
        && (tr - tl).perp_dot(bl - tl) > 0.0
}

pub(super) fn screen_quad(quad: [[f32; 2]; 4], viewport: PreviewViewport) -> [Vec2; 4] {
    quad.map(|point| viewport.canvas_point_to_screen(Vec2::from(point) * viewport.canvas_size))
}

pub(super) fn slice([tl, tr, br, bl]: [Vec2; 4], start: f32, end: f32) -> [Vec2; 4] {
    [
        tl.lerp(tr, start),
        tl.lerp(tr, end),
        bl.lerp(br, end),
        bl.lerp(br, start),
    ]
}

pub(super) fn distance(quad: [Vec2; 4], point: Vec2) -> f32 {
    let edges = (0..4).map(|i| (quad[i], quad[(i + 1) % 4]));
    if edges
        .clone()
        .all(|(a, b)| (b - a).perp_dot(point - a) >= 0.0)
    {
        return 0.0;
    }
    edges
        .map(|(a, b)| distance_to_segment(point, a, b))
        .fold(f32::INFINITY, f32::min)
}

pub(super) fn line_band_distance([tl, tr, br, bl]: [Vec2; 4], point: Vec2) -> f32 {
    let normal = ((tr - tl) + (br - bl)).normalize_or_zero().perp();
    let position = point.dot(normal);
    let top = tl.dot(normal).min(tr.dot(normal));
    let bottom = bl.dot(normal).max(br.dot(normal));
    (top - position).max(position - bottom).max(0.0)
}

pub(super) fn caret_distance(quad: [Vec2; 4], point: Vec2, at: f32) -> f32 {
    let [top, bottom] = caret_edge(quad, at);
    distance_to_segment(point, top, bottom)
}

pub(super) fn caret_edge([tl, tr, br, bl]: [Vec2; 4], at: f32) -> [Vec2; 2] {
    [tl.lerp(tr, at), bl.lerp(br, at)]
}

pub(super) fn touch_handle_center(anchor: Vec2, surface: Rect, radius: f32, side: f32) -> Vec2 {
    let inset = Vec2::splat(radius).min(surface.size() * 0.5);
    (anchor + Vec2::new(side * radius * 0.6, radius + 2.0))
        .clamp(surface.min + inset, surface.max - inset)
}

/// Fit an editable rectangle to the OCR region in the direction of the text.
pub(super) fn text_rectangle(points: [Vec2; 4]) -> Option<(Vec2, Vec2, f32)> {
    let right = (points[1] - points[0] + points[2] - points[3]).normalize_or_zero();
    if right == Vec2::ZERO {
        return None;
    }
    let down = right.perp();
    let local = points.map(|point| Vec2::new(point.dot(right), point.dot(down)));
    let min = local.into_iter().reduce(Vec2::min)?;
    let max = local.into_iter().reduce(Vec2::max)?;
    let size = max - min;
    (size.min_element() > 0.0).then_some((
        right * min.x + down * min.y,
        size,
        right.to_angle().to_degrees(),
    ))
}
