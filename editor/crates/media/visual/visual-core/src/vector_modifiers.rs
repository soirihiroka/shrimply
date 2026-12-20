//! Evaluation shared by vector renderers, before their rasterization boundary.
use crate::generated::{TextMaskOperation, VectorOperation};
use ika::gpu::canvas::Operation;
use panko::Vec2;
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve, resolve_transform,
};
use shrimply_property_model::timeline_value::{TimelineValue, TimelineValueType};
use shrimply_visual_modifiers::VectorModifierEffect;

pub(crate) struct Eval<'a, 'b> {
    pub evaluation: &'a VisualEvaluation,
    pub expressions: &'b mut TransformExpressionCache,
}

impl<'a, 'b> Eval<'a, 'b> {
    pub(crate) fn new(
        evaluation: &'a VisualEvaluation,
        expressions: &'b mut TransformExpressionCache,
    ) -> Self {
        Self {
            evaluation,
            expressions,
        }
    }
    pub(crate) fn resolve<T: TimelineValueType>(&mut self, value: &TimelineValue<T>) -> T {
        resolve(value, self.evaluation, self.expressions)
    }
    pub(crate) fn sc(&mut self, value: &TimelineValue<f32>, min: f32, max: f32) -> f32 {
        self.resolve(value).clamp(min, max)
    }
    pub(crate) fn s01(&mut self, value: &TimelineValue<f32>) -> f32 {
        self.sc(value, 0.0, 1.0)
    }
    pub(crate) fn phase(&mut self, speed: &TimelineValue<f32>) -> f32 {
        use num_traits::ToPrimitive;
        self.evaluation
            .expression_time()
            .seconds
            .to_f32()
            .expect("finite clip time")
            * self.resolve(speed)
    }
    pub(crate) fn rad(&mut self, value: &TimelineValue<f32>) -> f32 {
        self.resolve(value).to_radians()
    }
    pub(crate) fn u(&mut self, value: &TimelineValue<f32>, min: f32, max: f32) -> u32 {
        self.sc(value, min, max) as u32
    }
    pub(crate) fn v01(&mut self, value: &TimelineValue<Vec2>) -> Vec2 {
        self.resolve(value).clamp(Vec2::ZERO, Vec2::ONE)
    }
}

pub fn operation(
    effect: &VectorModifierEffect,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Option<VectorOperation> {
    let mut e = Eval::new(evaluation, expressions);
    Some(match effect {
        VectorModifierEffect::Transform(m) => Operation::Transform(
            resolve_transform(&m.transform, e.evaluation, e.expressions).matrix(),
        )
        .into(),
        VectorModifierEffect::Opacity(m) => Operation::Opacity(e.s01(&m.opacity)).into(),
        VectorModifierEffect::Repeat(m) => {
            let step = e.resolve(&m.step);
            let copies_x = e.resolve(&m.copies_x).round().max(1.0) as u32;
            let copies_y = e.resolve(&m.copies_y).round().max(1.0) as u32;
            let axis = panko_geometry::Axis::from(e.resolve(&m.row_offset_axis));
            let row_offset = axis.vector(e.resolve(&m.row_offset), 0.);
            Operation::Repeat {
                copies_x,
                copies_y,
                step,
                row_offset,
            }
            .into()
        }
        VectorModifierEffect::ShakyPath(m) => {
            let amplitude = e.resolve(&m.amplitude).max(0.0);
            if amplitude <= f32::EPSILON {
                return None;
            }
            let step_size = e.resolve(&m.step_size).max(0.1);
            let evolution = e.resolve(&m.evolution);
            let seed = e.resolve(&m.seed).round().clamp(0.0, u32::MAX as f32) as u32;
            VectorOperation::ShakyPath {
                amplitude,
                step_size,
                seed: panko_media::shaky_path_seed(seed, evolution),
            }
        }
        VectorModifierEffect::Hsv(m) => Operation::Hsv {
            hue_turns: e.resolve(&m.hue_degrees) / 360.0,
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
