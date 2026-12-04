use ika::{
    draw::{LineCap, LineJoin, StrokeOptions},
    gpu::scene::LayerEffect,
};
use panko::{Affine2, Color, Mat3, Vec2};
use panko_geometry::Rect;

use crate::{
    Cursor, Paint, PreviewCanvas, Stroke,
    drawing::{self, circle_path, path_rect, polyline_path},
};

pub const KEYPOINT_RADIUS: f32 = 4.5;
pub const KEYPOINT_HIT_RADIUS: f32 = 11.0;
pub const CONTROL_LINE_WIDTH: f32 = 2.0;
pub const ROTATION_HANDLE_OFFSET: f32 = 25.0;

const OUTLINE_BLUR_SIGMA: f32 = 0.75;
const OUTLINE_ALPHA_GAIN: f32 = 3.8;
const OUTLINE_TINT_MIX: f32 = 0.70;
const LIGHT_ACCENT_LUMA_THRESHOLD: f32 = 0.72;
const HANDLE_FILL_COLOR: Color = Color::WHITE;
const HANDLE_STROKE_WIDTH: f32 = CONTROL_LINE_WIDTH;

const EDGE_HANDLE_HALF_LENGTH: f32 = 9.0;
const EDGE_HANDLE_HALF_THICKNESS: f32 = 3.0;
const EDGE_HANDLE_MARGIN_FACTOR: f32 = 0.25;

const ROTATION_HANDLE_RADIUS: f32 = 8.5;
const ROTATION_ICON_NAME: &str = "view-refresh-symbolic";
const ROTATION_ICON_SIZE: f32 = 12.0;
const ROTATION_ICON_VIEWBOX: f32 = 16.0;
// Optical center of the circular arc in `view-refresh-symbolic.svg` (the arrowhead extends right).
const ROTATION_ICON_ARC_CENTER: Vec2 = Vec2::new(7.5, 8.5);
const ROTATION_CLEARANCE: f32 = ROTATION_HANDLE_RADIUS + 4.0;

const ANCHOR_RING_RADIUS: f32 = 7.0;
const ANCHOR_TICK_LENGTH: f32 = 3.5;
const ANCHOR_STROKE_WIDTH: f32 = 1.75;
const ANCHOR_DOT_RADIUS: f32 = 1.75;

pub fn selection_color() -> Color {
    shrimply_cross_ui_theme::current().accent_bg
}

pub fn selection_foreground() -> Color {
    shrimply_cross_ui_theme::current().accent_fg
}

/// Composites `draw` as a single control layer with a symmetric accent-tinted contrast outline
/// so every overlay primitive stays solid, continuous, and legible on any background.
pub fn with_control_outline(canvas: &PreviewCanvas, draw: impl FnOnce(&PreviewCanvas)) {
    canvas.save_layer_with(
        1.0,
        LayerEffect::Outline {
            sigma: OUTLINE_BLUR_SIGMA,
            alpha_gain: OUTLINE_ALPHA_GAIN,
            color: control_outline_color(selection_color()),
        },
    );
    draw(canvas);
    canvas.restore();
}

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
        match self {
            Self::TopLeft => Self::BottomRight,
            Self::Top => Self::Bottom,
            Self::TopRight => Self::BottomLeft,
            Self::Right => Self::Left,
            Self::BottomRight => Self::TopLeft,
            Self::Bottom => Self::Top,
            Self::BottomLeft => Self::TopRight,
            Self::Left => Self::Right,
        }
    }

    pub const fn axes(self) -> (i8, i8) {
        match self {
            Self::TopLeft => (-1, -1),
            Self::Top => (0, -1),
            Self::TopRight => (1, -1),
            Self::Right => (1, 0),
            Self::BottomRight => (1, 1),
            Self::Bottom => (0, 1),
            Self::BottomLeft => (-1, 1),
            Self::Left => (-1, 0),
        }
    }
}

pub fn bounds_handle_position(handle: BoundsHandle, bounds: Rect) -> Vec2 {
    let center = bounds.center();
    match handle {
        BoundsHandle::TopLeft => bounds.min,
        BoundsHandle::Top => Vec2::new(center.x, bounds.min.y),
        BoundsHandle::TopRight => Vec2::new(bounds.max.x, bounds.min.y),
        BoundsHandle::Right => Vec2::new(bounds.max.x, center.y),
        BoundsHandle::BottomRight => bounds.max,
        BoundsHandle::Bottom => Vec2::new(center.x, bounds.max.y),
        BoundsHandle::BottomLeft => Vec2::new(bounds.min.x, bounds.max.y),
        BoundsHandle::Left => Vec2::new(bounds.min.x, center.y),
    }
}

pub fn hit_bounds_handle(pointer: Vec2, transform: Mat3, bounds: Rect) -> Option<BoundsHandle> {
    BOUNDS_HANDLES.into_iter().find(|&handle| {
        hit_keypoint(
            pointer,
            transform.transform_point2(bounds_handle_position(handle, bounds)),
        )
    })
}

pub fn bounds_handle_cursor(handle: BoundsHandle) -> Cursor {
    match handle {
        BoundsHandle::Top | BoundsHandle::Bottom => Cursor::ResizeVertical,
        BoundsHandle::Left | BoundsHandle::Right => Cursor::ResizeHorizontal,
        BoundsHandle::TopLeft | BoundsHandle::BottomRight => Cursor::ResizeDiagonalDown,
        BoundsHandle::TopRight | BoundsHandle::BottomLeft => Cursor::ResizeDiagonalUp,
    }
}

pub fn hit_keypoint(pointer: Vec2, position: Vec2) -> bool {
    pointer.distance_squared(position) <= KEYPOINT_HIT_RADIUS * KEYPOINT_HIT_RADIUS
}

/// Computes `(stem_start, knob_center)` in screen space, flipping inward when the outward knob
/// would clip outside `visible_rect`.
pub fn rotation_handle_segment(transform: Mat3, bounds: Rect, visible_rect: Rect) -> (Vec2, Vec2) {
    let [top_left, top_right, bottom_right, bottom_left] = rect_corners(transform, bounds);
    let top = (top_left + top_right) * 0.5;
    let center = (top_left + top_right + bottom_left + bottom_right) * 0.25;
    let top_edge = top_right - top_left;
    let outward = if top_edge.length_squared() > f32::EPSILON {
        let normal = Vec2::new(top_edge.y, -top_edge.x).normalize();
        if normal.dot(top - center) < 0.0 {
            -normal
        } else {
            normal
        }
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

pub fn draw_control_line(canvas: &PreviewCanvas, start: Vec2, end: Vec2, color: Color) {
    drawing::line(canvas, start, end, Stroke::new(color, CONTROL_LINE_WIDTH));
}

pub fn draw_control_polyline(canvas: &PreviewCanvas, points: &[Vec2], closed: bool, color: Color) {
    drawing::polyline(
        canvas,
        points,
        closed,
        Paint::stroke(Stroke::new(color, CONTROL_LINE_WIDTH)),
    );
}

pub fn draw_control_rect(canvas: &PreviewCanvas, transform: Mat3, bounds: Rect, color: Color) {
    draw_control_polyline(canvas, &rect_corners(transform, bounds), true, color);
}

pub fn draw_keypoint(canvas: &PreviewCanvas, position: Vec2, color: Color) {
    drawing::circle(canvas, position, KEYPOINT_RADIUS, handle_paint(color));
}

pub fn draw_keypoints(canvas: &PreviewCanvas, positions: &[Vec2], color: Color) {
    for &position in positions {
        draw_keypoint(canvas, position, color);
    }
}

pub fn draw_bounds_handles(canvas: &PreviewCanvas, transform: Mat3, bounds: Rect, color: Color) {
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

pub fn draw_rotation_handle(canvas: &PreviewCanvas, position: Vec2) {
    canvas.circle(position, ROTATION_HANDLE_RADIUS, selection_color());
    let scale = ROTATION_ICON_SIZE / ROTATION_ICON_VIEWBOX;
    let origin = position - ROTATION_ICON_ARC_CENTER * scale;
    ika::icons::draw(
        canvas,
        ROTATION_ICON_NAME,
        path_rect(Rect::from_min_size(origin, Vec2::splat(ROTATION_ICON_SIZE))),
        selection_foreground(),
    )
    .expect("draw bundled rotation icon");
}

pub fn draw_anchor(canvas: &PreviewCanvas, position: Vec2) {
    let color = selection_color();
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

fn draw_edge_handle(canvas: &PreviewCanvas, position: Vec2, edge: Vec2, color: Color) {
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
        stroke: Some(Stroke::new(color, HANDLE_STROKE_WIDTH)),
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

fn rect_corners(transform: Mat3, bounds: Rect) -> [Vec2; 4] {
    [
        bounds.min,
        Vec2::new(bounds.max.x, bounds.min.y),
        bounds.max,
        Vec2::new(bounds.min.x, bounds.max.y),
    ]
    .map(|point| transform.transform_point2(point))
}

