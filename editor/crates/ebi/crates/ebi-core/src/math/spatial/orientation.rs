//! Build right-handed local frames and steer an existing frame toward a target.

use panko::{DMat4, DQuat, DVec3, DVec4, Vec3};
use std::f32::consts::PI;

const BASIS: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

// Half-angle chords retain precision near both poles and also define the
// angle to a zero direction, whose chord from a unit vector has length one.
pub(super) fn angle(u: Vec3, v: Vec3) -> f32 {
    let (u, v) = (u.normalize_or_zero(), v.normalize_or_zero());
    let flip = u.dot(v) < 0.;
    let chord = if flip { u + v } else { u - v };
    let theta = 2. * (0.5 * chord.length()).min(1.).asin();
    if flip { PI - theta } else { theta }
}

pub(super) fn align(
    rotation: DQuat,
    factor: f64,
    vector: DVec3,
    axis: usize,
    pivot: Option<usize>,
) -> DQuat {
    if pivot == Some(axis) || factor == 0. || vector == DVec3::ZERO {
        return rotation;
    }
    let (normal, turn) = if let Some(index) = pivot {
        // Keep the signed half-turn decision at field precision. A partial
        // turn can travel in opposite directions on either side of this tie.
        let q = rotation.as_quat();
        let hinge = q * BASIS[index].as_vec3();
        let project = |v: Vec3| v - hinge * v.dot(hinge);
        let x = project(q * BASIS[axis].as_vec3());
        let y = project(vector.as_vec3());
        let theta = angle(x, y);
        let negative = theta == PI || x.cross(y).dot(hinge) < 0.;
        let turn = if negative { -theta } else { theta };
        (rotation * BASIS[index], f64::from(turn))
    } else {
        let forward = rotation * BASIS[axis];
        let cross = forward.cross(vector);
        let axis = cross
            .try_normalize()
            .or_else(|| forward.cross(DVec3::X).try_normalize())
            .unwrap_or_else(|| forward.cross(DVec3::Y).normalize());
        (axis, cross.length().atan2(vector.dot(forward)))
    };
    DQuat::from_axis_angle(normal, factor * turn) * rotation
}

// Choose a deterministic roll when an input direction is missing or redundant.
fn perpendicular(v: DVec3) -> DVec3 {
    let reference = if v.x + v.y != 0. {
        DVec3::Z
    } else if v.x + v.z != 0. {
        -DVec3::Y
    } else {
        DVec3::X
    };
    reference.cross(v).normalize()
}

pub(super) fn axes(
    primary: DVec3,
    secondary: DVec3,
    primary_axis: usize,
    secondary_axis: usize,
) -> DQuat {
    if primary_axis == secondary_axis {
        return DQuat::IDENTITY;
    }
    let (first, second) = match (primary.try_normalize(), secondary.try_normalize()) {
        (None, None) => return DQuat::IDENTITY,
        (None, Some(y)) => (perpendicular(y), y),
        (Some(x), None) => (x, perpendicular(x)),
        (Some(x), Some(_)) => {
            // Cross before normalizing to preserve exact collinearity.
            let normal = primary
                .cross(secondary)
                .try_normalize()
                .unwrap_or_else(|| perpendicular(x));
            (x, normal.cross(x))
        }
    };
    let mut frame = [DVec3::ZERO; 3];
    frame[primary_axis] = first;
    frame[secondary_axis] = second;
    let last = 3 - primary_axis - secondary_axis;
    frame[last] = frame[(last + 1) % 3].cross(frame[(last + 2) % 3]);
    let [x, y, z] = frame.map(|v| v.extend(0.));
    let q = DMat4::from_cols(x, y, z, DVec4::W)
        .to_scale_rotation_translation()
        .1;
    if q.w < 0. { -q } else { q }
}
