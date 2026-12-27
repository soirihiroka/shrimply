//! Animated color parameters shared by native and Ika layer rendering.
use crate::vector_modifiers::Eval;
use panko::{Color, ColorCorrectionParams, Mat3};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation};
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
    let mut e = Eval::new(eval, expr);
    ColorCorrectionParams {
        exposure: e.sc(&m.exposure, -10.0, 10.0),
        gamma: e.sc(&m.gamma, 0.01, 10.0),
        temperature: e.sc(&m.temperature, -1.0, 1.0),
        tint: e.sc(&m.tint, -1.0, 1.0),
        brightness: e.sc(&m.brightness, -1.0, 1.0),
        contrast: e.sc(&m.contrast, -1.0, 1.0),
        hue_turns: e.resolve(&m.hue_degrees) / 360.0,
        saturation: e.sc(&m.saturation, 0.0, 2.0),
        value: e.sc(&m.value, 0.0, 2.0),
    }
}

pub fn posterize(
    m: &PosterizeModifier,
    eval: &VisualEvaluation,
    expr: &mut TransformExpressionCache,
) -> f32 {
    Eval::new(eval, expr).sc(&m.levels, 2.0, 256.0)
}

pub fn invert(
    m: &InvertModifier,
    eval: &VisualEvaluation,
    expr: &mut TransformExpressionCache,
) -> f32 {
    Eval::new(eval, expr).s01(&m.amount)
}

pub fn channel_mixer(
    m: &ChannelMixerModifier,
    eval: &VisualEvaluation,
    expr: &mut TransformExpressionCache,
) -> Mat3 {
    let mut e = Eval::new(eval, expr);
    Mat3::from_cols_array(
        &[
            &m.rr, &m.gr, &m.br, &m.rg, &m.gg, &m.bg, &m.rb, &m.gb, &m.bb,
        ]
        .map(|v| e.sc(v, -2.0, 2.0)),
    )
}

pub fn colorize_duotone(
    m: &ColorizeDuotoneModifier,
    eval: &VisualEvaluation,
    expr: &mut TransformExpressionCache,
) -> (Color, Color) {
    let mut e = Eval::new(eval, expr);
    (
        e.resolve(&m.shadow_color).into(),
        e.resolve(&m.highlight_color).into(),
    )
}

pub fn threshold(
    m: &ThresholdModifier,
    eval: &VisualEvaluation,
    expr: &mut TransformExpressionCache,
) -> (Color, Color, f32) {
    let mut e = Eval::new(eval, expr);
    (
        e.resolve(&m.low_color).into(),
        e.resolve(&m.high_color).into(),
        e.s01(&m.threshold),
    )
}
