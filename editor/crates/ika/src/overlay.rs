//! Selection bounds, handles, and contrast outlines for 2D overlays.

use crate::{
    draw::{LineCap, LineJoin, Path, StrokeOptions},
    gpu::{canvas::Canvas, scene::LayerEffect},
    with_layer, with_save,
};
use lyon_path::{Winding, math::point};
use panko::{Affine2, Color, Mat3, Vec2};
use panko_geometry::Rect;

pub mod drawing;

use drawing::{Paint, Stroke, path_rect};

pub const KEYPOINT_RADIUS: f32 = 4.5;
pub const CONTROL_LINE_WIDTH: f32 = 2.0;
pub const ROTATION_HANDLE_OFFSET: f32 = 25.0;

const OUTLINE_BLUR_SIGMA: f32 = 0.75;
const OUTLINE_ALPHA_GAIN: f32 = 3.8;
const OUTLINE_TINT_MIX: f32 = 0.70;
const LIGHT_ACCENT_LUMA_THRESHOLD: f32 = 0.72;

const EDGE_HANDLE_HALF_LENGTH: f32 = 9.0;
const EDGE_HANDLE_HALF_THICKNESS: f32 = 3.0;
const EDGE_HANDLE_MARGIN_FACTOR: f32 = 0.25;

const ROTATION_HANDLE_RADIUS: f32 = 8.5;
const ROTATION_CLEARANCE: f32 = ROTATION_HANDLE_RADIUS + 4.0;
const ROTATION_ICON_NAME: &str = "view-refresh-symbolic";
const ROTATION_ICON_SIZE: f32 = 12.0;
const ROTATION_ICON_VIEWBOX: f32 = 16.0;
// Optical center of the circular arc in `view-refresh-symbolic.svg` (the arrowhead extends right).
const ROTATION_ICON_ARC_CENTER: Vec2 = Vec2::new(7.5, 8.5);

const ANCHOR_RING_RADIUS: f32 = 7.0;
const ANCHOR_TICK_LENGTH: f32 = 3.5;
const ANCHOR_STROKE_WIDTH: f32 = 1.75;
const ANCHOR_DOT_RADIUS: f32 = 1.75;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BoundsHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

pub const BOUNDS_HANDLES: [BoundsHandle; 8] = [
    BoundsHandle::TopLeft,
    BoundsHandle::Top,
    BoundsHandle::TopRight,
    BoundsHandle::Right,
    BoundsHandle::BottomRight,
    BoundsHandle::Bottom,
    BoundsHandle::BottomLeft,
    BoundsHandle::Left,
];

impl BoundsHandle {
    pub const fn opposite(self) -> Self {
        BOUNDS_HANDLES[(self as usize + 4) % 8]
    }

    pub const fn axes(self) -> (i8, i8) {
        const AXES: [(i8, i8); 8] = [
            (-1, -1),
            (0, -1),
            (1, -1),
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
        ];
        AXES[self as usize]
    }
}

pub fn bounds_handle_position(handle: BoundsHandle, bounds: Rect) -> Vec2 {
    let (x, y) = handle.axes();
    let lerp = |a: f32, b: f32, s: i8| {
        let t = f32::from(s) * 0.5 + 0.5;
        a * (1.0 - t) + b * t
    };
    Vec2::new(
        lerp(bounds.min.x, bounds.max.x, x),
        lerp(bounds.min.y, bounds.max.y, y),
    )
}

/// Computes `(stem_start, knob_center)` in screen space, flipping inward when the outward knob
/// would clip outside `visible_rect`.
pub fn rotation_handle_segment(transform: Mat3, bounds: Rect, visible_rect: Rect) -> (Vec2, Vec2) {
    let [tl, tr, br, bl] = rect_corners(transform, bounds);
    let top = (tl + tr) * 0.5;
    let center = (tl + tr + bl + br) * 0.25;
    let edge = tr - tl;
    let outward = if edge.length_squared() > f32::EPSILON {
        let normal = Vec2::new(edge.y, -edge.x).normalize();
        if normal.dot(top - center) < 0.0 { -normal } else { normal }
    } else {
        (top - center).try_normalize().unwrap_or(-Vec2::Y)
    };
    let outside = top + outward * ROTATION_HANDLE_OFFSET;
    let inset = Rect::from_min_max(
        visible_rect.min + Vec2::splat(ROTATION_CLEARANCE),
        visible_rect.max - Vec2::splat(ROTATION_CLEARANCE),
    );
    let valid_inset = inset.min.x <= inset.max.x && inset.min.y <= inset.max.y;
    if valid_inset && inset.contains(outside) {
        return (top, outside);
    }
    let inside = top - outward * ROTATION_HANDLE_OFFSET;
    let min_half_height =
        ROTATION_HANDLE_OFFSET + ROTATION_HANDLE_RADIUS + ANCHOR_RING_RADIUS + ANCHOR_TICK_LENGTH;
    if valid_inset && top.distance(center) >= min_half_height && inset.contains(inside) {
        (top, inside)
    } else {
        (top, outside)
    }
}

fn rect_corners(transform: Mat3, bounds: Rect) -> [Vec2; 4] {
    [
        bounds.min,
        Vec2::new(bounds.max.x, bounds.min.y),
        bounds.max,
        Vec2::new(bounds.min.x, bounds.max.y),
    ]
    .map(|p| transform.transform_point2(p))
}

/// Composites `draw` as a single control layer with a symmetric accent-tinted contrast outline
/// so every overlay primitive stays solid, continuous, and legible on any background.
pub fn with_control_outline(canvas: &Canvas, accent: Color, draw: impl FnOnce(&Canvas)) {
    let target = if accent.rec709_luma() > LIGHT_ACCENT_LUMA_THRESHOLD {
        Color::BLACK
    } else {
        Color::WHITE
    };
    with_layer(
        canvas,
        1.0,
        LayerEffect::Outline {
            sigma: OUTLINE_BLUR_SIGMA,
            alpha_gain: OUTLINE_ALPHA_GAIN,
            color: accent.lerp(target, OUTLINE_TINT_MIX),
        },
        || draw(canvas),
    );
}

pub fn draw_control_line(canvas: &Canvas, start: Vec2, end: Vec2, color: Color) {
    drawing::line(canvas, start, end, Stroke::new(color, CONTROL_LINE_WIDTH));
}

pub fn draw_control_polyline(canvas: &Canvas, points: &[Vec2], closed: bool, color: Color) {
    drawing::polyline(
        canvas,
        points,
        closed,
        Paint::stroke(Stroke::new(color, CONTROL_LINE_WIDTH)),
    );
}

pub fn draw_control_rect(canvas: &Canvas, transform: Mat3, bounds: Rect, color: Color) {
    draw_control_polyline(canvas, &rect_corners(transform, bounds), true, color);
}

pub fn draw_keypoint(canvas: &Canvas, position: Vec2, color: Color) {
    drawing::circle(canvas, position, KEYPOINT_RADIUS, handle_paint(color));
}

pub fn draw_keypoints(canvas: &Canvas, positions: &[Vec2], color: Color) {
    for &position in positions {
        draw_keypoint(canvas, position, color);
    }
}

pub fn draw_bounds_handles(canvas: &Canvas, transform: Mat3, bounds: Rect, color: Color) {
    let corners = rect_corners(transform, bounds);
    for i in 0..4 {
        let (start, end) = (corners[i], corners[(i + 1) % 4]);
        draw_edge_handle(canvas, (start + end) * 0.5, end - start, color);
    }
    draw_keypoints(canvas, &corners, color);
}

pub fn draw_rotation_handle(canvas: &Canvas, position: Vec2, color: Color, icon_color: Color) {
    canvas.circle(position, ROTATION_HANDLE_RADIUS, color);
    let origin = position - ROTATION_ICON_ARC_CENTER * (ROTATION_ICON_SIZE / ROTATION_ICON_VIEWBOX);
    crate::icons::draw(
        canvas,
        ROTATION_ICON_NAME,
        path_rect(Rect::from_min_size(origin, Vec2::splat(ROTATION_ICON_SIZE))),
        icon_color,
    )
    .expect("draw bundled rotation icon");
}

pub fn draw_anchor(canvas: &Canvas, position: Vec2, color: Color) {
    let stroke = StrokeOptions::default()
        .with_line_width(ANCHOR_STROKE_WIDTH)
        .with_line_cap(LineCap::Round)
        .with_line_join(LineJoin::Round);
    let mut path = Path::builder();
    path.add_circle(point(position.x, position.y), ANCHOR_RING_RADIUS, Winding::Positive);
    for dir in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
        let a = position + dir * ANCHOR_RING_RADIUS;
        let b = position + dir * (ANCHOR_RING_RADIUS + ANCHOR_TICK_LENGTH);
        path.begin(point(a.x, a.y));
        path.line_to(point(b.x, b.y));
        path.end(false);
    }
    canvas.stroke(&path.build(), color, stroke);
    canvas.circle(position, ANCHOR_DOT_RADIUS, color);
}

fn draw_edge_handle(canvas: &Canvas, position: Vec2, edge: Vec2, color: Color) {
    let length = edge.length();
    if !length.is_finite() || length <= f32::EPSILON {
        draw_keypoint(canvas, position, color);
        return;
    }
    let max_half =
        (length * EDGE_HANDLE_MARGIN_FACTOR - KEYPOINT_RADIUS).max(EDGE_HANDLE_HALF_THICKNESS);
    let half = Vec2::new(EDGE_HANDLE_HALF_LENGTH.min(max_half), EDGE_HANDLE_HALF_THICKNESS);
    with_save(canvas, || {
        canvas.transform(Affine2::from_scale_angle_translation(
            Vec2::ONE,
            edge.y.atan2(edge.x),
            position,
        ));
        drawing::rect(
            canvas,
            Rect::from_min_max(-half, half),
            EDGE_HANDLE_HALF_THICKNESS,
            handle_paint(color),
        );
    });
}

fn handle_paint(color: Color) -> Paint {
    Paint {
        fill: Some(Color::WHITE),
        stroke: Some(Stroke::new(color, CONTROL_LINE_WIDTH)),
    }
}
