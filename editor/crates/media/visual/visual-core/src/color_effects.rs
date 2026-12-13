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
    modifier: &ColorCorrectionModifier,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> ColorCorrectionParams {
    let mut resolve = |value| resolve_scalar(value, evaluation, expressions);
    ColorCorrectionParams {
        exposure: resolve(&modifier.exposure).clamp(-10.0, 10.0),
        gamma: resolve(&modifier.gamma).clamp(0.01, 10.0),
        temperature: resolve(&modifier.temperature).clamp(-1.0, 1.0),
        tint: resolve(&modifier.tint).clamp(-1.0, 1.0),
        brightness: resolve(&modifier.brightness).clamp(-1.0, 1.0),
        contrast: resolve(&modifier.contrast).clamp(-1.0, 1.0),
        hue_turns: resolve(&modifier.hue_degrees) / 360.0,
        saturation: resolve(&modifier.saturation).clamp(0.0, 2.0),
        value: resolve(&modifier.value).clamp(0.0, 2.0),
    }
}

pub fn posterize(
    modifier: &PosterizeModifier,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> f32 {
    resolve_scalar(&modifier.levels, evaluation, expressions).clamp(2.0, 256.0)
}

pub fn invert(
    modifier: &InvertModifier,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> f32 {
    resolve_scalar(&modifier.amount, evaluation, expressions).clamp(0.0, 1.0)
}

pub fn channel_mixer(
    modifier: &ChannelMixerModifier,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Mat3 {
    let mut resolve = |value| resolve_scalar(value, evaluation, expressions).clamp(-2.0, 2.0);
    Mat3::from_cols_array(&[
        resolve(&modifier.rr),
        resolve(&modifier.gr),
        resolve(&modifier.br),
        resolve(&modifier.rg),
        resolve(&modifier.gg),
        resolve(&modifier.bg),
        resolve(&modifier.rb),
        resolve(&modifier.gb),
        resolve(&modifier.bb),
    ])
}

pub fn colorize_duotone(
    modifier: &ColorizeDuotoneModifier,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> (Color, Color) {
    (
        resolve_color(&modifier.shadow_color, evaluation, expressions).into(),
        resolve_color(&modifier.highlight_color, evaluation, expressions).into(),
    )
}

pub fn threshold(
    modifier: &ThresholdModifier,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> (Color, Color, f32) {
    (
        resolve_color(&modifier.low_color, evaluation, expressions).into(),
        resolve_color(&modifier.high_color, evaluation, expressions).into(),
        resolve_scalar(&modifier.threshold, evaluation, expressions).clamp(0.0, 1.0),
    )
}
