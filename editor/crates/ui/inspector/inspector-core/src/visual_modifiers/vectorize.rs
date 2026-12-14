use shrimply_project_document::project::VideoItem;
use shrimply_visual_modifiers::{
    ModifierEffect,
    vectorize::{
        MAX_ANGLE_DEGREES, MAX_BINARY_THRESHOLD, MAX_COLOR_PRECISION, MAX_GRADIENT_STEP,
        MAX_ITERATIONS, MAX_PATH_PRECISION, MAX_SEGMENT_LENGTH, MAX_SPECKLE_SIZE,
        MIN_COLOR_PRECISION, MIN_SEGMENT_LENGTH, VectorizeColorMode, VectorizeModifier,
        VectorizePathMode, VectorizePreset,
    },
};

use crate::{
    ControlKind, InspectorControl, InspectorRuntime, InspectorSection,
    present::{choice, enum_text, int_range, num, parse_enum},
};

pub(super) fn presentation(
    v: &VectorizeModifier,
    index: usize,
    modifier_id: uuid::Uuid,
    _runtime: InspectorRuntime,
) -> InspectorSection {
    let base = format!("/modifiers/{index}/effect/effect");
    let color = v.color_mode == VectorizeColorMode::Color;
    let spline = v.path_mode == VectorizePathMode::Spline;
    let mut section = InspectorSection::default();
    for (field, label, selected, opts, sensitive, commit) in [
        (
            "preset",
            "Preset",
            enum_text(v.preset),
            &[
                ("custom", "Custom"),
                ("poster", "Poster"),
                ("photo", "Photo"),
                ("black_and_white", "Black & White"),
            ][..],
            true,
            "edit-vectorize-preset",
        ),
        (
            "color_mode",
            "Color mode",
            enum_text(v.color_mode),
            &[("color", "Color"), ("black_and_white", "Black & White")],
            true,
            "edit-vectorize-option",
        ),
        (
            "hierarchy",
            "Hierarchy",
            enum_text(v.hierarchy),
            &[("stacked", "Stacked"), ("cutout", "Cutout")],
            color,
            "edit-vectorize-option",
        ),
        (
            "path_mode",
            "Path mode",
            enum_text(v.path_mode),
            &[
                ("pixel", "Pixel"),
                ("polygon", "Polygon"),
                ("spline", "Spline"),
            ],
            true,
            "edit-vectorize-option",
        ),
    ] {
        section.add(
            choice(format!("{base}/{field}"), label, selected, opts, commit).sensitive(sensitive),
        );
    }
    let int_ctrl = |field, label, val: u32, min, max, sensitive| {
        InspectorControl::new(ControlKind::Number, format!("{base}/{field}"), label)
            .value(val.to_string())
            .number(int_range(f64::from(min), f64::from(max), ""))
            .sensitive(sensitive)
            .live_commit("edit-vectorize-value")
    };
    for (field, label, val, min, max, sensitive) in [
        (
            "speckle_size",
            "Speckle size",
            v.speckle_size,
            0,
            MAX_SPECKLE_SIZE,
            true,
        ),
        (
            "color_precision",
            "Color precision",
            v.color_precision,
            MIN_COLOR_PRECISION,
            MAX_COLOR_PRECISION,
            color,
        ),
        (
            "gradient_step",
            "Gradient step",
            v.gradient_step,
            0,
            MAX_GRADIENT_STEP,
            color,
        ),
        (
            "binary_threshold",
            "B&W threshold",
            v.binary_threshold,
            0,
            MAX_BINARY_THRESHOLD,
            !color,
        ),
        (
            "corner_threshold_degrees",
            "Corner threshold",
            v.corner_threshold_degrees,
            0,
            MAX_ANGLE_DEGREES,
            spline,
        ),
    ] {
        section.add(int_ctrl(field, label, val, min, max, sensitive));
    }
    section.add(
        InspectorControl::new(
            ControlKind::Number,
            format!("{base}/segment_length"),
            "Segment length",
        )
        .value(v.segment_length.to_string())
        .number(num(
            f64::from(MIN_SEGMENT_LENGTH),
            f64::from(MAX_SEGMENT_LENGTH),
            0.1,
            1,
            "",
        ))
        .sensitive(spline)
        .live_commit("edit-vectorize-value"),
    );
    for (field, label, val, min, max, sensitive) in [
        (
            "max_iterations",
            "Max iterations",
            v.max_iterations,
            0,
            MAX_ITERATIONS,
            spline,
        ),
        (
            "splice_threshold_degrees",
            "Splice threshold",
            v.splice_threshold_degrees,
            0,
            MAX_ANGLE_DEGREES,
            spline,
        ),
        (
            "path_precision",
            "Path precision",
            v.path_precision,
            0,
            MAX_PATH_PRECISION,
            true,
        ),
    ] {
        section.add(int_ctrl(field, label, val, min, max, sensitive));
    }
    section.set_target(modifier_id);
    section
}

pub(super) fn set_field(
    item: &mut VideoItem,
    path: &str,
    text: &str,
) -> Option<Result<bool, String>> {
    const FIELDS: &[&str] = &[
        "preset",
        "color_mode",
        "hierarchy",
        "path_mode",
        "speckle_size",
        "color_precision",
        "gradient_step",
        "binary_threshold",
        "corner_threshold_degrees",
        "segment_length",
        "max_iterations",
        "splice_threshold_degrees",
        "path_precision",
    ];
    let (index, field) = super::split_modifier_path(path, "effect/effect/")?;
    if !FIELDS.contains(&field) {
        return None;
    }
    let Some(modifier) = item.modifiers.get_mut(index) else {
        return Some(Err("vectorize modifier is no longer available".into()));
    };
    let ModifierEffect::Vectorize(value) = &mut modifier.effect else {
        return Some(Err("modifier is no longer Vectorize".into()));
    };
    Some((|| {
        macro_rules! set_custom {
            ($f:ident, $next:expr) => {{
                let next = $next?;
                let changed = value.$f != next || value.preset != VectorizePreset::Custom;
                value.$f = next;
                value.preset = VectorizePreset::Custom;
                Ok(changed)
            }};
        }
        match field {
            "preset" => match parse_enum(text, "Vectorize option")? {
                preset if value.preset == preset => Ok(false),
                VectorizePreset::Custom => {
                    value.preset = VectorizePreset::Custom;
                    Ok(true)
                }
                preset => {
                    *value = VectorizeModifier::from_preset(preset);
                    Ok(true)
                }
            },
            "color_mode" => set_custom!(color_mode, parse_enum(text, "Vectorize option")),
            "hierarchy" => set_custom!(hierarchy, parse_enum(text, "Vectorize option")),
            "path_mode" => set_custom!(path_mode, parse_enum(text, "Vectorize option")),
            "speckle_size" => set_custom!(speckle_size, int_value(text, 0, MAX_SPECKLE_SIZE)),
            "color_precision" => set_custom!(
                color_precision,
                int_value(text, MIN_COLOR_PRECISION, MAX_COLOR_PRECISION)
            ),
            "gradient_step" => set_custom!(gradient_step, int_value(text, 0, MAX_GRADIENT_STEP)),
            "binary_threshold" => {
                set_custom!(binary_threshold, int_value(text, 0, MAX_BINARY_THRESHOLD))
            }
            "corner_threshold_degrees" => set_custom!(
                corner_threshold_degrees,
                int_value(text, 0, MAX_ANGLE_DEGREES)
            ),
            "segment_length" => set_custom!(
                segment_length,
                text.parse::<f32>()
                    .ok()
                    .filter(
                        |v| v.is_finite() && (MIN_SEGMENT_LENGTH..=MAX_SEGMENT_LENGTH).contains(v)
                    )
                    .ok_or_else(|| format!("invalid Vectorize value: {text}"))
            ),
            "max_iterations" => set_custom!(max_iterations, int_value(text, 0, MAX_ITERATIONS)),
            "splice_threshold_degrees" => set_custom!(
                splice_threshold_degrees,
                int_value(text, 0, MAX_ANGLE_DEGREES)
            ),
            "path_precision" => set_custom!(path_precision, int_value(text, 0, MAX_PATH_PRECISION)),
            _ => unreachable!(),
        }
    })())
}

fn int_value(text: &str, min: u32, max: u32) -> Result<u32, String> {
    text.parse::<u32>()
        .ok()
        .filter(|v| (min..=max).contains(v))
        .ok_or_else(|| format!("invalid Vectorize value: {text}"))
}
