#[cfg(target_arch = "wasm32")]
mod gpu;
mod uniforms;
#[cfg(target_arch = "wasm32")]
pub use gpu::Generator;
pub use uniforms::{solid, uniforms};

use shrimply_background::{Background, BackgroundGenerator};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation};
use shrimply_property_model::timeline_value::{
    TimelineBase, TimelineValue, TimelineValueType, TimelineVisitorMut, VisitTimelines,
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
            if value.expression.is_some() || matches!(value.base, TimelineBase::Keyframes(_)) {
                value.base = TimelineBase::Const(shrimply_project_evaluation::resolve(
                    value,
                    self.evaluation,
                    self.expressions,
                ));
                value.expression = None;
            }
        }
    }
    output.visit_timelines_mut(&mut Resolver {
        evaluation,
        expressions,
    });
    output
}
