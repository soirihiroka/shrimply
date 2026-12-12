use serde::de::DeserializeOwned;
use shrimply_project_document::project::VideoItem;
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect,
    color_grading::{ColorGradingGamut, ColorGradingModifier, ColorGradingTransfer},
};

use crate::{ControlKind, InspectorControl, InspectorRuntime, InspectorSection, NumberSpec};

pub(super) fn presentation(
    value: &ColorGradingModifier,
    source: &shrimply_asset::Asset,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let base = format!("/modifiers/{index}/effect/effect/config");
    let mut section = InspectorSection::default();

    if value.use_embedded_braw_lut
        || source
            .path()
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("braw"))
    {
        section.add(
            color_selector(
                format!("{base}/use_embedded_braw_lut"),
                "LUT source",
                value.use_embedded_braw_lut.to_string(),
                "edit-color-grading-lut",
                modifier_id,
                &[("false", "LUT file"), ("true", "Embedded")],
            )
            .tooltip("Use the look stored in the clip. An SDK sidecar takes precedence."),
        );
    }

    if !value.use_embedded_braw_lut {
        section.add(
            InspectorControl::new(
                ControlKind::Text,
                format!("{base}/lut_path"),
                "LUT file (.cube, .spi1d, .spi3d)",
            )
            .value(value.lut_path.clone())
            .immediate_commit("edit-color-grading-lut")
            .target(modifier_id),
        );
        #[cfg(not(target_arch = "wasm32"))]
        if !value.lut_path.is_empty() {
            if let Err(error) =
                shrimply_visual_core::raster_modifiers::load_lut_cached(&value.lut_path)
            {
                section.add(
                    InspectorControl::new(
                        ControlKind::ReadOnly,
                        format!("{base}/lut_status"),
                        "LUT status",
                    )
                    .value(error),
                );
            }
            section.add(color_selector(
                format!("{base}/lut_before_grade"),
                "LUT position",
                value.lut_before_grade.to_string(),
                "edit-color-grading-lut",
                modifier_id,
                &[
                    ("true", "Input (before grading)"),
                    ("false", "Look (after grading)"),
                ],
            ));
        }
        let input_lut = value.lut_before_grade && !value.lut_path.is_empty();
        for (field, label, selection, commit, choices) in [
            (
                "input_transfer",
                if input_lut {
                    "LUT output transfer"
                } else {
                    "Input transfer"
                },
                enum_text(value.input_transfer),
                "edit-color-grading-input-space",
                ColorGradingTransfer::CHOICES,
            ),
            (
                "input_gamut",
                if input_lut {
                    "LUT output gamut"
                } else {
                    "Input gamut"
                },
                enum_text(value.input_gamut),
                "edit-color-grading-input-space",
                ColorGradingGamut::CHOICES,
            ),
            (
                "output_transfer",
                "Grade output transfer",
                enum_text(value.output_transfer),
                "edit-color-grading-output-space",
                ColorGradingTransfer::CHOICES,
            ),
            (
                "output_gamut",
                "Grade output gamut",
                enum_text(value.output_gamut),
                "edit-color-grading-output-space",
                ColorGradingGamut::CHOICES,
            ),
        ] {
            let tooltip = if commit == "edit-color-grading-input-space" {
                "Color encoding entering the grade"
            } else {
                "Color encoding passed to the next effect"
            };
            section.add(
                color_selector(
                    format!("{base}/{field}"),
                    label,
                    selection,
                    commit,
                    modifier_id,
                    choices,
                )
                .tooltip(tooltip),
            );
        }
    }
    #[cfg(target_arch = "wasm32")]
    let has_lut = false;
    #[cfg(not(target_arch = "wasm32"))]
    let has_lut = matches!(
        shrimply_visual_core::raster_modifiers::embedded_braw_lut_for_grade(source),
        Ok(Some(_))
    );
    if !value.use_embedded_braw_lut || has_lut {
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
    }

    for (field, label, channels, minimum, maximum) in [
        ("lift", "Lift", &value.lift, -1.0, 1.0),
        ("gamma", "Gamma", &value.gamma, 0.1, 4.0),
        ("gain", "Gain", &value.gain, 0.0, 4.0),
        ("offset", "Offset", &value.offset, -1.0, 1.0),
    ] {
        for (channel, (name, timeline)) in ["red", "green", "blue"]
            .into_iter()
            .zip(channels)
            .enumerate()
        {
            section.add(super::modifier_scalar_control(
                format!("{base}/{field}/{channel}"),
                format!("{label} {name}"),
                timeline,
                runtime,
                NumberSpec {
                    minimum,
                    maximum,
                    drag_step: 0.01,
                    digits: 2,
                    unit: "",
                },
                false,
            ));
        }
    }
    for (field, label, timeline, minimum, maximum, drag_step, digits, unit) in [
        (
            "kelvin",
            "White balance",
            &value.kelvin,
            2000.0,
            15000.0,
            25.0,
            0,
            "K",
        ),
        ("tint", "Tint", &value.tint, -100.0, 100.0, 1.0, 1, ""),
        (
            "exposure",
            "Exposure",
            &value.exposure,
            -10.0,
            10.0,
            0.05,
            2,
            "stops",
        ),
        (
            "highlight_recovery",
            "Highlight recovery",
            &value.highlight_recovery,
            0.0,
            1.0,
            0.01,
            2,
            "",
        ),
        (
            "contrast",
            "Contrast",
            &value.contrast,
            0.0,
            2.0,
            0.01,
            2,
            "",
        ),
        (
            "midpoint",
            "Midpoint",
            &value.midpoint,
            0.05,
            0.95,
            0.01,
            2,
            "",
        ),
        (
            "highlights",
            "Highlights",
            &value.highlights,
            -1.0,
            1.0,
            0.01,
            2,
            "",
        ),
        ("shadows", "Shadows", &value.shadows, -1.0, 1.0, 0.01, 2, ""),
        (
            "saturation",
            "Saturation",
            &value.saturation,
            0.0,
            2.0,
            0.01,
            2,
            "",
        ),
        (
            "hue_shift",
            "Hue shift",
            &value.hue_shift,
            -180.0,
            180.0,
            1.0,
            2,
            "°",
        ),
        (
            "vibrance",
            "Vibrance",
            &value.vibrance,
            -1.0,
            1.0,
            0.01,
            2,
            "",
        ),
        ("mix", "Grade mix", &value.mix, 0.0, 1.0, 0.01, 2, ""),
        (
            "hue_center",
            "Qualifier hue",
            &value.hue_center,
            0.0,
            360.0,
            1.0,
            2,
            "°",
        ),
        (
            "hue_range",
            "Qualifier hue width",
            &value.hue_range,
            0.0,
            360.0,
            1.0,
            2,
            "°",
        ),
        (
            "luma_min",
            "Qualifier minimum luma",
            &value.luma_min,
            0.0,
            1.0,
            0.01,
            2,
            "",
        ),
        (
            "luma_max",
            "Qualifier maximum luma",
            &value.luma_max,
            0.0,
            1.0,
            0.01,
            2,
            "",
        ),
    ] {
        section.add(super::modifier_scalar_control(
            format!("{base}/{field}"),
            label,
            timeline,
            runtime,
            NumberSpec {
                minimum,
                maximum,
                drag_step,
                digits,
                unit,
            },
            false,
        ));
    }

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
            | "effect/effect/config/input_gamut"
            | "effect/effect/config/output_gamut"
            | "effect/effect/config/lut_path"
            | "effect/effect/config/use_embedded_braw_lut"
            | "effect/effect/config/lut_before_grade"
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
        "effect/effect/config/input_gamut" => set(&mut value.input_gamut, enum_value(text)),
        "effect/effect/config/output_gamut" => set(&mut value.output_gamut, enum_value(text)),
        "effect/effect/config/lut_path" => set(&mut value.lut_path, Ok(text.trim().to_string())),
        "effect/effect/config/lut_before_grade" => set(
            &mut value.lut_before_grade,
            text.parse().map_err(|_| "Invalid LUT position".into()),
        ),
        "effect/effect/config/use_embedded_braw_lut" => {
            let next = match text {
                #[cfg(not(target_arch = "wasm32"))]
                "true" => item.file.snapshot().and_then(|source| {
                    shrimply_visual_core::raster_modifiers::embedded_braw_lut(source).map(|_| true)
                }),
                "false" => Ok(false),
                _ => Err("Invalid LUT source".into()),
            };
            set(&mut value.use_embedded_braw_lut, next)
        }
        _ => unreachable!(),
    })
}

fn color_selector(
    path: String,
    label: &'static str,
    value: String,
    commit: &'static str,
    modifier_id: uuid::Uuid,
    choices: &[(&str, &str)],
) -> InspectorControl {
    InspectorControl::new(ControlKind::Selector, path, label)
        .value(value)
        .choices(
            choices.iter().map(|v| v.0.to_string()).collect(),
            choices.iter().map(|v| v.1.to_string()).collect(),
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
        .map_err(|error| format!("invalid color grading space: {error}"))
}
