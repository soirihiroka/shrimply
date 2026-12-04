//! Selection bounds, handles, and contrast outlines for 2D overlays.

use panko::{Affine2, Color, Mat3, Vec2};
use panko_geometry::Rect;

use crate::{
    draw::{LineCap, LineJoin, StrokeOptions},
    gpu::{canvas::Canvas, scene::LayerEffect},
};

pub mod drawing;
mod math;

use drawing::{Paint, Stroke, circle_path, path_rect, polyline_path};
use math::rect_corners;
pub use math::{
    BOUNDS_HANDLES, BoundsHandle, ROTATION_HANDLE_OFFSET, bounds_handle_position,
    rotation_handle_segment,
};

pub const KEYPOINT_RADIUS: f32 = 4.5;
pub const CONTROL_LINE_WIDTH: f32 = 2.0;

const OUTLINE_BLUR_SIGMA: f32 = 0.75;
const OUTLINE_ALPHA_GAIN: f32 = 3.8;
const OUTLINE_TINT_MIX: f32 = 0.70;
const LIGHT_ACCENT_LUMA_THRESHOLD: f32 = 0.72;
const HANDLE_FILL_COLOR: Color = Color::WHITE;

const EDGE_HANDLE_HALF_LENGTH: f32 = 9.0;
const EDGE_HANDLE_HALF_THICKNESS: f32 = 3.0;
const EDGE_HANDLE_MARGIN_FACTOR: f32 = 0.25;

const ROTATION_HANDLE_RADIUS: f32 = 8.5;
const ROTATION_ICON_NAME: &str = "view-refresh-symbolic";
const ROTATION_ICON_SIZE: f32 = 12.0;
const ROTATION_ICON_VIEWBOX: f32 = 16.0;
// Optical center of the circular arc in `view-refresh-symbolic.svg` (the arrowhead extends right).
const ROTATION_ICON_ARC_CENTER: Vec2 = Vec2::new(7.5, 8.5);

const ANCHOR_RING_RADIUS: f32 = 7.0;
const ANCHOR_TICK_LENGTH: f32 = 3.5;
const ANCHOR_STROKE_WIDTH: f32 = 1.75;
const ANCHOR_DOT_RADIUS: f32 = 1.75;

/// Composites `draw` as a single control layer with a symmetric accent-tinted contrast outline
/// so every overlay primitive stays solid, continuous, and legible on any background.
pub fn with_control_outline(canvas: &Canvas, accent: Color, draw: impl FnOnce(&Canvas)) {
    canvas.save_layer_with(
        1.0,
        LayerEffect::Outline {
            sigma: OUTLINE_BLUR_SIGMA,
            alpha_gain: OUTLINE_ALPHA_GAIN,
            color: control_outline_color(accent),
        },
    );
    draw(canvas);
    canvas.restore();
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
    let [top_left, top_right, bottom_right, bottom_left] = rect_corners(transform, bounds);
    for (start, end) in [
        (top_left, top_right),
        (top_right, bottom_right),
        (bottom_right, bottom_left),
        (bottom_left, top_left),
    ] {
        draw_edge_handle(canvas, (start + end) * 0.5, end - start, color);
    }
    for corner in [top_left, top_right, bottom_right, bottom_left] {
        draw_keypoint(canvas, corner, color);
    }
}

pub fn draw_rotation_handle(canvas: &Canvas, position: Vec2, color: Color, icon_color: Color) {
    canvas.circle(position, ROTATION_HANDLE_RADIUS, color);
    let scale = ROTATION_ICON_SIZE / ROTATION_ICON_VIEWBOX;
    let origin = position - ROTATION_ICON_ARC_CENTER * scale;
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
    canvas.stroke(&circle_path(position, ANCHOR_RING_RADIUS), color, stroke);
    for direction in [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y] {
        let ends = [
            position + direction * ANCHOR_RING_RADIUS,
            position + direction * (ANCHOR_RING_RADIUS + ANCHOR_TICK_LENGTH),
        ];
        canvas.stroke(&polyline_path(&ends, false), color, stroke);
    }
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
    let half_length = EDGE_HANDLE_HALF_LENGTH.min(max_half);
    let half = Vec2::new(half_length, EDGE_HANDLE_HALF_THICKNESS);
    canvas.save();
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
    canvas.restore();
}

fn handle_paint(color: Color) -> Paint {
    Paint {
        fill: Some(HANDLE_FILL_COLOR),
        stroke: Some(Stroke::new(color, CONTROL_LINE_WIDTH)),
    }
}

fn control_outline_color(accent: Color) -> Color {
    let target = if accent.rec709_luma() > LIGHT_ACCENT_LUMA_THRESHOLD {
        Color::BLACK
    } else {
        Color::WHITE
    };
    accent.lerp(target, OUTLINE_TINT_MIX)
}
