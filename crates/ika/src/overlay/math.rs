use panko::{Mat3, Vec2};
use panko_geometry::Rect;

use super::{ANCHOR_RING_RADIUS, ANCHOR_TICK_LENGTH, ROTATION_HANDLE_RADIUS};

pub const ROTATION_HANDLE_OFFSET: f32 = 25.0;
const ROTATION_CLEARANCE: f32 = ROTATION_HANDLE_RADIUS + 4.0;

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
    let (x, y) = handle.axes();
    let coordinate = |side, min, mid, max| match side {
        -1 => min,
        1 => max,
        _ => mid,
    };
    Vec2::new(
        coordinate(x, bounds.min.x, center.x, bounds.max.x),
        coordinate(y, bounds.min.y, center.y, bounds.max.y),
    )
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

pub(super) fn rect_corners(transform: Mat3, bounds: Rect) -> [Vec2; 4] {
    [
        bounds.min,
        Vec2::new(bounds.max.x, bounds.min.y),
        bounds.max,
        Vec2::new(bounds.min.x, bounds.max.y),
    ]
    .map(|point| transform.transform_point2(point))
}
