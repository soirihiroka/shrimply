use std::collections::BTreeSet;
use std::path::Path;

use panko::{Mat3, Vec2};
use panko_core::Fraction;
use panko_geometry::Rect;
use shrimply_audio_modifiers::{
    AudioModifierEffect, CompressorModifier, EchoModifier, EqualizerModifier, FilterMode,
    FilterModifier, GainModifier, LimiterModifier, LoudnessNormalizeModifier, NoiseGateModifier,
    PanModifier, PitchModifier, TremoloModifier,
};
use shrimply_media_import::interchange::{
    apply_audio_fade, apply_video_fade, interchange_path, math as ic_math, push_audio_modifier,
    push_raster_modifier, xml,
};
use shrimply_project_document::{
    AlphaMaskShape, AudioItem, CanvasSize, Interpolation, LayerBlendMode, Time, TransitionSide,
    VideoItem, VisualAlphaMask,
};
use shrimply_property_model::timeline_value::{
    TimelineCurveKeyframe, TimelineValue, TimelineValueType,
};
use shrimply_visual_modifiers::{
    RasterModifierEffect,
    chroma_key::ChromaKeyModifier,
    chromatic_aberration::ChromaticAberrationModifier,
    color_correction::ColorCorrectionModifier,
    color_grading::{ColorGradingModifier, LutModifier},
    colorize_duotone::ColorizeDuotoneModifier,
    crop::{CropEdges, CropModifier},
    directional_blur::DirectionalBlurModifier,
    dithering::DitheringModifier,
    edge_detection::EdgeDetectionModifier,
    emboss::EmbossModifier,
    film_grain::FilmGrainModifier,
    gaussian_blur::{GaussianBlurChannels, GaussianBlurModifier},
    glitch::GlitchModifier,
    glow_bloom::GlowBloomModifier,
    invert::InvertModifier,
    kaleidoscope::KaleidoscopeModifier,
    lens_distortion::LensDistortionModifier,
    luma_key::LumaKeyModifier,
    mirror::MirrorModifier,
    pixelate_mosaic::PixelateMosaicModifier,
    posterize::PosterizeModifier,
    sharpen::SharpenModifier,
    threshold::ThresholdModifier,
    vignette::VignetteModifier,
};

use super::{Converter, Element, ImportError, MltNode, invalid, math, parse_mlt_color};

const ALPHA_SPOT_SHAPE_COUNT: u32 = 4;
const ALPHA_SPOT_RECTANGLE: u32 = 0;
const ALPHA_SPOT_ELLIPSE: u32 = 1;
const ALPHA_SPOT_SIZE_SCALE: f32 = 2.0;
const ALPHA_SPOT_OPERATION_COUNT: u32 = 5;
const ALPHA_SPOT_WRITE_ON_CLEAR: u32 = 0;
const ALPHA_SPOT_MINIMUM: u32 = 2;
const ALPHA_SPOT_SUBTRACT: u32 = 4;

const MASKABLE_VISUAL_EFFECTS: &[&str] = &[
    "qtcrop",
    "avfilter.gblur",
    "avfilter.dblur",
    "frei0r.boxblur",
    "box_blur",
    "boxblur",
    "chroma",
    "frei0r.lumakey",
    "lumakey",
    "frei0r.saturat0r",
    "frei0r.hueshift0r",
    "frei0r.brightness",
    "brightness",
    "frei0r.contrast0r",
    "avfilter.eq",
    "lift_gamma_gain",
    "frei0r.colgate",
    "avfilter.lut3d",
    "invert",
    "frei0r.invert0r",
    "avfilter.negate",
    "avfilter.hflip",
    "avfilter.vflip",
    "frei0r.flippo",
    "mirror",
    "frei0r.pixeliz0r",
    "frei0r.vignette",
    "vignette",
    "frei0r.sharpness",
    "avfilter.unsharp",
    "frei0r.tint0r",
    "frei0r.posterize",
    "frei0r.threshold0r",
    "frei0r.glow",
    "frei0r.emboss",
    "frei0r.sobel",
    "frei0r.edgeglow",
    "frei0r.kaleid0sc0pe",
    "frei0r.defish0r",
    "avfilter.lenscorrection",
    "frei0r.rgbshift0r",
    "frei0r.rgbsplit0r",
    "frei0r.glitch0r",
    "avfilter.noise",
    "grain",
    "frei0r.dither",
];

type CropAnimation = [Vec<math::Keyframe<f32>>; 4];

#[derive(Clone, Copy)]
struct EffectContext {
    entry_in: i64,
    fps: Fraction,
    canvas_size: CanvasSize,
}

impl EffectContext {
    fn frame_time(self, frame: i64) -> Time {
        math::time(frame - self.entry_in, self.fps)
    }

    fn keyframes<T, U>(
        self,
        keyframes: Vec<math::Keyframe<T>>,
        map: impl Fn(T) -> U,
    ) -> TimelineValue<U>
    where
        U: TimelineValueType<Keyframe = TimelineCurveKeyframe<U>>,
    {
        ic_math::timeline_value(
            keyframes
                .into_iter()
                .map(|kf| (self.frame_time(kf.frame), map(kf.value), kf.interpolation))
                .collect(),
        )
    }

    fn scalar(
        self,
        filter: Element<'_>,
        property: &str,
        default: &str,
        map: impl Fn(f32) -> f32,
    ) -> Result<TimelineValue<f32>, ImportError> {
        let kfs = math::scalar_animation(filter.property(property).unwrap_or(default), self.fps)
            .map_err(invalid)?;
        Ok(self.keyframes(kfs, map))
    }

    fn vec2_pair(
        self,
        first: &str,
        second: &str,
        map: impl Fn(Vec2) -> Vec2,
    ) -> Result<TimelineValue<Vec2>, ImportError> {
        Ok(self.keyframes(
            math::scalar_pair_animation(first, second, self.fps).map_err(invalid)?,
            map,
        ))
    }

    fn vec2(
        self,
        filter: Element<'_>,
        px: &str,
        dx: &str,
        py: &str,
        dy: &str,
        map: impl Fn(Vec2) -> Vec2,
    ) -> Result<TimelineValue<Vec2>, ImportError> {
        self.vec2_pair(
            filter.property(px).unwrap_or(dx),
            filter.property(py).unwrap_or(dy),
            map,
        )
    }

    fn crop_modifier(self, crop: CropAnimation) -> RasterModifierEffect {
        let [top, right, bottom, left] = crop.map(|v| self.keyframes(v, |x| x));
        RasterModifierEffect::Crop(CropModifier::Percentage(CropEdges {
            top,
            right,
            bottom,
            left,
        }))
    }
}

struct QtblendGeometry {
    rects: Vec<math::Keyframe<math::RectValue>>,
    rotations: Vec<math::Keyframe<f32>>,
    rotation_anchors: Vec<math::Keyframe<Vec2>>,
    distort: bool,
}

impl QtblendGeometry {
    fn extend_frames(&self, frames: &mut BTreeSet<i64>) {
        frames.extend(self.rects.iter().map(|kf| kf.frame));
        frames.extend(self.rotations.iter().map(|kf| kf.frame));
        frames.extend(self.rotation_anchors.iter().map(|kf| kf.frame));
    }

    fn exact_interpolation(&self, frame: i64) -> Option<Interpolation> {
        math::exact_interpolation(&self.rects, frame)
            .or_else(|| math::exact_interpolation(&self.rotations, frame))
            .or_else(|| math::exact_interpolation(&self.rotation_anchors, frame))
    }
}

#[derive(Clone, Copy)]
struct SourceGeometry {
    size: Vec2,
    oriented_size: Vec2,
    anchor: Vec2,
    orientation: Mat3,
    rotation_degrees: f32,
}

impl Converter<'_> {
    fn effect_context(&self, entry_in: i64) -> EffectContext {
        EffectContext {
            entry_in,
            fps: self.fps,
            canvas_size: self.canvas_size,
        }
    }

    pub(super) fn track_gain_db(&self, tractor: Element<'_>) -> f32 {
        let mut db = 0.0_f32;
        for filter in
            xml::children(tractor, "filter").filter(|f| f.property("disable") != Some("1"))
        {
            match filter_id(filter) {
                "gain" => {
                    if let Some(gain) = filter
                        .property("gain")
                        .and_then(|v| v.parse::<f32>().ok())
                        .filter(|v| v.is_finite() && *v > 0.0)
                    {
                        db += ic_math::gain_db(gain);
                    }
                }
                "volume" => {
                    if let Ok(Some(level)) = constant_scalar_animation(
                        filter.property("level").unwrap_or("0=0"),
                        self.fps,
                    ) {
                        db += level;
                    }
                }
                _ => {}
            }
        }
        db.clamp(-60.0, 36.0)
    }

    pub(super) fn apply_visual_effects(
        &mut self,
        entry: Element<'_>,
        entry_in: i64,
        item: &mut VideoItem,
    ) -> Result<(), ImportError> {
        let ctx = self.effect_context(entry_in);
        let mut imported_crop = self.apply_qtblend(entry, ctx, item)?;
        let (mut inside_mask, mut active_mask) = (false, None);
        let filters: Vec<_> = xml::children(entry, "filter")
            .filter(|f| f.property("disable") != Some("1"))
            .collect();
        for (index, &filter) in filters.iter().enumerate() {
            let id = filter_id(filter);
            if id.starts_with("mask_start") {
                active_mask =
                    self.resolve_mask_group(filter, &filters[index + 1..], inside_mask, ctx)?;
                inside_mask = true;
                continue;
            }
            if id == "mask_apply" {
                inside_mask = false;
                active_mask = None;
                continue;
            }
            if (inside_mask && active_mask.is_none()) || id == "qtblend" {
                continue;
            }
            let modifier_start = item.modifiers.len();
            match id {
                "fade_from_black" => {
                    if let Some(dur) = filter_duration(filter, item.start, item.end, self.fps) {
                        apply_video_fade(item, TransitionSide::Intro, dur, self.canvas_size);
                    }
                }
                "fade_to_black" => {
                    if let Some(dur) = filter_duration(filter, item.start, item.end, self.fps) {
                        apply_video_fade(item, TransitionSide::Outro, dur, self.canvas_size);
                    }
                }
                "qtcrop" => {
                    let mut masked = None;
                    let slot = if active_mask.is_some() {
                        &mut masked
                    } else {
                        &mut imported_crop
                    };
                    self.apply_crop(filter, entry, ctx, item, slot)?;
                }
                "avfilter.gblur" => self.apply_blur(filter, ctx, item)?,
                "frei0r.boxblur" | "box_blur" | "boxblur" => {
                    let radius = if id == "frei0r.boxblur" {
                        ctx.scalar(filter, "blur", "0=0.05", |v| (v * 50.0).clamp(0.0, 100.0))?
                    } else {
                        ctx.scalar(filter, "hradius", "0=5", |v| v.clamp(0.0, 100.0))?
                    };
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::GaussianBlur(GaussianBlurModifier {
                            radius: scalar_to_vec2(&radius),
                            channels: GaussianBlurChannels::Rgba,
                        }),
                    );
                    self.warn("Kdenlive box blur was approximated with Shrimply Gaussian blur.");
                }
                "avfilter.dblur" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::DirectionalBlur(DirectionalBlurModifier {
                            angle_degrees: ctx.scalar(filter, "av.angle", "0=45", |v| v)?,
                            radius: ctx
                                .scalar(filter, "av.radius", "0=5", |v| v.clamp(0.0, 100.0))?,
                        }),
                    );
                }
                "chroma" => self.apply_chroma(filter, ctx, item)?,
                "frei0r.lumakey" | "lumakey" => {
                    let threshold = ctx.scalar(filter, "threshold", "0=0.5", |v| {
                        if v > 1.0 {
                            (v / 255.0).clamp(0.0, 1.0)
                        } else {
                            v.clamp(0.0, 1.0)
                        }
                    })?;
                    let softness = ctx.scalar(filter, "slope", "0=0.1", |v| {
                        if v > 1.0 {
                            (v / 255.0).clamp(0.0, 1.0)
                        } else {
                            v.clamp(0.0, 1.0)
                        }
                    })?;
                    let invert = filter.property("prelevel").is_some_and(|v| v != "0");
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::LumaKey(LumaKeyModifier {
                            threshold,
                            softness,
                            invert,
                        }),
                    );
                }
                "frei0r.saturat0r" => push_color_correction(
                    item,
                    ColorCorrectionModifier {
                        saturation: ctx.scalar(filter, "Saturation", "0=0.125", |v| v * 8.0)?,
                        ..Default::default()
                    },
                ),
                "frei0r.hueshift0r" => push_color_correction(
                    item,
                    ColorCorrectionModifier {
                        hue_degrees: ctx.scalar(filter, "Hue", "0=0", |v| v * 360.0)?,
                        ..Default::default()
                    },
                ),
                "frei0r.brightness" => push_color_correction(
                    item,
                    ColorCorrectionModifier {
                        brightness: ctx.scalar(filter, "Brightness", "0=0.5", |v| {
                            ((v - 0.5) * 2.0).clamp(-1.0, 1.0)
                        })?,
                        ..Default::default()
                    },
                ),
                "brightness" => push_color_correction(
                    item,
                    ColorCorrectionModifier {
                        value: ctx.scalar(filter, "level", "0=1", |v| v.clamp(0.0, 2.0))?,
                        ..Default::default()
                    },
                ),
                "frei0r.contrast0r" => push_color_correction(
                    item,
                    ColorCorrectionModifier {
                        contrast: ctx.scalar(filter, "Contrast", "0=0.5", |v| {
                            ((v - 0.5) * 2.0).clamp(-1.0, 1.0)
                        })?,
                        ..Default::default()
                    },
                ),
                "avfilter.eq" => push_color_correction(
                    item,
                    ColorCorrectionModifier {
                        brightness: ctx
                            .scalar(filter, "av.brightness", "0=0", |v| v.clamp(-1.0, 1.0))?,
                        contrast: ctx
                            .scalar(filter, "av.contrast", "0=1", |v| (v - 1.0).clamp(-1.0, 1.0))?,
                        saturation: ctx
                            .scalar(filter, "av.saturation", "0=1", |v| v.clamp(0.0, 2.0))?,
                        gamma: ctx.scalar(filter, "av.gamma", "0=1", |v| v.clamp(0.01, 10.0))?,
                        ..Default::default()
                    },
                ),
                "lift_gamma_gain" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::ColorGrading(Box::new(ColorGradingModifier {
                            lift: [
                                ctx.scalar(filter, "lift_r", "0=0", |v| v.clamp(-1.0, 1.0))?,
                                ctx.scalar(filter, "lift_g", "0=0", |v| v.clamp(-1.0, 1.0))?,
                                ctx.scalar(filter, "lift_b", "0=0", |v| v.clamp(-1.0, 1.0))?,
                            ],
                            gamma: [
                                ctx.scalar(filter, "gamma_r", "0=1", |v| v.clamp(0.1, 4.0))?,
                                ctx.scalar(filter, "gamma_g", "0=1", |v| v.clamp(0.1, 4.0))?,
                                ctx.scalar(filter, "gamma_b", "0=1", |v| v.clamp(0.1, 4.0))?,
                            ],
                            gain: [
                                ctx.scalar(filter, "gain_r", "0=1", |v| v.clamp(0.0, 4.0))?,
                                ctx.scalar(filter, "gain_g", "0=1", |v| v.clamp(0.0, 4.0))?,
                                ctx.scalar(filter, "gain_b", "0=1", |v| v.clamp(0.0, 4.0))?,
                            ],
                            ..Default::default()
                        })),
                    );
                }
                "frei0r.colgate" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::ColorGrading(Box::new(ColorGradingModifier {
                            kelvin: ctx.scalar(filter, "Color Temperature", "0=6500", |v| {
                                let k = if v <= 1.0 { v * 15000.0 } else { v };
                                k.clamp(1000.0, 15000.0)
                            })?,
                            ..Default::default()
                        })),
                    );
                }
                "avfilter.lut3d" => {
                    if let Some(file) = filter.property("av.file").filter(|s| !s.is_empty()) {
                        let lut_path = interchange_path(&self.root_dir, file)
                            .unwrap_or_else(|_| Path::new(file).to_path_buf())
                            .to_string_lossy()
                            .into_owned();
                        push_raster_modifier(
                            item,
                            RasterModifierEffect::Lut(LutModifier {
                                lut_path,
                                ..Default::default()
                            }),
                        );
                    }
                }
                "invert" | "frei0r.invert0r" | "avfilter.negate" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Invert(InvertModifier::default()),
                    );
                }
                "avfilter.hflip" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Mirror(MirrorModifier {
                            horizontal: true,
                            vertical: false,
                        }),
                    );
                }
                "avfilter.vflip" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Mirror(MirrorModifier {
                            horizontal: false,
                            vertical: true,
                        }),
                    );
                }
                "frei0r.flippo" => {
                    let horizontal = filter.property("X axis").is_some_and(|v| v != "0");
                    let vertical = filter.property("Y axis").is_some_and(|v| v != "0");
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Mirror(MirrorModifier {
                            horizontal,
                            vertical,
                        }),
                    );
                }
                "mirror" => {
                    let mode = filter.property("mirror").unwrap_or("horizontal");
                    let horizontal = matches!(mode, "horizontal" | "flop" | "xflip");
                    let vertical = matches!(mode, "vertical" | "flip" | "yflip");
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Mirror(MirrorModifier {
                            horizontal: horizontal || !vertical,
                            vertical,
                        }),
                    );
                }
                "frei0r.pixeliz0r" => {
                    let w = self.canvas_size.width.max(1) as f32;
                    let h = self.canvas_size.height.max(1) as f32;
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::PixelateMosaic(PixelateMosaicModifier {
                            block_width: ctx.scalar(filter, "Block Size X", "0=0.05", |v| {
                                (v * w).clamp(1.0, 512.0)
                            })?,
                            block_height: ctx.scalar(filter, "Block Size Y", "0=0.05", |v| {
                                (v * h).clamp(1.0, 512.0)
                            })?,
                        }),
                    );
                }
                "frei0r.vignette" | "vignette" => {
                    let (midpoint, softness, amount) = if id == "frei0r.vignette" {
                        (
                            ctx.scalar(filter, "clearCenter", "0=0.5", |v| v.clamp(0.0, 1.0))?,
                            ctx.scalar(filter, "soft", "0=0.5", |v| v.clamp(0.0, 1.0))?,
                            TimelineValue::new_const(0.6),
                        )
                    } else {
                        (
                            ctx.scalar(filter, "radius", "0=0.5", |v| v.clamp(0.0, 1.0))?,
                            ctx.scalar(filter, "smooth", "0=0.5", |v| v.clamp(0.0, 1.0))?,
                            ctx.scalar(filter, "opacity", "0=0.5", |v| v.clamp(0.0, 1.0))?,
                        )
                    };
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Vignette(VignetteModifier {
                            amount,
                            midpoint,
                            softness,
                        }),
                    );
                }
                "frei0r.sharpness" | "avfilter.unsharp" => {
                    let (amount, radius) = if id == "frei0r.sharpness" {
                        (
                            ctx.scalar(filter, "Amount", "0=0.3", |v| (v * 2.0).clamp(0.0, 2.0))?,
                            ctx.scalar(filter, "Size", "0=0.2", |v| (v * 10.0).clamp(0.5, 20.0))?,
                        )
                    } else {
                        (
                            ctx.scalar(filter, "av.la", "0=1", |v| v.clamp(0.0, 2.0))?,
                            ctx.scalar(filter, "av.lx", "0=5", |v| (v * 0.5).clamp(0.5, 20.0))?,
                        )
                    };
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Sharpen(SharpenModifier { amount, radius }),
                    );
                }
                "frei0r.tint0r" => {
                    let shadow_color = filter
                        .property("Map black to")
                        .and_then(|s| parse_mlt_color(s).ok())
                        .unwrap_or(shrimply_project_document::Color::<u8>::BLACK);
                    let highlight_color = filter
                        .property("Map white to")
                        .and_then(|s| parse_mlt_color(s).ok())
                        .unwrap_or(shrimply_project_document::Color::<u8>::WHITE);
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::ColorizeDuotone(ColorizeDuotoneModifier {
                            shadow_color: TimelineValue::new_const(shadow_color),
                            highlight_color: TimelineValue::new_const(highlight_color),
                        }),
                    );
                }
                "frei0r.posterize" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Posterize(PosterizeModifier {
                            levels: ctx.scalar(filter, "posterize_levels", "0=0.2", |v| {
                                if v <= 1.0 {
                                    (2.0 + v * 48.0).clamp(2.0, 256.0)
                                } else {
                                    v.clamp(2.0, 256.0)
                                }
                            })?,
                        }),
                    );
                }
                "frei0r.threshold0r" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Threshold(ThresholdModifier {
                            threshold: ctx
                                .scalar(filter, "Threshold", "0=0.5", |v| v.clamp(0.0, 1.0))?,
                            ..Default::default()
                        }),
                    );
                }
                "frei0r.glow" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::GlowBloom(GlowBloomModifier {
                            radius: ctx.scalar(filter, "Blur", "0=0.5", |v| {
                                (v * 40.0).clamp(0.0, 100.0)
                            })?,
                            ..Default::default()
                        }),
                    );
                }
                "frei0r.emboss" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Emboss(EmbossModifier {
                            direction_degrees: ctx
                                .scalar(filter, "azimuth", "0=0.375", |v| v * 360.0)?,
                            depth: ctx.scalar(filter, "width45", "0=0.25", |v| {
                                (v * 8.0).clamp(0.0, 20.0)
                            })?,
                            ..Default::default()
                        }),
                    );
                }
                "frei0r.sobel" | "frei0r.edgeglow" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::EdgeDetection(EdgeDetectionModifier::default()),
                    );
                }
                "frei0r.kaleid0sc0pe" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Kaleidoscope(KaleidoscopeModifier::default()),
                    );
                }
                "frei0r.defish0r" | "avfilter.lenscorrection" => {
                    let distortion = if id == "frei0r.defish0r" {
                        ctx.scalar(filter, "Amount", "0=0.2", |v| v.clamp(-1.0, 1.0))?
                    } else {
                        ctx.scalar(filter, "av.k1", "0=0.2", |v| v.clamp(-1.0, 1.0))?
                    };
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::LensDistortion(LensDistortionModifier {
                            distortion,
                            ..Default::default()
                        }),
                    );
                }
                "frei0r.rgbshift0r" | "frei0r.rgbsplit0r" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::ChromaticAberration(
                            ChromaticAberrationModifier::default(),
                        ),
                    );
                }
                "frei0r.glitch0r" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Glitch(GlitchModifier {
                            strength: ctx.scalar(filter, "Glitch frequency", "0=0.35", |v| {
                                v.clamp(0.0, 1.0)
                            })?,
                            ..Default::default()
                        }),
                    );
                }
                "avfilter.noise" | "grain" => {
                    let amount = if id == "avfilter.noise" {
                        ctx.scalar(filter, "av.alls", "0=10", |v| (v / 100.0).clamp(0.0, 1.0))?
                    } else {
                        ctx.scalar(filter, "noise", "0=10", |v| (v / 100.0).clamp(0.0, 1.0))?
                    };
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::FilmGrain(FilmGrainModifier {
                            amount,
                            ..Default::default()
                        }),
                    );
                }
                "frei0r.dither" => {
                    push_raster_modifier(
                        item,
                        RasterModifierEffect::Dithering(DitheringModifier::default()),
                    );
                }
                "avfilter.colorcorrect" => {
                    self.warn(
                        "Kdenlive selective color correction is unsupported and was skipped.",
                    );
                }
                "" => {}
                unsupported => self.warn(format!(
                    "Kdenlive video effect {unsupported} is unsupported and was skipped."
                )),
            }
            if let Some(mask) = &active_mask {
                let modifiers = &mut item.modifiers[modifier_start..];
                for modifier in modifiers {
                    modifier.alpha_mask = Some(mask.clone());
                }
            }
        }

        Ok(())
    }

    fn resolve_mask_group<'a>(
        &mut self,
        filter: Element<'a>,
        remaining: &[Element<'a>],
        inside_mask: bool,
        ctx: EffectContext,
    ) -> Result<Option<VisualAlphaMask>, ImportError> {
        if inside_mask {
            self.warn("A malformed nested Kdenlive effect-mask group was skipped.");
            return Ok(None);
        }
        let Some(group_len) = remaining.iter().position(|c| filter_id(*c) == "mask_apply") else {
            self.warn("An unterminated Kdenlive effect-mask group was skipped.");
            return Ok(None);
        };
        let group = &remaining[..group_len];
        if let Some(bad) = group
            .iter()
            .copied()
            .find(|c| !MASKABLE_VISUAL_EFFECTS.contains(&filter_id(*c)))
        {
            let id = filter_id(bad);
            self.warn(if id.is_empty() {
                "A Kdenlive effect-mask group containing an unidentified effect was skipped."
                    .to_owned()
            } else {
                format!("A Kdenlive effect-mask group containing unsupported or non-raster effect {id} was skipped.")
            });
            return Ok(None);
        }
        if !is_alpha_spot_mask(filter) {
            self.warn(format!(
                "Kdenlive effect mask {} cannot be represented by Shrimply; its grouped effects were skipped.",
                filter_id(filter)
            ));
            return Ok(None);
        }
        let Some(mask) = alpha_spot_mask(filter, ctx)? else {
            self.warn(
                "A Kdenlive Alpha Shapes effect mask used an unsupported shape or alpha operation; its grouped effects were skipped.",
            );
            return Ok(None);
        };
        if group.len() > 1 {
            self.warn(
                "A Kdenlive multi-effect mask group was approximated by applying its mask to each Shrimply modifier.",
            );
        }
        Ok(Some(mask))
    }

    fn apply_qtblend(
        &mut self,
        entry: Element<'_>,
        ctx: EffectContext,
        item: &mut VideoItem,
    ) -> Result<Option<CropAnimation>, ImportError> {
        let qtblends = qtblends_outside_effect_masks(entry, None);
        if qtblends.is_empty() {
            return Ok(None);
        }
        if qtblends.len() > 1 {
            self.warn(
                "Stacked Kdenlive transforms were matrix-composed; shear created by the composition is approximated.",
            );
        }
        let canvas_size = math::canvas_vec2(ctx.canvas_size);
        let geometries = qtblend_geometries(&qtblends, ctx.fps, canvas_size)?;
        let mut frames = BTreeSet::new();
        for g in &geometries {
            g.extend_frames(&mut frames);
        }

        let source = source_geometry(item);
        let canvas = Rect::from_xywh(0.0, 0.0, canvas_size.x, canvas_size.y);
        let stacked = geometries.len() > 1;
        let rot_source = geometries
            .iter()
            .rev()
            .find(|g| g.rotations.len() > 1)
            .or_else(|| geometries.last());
        let mut positions = Vec::with_capacity(frames.len());
        let mut scales = Vec::with_capacity(frames.len());
        let mut rotations = Vec::with_capacity(frames.len());
        let mut opacities = Vec::with_capacity(frames.len());
        let mut crop = CropAnimation::default();
        let mut approximated = false;

        for frame in frames {
            let mut matrix = source.orientation;
            let mut expected_rotation = source.rotation_degrees;
            let mut opacity = 1.0;
            let mut percentages = [0.0_f32; 4];
            for (index, g) in geometries.iter().enumerate() {
                let (step, rot, op) = qtblend_step(g, index == 0, source, canvas_size, frame);
                matrix = step * matrix;
                expected_rotation += rot;
                opacity *= op;
                if stacked && index + 1 < geometries.len() {
                    let (current, axis_aligned) =
                        math::transformed_crop_percentages(canvas, matrix, source.size)
                            .ok_or_else(|| {
                                invalid("stacked Kdenlive transform is not invertible")
                            })?;
                    percentages = std::array::from_fn(|i| percentages[i].max(current[i]));
                    approximated |= !axis_aligned;
                }
            }
            let (x_axis, y_axis) = (matrix.x_axis.truncate(), matrix.y_axis.truncate());
            let interp = geometries.last().map_or(Interpolation::Linear, |g| {
                math::interpolation_at(&g.rects, frame)
            });
            let rot_interp = rot_source.map_or(Interpolation::Linear, |g| {
                math::interpolation_at(&g.rotations, frame)
            });
            let time = ctx.frame_time(frame);
            positions.push((time, matrix.transform_point2(source.anchor), interp));
            scales.push((time, Vec2::new(x_axis.length(), y_axis.length()), interp));
            rotations.push((
                time,
                math::equivalent_angle_near(
                    x_axis.y.atan2(x_axis.x).to_degrees(),
                    expected_rotation,
                ),
                rot_interp,
            ));
            opacities.push((time, opacity, interp));
            if stacked {
                let crop_interp = geometries
                    .iter()
                    .find_map(|g| g.exact_interpolation(frame))
                    .unwrap_or(Interpolation::Linear);
                push_crop_frame(&mut crop, frame, percentages, crop_interp);
            }
        }
        item.transform.position = ic_math::timeline_value(positions);
        item.transform.anchor = TimelineValue::new_const(source.anchor);
        item.transform.scale = ic_math::timeline_value(scales);
        item.transform.shear = TimelineValue::new_const(Vec2::ZERO);
        item.transform.rotation_degrees = ic_math::timeline_value(rotations);
        item.compositing.opacity = ic_math::timeline_value(opacities);
        item.compositing.blend_mode = TimelineValue::new_const(
            match qtblends
                .last()
                .and_then(|f| f.property("compositing"))
                .unwrap_or("0")
            {
                "0" => LayerBlendMode::Normal,
                "12" => LayerBlendMode::Add,
                "13" => LayerBlendMode::Multiply,
                "14" => LayerBlendMode::Screen,
                "15" => LayerBlendMode::Overlay,
                "16" => LayerBlendMode::Darken,
                "17" => LayerBlendMode::Lighten,
                "18" => LayerBlendMode::ColorDodge,
                "19" => LayerBlendMode::ColorBurn,
                "20" => LayerBlendMode::HardLight,
                "21" => LayerBlendMode::SoftLight,
                "22" => LayerBlendMode::Difference,
                "23" => LayerBlendMode::Exclusion,
                unsupported => {
                    self.warn(format!(
                        "Kdenlive blend mode {unsupported} is unsupported and was imported as Normal."
                    ));
                    LayerBlendMode::Normal
                }
            },
        );
        if !stacked {
            return Ok(None);
        }
        if approximated {
            self.warn(
                "Intermediate clipping between rotated or sheared Kdenlive transforms was approximated with a source-aligned crop.",
            );
        }
        if !crop.iter().flatten().any(|kf| kf.value > 0.0) {
            return Ok(None);
        }
        push_raster_modifier(item, ctx.crop_modifier(crop.clone()));
        Ok(Some(crop))
    }

    fn apply_crop(
        &mut self,
        filter: Element<'_>,
        entry: Element<'_>,
        ctx: EffectContext,
        item: &mut VideoItem,
        imported_crop: &mut Option<CropAnimation>,
    ) -> Result<(), ImportError> {
        let circle = filter.property("circle").unwrap_or("0") != "0";
        let radius = constant_scalar_animation(filter.property("radius").unwrap_or("0"), ctx.fps)
            .map_err(invalid)?;
        if circle
            || radius != Some(0.0)
            || !transparent_color_animation(filter.property("color").unwrap_or("0x00000000"))
        {
            self.warn(
                "Rounded, circular, or colored Kdenlive crop padding was approximated as a rectangular crop.",
            );
        }
        let canvas_size = math::canvas_vec2(ctx.canvas_size);
        let rects = math::rect_animation(
            filter
                .property("rect")
                .ok_or_else(|| invalid("crop has no rectangle"))?,
            ctx.fps,
            canvas_size,
        )
        .map_err(invalid)?;
        let qtblends = qtblends_outside_effect_masks(entry, Some(filter));
        let geometries = qtblend_geometries(&qtblends, ctx.fps, canvas_size)?;
        let mut frames: BTreeSet<_> = rects.iter().map(|kf| kf.frame).collect();
        for g in &geometries {
            g.extend_frames(&mut frames);
        }
        let canvas_rect = Rect::from_xywh(0.0, 0.0, canvas_size.x, canvas_size.y);
        let source = source_geometry(item);
        let mut requested = CropAnimation::default();
        for frame in frames {
            let crop = math::value_at(&rects, frame, lerp_rect);
            let percentages = if geometries.is_empty() {
                math::crop_percentages(crop.rect, canvas_rect)
            } else {
                let (matrix, _, _) = qtblend_matrix_at(&geometries, source, canvas_size, frame);
                let (percentages, axis_aligned) =
                    math::transformed_crop_percentages(crop.rect, matrix, source.size).ok_or_else(
                        || invalid("crop follows a non-invertible Kdenlive transform"),
                    )?;
                if !axis_aligned {
                    self.warn(
                        "A Kdenlive canvas-aligned crop after rotation or shear was approximated with a source-aligned crop.",
                    );
                }
                percentages
            };
            let interpolation = math::exact_interpolation(&rects, frame)
                .or_else(|| geometries.iter().find_map(|g| g.exact_interpolation(frame)))
                .expect("crop frame must belong to the crop or preceding transforms");
            push_crop_frame(&mut requested, frame, percentages, interpolation);
        }
        let mut all_frames: BTreeSet<_> = requested[0].iter().map(|kf| kf.frame).collect();
        if let Some(existing) = imported_crop.as_ref() {
            all_frames.extend(existing[0].iter().map(|kf| kf.frame));
        }
        let existing = imported_crop.take();
        let (mut relative, mut combined) = (CropAnimation::default(), CropAnimation::default());
        for frame in all_frames {
            let req = requested
                .each_ref()
                .map(|v| math::value_at(v, frame, math::lerp_f32));
            let prev = existing.as_ref().map_or([0.0; 4], |e| {
                e.each_ref()
                    .map(|v| math::value_at(v, frame, math::lerp_f32))
            });
            let (rel, comb) = math::relative_crop(prev, req);
            let interp = math::exact_interpolation(&requested[0], frame)
                .or_else(|| math::exact_interpolation(&existing.as_ref()?[0], frame))
                .unwrap_or(Interpolation::Linear);
            push_crop_frame(&mut relative, frame, rel, interp);
            push_crop_frame(&mut combined, frame, comb, interp);
        }
        *imported_crop = Some(combined);
        push_raster_modifier(item, ctx.crop_modifier(relative));
        Ok(())
    }

    fn apply_blur(
        &mut self,
        filter: Element<'_>,
        ctx: EffectContext,
        item: &mut VideoItem,
    ) -> Result<(), ImportError> {
        let channels = match filter.property("av.planes").unwrap_or("7") {
            "7" => GaussianBlurChannels::Rgb,
            "8" => GaussianBlurChannels::Alpha,
            _ => {
                self.warn(
                    "Kdenlive Gaussian blur with partial color-plane selection was applied to all RGBA channels.",
                );
                GaussianBlurChannels::Rgba
            }
        };
        let sigma = filter.property("av.sigma").unwrap_or("0=10");
        let effect = GaussianBlurModifier {
            radius: ctx.vec2_pair(sigma, filter.property("av.sigmaV").unwrap_or(sigma), |v| {
                Vec2::new(v.x, if v.y < 0.0 { v.x } else { v.y })
            })?,
            channels,
        };
        push_raster_modifier(item, RasterModifierEffect::GaussianBlur(effect));
        Ok(())
    }

    fn apply_chroma(
        &mut self,
        filter: Element<'_>,
        ctx: EffectContext,
        item: &mut VideoItem,
    ) -> Result<(), ImportError> {
        let key_color = filter.property("key").map_or_else(
            || Ok(ChromaKeyModifier::default().key_color),
            |k| parse_mlt_color(k.rsplit('=').next().unwrap_or(k)).map(TimelineValue::new_const),
        )?;
        let effect = ChromaKeyModifier {
            key_color,
            similarity: ctx.scalar(filter, "variance", "0=0.35", |v| v)?,
            ..Default::default()
        };
        push_raster_modifier(item, RasterModifierEffect::ChromaKey(effect));
        Ok(())
    }

    pub(super) fn apply_audio_effects(
        &mut self,
        entry: Element<'_>,
        entry_in: i64,
        mut item: AudioItem,
    ) -> Result<AudioItem, ImportError> {
        let ctx = self.effect_context(entry_in);
        for filter in xml::children(entry, "filter").filter(|f| f.property("disable") != Some("1"))
        {
            match filter_id(filter) {
                "fadein" => {
                    if let Some(dur) = filter_duration(filter, item.start, item.end, self.fps) {
                        apply_audio_fade(&mut item, TransitionSide::Intro, dur);
                    }
                }
                "fadeout" => {
                    if let Some(dur) = filter_duration(filter, item.start, item.end, self.fps) {
                        apply_audio_fade(&mut item, TransitionSide::Outro, dur);
                    }
                }
                "gain" => {
                    let decibels = ctx.scalar(filter, "gain", "0=1", ic_math::gain_db)?;
                    push_audio_modifier(
                        &mut item,
                        AudioModifierEffect::Gain(GainModifier { decibels }),
                    );
                }
                "volume" => {
                    let decibels = ctx.scalar(filter, "level", "0=0", |v| v)?;
                    push_audio_modifier(
                        &mut item,
                        AudioModifierEffect::Gain(GainModifier { decibels }),
                    );
                }
                "panner" | "audiobalance" => {
                    let position = ctx.scalar(filter, "start", "0=0.5", |v| {
                        (v * 2.0 - 1.0).clamp(-1.0, 1.0)
                    })?;
                    push_audio_modifier(
                        &mut item,
                        AudioModifierEffect::Pan(PanModifier { position }),
                    );
                }
                "avfilter.lowpass" | "avfilter.highpass" => {
                    let mode = if filter_id(filter) == "avfilter.highpass" {
                        FilterMode::HighPass
                    } else {
                        FilterMode::LowPass
                    };
                    let cutoff_hz =
                        ctx.scalar(filter, "av.f", "0=1000", |v| v.clamp(20.0, 20_000.0))?;
                    push_audio_modifier(
                        &mut item,
                        AudioModifierEffect::Filter(Box::new(FilterModifier {
                            mode,
                            cutoff_hz,
                            ..Default::default()
                        })),
                    );
                }
                "rbpitch" => {
                    let semitones = ctx.scalar(filter, "pitchscale", "0=1", |v| {
                        (12.0 * v.max(0.01).log2()).clamp(-24.0, 24.0)
                    })?;
                    push_audio_modifier(
                        &mut item,
                        AudioModifierEffect::Pitch(Box::new(PitchModifier {
                            semitones,
                            ..Default::default()
                        })),
                    );
                }
                "avfilter.acompressor" => {
                    push_audio_modifier(
                        &mut item,
                        AudioModifierEffect::Compressor(Box::new(CompressorModifier {
                            threshold_db: ctx.scalar(filter, "av.threshold", "0=0.125", |v| {
                                if v > 0.0 && v <= 1.0 {
                                    ic_math::gain_db(v).clamp(-60.0, 0.0)
                                } else {
                                    v.clamp(-60.0, 0.0)
                                }
                            })?,
                            ratio: ctx.scalar(filter, "av.ratio", "0=2", |v| v.clamp(1.0, 20.0))?,
                            attack_ms: ctx
                                .scalar(filter, "av.attack", "0=20", |v| v.clamp(0.01, 2_000.0))?,
                            release_ms: ctx.scalar(filter, "av.release", "0=250", |v| {
                                v.clamp(0.01, 9_000.0)
                            })?,
                            makeup_db: ctx.scalar(filter, "av.makeup", "0=1", |v| {
                                if v > 0.0 {
                                    ic_math::gain_db(v).clamp(0.0, 36.0)
                                } else {
                                    0.0
                                }
                            })?,
                            ..Default::default()
                        })),
                    );
                }
                "avfilter.alimiter" => {
                    push_audio_modifier(
                        &mut item,
                        AudioModifierEffect::Limiter(Box::new(LimiterModifier {
                            ceiling_db: ctx.scalar(filter, "av.limit", "0=1", |v| {
                                if v > 0.0 && v <= 1.0 {
                                    ic_math::gain_db(v).clamp(-24.0, 0.0)
                                } else {
                                    v.clamp(-24.0, 0.0)
                                }
                            })?,
                            release_ms: ctx
                                .scalar(filter, "av.release", "0=50", |v| v.clamp(1.0, 8_000.0))?,
                        })),
                    );
                }
                "avfilter.aecho" => {
                    push_audio_modifier(
                        &mut item,
                        AudioModifierEffect::Echo(Box::new(EchoModifier {
                            delay_ms: ctx
                                .scalar(filter, "av.delays", "0=250", |v| v.clamp(1.0, 2_000.0))?,
                            feedback: ctx
                                .scalar(filter, "av.decays", "0=0.35", |v| v.clamp(0.0, 0.95))?,
                            ..Default::default()
                        })),
                    );
                }
                "avfilter.chorus" => {
                    push_audio_modifier(&mut item, AudioModifierEffect::Chorus(Box::default()));
                }
                "avfilter.tremolo" => {
                    push_audio_modifier(
                        &mut item,
                        AudioModifierEffect::Tremolo(Box::new(TremoloModifier {
                            rate_hz: ctx.scalar(filter, "av.f", "0=5", |v| v.clamp(0.1, 20.0))?,
                            depth: ctx.scalar(filter, "av.d", "0=0.5", |v| v.clamp(0.0, 1.0))?,
                        })),
                    );
                }
                "avfilter.agate" => {
                    push_audio_modifier(
                        &mut item,
                        AudioModifierEffect::NoiseGate(Box::new(NoiseGateModifier {
                            threshold_db: ctx.scalar(filter, "av.threshold", "0=0.01", |v| {
                                if v > 0.0 && v <= 1.0 {
                                    ic_math::gain_db(v).clamp(-80.0, 0.0)
                                } else {
                                    v.clamp(-80.0, 0.0)
                                }
                            })?,
                            attack_ms: ctx
                                .scalar(filter, "av.attack", "0=20", |v| v.clamp(0.1, 500.0))?,
                            release_ms: ctx
                                .scalar(filter, "av.release", "0=250", |v| v.clamp(1.0, 2_000.0))?,
                        })),
                    );
                }
                "ladspa.1197" => {
                    push_audio_modifier(
                        &mut item,
                        AudioModifierEffect::Equalizer(Box::new(EqualizerModifier {
                            low_db: ctx.scalar(filter, "0", "0=0", |v| v.clamp(-24.0, 24.0))?,
                            mid_db: ctx.scalar(filter, "1", "0=0", |v| v.clamp(-24.0, 24.0))?,
                            high_db: ctx.scalar(filter, "2", "0=0", |v| v.clamp(-24.0, 24.0))?,
                        })),
                    );
                }
                "loudness" | "dynamic_loudness" => {
                    push_audio_modifier(
                        &mut item,
                        AudioModifierEffect::LoudnessNormalize(Box::new(
                            LoudnessNormalizeModifier {
                                target_lufs: ctx.scalar(
                                    filter,
                                    "target_loudness",
                                    "0=-14",
                                    |v| v.clamp(-36.0, 0.0),
                                )?,
                                ..Default::default()
                            },
                        )),
                    );
                }
                "" => {}
                unsupported => self.warn(format!(
                    "Kdenlive audio effect {unsupported} is unsupported and was skipped."
                )),
            }
        }

        item.gain_mut_or_insert();
        Ok(item)
    }
}

fn scalar_to_vec2(value: &TimelineValue<f32>) -> TimelineValue<Vec2> {
    match &value.base {
        shrimply_property_model::timeline_value::TimelineBase::Const(v) => {
            TimelineValue::new_const(Vec2::splat(*v))
        }
        shrimply_property_model::timeline_value::TimelineBase::Keyframes(kfs) => {
            ic_math::timeline_value(
                kfs.iter()
                    .map(|kf| (kf.time, Vec2::splat(kf.value), kf.interpolation_to_next))
                    .collect(),
            )
        }
    }
}

fn alpha_spot_mask(
    filter: Element<'_>,
    ctx: EffectContext,
) -> Result<Option<VisualAlphaMask>, ImportError> {
    let shape = match math::frei0r_parameter_index(
        filter.property("filter.Shape").unwrap_or("0").parse()?,
        ALPHA_SPOT_SHAPE_COUNT,
    ) {
        ALPHA_SPOT_RECTANGLE => AlphaMaskShape::Rectangle,
        ALPHA_SPOT_ELLIPSE => AlphaMaskShape::Ellipse,
        _ => return Ok(None),
    };
    let outside_high = match (
        constant_scalar_animation(filter.property("filter.Min").unwrap_or("0=0"), ctx.fps)
            .map_err(invalid)?,
        constant_scalar_animation(filter.property("filter.Max").unwrap_or("0=1"), ctx.fps)
            .map_err(invalid)?,
    ) {
        (Some(0.0), Some(1.0)) => false,
        (Some(1.0), Some(0.0)) => true,
        _ => return Ok(None),
    };
    let invert = match math::frei0r_parameter_index(
        filter.property("filter.Operation").unwrap_or("0").parse()?,
        ALPHA_SPOT_OPERATION_COUNT,
    ) {
        ALPHA_SPOT_WRITE_ON_CLEAR | ALPHA_SPOT_MINIMUM => outside_high,
        ALPHA_SPOT_SUBTRACT => !outside_high,
        _ => return Ok(None),
    };
    Ok(Some(VisualAlphaMask {
        enabled: true,
        shape,
        center: ctx.vec2(
            filter,
            "filter.Position X",
            "0=0.5",
            "filter.Position Y",
            "0=0.5",
            |v| v,
        )?,
        size: ctx.vec2(
            filter,
            "filter.Size X",
            "0=0.1",
            "filter.Size Y",
            "0=0.1",
            |v| v * ALPHA_SPOT_SIZE_SCALE,
        )?,
        rotation_degrees: ctx.scalar(filter, "filter.Tilt", "0=0.5", math::frei0r_tilt_degrees)?,
        feather: ctx.scalar(filter, "filter.Transition width", "0=0.2", |v| {
            v.clamp(0.0, 1.0)
        })?,
        rounding: TimelineValue::new_const(0.0),
        vertices: vec![
            Vec2::new(-0.5, -0.5),
            Vec2::new(0.5, -0.5),
            Vec2::new(0.5, 0.5),
            Vec2::new(-0.5, 0.5),
        ],
        invert,
    }))
}

fn push_crop_frame(
    crop: &mut CropAnimation,
    frame: i64,
    values: [f32; 4],
    interpolation: Interpolation,
) {
    for (timeline, value) in crop.iter_mut().zip(values) {
        timeline.push(math::Keyframe {
            frame,
            value,
            interpolation,
        });
    }
}

fn qtblend_geometries(
    filters: &[Element<'_>],
    fps: Fraction,
    canvas_size: Vec2,
) -> Result<Vec<QtblendGeometry>, ImportError> {
    filters
        .iter()
        .map(|&filter| {
            let rects = filter.property("rect").map_or_else(
                || {
                    Ok(vec![math::Keyframe {
                        frame: 0,
                        value: math::RectValue {
                            rect: Rect::from_xywh(0.0, 0.0, canvas_size.x, canvas_size.y),
                            opacity: 1.0,
                        },
                        interpolation: Interpolation::Linear,
                    }])
                },
                |v| math::rect_animation(v, fps, canvas_size).map_err(invalid),
            )?;
            let rotations =
                math::scalar_animation(filter.property("rotation").unwrap_or("0=0"), fps)
                    .map_err(invalid)?;
            let default_anchor = if filter.property("rotate_center").is_some_and(|v| v != "0") {
                "0.5 0.5"
            } else {
                "0 0"
            };
            let rotation_anchors = math::point_animation(
                filter.property("rotate_anchor").unwrap_or(default_anchor),
                fps,
            )
            .map_err(invalid)?;
            Ok(QtblendGeometry {
                rects,
                rotations,
                rotation_anchors,
                distort: filter.property("distort") == Some("1"),
            })
        })
        .collect()
}

fn source_geometry(item: &VideoItem) -> SourceGeometry {
    let size = Vec2::new(
        item.source_width.max(1) as f32,
        item.source_height.max(1) as f32,
    );
    let anchor = size * 0.5;
    let rotation_degrees = item
        .default_transform
        .as_ref()
        .unwrap_or(&item.transform)
        .rotation_degrees
        .fallback();
    let oriented_size = math::oriented_size(size, rotation_degrees);
    SourceGeometry {
        size,
        oriented_size,
        anchor,
        orientation: Mat3::from_translation(oriented_size * 0.5)
            * Mat3::from_angle(rotation_degrees.to_radians())
            * Mat3::from_translation(-anchor),
        rotation_degrees,
    }
}

fn qtblend_step(
    geometry: &QtblendGeometry,
    first: bool,
    source: SourceGeometry,
    canvas_size: Vec2,
    frame: i64,
) -> (Mat3, f32, f32) {
    let rect = math::value_at(&geometry.rects, frame, lerp_rect);
    let rotation = math::value_at(&geometry.rotations, frame, math::lerp_f32);
    let rotation_anchor = math::value_at(&geometry.rotation_anchors, frame, Vec2::lerp);
    let input_size = if first {
        source.oriented_size
    } else {
        canvas_size
    };
    (
        math::qtblend_transform(
            input_size,
            rect.rect,
            rotation,
            geometry.distort,
            rotation_anchor,
        ),
        rotation,
        rect.opacity,
    )
}

fn qtblend_matrix_at(
    geometries: &[QtblendGeometry],
    source: SourceGeometry,
    canvas_size: Vec2,
    frame: i64,
) -> (Mat3, f32, f32) {
    let (mut matrix, mut rotation, mut opacity) =
        (source.orientation, source.rotation_degrees, 1.0);
    for (index, g) in geometries.iter().enumerate() {
        let (step, rot, op) = qtblend_step(g, index == 0, source, canvas_size, frame);
        matrix = step * matrix;
        rotation += rot;
        opacity *= op;
    }
    (matrix, rotation, opacity)
}

fn transparent_color_animation(value: &str) -> bool {
    value
        .split(';')
        .filter(|kf| !kf.trim().is_empty())
        .all(|kf| {
            let v = kf
                .rsplit_once('=')
                .map_or(kf, |(_, v)| v)
                .trim()
                .trim_start_matches("0x")
                .trim_start_matches('#');
            v.len() == 8 && v[6..].eq_ignore_ascii_case("00")
        })
}

fn lerp_rect(from: math::RectValue, to: math::RectValue, progress: f32) -> math::RectValue {
    math::RectValue {
        rect: Rect::from_min_max(
            from.rect.min.lerp(to.rect.min, progress),
            from.rect.max.lerp(to.rect.max, progress),
        ),
        opacity: math::lerp_f32(from.opacity, to.opacity, progress),
    }
}

fn filter_id<'a>(filter: Element<'a>) -> &'a str {
    filter
        .property("kdenlive_id")
        .or_else(|| filter.property("mlt_service"))
        .unwrap_or_default()
}

fn is_alpha_spot_mask(filter: Element<'_>) -> bool {
    matches!(
        filter_id(filter),
        "mask_start-frei0r.alphaspot" | "mask_start-frei0r.alpha0ps_alphaspot"
    ) || matches!(
        filter.property("filter"),
        Some("frei0r.alphaspot" | "frei0r.alpha0ps_alphaspot")
    )
}

fn qtblends_outside_effect_masks<'a>(
    entry: Element<'a>,
    stop: Option<Element<'a>>,
) -> Vec<Element<'a>> {
    let mut inside_mask = false;
    let mut qtblends = Vec::new();
    for filter in xml::children(entry, "filter") {
        if stop == Some(filter) {
            break;
        }
        if filter.property("disable") == Some("1") {
            continue;
        }
        let id = filter_id(filter);
        if id.starts_with("mask_start") {
            inside_mask = true;
        } else if id == "mask_apply" {
            inside_mask = false;
        } else if !inside_mask && filter.property("mlt_service") == Some("qtblend") {
            qtblends.push(filter);
        }
    }
    qtblends
}

fn constant_scalar_animation(value: &str, fps: Fraction) -> Result<Option<f32>, String> {
    let values = math::scalar_animation(value, fps)?;
    let first = values[0].value;
    Ok(values.iter().all(|kf| kf.value == first).then_some(first))
}

fn push_color_correction(item: &mut VideoItem, effect: ColorCorrectionModifier) {
    push_raster_modifier(
        item,
        RasterModifierEffect::ColorCorrection(Box::new(effect)),
    );
}

fn filter_duration(filter: Element<'_>, start: Time, end: Time, fps: Fraction) -> Option<Time> {
    let dur = filter
        .attribute("out")
        .and_then(|out| {
            let s = math::parse_frame(filter.attribute("in").unwrap_or("0"), fps).ok()?;
            let e = math::parse_frame(out, fps).ok()?;
            (e >= s).then(|| math::time(e - s + 1, fps))
        })
        .unwrap_or(Time {
            seconds: end.seconds - start.seconds,
        });
    (dur > Time::ZERO).then_some(dur)
}
