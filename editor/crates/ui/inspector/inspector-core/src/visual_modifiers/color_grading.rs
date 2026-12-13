use serde::de::DeserializeOwned;
use shrimply_project_document::project::VideoItem;
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect,
    color_grading::{ColorGradingGamut, ColorGradingModifier, ColorGradingTransfer},
};

use crate::{
    ControlKind, InspectorControl, InspectorRuntime, InspectorSection,
    present::{SectionBuilder, UNIT, enum_text, num, range},
};

pub(super) fn presentation(
    value: &ColorGradingModifier,
    source: &shrimply_asset::Asset,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    let sel =
        |path: String, label: &str, val: String, commit: &'static str, choices: &[(&str, &str)]| {
            crate::present::choice(path, label, val, choices, commit).target(modifier_id)
        };

    if value.use_embedded_braw_lut
        || source
            .path()
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("braw"))
    {
        b.add(
            sel(
                b.path("use_embedded_braw_lut"),
                "LUT source",
                value.use_embedded_braw_lut.to_string(),
                "edit-color-grading-lut",
                &[("false", "LUT file"), ("true", "Embedded")],
            )
            .tooltip("Use the look stored in the clip. An SDK sidecar takes precedence."),
        );
    }

    if !value.use_embedded_braw_lut {
        b.add(
            InspectorControl::new(
                ControlKind::Text,
                b.path("lut_path"),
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
                b.add(
                    InspectorControl::new(
                        ControlKind::ReadOnly,
                        b.path("lut_status"),
                        "LUT status",
                    )
                    .value(error),
                );
            }
            b.add(sel(
                b.path("lut_before_grade"),
                "LUT position",
                value.lut_before_grade.to_string(),
                "edit-color-grading-lut",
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
            b.add(sel(b.path(field), label, selection, commit, choices).tooltip(tooltip));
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
        b.f32("lut_intensity", "LUT intensity", &value.lut_intensity, UNIT);
    }

    for (field, label, channels, min, max) in [
        ("lift", "Lift", &value.lift, -1.0, 1.0),
        ("gamma", "Gamma", &value.gamma, 0.1, 4.0),
        ("gain", "Gain", &value.gain, 0.0, 4.0),
        ("offset", "Offset", &value.offset, -1.0, 1.0),
    ] {
        for (channel, (name, tl)) in ["red", "green", "blue"]
            .into_iter()
            .zip(channels)
            .enumerate()
        {
            b.f32(
                &format!("{field}/{channel}"),
                &format!("{label} {name}"),
                tl,
                range(min, max, ""),
            );
        }
    }
    for (field, label, tl, spec) in [
        (
            "kelvin",
            "White balance",
            &value.kelvin,
            num(2000.0, 15000.0, 25.0, 0, "K"),
        ),
        ("tint", "Tint", &value.tint, num(-100.0, 100.0, 1.0, 1, "")),
        (
            "exposure",
            "Exposure",
            &value.exposure,
            num(-10.0, 10.0, 0.05, 2, "stops"),
        ),
        (
            "highlight_recovery",
            "Highlight recovery",
            &value.highlight_recovery,
            UNIT,
        ),
        ("contrast", "Contrast", &value.contrast, range(0.0, 2.0, "")),
        (
            "midpoint",
            "Midpoint",
            &value.midpoint,
            range(0.05, 0.95, ""),
        ),
        (
            "highlights",
            "Highlights",
            &value.highlights,
            range(-1.0, 1.0, ""),
        ),
        ("shadows", "Shadows", &value.shadows, range(-1.0, 1.0, "")),
        (
            "saturation",
            "Saturation",
            &value.saturation,
            range(0.0, 2.0, ""),
        ),
        (
            "hue_shift",
            "Hue shift",
            &value.hue_shift,
            num(-180.0, 180.0, 1.0, 2, "°"),
        ),
        (
            "vibrance",
            "Vibrance",
            &value.vibrance,
            range(-1.0, 1.0, ""),
        ),
        ("mix", "Grade mix", &value.mix, UNIT),
        (
            "hue_center",
            "Qualifier hue",
            &value.hue_center,
            num(0.0, 360.0, 1.0, 2, "°"),
        ),
        (
            "hue_range",
            "Qualifier hue width",
            &value.hue_range,
            num(0.0, 360.0, 1.0, 2, "°"),
        ),
        ("luma_min", "Qualifier minimum luma", &value.luma_min, UNIT),
        ("luma_max", "Qualifier maximum luma", &value.luma_max, UNIT),
    ] {
        b.f32(field, label, tl, spec);
    }

    b.finish(None)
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

fn set<T: PartialEq>(field: &mut T, next: Result<T, String>) -> Result<bool, String> {
    let next = next?;
    if *field == next {
        return Ok(false);
    }
    *field = next;
    Ok(true)
}

fn enum_value<T: DeserializeOwned>(text: &str) -> Result<T, String> {
    serde_json::from_value(serde_json::Value::String(text.to_string()))
        .map_err(|error| format!("invalid color grading space: {error}"))
}
