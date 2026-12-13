//! Parameter evaluation shared by the CUDA and Metal modifier adapters.
use panko::Vec2;
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve, resolve_color, resolve_scalar,
    resolve_vec2,
};
use shrimply_property_model::timeline_value::{TimelineExpressionValue, TimelineValue};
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

pub(crate) struct Eval<'a, 'b> {
    pub evaluation: &'a VisualEvaluation,
    pub expressions: &'b mut TransformExpressionCache,
}

impl Eval<'_, '_> {
    pub(crate) fn r<T: TimelineExpressionValue>(&mut self, value: &TimelineValue<T>) -> T {
        resolve(value, self.evaluation, self.expressions)
    }
    pub(crate) fn s(&mut self, value: &TimelineValue<f32>) -> f32 {
        resolve_scalar(value, self.evaluation, self.expressions)
    }
    pub(crate) fn sc(&mut self, value: &TimelineValue<f32>, min: f32, max: f32) -> f32 {
        self.s(value).clamp(min, max)
    }
    pub(crate) fn u(&mut self, value: &TimelineValue<f32>, min: f32, max: f32) -> u32 {
        self.sc(value, min, max) as u32
    }
    pub(crate) fn v(&mut self, value: &TimelineValue<Vec2>) -> Vec2 {
        resolve_vec2(value, self.evaluation, self.expressions)
    }
    pub(crate) fn v01(&mut self, value: &TimelineValue<Vec2>) -> Vec2 {
        self.v(value).clamp(Vec2::ZERO, Vec2::ONE)
    }
    pub(crate) fn c(&mut self, value: &TimelineValue<panko::Color<u8>>) -> panko::Color<u8> {
        resolve_color(value, self.evaluation, self.expressions)
    }
    pub(crate) fn t(&self) -> panko_core::Time {
        self.evaluation.local_time()
    }
}

pub fn pixel_effect(
    effect: &E,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Option<PixelEffect> {
    let mut e = Eval {
        evaluation,
        expressions,
    };
    Some(match effect {
        E::DropShadow(m) => PixelEffect::DropShadow(DropShadowParams {
            offset: e.v(&m.offset),
            radius: e.u(&m.blur_radius, 0.0, 32.0),
            color: e.c(&m.color).to_rgba_u32(),
        }),
        E::GlowBloom(m) => PixelEffect::GlowBloom {
            threshold: e.sc(&m.threshold, 0.0, 1.0),
            radius: e.u(&m.radius, 0.0, 32.0),
            intensity: e.sc(&m.intensity, 0.0, 5.0),
        },
        E::ChromaKey(m) => PixelEffect::ChromaKey(ChromaKeyParams {
            key: e.c(&m.key_color).into(),
            similarity: e.sc(&m.similarity, 0.0, 1.0),
            softness: e.sc(&m.softness, 0.0, 1.0),
            spill: e.sc(&m.spill_suppression, 0.0, 1.0),
        }),
        E::BulgePinch(m) => PixelEffect::BulgePinch {
            center: e.v01(&m.center),
            radius_fraction: e.sc(&m.radius, 0.0, 1.0),
            strength: e.sc(&m.strength, -1.0, 1.0),
        },
        E::Twirl(m) => PixelEffect::Twirl {
            center: e.v01(&m.center),
            radius_fraction: e.sc(&m.radius, 0.0, 1.0),
            angle: e.s(&m.angle_degrees).to_radians(),
        },
        E::WaveRipple(m) => PixelEffect::WaveRipple(WaveRippleParams {
            amplitude: e.sc(&m.amplitude, -512.0, 512.0),
            wavelength: e.sc(&m.wavelength, 1.0, 4096.0),
            angle: e.s(&m.angle_degrees).to_radians(),
            phase: e.s(&m.phase),
        }),
        E::DisplacementMap(m) => PixelEffect::DisplacementMap {
            amount: e.sc(&m.amount, -512.0, 512.0),
            scale: e.sc(&m.scale, 1.0, 4096.0),
            phase: e.s(&m.phase),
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
            rotation: e.s(&m.rotation_degrees).to_radians(),
        }),
        E::ChannelMixer(m) => PixelEffect::ChannelMixer(crate::color_effects::channel_mixer(
            m,
            e.evaluation,
            e.expressions,
        )),
        E::ColorizeDuotone(m) => {
            let (shadow, highlight) =
                crate::color_effects::colorize_duotone(m, e.evaluation, e.expressions);
            PixelEffect::ColorizeDuotone(ColorizeDuotoneParams { shadow, highlight })
        }
        E::Threshold(m) => {
            let (low, high, threshold) =
                crate::color_effects::threshold(m, e.evaluation, e.expressions);
            PixelEffect::Threshold(ThresholdParams {
                low,
                high,
                threshold,
            })
        }
        E::EdgeDetection(m) => PixelEffect::EdgeDetection(EdgeDetectionParams {
            edge: e.c(&m.edge_color).into(),
            background: e.c(&m.background_color).into(),
            amount: e.sc(&m.amount, 0.0, 1.0),
        }),
        E::AlphaOutline(m) => PixelEffect::AlphaOutline {
            radius: e.u(&m.width, 0.0, 32.0),
            color: e.c(&m.color).to_rgba_u32(),
        },
        E::ErodeDilate(m) => {
            let radius = e.u(&m.radius, 0.0, 100.0);
            match m.operation.value_at(e.t()) {
                ErodeDilateOperation::Erode => PixelEffect::Erode(radius),
                ErodeDilateOperation::Dilate => PixelEffect::Dilate(radius),
            }
        }
        E::FilmGrain(m) => PixelEffect::FilmGrain {
            amount: e.sc(&m.amount, 0.0, 2.0),
            size: e.sc(&m.size, 1.0, 256.0),
            colored: e.sc(&m.colored, 0.0, 1.0),
            seed: e.s(&m.seed),
        },
        E::Halftone(m) => PixelEffect::Halftone(HalftoneParams {
            size: e.sc(&m.size, 1.0, 1024.0),
            angle: e.s(&m.angle_degrees),
            contrast: e.sc(&m.contrast, 0.0, 10.0),
            mode: m.mode.value_at(e.t()) as u32,
            channel_offset: e.sc(&m.rgb_distance, 0.0, 1024.0),
            channel_angle_offset: e.s(&m.channel_angle_offset),
        }),
        E::Kuwahara(m) => PixelEffect::Kuwahara {
            radius: e.u(&m.radius, 0.0, 32.0),
            generalized: m.version.value_at(e.t()) == KuwaharaVersion::Generalized,
        },
        E::ScanlinesCrt(m) => PixelEffect::ScanlinesCrt(ScanlinesCrtParams {
            spacing: e.sc(&m.spacing, 1.0, 100.0),
            intensity: e.sc(&m.intensity, 0.0, 1.0),
            curvature: e.sc(&m.curvature, 0.0, 2.0),
            mask: e.sc(&m.mask_strength, 0.0, 1.0),
        }),
        E::Invert(m) => {
            PixelEffect::Invert(crate::color_effects::invert(m, e.evaluation, e.expressions))
        }
        E::ColorCorrection(m) => PixelEffect::ColorCorrection(
            crate::color_effects::color_correction(m, e.evaluation, e.expressions),
        ),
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
        E::Posterize(m) => PixelEffect::Posterize(crate::color_effects::posterize(
            m,
            e.evaluation,
            e.expressions,
        )),
        E::Mirror(m) => PixelEffect::Mirror {
            horizontal: u32::from(m.horizontal),
            vertical: u32::from(m.vertical),
        },
        E::Vignette(m) => PixelEffect::Vignette {
            amount: e.sc(&m.amount, 0.0, 1.0),
            midpoint: e.sc(&m.midpoint, 0.0, 1.0),
            softness: e.sc(&m.softness, 0.0, 1.0),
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
            direction: e.s(&m.direction_degrees),
            depth: e.sc(&m.depth, 0.0, 10.0),
            amount: e.sc(&m.amount, 0.0, 1.0),
        },
        E::LumaKey(m) => PixelEffect::LumaKey {
            threshold: e.sc(&m.threshold, 0.0, 1.0),
            softness: e.sc(&m.softness, 0.0, 1.0),
            invert: m.invert,
        },
        E::DirectionalBlur(m) => PixelEffect::DirectionalBlur {
            radius: e.u(&m.radius, 0.0, 100.0),
            angle: e.s(&m.angle_degrees).to_radians(),
        },
        E::ZoomBlur(m) => PixelEffect::ZoomBlur(ZoomBlurParams {
            center: e.v01(&m.center),
            strength: e.sc(&m.strength, -1.0, 1.0),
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
    let mut e = Eval {
        evaluation,
        expressions,
    };
    let corners = [
        &effect.top_left,
        &effect.top_right,
        &effect.bottom_right,
        &effect.bottom_left,
    ]
    .map(|value| e.v01(value));
    let perspective = e.sc(&effect.perspective, 0.0, 1.0);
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
