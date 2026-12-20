//! Parameter evaluation shared by the native and browser GPU adapters.
use crate::color_effects as ce;
use crate::vector_modifiers::Eval;
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation};
use shrimply_render_core::{
    ChromaKeyParams, ColorizeDuotoneParams, DropShadowParams, EdgeDetectionParams, HalftoneParams,
    KaleidoscopeParams, RadialBlurParams, ScanlinesCrtParams, ThresholdParams, WaveRippleParams,
    ZoomBlurParams,
    effects::{CornerPin, PixelEffect},
};
use shrimply_visual_modifiers::{
    RasterModifierEffect as E, corner_pin::CornerPinModifier, erode_dilate::ErodeDilateOperation,
    gaussian_blur::GaussianBlurChannels, kuwahara::KuwaharaVersion,
};

pub fn pixel_effect(
    effect: &E,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Option<PixelEffect> {
    let mut e = Eval::new(evaluation, expressions);
    Some(match effect {
        E::DropShadow(m) => PixelEffect::DropShadow(DropShadowParams {
            offset: e.resolve(&m.offset),
            radius: e.u(&m.blur_radius, 0.0, 32.0),
            color: e.resolve(&m.color).to_rgba_u32(),
        }),
        E::GlowBloom(m) => PixelEffect::GlowBloom {
            threshold: e.s01(&m.threshold),
            radius: e.u(&m.radius, 0.0, 32.0),
            intensity: e.sc(&m.intensity, 0.0, 5.0),
        },
        E::ChromaKey(m) => PixelEffect::ChromaKey(ChromaKeyParams {
            key: e.resolve(&m.key_color).into(),
            similarity: e.s01(&m.similarity),
            softness: e.s01(&m.softness),
            spill: e.s01(&m.spill_suppression),
        }),
        E::BulgePinch(m) => PixelEffect::BulgePinch {
            center: e.v01(&m.center),
            radius_fraction: e.s01(&m.radius),
            strength: e.sc(&m.strength, -1.0, 1.0),
        },
        E::Twirl(m) => PixelEffect::Twirl {
            center: e.v01(&m.center),
            radius_fraction: e.s01(&m.radius),
            angle: e.rad(&m.angle_degrees),
        },
        E::WaveRipple(m) => PixelEffect::WaveRipple(WaveRippleParams {
            amplitude: e.sc(&m.amplitude, -512.0, 512.0),
            wavelength: e.sc(&m.wavelength, 1.0, 4096.0),
            angle: e.rad(&m.angle_degrees),
            phase: e.resolve(&m.phase),
        }),
        E::DisplacementMap(m) => PixelEffect::DisplacementMap {
            amount: e.sc(&m.amount, -512.0, 512.0),
            scale: e.sc(&m.scale, 1.0, 4096.0),
            phase: e.resolve(&m.phase),
        },
        E::Fisheye(m) => PixelEffect::Fisheye {
            center: e.v01(&m.center),
            intensity: e.sc(&m.intensity, -1.0, 1.0),
        },
        E::LensDistortion(m) => PixelEffect::LensDistortion {
            center: e.v01(&m.center),
            distortion: e.sc(&m.distortion, -2.0, 2.0),
        },
        E::Kaleidoscope(m) => PixelEffect::Kaleidoscope(KaleidoscopeParams {
            center: e.v01(&m.center),
            segments: e.u(&m.segments, 2.0, 64.0),
            rotation: e.rad(&m.rotation_degrees),
        }),
        E::ChannelMixer(m) => {
            PixelEffect::ChannelMixer(ce::channel_mixer(m, e.evaluation, e.expressions))
        }
        E::ColorizeDuotone(m) => {
            let (shadow, highlight) = ce::colorize_duotone(m, e.evaluation, e.expressions);
            PixelEffect::ColorizeDuotone(ColorizeDuotoneParams { shadow, highlight })
        }
        E::Threshold(m) => {
            let (low, high, threshold) = ce::threshold(m, e.evaluation, e.expressions);
            PixelEffect::Threshold(ThresholdParams {
                low,
                high,
                threshold,
            })
        }
        E::EdgeDetection(m) => PixelEffect::EdgeDetection(EdgeDetectionParams {
            edge: e.resolve(&m.edge_color).into(),
            background: e.resolve(&m.background_color).into(),
            amount: e.s01(&m.amount),
        }),
        E::AlphaOutline(m) => PixelEffect::AlphaOutline {
            radius: e.u(&m.width, 0.0, 32.0),
            color: e.resolve(&m.color).to_rgba_u32(),
        },
        E::ErodeDilate(m) => {
            let radius = e.u(&m.radius, 0.0, 100.0);
            match e.resolve(&m.operation) {
                ErodeDilateOperation::Erode => PixelEffect::Erode(radius),
                ErodeDilateOperation::Dilate => PixelEffect::Dilate(radius),
            }
        }
        E::FilmGrain(m) => PixelEffect::FilmGrain {
            amount: e.sc(&m.amount, 0.0, 2.0),
            size: e.sc(&m.size, 1.0, 256.0),
            colored: e.s01(&m.colored),
            seed: e.resolve(&m.seed),
        },
        E::Halftone(m) => PixelEffect::Halftone(HalftoneParams {
            size: e.sc(&m.size, 1.0, 1024.0),
            angle: e.resolve(&m.angle_degrees),
            contrast: e.sc(&m.contrast, 0.0, 10.0),
            mode: e.resolve(&m.mode) as u32,
            channel_offset: e.sc(&m.rgb_distance, 0.0, 1024.0),
            channel_angle_offset: e.resolve(&m.channel_angle_offset),
        }),
        E::Kuwahara(m) => PixelEffect::Kuwahara {
            radius: e.u(&m.radius, 0.0, 32.0),
            generalized: e.resolve(&m.version) == KuwaharaVersion::Generalized,
        },
        E::ScanlinesCrt(m) => PixelEffect::ScanlinesCrt(ScanlinesCrtParams {
            spacing: e.sc(&m.spacing, 1.0, 100.0),
            intensity: e.s01(&m.intensity),
            curvature: e.sc(&m.curvature, 0.0, 2.0),
            mask: e.s01(&m.mask_strength),
        }),
        E::Invert(m) => PixelEffect::Invert(ce::invert(m, e.evaluation, e.expressions)),
        E::ColorCorrection(m) => {
            PixelEffect::ColorCorrection(ce::color_correction(m, e.evaluation, e.expressions))
        }
        E::GaussianBlur(m) => {
            let radius = crate::blur::radius(m, e.evaluation, e.expressions);
            let (blur_rgb, blur_alpha) = match m.channels {
                GaussianBlurChannels::Rgba => (true, true),
                GaussianBlurChannels::Rgb => (true, false),
                GaussianBlurChannels::Alpha => (false, true),
            };
            PixelEffect::GaussianBlur {
                radius_x: radius.x as u32,
                radius_y: radius.y as u32,
                blur_rgb,
                blur_alpha,
            }
        }
        E::Posterize(m) => PixelEffect::Posterize(ce::posterize(m, e.evaluation, e.expressions)),
        E::Mirror(m) => PixelEffect::Mirror {
            horizontal: u32::from(m.horizontal),
            vertical: u32::from(m.vertical),
        },
        E::Vignette(m) => PixelEffect::Vignette {
            amount: e.s01(&m.amount),
            midpoint: e.s01(&m.midpoint),
            softness: e.s01(&m.softness),
        },
        E::PixelateMosaic(m) => PixelEffect::PixelateMosaic {
            block_width: e.u(&m.block_width, 1.0, 512.0),
            block_height: e.u(&m.block_height, 1.0, 512.0),
        },
        E::Sharpen(m) => PixelEffect::Sharpen {
            amount: e.sc(&m.amount, 0.0, 2.0),
            radius: e.u(&m.radius, 0.0, 20.0),
        },
        E::ChromaticAberration(m) => PixelEffect::ChromaticAberration(
            [
                &m.red_offset_x,
                &m.red_offset_y,
                &m.blue_offset_x,
                &m.blue_offset_y,
            ]
            .map(|v| e.sc(v, -4096.0, 4096.0)),
        ),
        E::Emboss(m) => PixelEffect::Emboss {
            direction: e.resolve(&m.direction_degrees),
            depth: e.sc(&m.depth, 0.0, 10.0),
            amount: e.s01(&m.amount),
        },
        E::LumaKey(m) => PixelEffect::LumaKey {
            threshold: e.s01(&m.threshold),
            softness: e.s01(&m.softness),
            invert: m.invert,
        },
        E::DirectionalBlur(m) => PixelEffect::DirectionalBlur {
            radius: e.u(&m.radius, 0.0, 100.0),
            angle: e.rad(&m.angle_degrees),
        },
        E::ZoomBlur(m) => PixelEffect::ZoomBlur(ZoomBlurParams {
            center: e.v01(&m.center),
            strength: e.sc(&m.strength, -1.0, 1.0),
            color_split: e.s01(&m.color_split),
            samples: e.u(&m.samples, 1.0, 128.0),
        }),
        E::RadialBlur(m) => PixelEffect::RadialBlur(RadialBlurParams {
            center: e.v01(&m.center),
            angle: e.sc(&m.angle_degrees, -360.0, 360.0).to_radians(),
            samples: e.u(&m.samples, 1.0, 128.0),
        }),
        _ => return None,
    })
}

pub fn corner_pin(
    effect: &CornerPinModifier,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Result<PixelEffect, String> {
    let mut e = Eval::new(evaluation, expressions);
    let corners = [
        &effect.top_left,
        &effect.top_right,
        &effect.bottom_right,
        &effect.bottom_left,
    ]
    .map(|v| e.v01(v));
    pin_quad(corners, e.s01(&effect.perspective))
}

pub(crate) fn pin_quad(corners: [panko::Vec2; 4], perspective: f32) -> Result<PixelEffect, String> {
    let inverse_homography = if corners == panko_geometry::UNIT_QUAD {
        panko::Mat3::IDENTITY
    } else {
        panko_geometry::corner_pin_inverse(corners)
            .ok_or("corner pin destination must be a non-degenerate convex quadrilateral")?
    };
    Ok(PixelEffect::CornerPin(CornerPin {
        inverse_homography,
        corners,
        perspective,
    }))
}
