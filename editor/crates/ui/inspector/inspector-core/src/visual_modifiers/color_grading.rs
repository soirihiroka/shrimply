use shrimply_editor_state::player_state::ProjectChange;
use shrimply_project_document::project::{Time, VideoItem};
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect,
    color_grading::{
        ColorGradingGamut, ColorGradingModifier, ColorGradingTransfer, ColorSpaceTransformModifier,
        LutModifier,
    },
};

use crate::{
    ControlKind, InspectorCommit, InspectorControl, InspectorController, InspectorRuntime,
    InspectorSection, InspectorTarget,
    present::{SectionBuilder, UNIT, choice, enum_text},
};

fn evaluate_grading(value: &ColorGradingModifier, t: Time) -> [f32; 28] {
    [
        value.lift[0].value_at(t),
        value.lift[1].value_at(t),
        value.lift[2].value_at(t),
        value.gamma[0].value_at(t),
        value.gamma[1].value_at(t),
        value.gamma[2].value_at(t),
        value.gain[0].value_at(t),
        value.gain[1].value_at(t),
        value.gain[2].value_at(t),
        value.offset[0].value_at(t),
        value.offset[1].value_at(t),
        value.offset[2].value_at(t),
        value.lift_saturation.value_at(t),
        value.gamma_saturation.value_at(t),
        value.gain_saturation.value_at(t),
        value.kelvin.value_at(t),
        value.tint.value_at(t),
        value.exposure.value_at(t),
        value.highlight_recovery.value_at(t),
        value.contrast.value_at(t),
        value.midpoint.value_at(t),
        value.highlights.value_at(t),
        value.shadows.value_at(t),
        value.saturation.value_at(t),
        value.vibrance.value_at(t),
        value.hue_shift.value_at(t),
        value.mix.value_at(t),
        value.hue_center.value_at(t),
    ]
}

fn evaluate_grading_full(value: &ColorGradingModifier, t: Time) -> [f32; 31] {
    let head = evaluate_grading(value, t);
    let mut out = [0.0; 31];
    out[..28].copy_from_slice(&head);
    out[28] = value.hue_range.value_at(t);
    out[29] = value.luma_min.value_at(t);
    out[30] = value.luma_max.value_at(t);
    out
}

pub(super) fn presentation(
    value: &ColorGradingModifier,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    let vals = evaluate_grading_full(value, runtime.time);
    let mut control =
        InspectorControl::new(ControlKind::ColorGrading, b.path("grading"), "").target(modifier_id);
    control.components = vals.iter().map(|v| format!("{v}")).collect();
    b.add(control);
    b.finish(None)
}

pub(super) fn cst_presentation(
    value: &ColorSpaceTransformModifier,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    let sel = |path, label, val: String, commit, choices: &[(&str, &str)]| {
        choice(path, label, val, choices, commit).target(modifier_id)
    };
    for (field, label, selection, commit, choices, tip) in [
        (
            "input_transfer",
            "Input transfer",
            enum_text(value.input_transfer),
            "edit-cst-input-space",
            ColorGradingTransfer::CHOICES,
            "Color transfer curve entering the transform",
        ),
        (
            "input_gamut",
            "Input gamut",
            enum_text(value.input_gamut),
            "edit-cst-input-space",
            ColorGradingGamut::CHOICES,
            "Color primaries entering the transform",
        ),
        (
            "output_transfer",
            "Output transfer",
            enum_text(value.output_transfer),
            "edit-cst-output-space",
            ColorGradingTransfer::CHOICES,
            "Color transfer curve passed to the next modifier",
        ),
        (
            "output_gamut",
            "Output gamut",
            enum_text(value.output_gamut),
            "edit-cst-output-space",
            ColorGradingGamut::CHOICES,
            "Color primaries passed to the next modifier",
        ),
    ] {
        b.add(sel(b.path(field), label, selection, commit, choices).tooltip(tip));
    }
    b.finish(None)
}

pub(super) fn lut_presentation(
    project: &shrimply_project_document::project::Project,
    value: &LutModifier,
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
                "edit-lut",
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
            .immediate_commit("edit-lut")
            .target(modifier_id),
        );
        if !value.lut_path.is_empty()
            && let Err(error) =
                shrimply_visual_core::raster_modifiers::project_lut(project, &value.lut_path)
        {
            b.add(
                InspectorControl::new(ControlKind::ReadOnly, b.path("lut_status"), "LUT status")
                    .value(error),
            );
        }
    }
    let has_embedded = matches!(
        shrimply_visual_core::raster_modifiers::embedded_braw_lut_for_grade(source),
        Ok(Some(_))
    );
    if !value.use_embedded_braw_lut || has_embedded {
        b.f32("intensity", "Intensity", &value.intensity, UNIT);
    }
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
        return Some(Err("LUT modifier is no longer available".into()));
    };
    let ModifierEffect::Raster(effect) = &mut modifier.effect else {
        return None;
    };
    let RasterModifierEffect::Lut(value) = &mut **effect else {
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

impl InspectorController {
    /// Apply updated values from the interactive Color Grading widget (31 floats matching
    /// `ControlKind::ColorGrading` component order), preserving keyframes at the playhead.
    pub fn set_color_grading(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        vals: &[f32; 31],
        commit: InspectorCommit<'_>,
    ) -> Result<[f32; 31], String> {
        use shrimply_property_model::timeline_value::{
            CurveEditPolicy, CurveKeyframeInsert, edit_curve_value,
        };
        let address = crate::timeline::video_item_address(target)
            .ok_or("Select a visual clip to edit Color Grading")?;
        let playhead = shrimply_editor_state::player_state::current_time(&self.player_state);
        let policy = CurveEditPolicy {
            unchanged_keyframe_is_noop: true,
            insert: CurveKeyframeInsert::Default,
        };
        let mut project = self.project.borrow_mut();
        let t = project
            .keyframe_time(&address, playhead)
            .unwrap_or(Time::ZERO);
        let item = project
            .video_item_mut(&address)
            .ok_or("Clip is no longer available")?;
        let modifier = item
            .modifiers
            .iter_mut()
            .find(|m| m.id == modifier_id)
            .ok_or("Color grading modifier is no longer available")?;
        let ModifierEffect::Raster(effect) = &mut modifier.effect else {
            return Err("Selected modifier is not Color grading".into());
        };
        let RasterModifierEffect::ColorGrading(cg) = &mut **effect else {
            return Err("Selected modifier is not Color grading".into());
        };
        let edit = |tv: &mut shrimply_property_model::timeline_value::TimelineValue<f32>,
                    val: f32,
                    min: f32,
                    max: f32| {
            let clamped = val.clamp(min, max);
            edit_curve_value(tv, t, clamped, |a, b| (a - b).abs() < 1e-4, policy);
        };
        for ch in 0..3 {
            edit(&mut cg.lift[ch], vals[ch], -1.0, 1.0);
            edit(&mut cg.gamma[ch], vals[3 + ch], 0.1, 4.0);
            edit(&mut cg.gain[ch], vals[6 + ch], 0.0, 4.0);
            edit(&mut cg.offset[ch], vals[9 + ch], -1.0, 1.0);
        }
        edit(&mut cg.lift_saturation, vals[12], 0.0, 2.0);
        edit(&mut cg.gamma_saturation, vals[13], 0.0, 2.0);
        edit(&mut cg.gain_saturation, vals[14], 0.0, 2.0);
        edit(&mut cg.kelvin, vals[15], 2000.0, 15000.0);
        edit(&mut cg.tint, vals[16], -100.0, 100.0);
        edit(&mut cg.exposure, vals[17], -10.0, 10.0);
        edit(&mut cg.highlight_recovery, vals[18], 0.0, 1.0);
        edit(&mut cg.contrast, vals[19], 0.0, 2.0);
        edit(&mut cg.midpoint, vals[20], 0.05, 0.95);
        edit(&mut cg.highlights, vals[21], -1.0, 1.0);
        edit(&mut cg.shadows, vals[22], -1.0, 1.0);
        edit(&mut cg.saturation, vals[23], 0.0, 2.0);
        edit(&mut cg.vibrance, vals[24], -1.0, 1.0);
        edit(&mut cg.hue_shift, vals[25], -180.0, 180.0);
        edit(&mut cg.mix, vals[26], 0.0, 1.0);
        edit(&mut cg.hue_center, vals[27], 0.0, 360.0);
        edit(&mut cg.hue_range, vals[28], 0.0, 360.0);
        edit(&mut cg.luma_min, vals[29], 0.0, 1.0);
        edit(&mut cg.luma_max, vals[30], 0.0, 1.0);

        let snapshot = evaluate_grading_full(cg, t);
        let deferred = matches!(commit, InspectorCommit::Deferred);
        crate::model::commit_project(&project, commit);
        drop(project);
        self.refresh(ProjectChange {
            video: true,
            live_preview: true,
            inspector: !deferred,
            ..Default::default()
        });
        Ok(snapshot)
    }
}
