//! Evaluation shared by vector renderers, before their rasterization boundary.
use crate::generated::{TextMaskOperation, VectorOperation};
use ika::gpu::canvas::Operation;
use panko::Vec2;
use panko_geometry::ResolvedTransform2D;
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve_scalar, resolve_vec2,
};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_evaluation::{resolve, resolve_color};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_property_model::timeline_value::TimelineExpressionValue;
use shrimply_property_model::timeline_value::TimelineValue;
use shrimply_visual_modifiers::{
    VectorModifierEffect, opacity::OpacityModifier, transform::TransformModifier,
};

pub(crate) struct Eval<'a, 'b> {
    pub evaluation: &'a VisualEvaluation,
    pub expressions: &'b mut TransformExpressionCache,
}

impl Eval<'_, '_> {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn r<T: TimelineExpressionValue>(&mut self, value: &TimelineValue<T>) -> T {
        resolve(value, self.evaluation, self.expressions)
    }
    pub(crate) fn s(&mut self, value: &TimelineValue<f32>) -> f32 {
        resolve_scalar(value, self.evaluation, self.expressions)
    }
    pub(crate) fn sc(&mut self, value: &TimelineValue<f32>, min: f32, max: f32) -> f32 {
        self.s(value).clamp(min, max)
    }
    pub(crate) fn s01(&mut self, value: &TimelineValue<f32>) -> f32 {
        self.sc(value, 0.0, 1.0)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn rad(&mut self, value: &TimelineValue<f32>) -> f32 {
        self.s(value).to_radians()
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn u(&mut self, value: &TimelineValue<f32>, min: f32, max: f32) -> u32 {
        self.sc(value, min, max) as u32
    }
    pub(crate) fn v(&mut self, value: &TimelineValue<Vec2>) -> Vec2 {
        resolve_vec2(value, self.evaluation, self.expressions)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn v01(&mut self, value: &TimelineValue<Vec2>) -> Vec2 {
        self.v(value).clamp(Vec2::ZERO, Vec2::ONE)
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn c(&mut self, value: &TimelineValue<panko::Color<u8>>) -> panko::Color<u8> {
        resolve_color(value, self.evaluation, self.expressions)
    }
    pub(crate) fn t(&self) -> panko_core::Time {
        self.evaluation.local_time()
    }
}

pub fn transform(
    effect: &TransformModifier,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> ResolvedTransform2D {
    let mut e = Eval {
        evaluation,
        expressions,
    };
    ResolvedTransform2D {
        position: e.v(effect.position()),
        anchor: e.v(effect.anchor()),
        scale: e.v(effect.scale()),
        shear: e.v(effect.shear()),
        rotation_degrees: e.s(effect.rotation_degrees()),
    }
}

pub fn opacity(
    effect: &OpacityModifier,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> f32 {
    Eval {
        evaluation,
        expressions,
    }
    .s01(&effect.opacity)
}

pub fn operation(
    effect: &VectorModifierEffect,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Option<VectorOperation> {
    let mut e = Eval {
        evaluation,
        expressions,
    };
    Some(match effect {
        VectorModifierEffect::Transform(m) => {
            Operation::Transform(transform(m, e.evaluation, e.expressions).matrix()).into()
        }
        VectorModifierEffect::Opacity(m) => Operation::Opacity(e.s01(&m.opacity)).into(),
        VectorModifierEffect::Repeat(m) => {
            use shrimply_visual_modifiers::repeat::RepeatOffsetAxis;
            let step = e.v(&m.step);
            let copies_x = e.s(&m.copies_x).round().max(1.0) as u32;
            let copies_y = e.s(&m.copies_y).round().max(1.0) as u32;
            let offset = e.s(&m.row_offset);
            let row_offset = match m.row_offset_axis.value_at(e.t()) {
                RepeatOffsetAxis::X => Vec2::new(offset, 0.0),
                RepeatOffsetAxis::Y => Vec2::new(0.0, offset),
            };
            Operation::Repeat {
                copies_x,
                copies_y,
                step,
                row_offset,
            }
            .into()
        }
        VectorModifierEffect::ShakyPath(m) => {
            let amplitude = e.s(&m.amplitude).max(0.0);
            if amplitude <= f32::EPSILON {
                return None;
            }
            let step_size = e.s(&m.step_size).max(0.1);
            let evolution = e.s(&m.evolution);
            let seed = e.s(&m.seed).round().clamp(0.0, u32::MAX as f32) as u32;
            VectorOperation::ShakyPath {
                amplitude,
                step_size,
                seed: panko_media::shaky_path_seed(seed, evolution),
            }
        }
        VectorModifierEffect::Hsv(m) => Operation::Hsv {
            hue_turns: e.s(&m.hue_degrees) / 360.0,
            saturation: e.sc(&m.saturation, 0.0, 2.0),
            value: e.sc(&m.value, 0.0, 2.0),
        }
        .into(),
        VectorModifierEffect::PathOffset(_) => return None,
        VectorModifierEffect::TextMask(m) => {
            let amount = e.s01(&m.amount);
            if amount >= 1.0 {
                return None;
            }
            VectorOperation::TextMask(TextMaskOperation {
                amount,
                partial_mode: m.partial_mode,
                direction: m.direction,
            })
        }
    })
}
