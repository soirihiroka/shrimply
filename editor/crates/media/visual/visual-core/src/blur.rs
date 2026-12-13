use panko::Vec2;
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation, resolve_vec2};
use shrimply_visual_modifiers::gaussian_blur::GaussianBlurModifier;

pub fn radius(
    modifier: &GaussianBlurModifier,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Vec2 {
    resolve_vec2(&modifier.radius, evaluation, expressions)
        .clamp(Vec2::ZERO, Vec2::splat(100.0))
        .floor()
}
