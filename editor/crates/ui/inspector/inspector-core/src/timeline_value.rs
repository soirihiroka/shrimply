use panko::{Vec2, Vec3};
use shrimply_project_document::project::Time;
use shrimply_property_model::timeline_value::{
    CurveEditPolicy, CurveKeyframeInsert, TimelineBase, TimelineValue, edit_curve_value,
};

use crate::NumberConstraint;

pub const SCALAR_EXPRESSION_DEFAULT: &str = "value";
pub const VECTOR2_EXPRESSION_DEFAULT: &str = "[x, y]";
pub const VECTOR3_EXPRESSION_DEFAULT: &str = "[x, y, z]";

pub(crate) fn move_stored_scalar_keyframes(
    value: &mut TimelineValue<f32>,
    changes: &[(Time, Time, f32)],
    constraint: NumberConstraint,
) -> bool {
    let changes: Vec<_> = changes
        .iter()
        .map(|(old, time, stored)| (*old, *time, constraint.clamp_f32(*stored)))
        .collect();
    changes.iter().all(|(_, _, stored)| stored.is_finite())
        && crate::keyframe_model::update_keyframes(value, &changes)
}

pub(crate) fn constrain_scalar_keyframes(
    value: &mut TimelineValue<f32>,
    times: &[Time],
    constraint: NumberConstraint,
) {
    let TimelineBase::Keyframes(keyframes) = &mut value.base else {
        return;
    };
    for keyframe in keyframes.iter_mut().filter(|k| times.contains(&k.time)) {
        keyframe.value = constraint.clamp_f32(keyframe.value);
    }
}

pub(crate) fn set_vec2_value(value: &mut TimelineValue<Vec2>, time: Time, next: Vec2) -> bool {
    edit_curve_value(
        value,
        time,
        next,
        |current, next| (*current - *next).length_squared() <= 0.000_001,
        CurveEditPolicy {
            unchanged_keyframe_is_noop: false,
            insert: CurveKeyframeInsert::InheritPreviousInterpolation,
        },
    )
}

pub(crate) fn set_vec3_value(value: &mut TimelineValue<Vec3>, time: Time, next: Vec3) -> bool {
    next.is_finite()
        && edit_curve_value(
            value,
            time,
            next,
            |current, next| current.abs_diff_eq(*next, 0.000_001),
            CurveEditPolicy {
                unchanged_keyframe_is_noop: false,
                insert: CurveKeyframeInsert::InheritPreviousInterpolation,
            },
        )
}

pub(crate) fn format_vec2(value: Vec2, prefixes: [&str; 2], digits: usize, unit: &str) -> String {
    format!(
        "{} {:.*}{}  {} {:.*}{}",
        prefixes[0], digits, value.x, unit, prefixes[1], digits, value.y, unit,
    )
}

pub(crate) fn format_vec3(value: Vec3, prefixes: [&str; 3], digits: usize, unit: &str) -> String {
    format!(
        "{} {:.*}{}  {} {:.*}{}  {} {:.*}{}",
        prefixes[0],
        digits,
        value.x,
        unit,
        prefixes[1],
        digits,
        value.y,
        unit,
        prefixes[2],
        digits,
        value.z,
        unit,
    )
}
