use shrimply_project_document::project::VideoItem;
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect,
    color_grading::{ColorGradingGamut, ColorGradingModifier, ColorGradingTransfer},
};

use crate::{
    ControlKind, InspectorControl, InspectorRuntime, InspectorSection,
    present::{SectionBuilder, UNIT, choice, enum_text, fields, num, range},
};

pub(super) fn presentation(
    value: &ColorGradingModifier,
    source: &shrimply_asset::Asset,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    let sel = |path, label, val: String, commit, choices: &[(&str, &str)]| {
        choice(path, label, val, choices, commit).target(modifier_id)
    };
    if value.use_embedded_braw_lut
        || source
            .path()
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("braw"))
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
        for (field, label, selection, commit, choices, tip) in [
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
                "Color encoding entering the grade",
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
                "Color encoding entering the grade",
            ),
            (
                "output_transfer",
                "Grade output transfer",
                enum_text(value.output_transfer),
                "edit-color-grading-output-space",
                ColorGradingTransfer::CHOICES,
                "Color encoding passed to the next effect",
            ),
            (
                "output_gamut",
                "Grade output gamut",
                enum_text(value.output_gamut),
                "edit-color-grading-output-space",
                ColorGradingGamut::CHOICES,
                "Color encoding passed to the next effect",
            ),
        ] {
            b.add(sel(b.path(field), label, selection, commit, choices).tooltip(tip));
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
        for (ch, (name, tl)) in ["red", "green", "blue"]
            .into_iter()
            .zip(channels)
            .enumerate()
        {
            b.f32(
                &format!("{field}/{ch}"),
                &format!("{label} {name}"),
                tl,
                range(min, max, ""),
            );
        }
    }
    fields!(b, value;
        f32 kelvin => "White balance", num(2000.0, 15000.0, 25.0, 0, "K");
        f32 tint => "Tint", num(-100.0, 100.0, 1.0, 1, "");
        f32 exposure => "Exposure", num(-10.0, 10.0, 0.05, 2, "stops");
        f32 highlight_recovery => "Highlight recovery", UNIT;
        f32 contrast => "Contrast", range(0.0, 2.0, "");
        f32 midpoint => "Midpoint", range(0.05, 0.95, "");
        f32 highlights => "Highlights", range(-1.0, 1.0, "");
        f32 shadows => "Shadows", range(-1.0, 1.0, "");
        f32 saturation => "Saturation", range(0.0, 2.0, "");
        f32 hue_shift => "Hue shift", num(-180.0, 180.0, 1.0, 2, "°");
        f32 vibrance => "Vibrance", range(-1.0, 1.0, "");
        f32 mix => "Grade mix", UNIT;
        f32 hue_center => "Qualifier hue", num(0.0, 360.0, 1.0, 2, "°");
        f32 hue_range => "Qualifier hue width", num(0.0, 360.0, 1.0, 2, "°");
        f32 luma_min => "Qualifier minimum luma", UNIT;
        f32 luma_max => "Qualifier maximum luma", UNIT;
    );
    b.finish(None)
}

pub(super) fn set_field(
    item: &mut VideoItem,
    path: &str,
    text: &str,
) -> Option<Result<bool, String>> {
    let (index, rest) = super::split_modifier_path(path, "effect/effect/config/")?;
    if !matches!(rest, "lut_path" | "use_embedded_braw_lut") {
        return None;
    }
    let Some(modifier) = item.modifiers.get_mut(index) else {
        return Some(Err("color grading modifier is no longer available".into()));
    };
    let ModifierEffect::Raster(effect) = &mut modifier.effect else {
        return None;
    };
    let RasterModifierEffect::ColorGrading(value) = &mut **effect else {
        return None;
    };
    Some(match rest {
        "lut_path" => {
            let next = text.trim();
            if value.lut_path == next {
                Ok(false)
            } else {
                value.lut_path = next.into();
                Ok(true)
            }
        }
        "use_embedded_braw_lut" => {
            let next = match text {
                #[cfg(not(target_arch = "wasm32"))]
                "true" => item.file.snapshot().and_then(|s| {
                    shrimply_visual_core::raster_modifiers::embedded_braw_lut(s).map(|_| true)
                }),
                "false" => Ok(false),
                _ => Err("Invalid LUT source".into()),
            };
            next.map(|next| {
                let changed = value.use_embedded_braw_lut != next;
                value.use_embedded_braw_lut = next;
                changed
            })
        }
        _ => unreachable!(),
    })
}
