//! Animated color parameters shared by native and Ika layer rendering.
use panko::{Color, ColorCorrectionParams, Mat3};
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve_color, resolve_scalar,
};
use shrimply_visual_modifiers::{
    channel_mixer::ChannelMixerModifier, color_correction::ColorCorrectionModifier,
    colorize_duotone::ColorizeDuotoneModifier, invert::InvertModifier,
    posterize::PosterizeModifier, threshold::ThresholdModifier,
};

pub fn color_correction(
    m: &ColorCorrectionModifier,
    eval: &VisualEvaluation,
    expr: &mut TransformExpressionCache,
) -> ColorCorrectionParams {
    let mut s = |v| resolve_scalar(v, eval, expr);
    ColorCorrectionParams {
        exposure: s(&m.exposure).clamp(-10.0, 10.0),
        gamma: s(&m.gamma).clamp(0.01, 10.0),
        temperature: s(&m.temperature).clamp(-1.0, 1.0),
        tint: s(&m.tint).clamp(-1.0, 1.0),
        brightness: s(&m.brightness).clamp(-1.0, 1.0),
        contrast: s(&m.contrast).clamp(-1.0, 1.0),
        hue_turns: s(&m.hue_degrees) / 360.0,
        saturation: s(&m.saturation).clamp(0.0, 2.0),
        value: s(&m.value).clamp(0.0, 2.0),
    }
}

pub fn posterize(
    m: &PosterizeModifier,
    eval: &VisualEvaluation,
    expr: &mut TransformExpressionCache,
) -> f32 {
    resolve_scalar(&m.levels, eval, expr).clamp(2.0, 256.0)
}

pub fn invert(
    m: &InvertModifier,
    eval: &VisualEvaluation,
    expr: &mut TransformExpressionCache,
) -> f32 {
    resolve_scalar(&m.amount, eval, expr).clamp(0.0, 1.0)
}

pub fn channel_mixer(
    m: &ChannelMixerModifier,
    eval: &VisualEvaluation,
    expr: &mut TransformExpressionCache,
) -> Mat3 {
    let mut s = |v| resolve_scalar(v, eval, expr).clamp(-2.0, 2.0);
    Mat3::from_cols_array(&[
        s(&m.rr),
        s(&m.gr),
        s(&m.br),
        s(&m.rg),
        s(&m.gg),
        s(&m.bg),
        s(&m.rb),
        s(&m.gb),
        s(&m.bb),
    ])
}

pub fn colorize_duotone(
    m: &ColorizeDuotoneModifier,
    eval: &VisualEvaluation,
    expr: &mut TransformExpressionCache,
) -> (Color, Color) {
    (
        resolve_color(&m.shadow_color, eval, expr).into(),
        resolve_color(&m.highlight_color, eval, expr).into(),
    )
}

pub fn threshold(
    m: &ThresholdModifier,
    eval: &VisualEvaluation,
    expr: &mut TransformExpressionCache,
) -> (Color, Color, f32) {
    (
        resolve_color(&m.low_color, eval, expr).into(),
        resolve_color(&m.high_color, eval, expr).into(),
        resolve_scalar(&m.threshold, eval, expr).clamp(0.0, 1.0),
    )
}
