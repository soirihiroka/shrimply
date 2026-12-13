use shrimply_project_document::project::{ItemAddress, Project, Time, VideoItem};
use shrimply_property_model::timeline_value::{TimelineStep, TimelineValue};
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect, VectorModifierEffect, crop::CropModifier,
    halftone::HalftoneMode, scene_3d::{GroundKind, Scene3dModifierEffect},
    transform::TransformModifier,
};
use uuid::Uuid;

use super::{
    cache, color_grading, dithering, enum_text, mask, modifier_boolean_control,
    modifier_color_control, modifier_scalar_control, modifier_vector2_control,
    modifier_vector3_control, object_3d, sam2, shape_3d, text_3d, transparent_fill, vectorize,
};
use crate::{InspectorRuntime, InspectorSection, NumberSpec};

struct Builder {
    base: String,
    runtime: InspectorRuntime,
    section: InspectorSection,
}

const UNIT: NumberSpec = NumberSpec {
    minimum: 0.0,
    maximum: 1.0,
    drag_step: 0.01,
    digits: 2,
    unit: "",
};
const UNIT_X: NumberSpec = NumberSpec { unit: "x", ..UNIT };
const SIGNED_UNIT: NumberSpec = NumberSpec { minimum: -1.0, ..UNIT };
const PX_INT: NumberSpec = NumberSpec {
    minimum: -1_000_000.0,
    maximum: 1_000_000.0,
    drag_step: 1.0,
    digits: 0,
    unit: "px",
};
const PX_F32: NumberSpec = NumberSpec {
    minimum: -1_000_000.0,
    maximum: 1_000_000.0,
    drag_step: 0.01,
    digits: 2,
    unit: "px",
};
const DEG: NumberSpec = NumberSpec {
    minimum: -1_000_000.0,
    maximum: 1_000_000.0,
    drag_step: 1.0,
    digits: 2,
    unit: "deg",
};
const DEG_SYM: NumberSpec = NumberSpec { unit: "°", ..DEG };
const POS_3D: NumberSpec = NumberSpec {
    minimum: -1_000_000.0,
    maximum: 1_000_000.0,
    drag_step: 0.1,
    digits: 2,
    unit: "",
};

const fn range(minimum: f64, maximum: f64, unit: &'static str) -> NumberSpec {
    NumberSpec {
        minimum,
        maximum,
        drag_step: 0.01,
        digits: 2,
        unit,
    }
}

const fn int_range(minimum: f64, maximum: f64, unit: &'static str) -> NumberSpec {
    NumberSpec {
        minimum,
        maximum,
        drag_step: 1.0,
        digits: 0,
        unit,
    }
}

impl Builder {
    fn new(base: String, runtime: InspectorRuntime) -> Self {
        Self {
            base,
            runtime,
            section: InspectorSection::default(),
        }
    }

    fn path(&self, field: &str) -> String {
        format!("{}/{field}", self.base)
    }

    fn f32(&mut self, field: &str, label: &str, tl: &TimelineValue<f32>, spec: NumberSpec) -> &mut Self {
        self.section.add(modifier_scalar_control(
            self.path(field),
            label,
            tl,
            self.runtime,
            spec,
            false,
        ));
        self
    }

    fn rot(&mut self, field: &str, label: &str, tl: &TimelineValue<f32>, spec: NumberSpec) -> &mut Self {
        self.section.add(modifier_scalar_control(
            self.path(field),
            label,
            tl,
            self.runtime,
            spec,
            true,
        ));
        self
    }

    fn int(&mut self, field: &str, label: &str, tl: &TimelineValue<f32>, spec: NumberSpec) -> &mut Self {
        self.section.add(
            modifier_scalar_control(self.path(field), label, tl, self.runtime, spec, false)
                .integer(),
        );
        self
    }

    fn vec2(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<panko::Vec2>,
        spec: NumberSpec,
        lock: bool,
    ) -> &mut Self {
        self.section.add(modifier_vector2_control(
            self.path(field),
            label,
            tl,
            self.runtime,
            spec,
            lock,
        ));
        self
    }

    fn vec3(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<panko::Vec3>,
        spec: NumberSpec,
        rotating: bool,
    ) -> &mut Self {
        self.section.add(modifier_vector3_control(
            self.path(field),
            label,
            tl,
            self.runtime,
            spec,
            false,
            rotating,
        ));
        self
    }

    fn color(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<shrimply_property_model::Color<u8>>,
    ) -> &mut Self {
        self.section
            .add(modifier_color_control(self.path(field), label, tl, self.runtime));
        self
    }

    fn toggle(&mut self, field: &str, label: &str, value: bool, commit: &'static str) -> &mut Self {
        self.section
            .add(modifier_boolean_control(self.path(field), label, value, commit));
        self
    }

    fn step<T: TimelineStep>(
        &mut self,
        field: &str,
        label: &str,
        tl: &TimelineValue<T>,
        commit: &'static str,
        immediate: bool,
    ) -> &mut Self {
        let control =
            crate::selector::layered_step_selector(self.path(field), label, tl, self.runtime);
        self.section.add(if immediate {
            control.immediate_commit(commit)
        } else {
            control.live_commit(commit)
        });
        self
    }

    fn choice(
        &mut self,
        field: &str,
        label: &str,
        value: impl Into<String>,
        options: &[(&str, &str)],
        commit: &'static str,
    ) -> &mut Self {
        self.section.add(
            crate::selector::selector(
                self.path(field),
                label,
                value,
                options.iter().map(|&(v, l)| (v.into(), l.into())),
            )
            .immediate_commit(commit),
        );
        self
    }

    fn finish(mut self, target: Option<Uuid>) -> InspectorSection {
        if let Some(id) = target {
            self.section.set_target(id);
        }
        self.section
    }
}

fn transform_section(value: &TransformModifier, index: usize, runtime: InspectorRuntime) -> InspectorSection {
    let mut b = Builder::new(format!("/modifiers/{index}/effect/effect/config/transform"), runtime);
    let scale = NumberSpec { unit: "x", ..PX_F32 };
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
    let cfg = || Builder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    let max_f = NumberSpec::default().maximum;
    let min_f = NumberSpec::default().minimum;
    Some(match effect {
        ModifierEffect::Vector(effect) => match &**effect {
            VectorModifierEffect::Transform(v) => transform_section(v, index, runtime),
            VectorModifierEffect::Opacity(v) => {
                let mut b = cfg();
                b.f32("opacity", "Opacity", &v.opacity, UNIT);
                b.finish(None)
            }
            VectorModifierEffect::PathOffset(v) => {
                let mut b = cfg();
                b.f32("amplitude", "Amplitude", &v.amplitude, range(0.0, max_f, "px"))
                    .f32("spacing", "Spacing", &v.spacing, range(0.1, max_f, "px"))
                    .int("seed", "Seed", &v.seed, int_range(0.0, max_f, ""))
                    .int("evolution", "Evolution", &v.evolution, int_range(min_f, max_f, ""));
                b.finish(Some(modifier_id))
            }
            VectorModifierEffect::Repeat(v) => {
                let mut b = cfg();
                b.int("copies_x", "Copies X", &v.copies_x, int_range(1.0, max_f, ""))
                    .int("copies_y", "Copies Y", &v.copies_y, int_range(1.0, max_f, ""))
                    .vec2("step", "Step", &v.step, PX_INT, false)
                    .f32("row_offset", "Row offset", &v.row_offset, PX_F32)
                    .step("row_offset_axis", "Offset axis", &v.row_offset_axis, "edit-vector-repeat-offset-axis", false);
                b.finish(Some(modifier_id))
            }
            VectorModifierEffect::ShakyPath(v) => {
                let mut b = cfg();
                b.f32("amplitude", "Amplitude", &v.amplitude, range(0.0, max_f, "px"))
                    .f32("step_size", "Step size", &v.step_size, range(0.1, max_f, "px"))
                    .int("seed", "Seed", &v.seed, int_range(0.0, max_f, ""))
                    .int("evolution", "Evolution", &v.evolution, int_range(min_f, max_f, ""));
                b.finish(Some(modifier_id))
            }
            VectorModifierEffect::Hsv(v) => {
                let mut b = cfg();
                b.rot("hue_degrees", "Hue", &v.hue_degrees, DEG)
                    .f32("saturation", "Saturation", &v.saturation, range(0.0, 2.0, ""))
                    .f32("value", "Value", &v.value, range(0.0, 2.0, ""));
                b.finish(None)
            }
            VectorModifierEffect::TextMask(v) => {
                let mut b = cfg();
                b.f32("amount", "Amount", &v.amount, UNIT)
                    .choice("partial_mode", "Partial mode", enum_text(v.partial_mode), &[("clip", "Clip"), ("fade", "Fade"), ("snap", "Snap")], "edit-text-mask")
                    .choice("direction", "Direction", enum_text(v.direction), &[("left_to_right", "Left to right"), ("right_to_left", "Right to left"), ("top_to_bottom", "Top to bottom"), ("bottom_to_top", "Bottom to top")], "edit-text-mask");
                b.finish(Some(modifier_id))
            }
        },
        ModifierEffect::Vectorize(v) => vectorize::presentation(v, index, modifier_id, runtime),
        ModifierEffect::Rasterize(v) => {
            let mut b = Builder::new(format!("/modifiers/{index}/effect/effect"), runtime);
            b.vec2("size", "Size", v.size(), PX_INT, false)
                .step("sample_method", "Upsampling", &v.sample_method, "edit-rasterize-upsampling", false);
            b.finish(Some(modifier_id))
        }
        ModifierEffect::Raster(effect) => match &**effect {
            RasterModifierEffect::AlphaOutline(v) => {
                let mut b = cfg();
                b.f32("width", "Width", &v.width, range(0.0, 100.0, "px"))
                    .color("color", "Color", &v.color);
                b.finish(None)
            }
            RasterModifierEffect::BulgePinch(v) => {
                let mut b = cfg();
                b.vec2("center", "Center", &v.center, UNIT_X, false)
                    .f32("radius", "Radius", &v.radius, UNIT_X)
                    .f32("strength", "Strength", &v.strength, SIGNED_UNIT);
                b.finish(None)
            }
            #[cfg(target_arch = "wasm32")]
            RasterModifierEffect::Cache(_) => return None,
            #[cfg(not(target_arch = "wasm32"))]
            RasterModifierEffect::Cache(v) => cache::presentation(v, index, modifier_id, address, runtime),
            RasterModifierEffect::ChannelMixer(v) => {
                let mut b = cfg();
                for (f, l, t) in [
                    ("rr", "Red ← red", &v.rr), ("rg", "Red ← green", &v.rg), ("rb", "Red ← blue", &v.rb),
                    ("gr", "Green ← red", &v.gr), ("gg", "Green ← green", &v.gg), ("gb", "Green ← blue", &v.gb),
                    ("br", "Blue ← red", &v.br), ("bg", "Blue ← green", &v.bg), ("bb", "Blue ← blue", &v.bb),
                ] {
                    b.f32(f, l, t, range(-2.0, 2.0, ""));
                }
                b.finish(None)
            }
            RasterModifierEffect::ChromaKey(v) => {
                let mut b = cfg();
                b.color("key_color", "Key color", &v.key_color)
                    .f32("similarity", "Similarity", &v.similarity, UNIT)
                    .f32("softness", "Softness", &v.softness, UNIT)
                    .f32("spill_suppression", "Spill", &v.spill_suppression, UNIT);
                b.finish(None)
            }
            RasterModifierEffect::ChromaticAberration(v) => {
                let mut b = cfg();
                b.f32("red_offset_x", "Red X", &v.red_offset_x, PX_F32)
                    .f32("red_offset_y", "Red Y", &v.red_offset_y, PX_F32)
                    .f32("blue_offset_x", "Blue X", &v.blue_offset_x, PX_F32)
                    .f32("blue_offset_y", "Blue Y", &v.blue_offset_y, PX_F32);
                b.finish(None)
            }
            RasterModifierEffect::ColorCorrection(v) => {
                let mut b = cfg();
                b.f32("exposure", "Exposure", &v.exposure, range(-10.0, 10.0, "stops"))
                    .f32("gamma", "Gamma", &v.gamma, range(0.01, 10.0, ""))
                    .f32("temperature", "Temperature", &v.temperature, SIGNED_UNIT)
                    .f32("tint", "Tint", &v.tint, SIGNED_UNIT)
                    .f32("brightness", "Brightness", &v.brightness, SIGNED_UNIT)
                    .f32("contrast", "Contrast", &v.contrast, SIGNED_UNIT)
                    .rot("hue_degrees", "Hue", &v.hue_degrees, DEG)
                    .f32("saturation", "Saturation", &v.saturation, range(0.0, 2.0, ""))
                    .f32("value", "Value", &v.value, range(0.0, 2.0, ""));
                b.finish(None)
            }
            RasterModifierEffect::ColorGrading(v) => {
                color_grading::presentation(v, &item.file, index, modifier_id, runtime)
            }
            RasterModifierEffect::ColorizeDuotone(v) => {
                let mut b = cfg();
                b.color("shadow_color", "Shadow color", &v.shadow_color)
                    .color("highlight_color", "Highlight color", &v.highlight_color);
                b.finish(None)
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
            RasterModifierEffect::DirectionalBlur(v) => {
                let mut b = cfg();
                b.f32("radius", "Radius", &v.radius, range(0.0, 100.0, "px"))
                    .rot("angle_degrees", "Angle", &v.angle_degrees, DEG);
                b.finish(None)
            }
            RasterModifierEffect::DisplacementMap(v) => {
                let mut b = cfg();
                b.f32("amount", "Amount", &v.amount, PX_F32)
                    .f32("scale", "Scale", &v.scale, range(0.0, max_f, "px"))
                    .rot("phase", "Phase", &v.phase, DEG);
                b.finish(None)
            }
            RasterModifierEffect::Dithering(v) => dithering::presentation(v, index, modifier_id, runtime),
            RasterModifierEffect::DropShadow(v) => {
                let mut b = cfg();
                b.vec2("offset", "Offset", &v.offset, PX_INT, false)
                    .f32("blur_radius", "Blur", &v.blur_radius, range(0.0, 100.0, "px"))
                    .color("color", "Color", &v.color);
                b.finish(None)
            }
            RasterModifierEffect::EdgeDetection(v) => {
                let mut b = cfg();
                b.f32("amount", "Amount", &v.amount, UNIT)
                    .color("edge_color", "Edge color", &v.edge_color)
                    .color("background_color", "Background color", &v.background_color);
                b.finish(None)
            }
            RasterModifierEffect::Emboss(v) => {
                let mut b = cfg();
                b.rot("direction_degrees", "Direction", &v.direction_degrees, DEG)
                    .f32("depth", "Depth", &v.depth, range(0.0, 20.0, ""))
                    .f32("amount", "Amount", &v.amount, UNIT);
                b.finish(None)
            }
            RasterModifierEffect::ErodeDilate(v) => {
                let mut b = cfg();
                b.step("operation", "Operation", &v.operation, "edit-erode-dilate-operation", false)
                    .int("radius", "Radius", &v.radius, int_range(0.0, 128.0, "px"));
                b.finish(None)
            }
            RasterModifierEffect::FilmGrain(v) => {
                let mut b = cfg();
                b.f32("amount", "Amount", &v.amount, UNIT)
                    .f32("size", "Size", &v.size, range(0.1, 20.0, ""))
                    .f32("colored", "Color", &v.colored, UNIT)
                    .int("seed", "Seed", &v.seed, int_range(0.0, max_f, ""));
                b.finish(None)
            }
            RasterModifierEffect::Fisheye(v) => {
                let mut b = cfg();
                b.f32("intensity", "Intensity", &v.intensity, SIGNED_UNIT)
                    .vec2("center", "Center", &v.center, UNIT_X, false);
                b.finish(None)
            }
            RasterModifierEffect::GaussianBlur(v) => {
                let mut b = cfg();
                b.vec2("radius", "Radius", &v.radius, int_range(0.0, 100.0, "px"), true);
                b.finish(None)
            }
            RasterModifierEffect::GlowBloom(v) => {
                let mut b = cfg();
                b.f32("threshold", "Threshold", &v.threshold, UNIT)
                    .f32("radius", "Radius", &v.radius, range(0.0, 100.0, "px"))
                    .f32("intensity", "Intensity", &v.intensity, range(0.0, 10.0, ""));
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
            RasterModifierEffect::Invert(v) => {
                let mut b = cfg();
                b.f32("amount", "Amount", &v.amount, UNIT);
                b.finish(None)
            }
            RasterModifierEffect::Kaleidoscope(v) => {
                let mut b = cfg();
                b.vec2("center", "Center", &v.center, UNIT_X, false)
                    .int("segments", "Segments", &v.segments, int_range(2.0, 64.0, ""))
                    .rot("rotation_degrees", "Rotation", &v.rotation_degrees, DEG);
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Kuwahara(v) => {
                let mut b = cfg();
                b.step("version", "Version", &v.version, "edit-kuwahara-version", false)
                    .f32("radius", "Radius", &v.radius, range(0.0, 32.0, "px"));
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::LensDistortion(v) => {
                let mut b = cfg();
                b.f32("distortion", "Distortion", &v.distortion, SIGNED_UNIT)
                    .vec2("center", "Center", &v.center, UNIT_X, false);
                b.finish(None)
            }
            RasterModifierEffect::LumaKey(v) => {
                let mut b = cfg();
                b.f32("threshold", "Threshold", &v.threshold, UNIT)
                    .f32("softness", "Softness", &v.softness, UNIT)
                    .toggle("invert", "Invert", v.invert, "edit-luma-key-invert");
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Mask(v) => mask::presentation(project, address, v, index, modifier_id, runtime),
            RasterModifierEffect::Mirror(v) => {
                let mut b = cfg();
                b.toggle("horizontal", "Horizontal", v.horizontal, "edit-mirror")
                    .toggle("vertical", "Vertical", v.vertical, "edit-mirror");
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Transform(v) => transform_section(v, index, runtime),
            RasterModifierEffect::Opacity(v) => {
                let mut b = cfg();
                b.f32("opacity", "Opacity", &v.opacity, UNIT);
                b.finish(None)
            }
            RasterModifierEffect::PixelateMosaic(v) => {
                let mut b = cfg();
                b.int("block_width", "Block width", &v.block_width, int_range(1.0, 512.0, ""))
                    .int("block_height", "Block height", &v.block_height, int_range(1.0, 512.0, ""));
                b.finish(None)
            }
            RasterModifierEffect::Posterize(v) => {
                let mut b = cfg();
                b.int("levels", "Levels", &v.levels, int_range(2.0, 256.0, ""));
                b.finish(None)
            }
            RasterModifierEffect::RadialBlur(v) => {
                let mut b = cfg();
                b.vec2("center", "Center", &v.center, UNIT_X, false)
                    .rot("angle_degrees", "Angle", &v.angle_degrees, NumberSpec { minimum: -360.0, maximum: 360.0, ..DEG })
                    .int("samples", "Samples", &v.samples, int_range(2.0, 128.0, ""));
                b.finish(None)
            }
            RasterModifierEffect::Sampling(v) => {
                let mut b = cfg();
                b.step("method", "Method", &v.method, "edit-raster-sampling", false);
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::ScanlinesCrt(v) => {
                let mut b = cfg();
                b.f32("spacing", "Spacing", &v.spacing, range(1.0, 100.0, "px"))
                    .f32("intensity", "Intensity", &v.intensity, UNIT)
                    .f32("curvature", "Curvature", &v.curvature, UNIT)
                    .f32("mask_strength", "Mask strength", &v.mask_strength, UNIT);
                b.finish(Some(modifier_id))
            }
            RasterModifierEffect::Sharpen(v) => {
                let mut b = cfg();
                b.f32("amount", "Amount", &v.amount, range(0.0, 2.0, ""))
                    .f32("radius", "Radius", &v.radius, range(0.0, 20.0, "px"));
                b.finish(None)
            }
            RasterModifierEffect::Sam2(v) => sam2::presentation(address, v, index, modifier_id, runtime),
            RasterModifierEffect::Threshold(v) => {
                let mut b = cfg();
                b.f32("threshold", "Threshold", &v.threshold, UNIT)
                    .color("low_color", "Low color", &v.low_color)
                    .color("high_color", "High color", &v.high_color);
                b.finish(None)
            }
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
            RasterModifierEffect::Twirl(v) => {
                let mut b = cfg();
                b.vec2("center", "Center", &v.center, UNIT_X, false)
                    .f32("radius", "Radius", &v.radius, UNIT_X)
                    .rot("angle_degrees", "Angle", &v.angle_degrees, DEG);
                b.finish(None)
            }
            RasterModifierEffect::Vignette(v) => {
                let mut b = cfg();
                b.f32("amount", "Amount", &v.amount, UNIT)
                    .f32("midpoint", "Midpoint", &v.midpoint, UNIT)
                    .f32("softness", "Softness", &v.softness, UNIT);
                b.finish(None)
            }
            RasterModifierEffect::WaveRipple(v) => {
                let mut b = cfg();
                b.f32("amplitude", "Amplitude", &v.amplitude, PX_F32)
                    .f32("wavelength", "Wavelength", &v.wavelength, range(0.0, max_f, "px"))
                    .rot("angle_degrees", "Angle", &v.angle_degrees, DEG)
                    .rot("phase", "Phase", &v.phase, DEG);
                b.finish(None)
            }
            RasterModifierEffect::ZoomBlur(v) => {
                let mut b = cfg();
                b.vec2("center", "Center", &v.center, UNIT_X, false)
                    .f32("strength", "Strength", &v.strength, SIGNED_UNIT)
                    .int("samples", "Samples", &v.samples, int_range(2.0, 128.0, ""));
                b.finish(None)
            }
        },
        ModifierEffect::Scene3d(effect) => match &**effect {
            Scene3dModifierEffect::Object(v) => object_3d::presentation(v, index, modifier_id, runtime),
            Scene3dModifierEffect::Ground(v) => {
                let mut b = cfg();
                b.choice("kind", "Kind", enum_text(v.kind), &[("infinite", "Infinite"), ("square", "Square")], "edit-ground-kind");
                if v.kind == GroundKind::Square {
                    b.f32("size", "Size", &v.size, range(f64::EPSILON, max_f, ""));
                }
                b.choice("composite_enabled", "Composite background", v.composite_enabled.to_string(), &[("false", "Off"), ("true", "On")], "edit-ground-composite");
                if v.composite_enabled {
                    b.f32("intensity", "Ground intensity", &v.intensity, range(0.0, max_f, ""));
                }
                b.vec3("position", "Position", &v.position, POS_3D, false)
                    .vec3("rotation_degrees", "Rotation", &v.rotation_degrees, DEG_SYM, false)
                    .f32("opacity", "Opacity", &v.opacity, UNIT)
                    .f32("shadow_strength", "Shadow strength", &v.shadow_strength, UNIT)
                    .f32("reflection", "Reflection opacity", &v.reflection, UNIT)
                    .f32("roughness", "Roughness", &v.roughness, UNIT);
                b.finish(Some(modifier_id))
            }
            Scene3dModifierEffect::PointLight(v) => {
                let mut b = cfg();
                b.vec3("position", "Position", &v.position, POS_3D, false)
                    .color("color", "Color", &v.color)
                    .f32("intensity", "Intensity", &v.intensity, range(0.0, max_f, ""))
                    .f32("range", "Range", &v.range, range(f64::EPSILON, max_f, ""))
                    .f32("radius", "Radius", &v.radius, range(0.0, max_f, ""));
                b.finish(Some(modifier_id))
            }
            Scene3dModifierEffect::Shape(v) => shape_3d::presentation(v, index, modifier_id, runtime),
            Scene3dModifierEffect::Text(v) => text_3d::presentation(v, index, modifier_id, runtime),
            Scene3dModifierEffect::SunLight(v) => {
                let mut b = cfg();
                b.vec3("rotation_degrees", "Rotation", &v.rotation_degrees, DEG_SYM, true)
                    .color("color", "Color", &v.color)
                    .f32("intensity", "Intensity", &v.intensity, range(0.0, max_f, ""))
                    .f32("angular_radius_degrees", "Angular radius", &v.angular_radius_degrees, range(0.0, 45.0, "°"));
                b.finish(Some(modifier_id))
            }
        },
    })
}
