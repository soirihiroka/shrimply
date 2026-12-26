use shrimply_project_document::project::{ItemAddress, Project, VideoItem};
use shrimply_property_model::modifier_model::ModifierModel;
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect, VectorModifierEffect, crop::CropModifier,
    halftone::HalftoneMode, scene_3d::Scene3dModifierEffect, transform::TransformModifier,
};
use uuid::Uuid;

use super::{
    color_grading, dithering, mask, object_3d, sam2, shape_3d, text_3d, transparent_fill, vectorize,
};
use crate::{
    InspectorRuntime, InspectorSection,
    present::{
        DEF_MAX, DEG, PX_F32, PX_INT, SectionBuilder, UNIT, UNIT_X, eval_time, fields, int_range,
        range,
    },
};

fn transform_section(
    value: &TransformModifier,
    index: usize,
    runtime: InspectorRuntime,
) -> InspectorSection {
    crate::present::transform_section(
        format!("/modifiers/{index}/effect/effect/config/transform"),
        &value.transform,
        runtime,
        None,
    )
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
    if let Some(shrimply_visual_modifiers::SharedEffect::Transform(t)) = effect.shared() {
        return Some(transform_section(t, index, runtime));
    }
    let params = effect.params();
    if !params.is_empty() {
        let mut b = cfg();
        if let ModifierEffect::Raster(effect) = effect
            && let RasterModifierEffect::DisplacementMap(map) = &**effect
        {
            mask::source_control(&mut b, project, address, map.item_id, modifier_id);
        }
        b.params(&params);
        return Some(b.finish(Some(modifier_id)));
    }

    Some(match effect {
        ModifierEffect::Vector(effect) => match &**effect {
            VectorModifierEffect::Repeat(v) => {
                let mut b = cfg();
                fields!(b, v;
                    int copies_x => "Copies X", int_range(1.0, DEF_MAX, "");
                    int copies_y => "Copies Y", int_range(1.0, DEF_MAX, "");
                    vec2 step => "Step", PX_INT;
                    f32 row_offset => "Row offset", PX_F32;
                    step row_offset_axis => "Offset axis", "edit-vector-repeat-offset-axis";
                );
                b.finish(Some(modifier_id))
            }
            _ => unreachable!("handled by ModifierModel::params"),
        },
        ModifierEffect::Inochi2D(v) => super::inochi::presentation(v, index, modifier_id, runtime),
        ModifierEffect::Vectorize(v) => vectorize::presentation(v, index, modifier_id, runtime),
        ModifierEffect::Rasterize(v) => {
            let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect"), runtime);
            b.vec2("size", "Size", v.size(), PX_INT, false).step(
                "sample_method",
                "Upsampling",
                &v.sample_method,
                "edit-rasterize-upsampling",
                false,
            );
            b.finish(Some(modifier_id))
        }
        ModifierEffect::Raster(effect) => match &**effect {
            #[cfg(target_arch = "wasm32")]
            RasterModifierEffect::Cache(_) => return None,
            #[cfg(not(target_arch = "wasm32"))]
            RasterModifierEffect::Cache(v) => {
                crate::audio_cache::visual_cache_presentation(v, index, modifier_id, address)
            }
            RasterModifierEffect::ChromaticAberration(v) => {
                let mut b = cfg();
                fields!(b, v;
                    f32 red_offset_x => "Red X", PX_F32;
                    f32 red_offset_y => "Red Y", PX_F32;
                    f32 blue_offset_x => "Blue X", PX_F32;
                    f32 blue_offset_y => "Blue Y", PX_F32;
                );
                b.finish(None)
            }
            RasterModifierEffect::ColorCurves(v) => {
                use shrimply_visual_modifiers::color_curves::CurveChannel;
                let t = eval_time(runtime);
                let mut b = cfg();
                b.enum_choice(
                    "channel",
                    "Channel",
                    v.channel,
                    CurveChannel::CHOICES,
                    "edit-curve-channel",
                );
                let field = crate::present::enum_text(v.channel);
                let points = v.points(v.channel);
                let (labels, spec): (&[&str], _) = if v.channel.cyclic() {
                    (
                        &["Red", "Yellow", "Green", "Cyan", "Blue", "Magenta"],
                        range(-1.0, 1.0, ""),
                    )
                } else {
                    (
                        &["Black", "Shadows", "Midtones", "Highlights", "White"],
                        UNIT,
                    )
                };
                let graph = crate::InspectorControl::new(
                    crate::ControlKind::ColorCurve,
                    b.path(&field),
                    "",
                )
                .value(&field)
                .components(points.iter().map(|v| v.value_at(t).to_string()).collect())
                .prefixes(labels.iter().copied());
                b.add(graph);
                for (i, (value, label)) in points.iter().zip(labels).enumerate() {
                    b.f32_c(&format!("{field}/{i}"), label, value, spec);
                }
                b.f32_c("mix", "Mix", &v.mix, UNIT);
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::ColorGrading(v) => {
                color_grading::presentation(v, index, modifier_id, runtime)
            }
            RasterModifierEffect::ColorSpaceTransform(v) => {
                color_grading::cst_presentation(v, index, modifier_id, runtime)
            }
            RasterModifierEffect::Lut(v) => {
                color_grading::lut_presentation(project, v, &item.file, index, modifier_id, runtime)
            }
            RasterModifierEffect::CornerPin(v) => {
                let mut b = cfg();
                fields!(b, v;
                    vec2 top_left => "Top left", UNIT_X;
                    vec2 top_right => "Top right", UNIT_X;
                    vec2 bottom_right => "Bottom right", UNIT_X;
                    vec2 bottom_left => "Bottom left", UNIT_X;
                    f32 perspective => "Perspective", UNIT;
                );
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Crop(v) => {
                let (mode, edges, max, unit) = match v {
                    CropModifier::Percentage(edges) => ("percentage", edges, 100.0, "%"),
                    CropModifier::Pixels(edges) => ("pixels", edges, DEF_MAX, "px"),
                };
                let mut b = cfg();
                b.choice(
                    "mode",
                    "Mode",
                    mode,
                    &[("percentage", "Percentage"), ("pixels", "Pixels")],
                    "edit-crop-mode",
                );
                let spec = range(0.0, max, unit);
                fields!(b, edges, "values/";
                    f32 top => "Top", spec;
                    f32 right => "Right", spec;
                    f32 bottom => "Bottom", spec;
                    f32 left => "Left", spec;
                );
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Dithering(v) => {
                dithering::presentation(v, index, modifier_id, runtime)
            }
            RasterModifierEffect::ErodeDilate(v) => {
                let mut b = cfg();
                fields!(b, v;
                    step operation => "Operation", "edit-erode-dilate-operation";
                    int radius => "Radius", int_range(0.0, 128.0, "px");
                );
                b.finish(None)
            }
            RasterModifierEffect::Halftone(v) => {
                let mode = v.mode.value_at(eval_time(runtime));
                let mut b = cfg();
                fields!(b, v;
                    f32 size => "Size", range(1.0, 100.0, "px");
                    f32 angle_degrees => if mode == HalftoneMode::Monochrome { "Angle" } else { "Base angle" }, DEG;
                    f32 contrast => "Contrast", range(0.0, 10.0, "");
                    step mode => "Mode", "edit-halftone-mode";
                );
                if mode != HalftoneMode::Monochrome {
                    fields!(b, v;
                        f32 rgb_distance => "Channel offset", range(0.0, 100.0, "px");
                        f32 channel_angle_offset => "Channel angle offset", DEG;
                    );
                }
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Kuwahara(v) => {
                let mut b = cfg();
                fields!(b, v;
                    step version => "Version", "edit-kuwahara-version";
                    f32 radius => "Radius", range(0.0, 32.0, "px");
                );
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Mask(v) => {
                mask::presentation(project, address, v, index, modifier_id, runtime)
            }
            RasterModifierEffect::Sampling(v) => {
                let mut b = cfg();
                b.step("method", "Method", &v.method, "edit-raster-sampling", false);
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Sam2(v) => {
                sam2::presentation(address, v, index, modifier_id, runtime)
            }
            RasterModifierEffect::TransparentFill(v) => transparent_fill::presentation(
                v,
                index,
                modifier_id,
                #[cfg(not(target_arch = "wasm32"))]
                shrimply_visual_core::transparent_fill::analysis::status(
                    project,
                    address,
                    modifier_id,
                ),
                runtime,
            ),
            RasterModifierEffect::TextureBounds(v) => {
                let mut b = cfg();
                fields!(b, v.edges, "edges/";
                    f32 top => "Top", PX_F32;
                    f32 right => "Right", PX_F32;
                    f32 bottom => "Bottom", PX_F32;
                    f32 left => "Left", PX_F32;
                );
                b.step(
                    "address_mode",
                    "Addressing",
                    &v.address_mode,
                    "edit-texture-addressing",
                    true,
                );
                b.finish(Some(modifier_id))
            }
            _ => unreachable!("handled by ModifierModel::params"),
        },
        ModifierEffect::Scene3d(effect) => match &**effect {
            Scene3dModifierEffect::Object(v) => {
                object_3d::presentation(v, index, modifier_id, runtime)
            }
            Scene3dModifierEffect::Shape(v) => {
                shape_3d::presentation(v, index, modifier_id, runtime)
            }
            Scene3dModifierEffect::Text(v) => text_3d::presentation(v, index, modifier_id, runtime),
            _ => unreachable!("handled by ModifierModel::params"),
        },
    })
}
