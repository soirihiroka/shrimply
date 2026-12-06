use serde::de::DeserializeOwned;
use shrimply_project_document::project::VideoItem;
use shrimply_property_model::timeline_value::TimelineValue;
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect, color_grading::ColorGradingModifier,
};

use crate::{ControlKind, InspectorControl, InspectorRuntime, InspectorSection, NumberSpec};

const TRANSFER_CHOICES: &[(&str, &str)] = &[
    ("srgb", "sRGB / Rec.709"),
    ("linear", "Linear"),
    ("bmd_film_gen5", "Blackmagic Film Gen 5"),
    ("bmd_film_gen4", "Blackmagic Film Gen 4"),
    ("bmd_extended_video", "Blackmagic Extended Video"),
    ("aces_cct", "ACEScct"),
];

struct GradingControl<'a> {
    field: &'static str,
    label: &'static str,
    timeline: &'a TimelineValue<f32>,
    minimum: f64,
    maximum: f64,
    drag_step: f64,
    digits: u32,
    unit: &'static str,
}

pub(super) fn presentation(
    value: &ColorGradingModifier,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let base = format!("/modifiers/{index}/effect/effect/config");
    let mut section = InspectorSection::default();

    section.add(transfer_selector(
        format!("{base}/input_transfer"),
        "Input space",
        enum_text(value.input_transfer),
        "edit-color-grading-input-space",
        modifier_id,
    ));
    section.add(transfer_selector(
        format!("{base}/output_transfer"),
        "Output space",
        enum_text(value.output_transfer),
        "edit-color-grading-output-space",
        modifier_id,
    ));

    let rows = [
        GradingControl {
            field: "kelvin",
            label: "White balance",
            timeline: &value.kelvin,
            minimum: 2000.0,
            maximum: 15000.0,
            drag_step: 25.0,
            digits: 0,
            unit: "K",
        },
        GradingControl {
            field: "tint",
            label: "Tint",
            timeline: &value.tint,
            minimum: -100.0,
            maximum: 100.0,
            drag_step: 1.0,
            digits: 1,
            unit: "",
        },
        GradingControl {
            field: "exposure",
            label: "Exposure",
            timeline: &value.exposure,
            minimum: -10.0,
            maximum: 10.0,
            drag_step: 0.05,
            digits: 2,
            unit: "stops",
        },
        GradingControl {
            field: "highlight_recovery",
            label: "Highlight recovery",
            timeline: &value.highlight_recovery,
            minimum: 0.0,
            maximum: 1.0,
            drag_step: 0.01,
            digits: 2,
            unit: "",
        },
        GradingControl {
            field: "contrast",
            label: "Contrast",
            timeline: &value.contrast,
            minimum: 0.0,
            maximum: 2.0,
            drag_step: 0.01,
            digits: 2,
            unit: "",
        },
        GradingControl {
            field: "midpoint",
            label: "Midpoint",
            timeline: &value.midpoint,
            minimum: 0.05,
            maximum: 0.95,
            drag_step: 0.01,
            digits: 2,
            unit: "",
        },
        GradingControl {
            field: "highlights",
            label: "Highlights",
            timeline: &value.highlights,
            minimum: -1.0,
            maximum: 1.0,
            drag_step: 0.01,
            digits: 2,
            unit: "",
        },
        GradingControl {
            field: "shadows",
            label: "Shadows",
            timeline: &value.shadows,
            minimum: -1.0,
            maximum: 1.0,
            drag_step: 0.01,
            digits: 2,
            unit: "",
        },
        GradingControl {
            field: "saturation",
            label: "Saturation",
            timeline: &value.saturation,
            minimum: 0.0,
            maximum: 2.0,
            drag_step: 0.01,
            digits: 2,
            unit: "",
        },
    ];
    for row in rows {
        section.add(super::modifier_scalar_control(
            format!("{base}/{}", row.field),
            row.label,
            row.timeline,
            runtime,
            NumberSpec {
                minimum: row.minimum,
                maximum: row.maximum,
                drag_step: row.drag_step,
                digits: row.digits,
                unit: row.unit,
            },
            false,
        ));
    }

    section.add(
        InspectorControl::new(
            ControlKind::Text,
            format!("{base}/lut_path"),
            "3D LUT (.cube)",
        )
        .value(value.lut_path.clone())
        .immediate_commit("edit-color-grading-lut")
        .target(modifier_id),
    );
    section.add(super::modifier_scalar_control(
        format!("{base}/lut_intensity"),
        "LUT intensity",
        &value.lut_intensity,
        runtime,
        NumberSpec {
            minimum: 0.0,
            maximum: 1.0,
            drag_step: 0.01,
            digits: 2,
            unit: "",
        },
        false,
    ));
    section
}

pub(super) fn set_field(
    item: &mut VideoItem,
    path: &str,
    text: &str,
) -> Option<Result<bool, String>> {
    let (index, field) = path.strip_prefix("/modifiers/")?.split_once('/')?;
    if !matches!(
        field,
        "effect/effect/config/input_transfer"
            | "effect/effect/config/output_transfer"
            | "effect/effect/config/lut_path"
    ) {
        return None;
    }
    let Some(modifier) = index
        .parse::<usize>()
        .ok()
        .and_then(|index| item.modifiers.get_mut(index))
    else {
        return Some(Err(
            "color grading modifier is no longer available".to_string()
        ));
    };
    let ModifierEffect::Raster(effect) = &mut modifier.effect else {
        return None;
    };
    let RasterModifierEffect::ColorGrading(value) = &mut **effect else {
        return None;
    };
    Some(match field {
        "effect/effect/config/input_transfer" => set(&mut value.input_transfer, enum_value(text)),
        "effect/effect/config/output_transfer" => set(&mut value.output_transfer, enum_value(text)),
        "effect/effect/config/lut_path" => set(&mut value.lut_path, Ok(text.trim().to_string())),
        _ => unreachable!(),
    })
}

fn transfer_selector(
    path: String,
    label: &'static str,
    value: String,
    commit: &'static str,
    modifier_id: uuid::Uuid,
) -> InspectorControl {
    InspectorControl::new(ControlKind::Selector, path, label)
        .value(value)
        .choices(
            TRANSFER_CHOICES.iter().map(|v| v.0.to_string()).collect(),
            TRANSFER_CHOICES.iter().map(|v| v.1.to_string()).collect(),
        )
        .immediate_commit(commit)
        .target(modifier_id)
}

fn set<T: PartialEq>(field: &mut T, next: Result<T, String>) -> Result<bool, String> {
    let next = next?;
    if *field == next {
        return Ok(false);
    }
    *field = next;
    Ok(true)
}

fn enum_text(value: impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .expect("color grading enum must serialize")
        .as_str()
        .expect("color grading enum must be text")
        .to_string()
}

fn enum_value<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_value(serde_json::Value::String(text.to_string()))
        .map_err(|error| format!("invalid color grading transfer space: {error}"))
}
