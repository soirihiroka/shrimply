#[cfg(target_arch = "wasm32")]
mod gpu;
mod uniforms;
#[cfg(target_arch = "wasm32")]
pub use gpu::Generator;
pub use uniforms::{solid, uniforms};

use std::any::Any;

use shrimply_background::{Background, BackgroundGenerator};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation};
use shrimply_property_model::timeline_value::{
    TimelineBase, TimelineBool, TimelineExpressionValue, TimelineValue, TimelineValueType,
    TimelineVisitorMut, VisitTimelines,
};

pub fn resolve(
    source: &Background,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Background {
    let mut output = source.clone();
    let seed = match &mut output.generator {
        BackgroundGenerator::Grid(g) => Some(&mut g.seed),
        BackgroundGenerator::WhiteNoise(g) => Some(&mut g.seed),
        BackgroundGenerator::PerlinNoise(g) => Some(&mut g.seed),
        BackgroundGenerator::CenteredLines(g) => Some(&mut g.seed),
        BackgroundGenerator::Voronoi(g) => Some(&mut g.seed),
        _ => None,
    };
    if let Some(seed) = seed
        && let TimelineBase::Keyframes(keyframes) = &seed.base
    {
        let value = keyframes
            .iter()
            .rev()
            .find(|k| k.time <= evaluation.local_time())
            .map_or_else(|| seed.fallback(), |k| k.value);
        seed.base = TimelineBase::Const(value);
    }

    struct Resolver<'a> {
        evaluation: &'a VisualEvaluation,
        expressions: &'a mut TransformExpressionCache,
    }
    impl<'a> TimelineVisitorMut<'a> for Resolver<'_> {
        fn visit_mut<T: TimelineValueType + 'static>(&mut self, value: &'a mut TimelineValue<T>) {
            fn apply<U: TimelineExpressionValue + 'static>(
                any: &mut dyn Any,
                evaluation: &VisualEvaluation,
                expressions: &mut TransformExpressionCache,
            ) -> bool {
                let Some(v) = any.downcast_mut::<TimelineValue<U>>() else {
                    return false;
                };
                v.base = TimelineBase::Const(shrimply_project_evaluation::resolve(
                    v,
                    evaluation,
                    expressions,
                ));
                v.expression = None;
                true
            }
            let any: &mut dyn Any = value;
            let _ = apply::<f32>(any, self.evaluation, self.expressions)
                || apply::<panko::Vec2>(any, self.evaluation, self.expressions)
                || apply::<panko::Color<u8>>(any, self.evaluation, self.expressions)
                || apply::<u32>(any, self.evaluation, self.expressions)
                || apply::<TimelineBool>(any, self.evaluation, self.expressions);
        }
    }
    output.visit_timelines_mut(&mut Resolver {
        evaluation,
        expressions,
    });
    output
}
