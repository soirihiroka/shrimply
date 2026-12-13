use shrimply_project_document::project::{ItemAddress, Project, Time, VideoItem};
use shrimply_property_model::{NumberRange, Param, modifier_model::ModifierModel};
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect, VectorModifierEffect, crop::CropModifier,
    halftone::HalftoneMode, scene_3d::Scene3dModifierEffect, transform::TransformModifier,
};
use uuid::Uuid;

use super::{
    cache, color_grading, dithering, mask, object_3d, sam2, shape_3d, text_3d, transparent_fill,
    vectorize,
};
use crate::{
    InspectorRuntime, InspectorSection, NumberSpec,
    present::{DEG, DEG_SYM, PX_F32, PX_INT, SectionBuilder, UNIT, UNIT_X, int_range, range},
};

fn number_spec(r: NumberRange) -> NumberSpec {
    NumberSpec {
        minimum: r.min,
        maximum: r.max,
        drag_step: r.step,
        digits: r.digits,
        unit: r.unit,
    }
}

fn apply_params(b: &mut SectionBuilder, params: &[Param<'_>]) {
    for param in params {
        match param {
            Param::Scalar {
                field,
                label,
                value,
                range,
                integer,
                rotating,
            } => {
                let spec = number_spec(*range);
                if *integer {
                    b.int(field, label, value, spec);
                } else if *rotating {
                    b.rot(field, label, value, spec);
                } else {
                    b.f32(field, label, value, spec);
                }
            }
            Param::Vec2 {
                field,
                label,
                value,
                range,
                lock,
            } => {
                b.vec2(field, label, value, number_spec(*range), *lock);
            }
            Param::Vec3 {
                field,
                label,
                value,
                range,
                rotating,
            } => {
                b.vec3(field, label, value, number_spec(*range), *rotating);
            }
            Param::Color {
                field,
                label,
                value,
            } => {
                b.color(field, label, value);
            }
            Param::Boolean {
                field,
                label,
                value,
                commit,
            } => {
                b.toggle(field, label, *value, commit);
            }
            Param::Selector {
                field,
                label,
                value,
                options,
                commit,
            } => {
                b.choice(field, label, *value, options, commit);
            }
            Param::Number { .. } | Param::Resource { .. } => {}
        }
    }
}

fn transform_section(
    value: &TransformModifier,
    index: usize,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(
        format!("/modifiers/{index}/effect/effect/config/transform"),
        runtime,
    );
    let scale = NumberSpec {
        unit: "x",
        ..PX_F32
    };
    b.vec2("position", "Position", value.position(), PX_INT, false)
        .vec2("anchor", "Anchor", value.anchor(), PX_INT, false)
        .vec2("scale", "Scale", value.scale(), scale, true)
        .vec2("shear", "Shear", value.shear(), PX_INT, false)
        .rot("rotation_degrees", "Rotation", value.rotation_degrees(), DEG_SYM);
    b.finish(None)
}

pub(super) fn effect_body(
    project: &Project,
    address: &ItemAddress,
    item: &VideoItem,
    effect: &ModifierEffect,
    index: usize,
    modifier_id: Uuid,
    runtime: InspectorRuntime,
) -> Option<InspectorSection> {
    let cfg = || SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    let max_f = NumberSpec::default().maximum;

    // Modifiers that declare their UI controls directly via `ModifierModel::params()`.
    let params = effect.params();
    if !params.is_empty() {
        let mut b = cfg();
        apply_params(&mut b, &params);
        let targeted = matches!(
            effect,
            ModifierEffect::Scene3d(_)
                | ModifierEffect::Vector(v)
                    if matches!(
                        &**v,
                        VectorModifierEffect::PathOffset(_)
                            | VectorModifierEffect::ShakyPath(_)
                            | VectorModifierEffect::TextMask(_)
                    )
        ) || matches!(
            effect,
            ModifierEffect::Raster(r)
                if matches!(
                    &**r,
                    RasterModifierEffect::Kaleidoscope(_)
                        | RasterModifierEffect::LumaKey(_)
                        | RasterModifierEffect::Mirror(_)
                        | RasterModifierEffect::ScanlinesCrt(_)
                )
        );
        return Some(b.finish(targeted.then_some(modifier_id)));
    }

    Some(match effect {
        ModifierEffect::Vector(effect) => match &**effect {
            VectorModifierEffect::Transform(v) => transform_section(v, index, runtime),
            VectorModifierEffect::Repeat(v) => {
                let mut b = cfg();
                b.int("copies_x", "Copies X", &v.copies_x, int_range(1.0, max_f, ""))
                    .int("copies_y", "Copies Y", &v.copies_y, int_range(1.0, max_f, ""))
                    .vec2("step", "Step", &v.step, PX_INT, false)
                    .f32("row_offset", "Row offset", &v.row_offset, PX_F32)
                    .step("row_offset_axis", "Offset axis", &v.row_offset_axis, "edit-vector-repeat-offset-axis", false);
                b.finish(Some(modifier_id))
            }
            _ => unreachable!("handled by ModifierModel::params"),
        },
        ModifierEffect::Vectorize(v) => vectorize::presentation(v, index, modifier_id, runtime),
        ModifierEffect::Rasterize(v) => {
            let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect"), runtime);
            b.vec2("size", "Size", v.size(), PX_INT, false)
                .step("sample_method", "Upsampling", &v.sample_method, "edit-rasterize-upsampling", false);
            b.finish(Some(modifier_id))
        }
        ModifierEffect::Raster(effect) => match &**effect {
            #[cfg(target_arch = "wasm32")]
            RasterModifierEffect::Cache(_) => return None,
            #[cfg(not(target_arch = "wasm32"))]
            RasterModifierEffect::Cache(v) => cache::presentation(v, index, modifier_id, address, runtime),
            RasterModifierEffect::ChromaticAberration(v) => {
                let mut b = cfg();
                b.f32("red_offset_x", "Red X", &v.red_offset_x, PX_F32)
                    .f32("red_offset_y", "Red Y", &v.red_offset_y, PX_F32)
                    .f32("blue_offset_x", "Blue X", &v.blue_offset_x, PX_F32)
                    .f32("blue_offset_y", "Blue Y", &v.blue_offset_y, PX_F32);
                b.finish(None)
            }
            RasterModifierEffect::ColorGrading(v) => {
                color_grading::presentation(v, &item.file, index, modifier_id, runtime)
            }
            RasterModifierEffect::CornerPin(v) => {
                let mut b = cfg();
                b.vec2("top_left", "Top left", &v.top_left, UNIT_X, false)
                    .vec2("top_right", "Top right", &v.top_right, UNIT_X, false)
                    .vec2("bottom_right", "Bottom right", &v.bottom_right, UNIT_X, false)
                    .vec2("bottom_left", "Bottom left", &v.bottom_left, UNIT_X, false)
                    .f32("perspective", "Perspective", &v.perspective, UNIT);
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Crop(v) => {
                let (mode, edges, max, unit) = match v {
                    CropModifier::Percentage(edges) => ("percentage", edges, 100.0, "%"),
                    CropModifier::Pixels(edges) => ("pixels", edges, max_f, "px"),
                };
                let mut b = cfg();
                b.choice("mode", "Mode", mode, &[("percentage", "Percentage"), ("pixels", "Pixels")], "edit-crop-mode");
                let spec = range(0.0, max, unit);
                b.f32("values/top", "Top", &edges.top, spec)
                    .f32("values/right", "Right", &edges.right, spec)
                    .f32("values/bottom", "Bottom", &edges.bottom, spec)
                    .f32("values/left", "Left", &edges.left, spec);
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Dithering(v) => dithering::presentation(v, index, modifier_id, runtime),
            RasterModifierEffect::ErodeDilate(v) => {
                let mut b = cfg();
                b.step("operation", "Operation", &v.operation, "edit-erode-dilate-operation", false)
                    .int("radius", "Radius", &v.radius, int_range(0.0, 128.0, "px"));
                b.finish(None)
            }
            RasterModifierEffect::Halftone(v) => {
                let mode = v.mode.value_at(runtime.local_time.unwrap_or(Time::ZERO));
                let mut b = cfg();
                b.f32("size", "Size", &v.size, range(1.0, 100.0, "px"))
                    .rot("angle_degrees", if mode == HalftoneMode::Monochrome { "Angle" } else { "Base angle" }, &v.angle_degrees, DEG)
                    .f32("contrast", "Contrast", &v.contrast, range(0.0, 10.0, ""))
                    .step("mode", "Mode", &v.mode, "edit-halftone-mode", false);
                if mode != HalftoneMode::Monochrome {
                    b.f32("rgb_distance", "Channel offset", &v.rgb_distance, range(0.0, 100.0, "px"))
                        .rot("channel_angle_offset", "Channel angle offset", &v.channel_angle_offset, DEG);
                }
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Kuwahara(v) => {
                let mut b = cfg();
                b.step("version", "Version", &v.version, "edit-kuwahara-version", false)
                    .f32("radius", "Radius", &v.radius, range(0.0, 32.0, "px"));
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Mask(v) => mask::presentation(project, address, v, index, modifier_id, runtime),
            RasterModifierEffect::Transform(v) => transform_section(v, index, runtime),
            RasterModifierEffect::Sampling(v) => {
                let mut b = cfg();
                b.step("method", "Method", &v.method, "edit-raster-sampling", false);
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Sam2(v) => sam2::presentation(address, v, index, modifier_id, runtime),
            RasterModifierEffect::TransparentFill(v) => transparent_fill::presentation(
                v,
                index,
                modifier_id,
                #[cfg(not(target_arch = "wasm32"))]
                shrimply_visual_core::transparent_fill::analysis::status(project, address, modifier_id),
                runtime,
            ),
            RasterModifierEffect::TextureBounds(v) => {
                let mut b = cfg();
                b.f32("edges/top", "Top", &v.edges.top, PX_F32)
                    .f32("edges/right", "Right", &v.edges.right, PX_F32)
                    .f32("edges/bottom", "Bottom", &v.edges.bottom, PX_F32)
                    .f32("edges/left", "Left", &v.edges.left, PX_F32)
                    .step("address_mode", "Addressing", &v.address_mode, "edit-texture-addressing", true);
                b.finish(Some(modifier_id))
            }
            _ => unreachable!("handled by ModifierModel::params"),
        },
        ModifierEffect::Scene3d(effect) => match &**effect {
            Scene3dModifierEffect::Object(v) => object_3d::presentation(v, index, modifier_id, runtime),
            Scene3dModifierEffect::Shape(v) => shape_3d::presentation(v, index, modifier_id, runtime),
            Scene3dModifierEffect::Text(v) => text_3d::presentation(v, index, modifier_id, runtime),
            _ => unreachable!("handled by ModifierModel::params"),
        },
    })
}
