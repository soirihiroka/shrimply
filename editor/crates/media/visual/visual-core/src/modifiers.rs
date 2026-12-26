//! Parameter evaluation shared by the native and browser GPU adapters.
use crate::color_effects as ce;
use crate::generated::VectorOperation;

use crate::vector_modifiers::Eval;
use shrimply_project_document::project::{CanvasSize, VideoItem};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation};
use shrimply_render_core::{
    ChromaKeyParams, ColorizeDuotoneParams, DropShadowParams, EdgeDetectionParams, HalftoneParams,
    KaleidoscopeParams, RadialBlurParams, ScanlinesCrtParams, ThresholdParams, WaveRippleParams,
    ZoomBlurParams,
    effects::{CornerPin, PixelEffect},
};
use shrimply_visual_modifiers::rasterize::RasterizeModifier;
use shrimply_visual_modifiers::{ModifierEffect, SharedEffect, VisualKind};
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
            halation_tint: None,
            threshold: e.s01(&m.threshold),
            radius: e.u(&m.radius, 0.0, 32.0),
            intensity: e.sc(&m.intensity, 0.0, 5.0),
        },
        E::Glitch(m) => PixelEffect::Glitch {
            strength: e.s01(&m.strength),
            color_split: e.s01(&m.color_split),
            blocks: e.s01(&m.blocks),
            seed: e
                .u(&m.seed, 0.0, u32::MAX as f32)
                .wrapping_add(e.phase(&m.speed).floor() as u32),
        },
        E::TurbulentDisplacement(m) => PixelEffect::TurbulentDisplacement {
            amount: e.sc(&m.amount, -1024.0, 1024.0),
            scale: e.sc(&m.scale, 1.0, 4096.0),
            detail: e.u(&m.detail, 1.0, 8.0),
            evolution: e.resolve(&m.evolution) + e.phase(&m.speed),
            seed: e.u(&m.seed, 0.0, u32::MAX as f32),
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
        E::Dots(m) => PixelEffect::Dots {
            size: e.sc(&m.size, 1.0, 512.0),
            background: e.resolve(&m.background_color).to_rgba_u32(),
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
        E::LensFlare(m) => PixelEffect::LensFlare {
            center: e.v01(&m.center),
            scale: e.sc(&m.scale, 0.0, 4.0),
            intensity: e.sc(&m.intensity, 0.0, 5.0),
            ghosts: e.s01(&m.ghosts),
            tint: e.resolve(&m.tint).to_rgba_u32(),
        },
        E::AnamorphicStreaks(m) => PixelEffect::Diffraction {
            threshold: e.s01(&m.threshold),
            radius: e.sc(&m.radius, 0.0, 256.0),
            angle: e.rad(&m.angle_degrees),
            axes: 1,
            intensity: e.sc(&m.intensity, 0.0, 5.0),
            tint: e.resolve(&m.tint).to_rgba_u32(),
        },
        E::Starburst(m) => PixelEffect::Diffraction {
            threshold: e.s01(&m.threshold),
            radius: e.sc(&m.radius, 0.0, 96.0),
            angle: e.rad(&m.angle_degrees),
            axes: e.u(&m.axes, 2.0, 8.0),
            intensity: e.sc(&m.intensity, 0.0, 5.0),
            tint: e.resolve(&m.tint).to_rgba_u32(),
        },
        E::Halation(m) => PixelEffect::GlowBloom {
            threshold: e.s01(&m.threshold),
            radius: e.u(&m.radius, 0.0, 64.0),
            intensity: e.sc(&m.intensity, 0.0, 5.0),
            halation_tint: Some(e.resolve(&m.tint).to_rgba_u32()),
        },
        E::LightRays(m) => PixelEffect::LightRays {
            center: e.v01(&m.center),
            threshold: e.s01(&m.threshold),
            distance: e.s01(&m.distance),
            intensity: e.sc(&m.intensity, 0.0, 5.0),
            samples: e.u(&m.samples, 2.0, 256.0),
            tint: e.resolve(&m.tint).to_rgba_u32(),
        },
        E::LightLeaks(m) => PixelEffect::LightLeaks {
            center: e.v01(&m.center),
            scale: e.sc(&m.scale, 0.0, 4.0),
            angle: e.rad(&m.angle_degrees),
            phase: e.phase(&m.speed) + e.rad(&m.phase),
            intensity: e.sc(&m.intensity, 0.0, 5.0),
            tint: e.resolve(&m.tint).to_rgba_u32(),
        },
        E::LightSweep(m) => PixelEffect::LightSweep {
            center: e.v01(&m.center),
            width: e.sc(&m.width, 0.0, 2048.0),
            angle: e.rad(&m.angle_degrees),
            intensity: e.sc(&m.intensity, 0.0, 5.0),
            tint: e.resolve(&m.tint).to_rgba_u32(),
        },
        E::BokehBlur(m) => PixelEffect::ApertureBlur {
            radius: e.sc(&m.radius, 0.0, 100.0),
            blades: e.u(&m.blades, 3.0, 16.0),
            roundness: e.s01(&m.roundness),
            angle: e.rad(&m.rotation),
            gain: e.sc(&m.gain, 0.0, 10.0),
            samples: e.u(&m.samples, 8.0, 256.0),
            focus: None,
        },
        E::TiltShift(m) => PixelEffect::ApertureBlur {
            radius: e.sc(&m.radius, 0.0, 100.0),
            blades: 6,
            roundness: 1.0,
            angle: e.rad(&m.angle_degrees),
            gain: e.sc(&m.gain, 0.0, 10.0),
            samples: e.u(&m.samples, 8.0, 256.0),
            focus: Some(shrimply_render_core::effects::FocusBand {
                center: e.v01(&m.center),
                width: e.s01(&m.band_width),
                feather: e.s01(&m.feather),
            }),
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

/// One ordered stack for native and browser rendering. Only the first explicit
/// rasterization of a native vector changes the source's drawing resolution.
#[derive(Default)]
pub struct Plan<'a> {
    paths: Vec<usize>,
    pub pixels: Vec<usize>,
    pub rasterize: Option<&'a RasterizeModifier>,
}

pub fn plan(item: &VideoItem) -> Result<Plan<'_>, String> {
    use shrimply_project_document::project::VideoItemContent;
    let mut plan = Plan::default();
    item.visit_modifier_stages(&item.modifiers, |index, before, after| {
        let effect = &item.modifiers[index].effect;
        match effect {
            ModifierEffect::Inochi2D(_)
            | ModifierEffect::Vectorize(_)
            | ModifierEffect::Scene3d(_) => {}
            // Native paths can be drawn directly into the requested grid.
            // Browser layers and Ebi are already drawn to an existing target.
            ModifierEffect::Rasterize(r)
                if before == VisualKind::Vector
                    && !cfg!(target_arch = "wasm32")
                    && !matches!(item.content, VideoItemContent::Ebi(_)) =>
            {
                plan.rasterize = Some(r)
            }
            _ if after == VisualKind::Vector => plan.paths.push(index),
            _ => plan.pixels.push(index),
        }
    })?;
    Ok(plan)
}

impl Plan<'_> {
    pub fn vector_operations(
        &self,
        item: &VideoItem,
        evaluation: &VisualEvaluation,
        expressions: &mut TransformExpressionCache,
    ) -> Result<Vec<VectorOperation>, String> {
        let mut operations = Vec::with_capacity(self.paths.len() + 1);
        for &index in &self.paths {
            let modifier = &item.modifiers[index];
            if modifier.alpha_mask.as_ref().is_some_and(|m| m.enabled) {
                return Err("A path modifier cannot use a pixel mask".into());
            }
            if let Some(effect) = modifier.effect.shared() {
                use ika::gpu::canvas::Operation;
                operations.push(
                    match Eval::new(evaluation, expressions).shared(effect) {
                        Resolved::Transform(t) => Operation::Transform(t.matrix),
                        Resolved::Opacity(a) => Operation::Opacity(a),
                    }
                    .into(),
                );
            } else if let ModifierEffect::Vector(effect) = &modifier.effect {
                operations.extend(crate::vector_modifiers::operation(
                    effect,
                    evaluation,
                    expressions,
                ));
            }
        }
        Ok(operations)
    }
}

pub fn sample_grid(
    effect: &RasterizeModifier,
    native: CanvasSize,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> CanvasSize {
    let s = shrimply_project_evaluation::resolve(effect.size(), evaluation, expressions);
    let [width, height] = math::sample_grid(s, [native.width, native.height]);
    CanvasSize { width, height }
}

pub(crate) enum Resolved {
    Transform(panko_geometry::ComposedTransform2D),
    Opacity(f32),
}

impl Eval<'_, '_> {
    pub(crate) fn shared(&mut self, effect: SharedEffect<'_>) -> Resolved {
        match effect {
            SharedEffect::Transform(m) => Resolved::Transform(
                shrimply_project_evaluation::resolve_transform(
                    &m.transform,
                    self.evaluation,
                    self.expressions,
                )
                .composed(),
            ),
            SharedEffect::Opacity(m) => Resolved::Opacity(self.s01(&m.opacity)),
        }
    }
}

pub mod math {
    use shrimply_project_document::project::MAX_CANVAS_DIMENSION;
    pub fn pixel_aspect(size: [u32; 2], samples: panko::Vec2, scale: panko::Vec2) -> Option<f32> {
        let grid = sample_grid(samples, size);
        let pitch = scale.abs() * sample_transform(size, grid).transform_vector2(panko::Vec2::ONE);
        let ratio = pitch.x / pitch.y;
        (ratio.is_finite() && ratio > 0.).then_some(ratio)
    }

    pub fn aspect_scale(
        mut scale: panko::Vec2,
        current: f32,
        ratio: f32,
    ) -> Result<panko::Vec2, String> {
        scale.x *= ratio / current;
        if !scale.is_finite() || scale.x == 0. || ratio <= 0. {
            return Err("Pixel aspect ratio must be finite and positive".into());
        }
        Ok(scale)
    }

    pub fn sample_transform(input: [u32; 2], output: [u32; 2]) -> panko::Mat3 {
        let size = |s: [u32; 2]| panko::Vec2::from_array(s.map(|v| v as f32));
        panko::Mat3::from_scale(size(input) / size(output))
    }

    pub fn sample_grid(s: panko::Vec2, native: [u32; 2]) -> [u32; 2] {
        std::array::from_fn(|axis| {
            if s[axis] > 0. {
                s[axis].round().clamp(1., MAX_CANVAS_DIMENSION as f32) as u32
            } else {
                native[axis]
            }
        })
    }
}
