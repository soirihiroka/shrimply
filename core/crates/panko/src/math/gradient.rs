//! Focal radial-gradient geometry in normalized unit-circle coordinates.

use crate::Vec2;

/// Place an outlying focal point just within the circle to keep the cone nondegenerate.
pub fn radial_focus(focus: Vec2) -> Vec2 {
    if focus.length_squared() >= 1. {
        focus.normalize() * (1. - f32::EPSILON.sqrt())
    } else {
        focus
    }
}

/// Sample a normalized radial gradient using its inner focus and outer circle.
pub fn radial_offset(point: Vec2, focus: Vec2) -> f32 {
    let point = point - focus;
    let b = point.dot(focus);
    let a = 1. - focus.length_squared();
    (b + (b * b + a * point.length_squared()).sqrt()) / a
}
