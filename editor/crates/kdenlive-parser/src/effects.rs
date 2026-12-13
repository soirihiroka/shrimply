use std::{collections::BTreeSet, error::Error};

use panko::{Mat3, Vec2};
use panko_core::{Fraction, fit_nonnegative_fraction_pair};
use panko_geometry::Rect;
use shrimply_audio_modifiers::{AudioModifier, AudioModifierEffect, GainModifier};
use shrimply_media_import::interchange::xml;
use shrimply_project_document::{
    AlphaMaskShape, AudioItem, AudioTransition, CanvasSize, Interpolation, LayerBlendMode, Time,
    TransitionSide, VideoItem, VisualAlphaMask, VisualModifier, VisualTransition,
};
use shrimply_property_model::timeline_value::{
    TimelineBase, TimelineCurveKeyframe, TimelineValue, TimelineValueType,
};
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect,
    chroma_key::ChromaKeyModifier,
    color_correction::ColorCorrectionModifier,
    crop::{CropEdges, CropModifier},
    gaussian_blur::{GaussianBlurChannels, GaussianBlurModifier},
};
use uuid::Uuid;

use super::{Converter, Element, MltNode, invalid, math, parse_mlt_color};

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
    "chroma",
    "frei0r.saturat0r",
    "frei0r.hueshift0r",
    "lift_gamma_gain",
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
        timeline_value(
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
    ) -> Result<TimelineValue<f32>, Box<dyn Error + Send + Sync>> {
        let keyframes =
            math::scalar_animation(filter.property(property).unwrap_or(default), self.fps)
                .map_err(invalid)?;
        Ok(self.keyframes(keyframes, map))
    }

    fn vec2_pair(
        self,
        first: &str,
        second: &str,
        map: impl Fn(Vec2) -> Vec2,
    ) -> Result<TimelineValue<Vec2>, Box<dyn Error + Send + Sync>> {
        let keyframes = math::scalar_pair_animation(first, second, self.fps).map_err(invalid)?;
        Ok(self.keyframes(keyframes, map))
    }

    fn vec2(
        self,
        filter: Element<'_>,
        prop_x: &str,
        default_x: &str,
        prop_y: &str,
        default_y: &str,
        map: impl Fn(Vec2) -> Vec2,
    ) -> Result<TimelineValue<Vec2>, Box<dyn Error + Send + Sync>> {
        self.vec2_pair(
            filter.property(prop_x).unwrap_or(default_x),
            filter.property(prop_y).unwrap_or(default_y),
            map,
        )
    }

    fn crop_modifier(self, crop: CropAnimation) -> RasterModifierEffect {
        let [top, right, bottom, left] = crop.map(|values| self.keyframes(values, |value| value));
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
        exact_interpolation(&self.rects, frame)
            .or_else(|| exact_interpolation(&self.rotations, frame))
            .or_else(|| exact_interpolation(&self.rotation_anchors, frame))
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

    pub(super) fn apply_visual_effects(
        &mut self,
        entry: Element<'_>,
        entry_in: i64,
        item: &mut VideoItem,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        let ctx = self.effect_context(entry_in);
        let mut imported_crop = self.apply_qtblend(entry, ctx, item)?;
        let mut inside_mask = false;
        let mut active_mask = None;
        let filters = xml::children(entry, "filter")
            .filter(|filter| filter.property("disable") != Some("1"))
            .collect::<Vec<_>>();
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
                    item.transitions.intro = Some(VisualTransition::new(
                        TransitionSide::Intro,
                        filter_duration(filter, item.start, item.end, self.fps),
                        self.canvas_size,
                    ));
                }
                "fade_to_black" => {
                    item.transitions.outro = Some(VisualTransition::new(
                        TransitionSide::Outro,
                        filter_duration(filter, item.start, item.end, self.fps),
                        self.canvas_size,
                    ));
                }
                "qtcrop" => {
                    if active_mask.is_some() {
                        let mut masked_crop = None;
                        self.apply_crop(filter, entry, ctx, item, &mut masked_crop)?;
                    } else {
                        self.apply_crop(filter, entry, ctx, item, &mut imported_crop)?;
                    }
                }
                "avfilter.gblur" => self.apply_blur(filter, ctx, item)?,
                "chroma" => self.apply_chroma(filter, ctx, item)?,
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
                "lift_gamma_gain" => {
                    push_color_correction(
                        item,
                        ColorCorrectionModifier {
                            brightness: ctx.scalar(filter, "lift_r", "0=0", |v| v)?,
                            gamma: ctx.scalar(filter, "gamma_r", "0=1", |v| v)?,
                            value: ctx.scalar(filter, "gain_r", "0=1", |v| v)?,
                            ..Default::default()
                        },
                    );
                    self.warnings.insert(
                        "Kdenlive lift/gamma/gain was approximated with Shrimply color correction; per-channel differences cannot be represented."
                            .to_owned(),
                    );
                }
                "avfilter.colorcorrect" => {
                    self.warnings.insert(
                        "Kdenlive selective color correction is unsupported and was skipped."
                            .to_owned(),
                    );
                }
                "" => {}
                unsupported => {
                    self.warnings.insert(format!(
                        "Kdenlive video effect {unsupported} is unsupported and was skipped."
                    ));
                }
            }
            if let Some(mask) = &active_mask {
                let modifiers = &mut item.modifiers[modifier_start..];
                assert!(
                    !modifiers.is_empty(),
                    "supported masked Kdenlive effect did not create a modifier"
                );
                for modifier in modifiers {
                    modifier.alpha_mask = Some(mask.clone());
                }
            }
        }
        fit_transition_durations(
            item.transitions.intro.as_mut().map(|t| &mut t.duration),
            item.transitions.outro.as_mut().map(|t| &mut t.duration),
            item.start,
            item.end,
        );
        Ok(())
    }

    fn resolve_mask_group<'a>(
        &mut self,
        filter: Element<'a>,
        remaining: &[Element<'a>],
        inside_mask: bool,
        ctx: EffectContext,
    ) -> Result<Option<VisualAlphaMask>, Box<dyn Error + Send + Sync>> {
        if inside_mask {
            self.warnings
                .insert("A malformed nested Kdenlive effect-mask group was skipped.".to_owned());
            return Ok(None);
        }
        let Some(group_len) = remaining
            .iter()
            .position(|candidate| filter_id(*candidate) == "mask_apply")
        else {
            self.warnings
                .insert("An unterminated Kdenlive effect-mask group was skipped.".to_owned());
            return Ok(None);
        };
        let group = &remaining[..group_len];
        if let Some(unsupported) = group
            .iter()
            .copied()
            .find(|candidate| !MASKABLE_VISUAL_EFFECTS.contains(&filter_id(*candidate)))
        {
            let unsupported = filter_id(unsupported);
            self.warnings.insert(if unsupported.is_empty() {
                "A Kdenlive effect-mask group containing an unidentified effect was skipped."
                    .to_owned()
            } else {
                format!(
                    "A Kdenlive effect-mask group containing unsupported or non-raster effect {unsupported} was skipped."
                )
            });
            return Ok(None);
        }
        if !is_alpha_spot_mask(filter) {
            self.warnings.insert(format!(
                "Kdenlive effect mask {} cannot be represented by Shrimply; its grouped effects were skipped.",
                filter_id(filter)
            ));
            return Ok(None);
        }
        let Some(mask) = alpha_spot_mask(filter, ctx)? else {
            self.warnings.insert(
                "A Kdenlive Alpha Shapes effect mask used an unsupported shape or alpha operation; its grouped effects were skipped."
                    .to_owned(),
            );
            return Ok(None);
        };
        if group.len() > 1 {
            self.warnings.insert(
                "A Kdenlive multi-effect mask group was approximated by applying its mask to each Shrimply modifier."
                    .to_owned(),
            );
        }
        Ok(Some(mask))
    }

    fn apply_qtblend(
        &mut self,
        entry: Element<'_>,
        ctx: EffectContext,
        item: &mut VideoItem,
    ) -> Result<Option<CropAnimation>, Box<dyn Error + Send + Sync>> {
        let qtblends = qtblends_outside_effect_masks(entry, None);
        if qtblends.is_empty() {
            return Ok(None);
        }
        if qtblends.len() > 1 {
            self.warnings.insert(
                "Stacked Kdenlive transforms were matrix-composed; shear created by the composition is approximated."
                    .to_owned(),
            );
        }

        let canvas_size = math::canvas_vec2(ctx.canvas_size);
        let geometries = qtblend_geometries(&qtblends, ctx.fps, canvas_size)?;
        let mut frames = BTreeSet::new();
        for geometry in &geometries {
            geometry.extend_frames(&mut frames);
        }

        let source = source_geometry(item);
        let mut positions = Vec::with_capacity(frames.len());
        let mut scales = Vec::with_capacity(frames.len());
        let mut rotations = Vec::with_capacity(frames.len());
        let mut opacities = Vec::with_capacity(frames.len());
        for &frame in &frames {
            let (matrix, expected_rotation, opacity) =
                qtblend_matrix_at(&geometries, source, canvas_size, frame);
            let x_axis = matrix.x_axis.truncate();
            let y_axis = matrix.y_axis.truncate();
            let scale = Vec2::new(x_axis.length(), y_axis.length());
            let rotation = math::equivalent_angle_near(
                x_axis.y.atan2(x_axis.x).to_degrees(),
                expected_rotation,
            );
            let interpolation = geometries
                .last()
                .map(|geometry| interpolation_at(&geometry.rects, frame))
                .unwrap_or(Interpolation::Linear);
            let rotation_interpolation = geometries
                .iter()
                .rev()
                .find(|geometry| geometry.rotations.len() > 1)
                .or_else(|| geometries.last())
                .map(|geometry| interpolation_at(&geometry.rotations, frame))
                .unwrap_or(Interpolation::Linear);
            let time = ctx.frame_time(frame);
            positions.push((time, matrix.transform_point2(source.anchor), interpolation));
            scales.push((time, scale, interpolation));
            rotations.push((time, rotation, rotation_interpolation));
            opacities.push((time, opacity, interpolation));
        }
        item.transform.position = timeline_value(positions);
        item.transform.anchor = TimelineValue::new_const(source.anchor);
        item.transform.scale = timeline_value(scales);
        item.transform.shear = TimelineValue::new_const(Vec2::ZERO);
        item.transform.rotation_degrees = timeline_value(rotations);
        item.compositing.opacity = timeline_value(opacities);
        item.compositing.blend_mode = TimelineValue::new_const(
            match qtblends
                .last()
                .and_then(|filter| filter.property("compositing"))
                .unwrap_or("0")
            {
                "0" => LayerBlendMode::Normal,
                "14" => LayerBlendMode::Screen,
                unsupported => {
                    self.warnings.insert(format!(
                        "Kdenlive blend mode {unsupported} is unsupported and was imported as Normal."
                    ));
                    LayerBlendMode::Normal
                }
            },
        );
        if geometries.len() == 1 {
            return Ok(None);
        }

        let canvas = Rect::from_xywh(0.0, 0.0, canvas_size.x, canvas_size.y);
        let mut crop = CropAnimation::default();
        let mut approximated = false;
        for frame in frames {
            let mut percentages = [0.0_f32; 4];
            let mut matrix = source.orientation;
            for (index, geometry) in geometries[..geometries.len() - 1].iter().enumerate() {
                matrix = qtblend_step(geometry, index == 0, source, canvas_size, frame).0 * matrix;
                let (current, axis_aligned) =
                    math::transformed_crop_percentages(canvas, matrix, source.size)
                        .ok_or_else(|| invalid("stacked Kdenlive transform is not invertible"))?;
                percentages = std::array::from_fn(|index| percentages[index].max(current[index]));
                approximated |= !axis_aligned;
            }
            let interpolation = geometries
                .iter()
                .find_map(|geometry| geometry.exact_interpolation(frame))
                .unwrap_or(Interpolation::Linear);
            push_crop_frame(&mut crop, frame, percentages, interpolation);
        }
        if approximated {
            self.warnings.insert(
                "Intermediate clipping between rotated or sheared Kdenlive transforms was approximated with a source-aligned crop."
                    .to_owned(),
            );
        }
        if !crop.iter().flatten().any(|keyframe| keyframe.value > 0.0) {
            return Ok(None);
        }
        push_raster(item, ctx.crop_modifier(crop.clone()));
        Ok(Some(crop))
    }

    fn apply_crop(
        &mut self,
        filter: Element<'_>,
        entry: Element<'_>,
        ctx: EffectContext,
        item: &mut VideoItem,
        imported_crop: &mut Option<CropAnimation>,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        let circle = filter.property("circle").unwrap_or("0") != "0";
        let radius = constant_scalar_animation(filter.property("radius").unwrap_or("0"), ctx.fps)
            .map_err(invalid)?;
        if circle
            || radius != Some(0.0)
            || !transparent_color_animation(filter.property("color").unwrap_or("0x00000000"))
        {
            self.warnings.insert(
                "Rounded, circular, or colored Kdenlive crop padding was approximated as a rectangular crop."
                    .to_owned(),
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
        let mut frames = rects.iter().map(|kf| kf.frame).collect::<BTreeSet<_>>();
        for geometry in &geometries {
            geometry.extend_frames(&mut frames);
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
                    self.warnings.insert(
                        "A Kdenlive canvas-aligned crop after rotation or shear was approximated with a source-aligned crop."
                            .to_owned(),
                    );
                }
                percentages
            };
            let interpolation = exact_interpolation(&rects, frame)
                .or_else(|| {
                    geometries
                        .iter()
                        .find_map(|geometry| geometry.exact_interpolation(frame))
                })
                .expect("crop frame must belong to the crop or preceding transforms");
            push_crop_frame(&mut requested, frame, percentages, interpolation);
        }
        let mut all_frames = requested[0]
            .iter()
            .map(|kf| kf.frame)
            .collect::<BTreeSet<_>>();
        if let Some(existing) = imported_crop.as_ref() {
            all_frames.extend(existing[0].iter().map(|kf| kf.frame));
        }
        let existing = imported_crop.take();
        let mut relative = CropAnimation::default();
        let mut combined = CropAnimation::default();
        for frame in all_frames {
            let requested_values = requested
                .each_ref()
                .map(|values| math::value_at(values, frame, math::lerp_f32));
            let existing_values = existing.as_ref().map_or([0.0; 4], |existing| {
                existing
                    .each_ref()
                    .map(|values| math::value_at(values, frame, math::lerp_f32))
            });
            let (relative_values, combined_values) =
                math::relative_crop(existing_values, requested_values);
            let interpolation = exact_interpolation(&requested[0], frame)
                .or_else(|| exact_interpolation(&existing.as_ref()?[0], frame))
                .unwrap_or(Interpolation::Linear);
            push_crop_frame(&mut relative, frame, relative_values, interpolation);
            push_crop_frame(&mut combined, frame, combined_values, interpolation);
        }
        *imported_crop = Some(combined);
        push_raster(item, ctx.crop_modifier(relative));
        Ok(())
    }

    fn apply_blur(
        &mut self,
        filter: Element<'_>,
        ctx: EffectContext,
        item: &mut VideoItem,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        let channels = match filter.property("av.planes").unwrap_or("7") {
            "7" => GaussianBlurChannels::Rgb,
            "8" => GaussianBlurChannels::Alpha,
            _ => {
                self.warnings.insert(
                    "Kdenlive Gaussian blur with partial color-plane selection was applied to all RGBA channels."
                        .to_owned(),
                );
                GaussianBlurChannels::Rgba
            }
        };
        let sigma = filter.property("av.sigma").unwrap_or("0=10");
        let effect = GaussianBlurModifier {
            radius: ctx.vec2_pair(
                sigma,
                filter.property("av.sigmaV").unwrap_or(sigma),
                |value| Vec2::new(value.x, if value.y < 0.0 { value.x } else { value.y }),
            )?,
            channels,
        };
        push_raster(item, RasterModifierEffect::GaussianBlur(effect));
        Ok(())
    }

    fn apply_chroma(
        &mut self,
        filter: Element<'_>,
        ctx: EffectContext,
        item: &mut VideoItem,
    ) -> Result<(), Box<dyn Error + Send + Sync>> {
        let effect = ChromaKeyModifier {
            key_color: filter.property("key").map_or_else(
                || Ok(ChromaKeyModifier::default().key_color),
                |key| {
                    parse_mlt_color(key.rsplit('=').next().unwrap_or(key))
                        .map(TimelineValue::new_const)
                },
            )?,
            similarity: ctx.scalar(filter, "variance", "0=0.35", |v| v)?,
            ..Default::default()
        };
        push_raster(item, RasterModifierEffect::ChromaKey(effect));
        Ok(())
    }

    pub(super) fn apply_audio_effects(
        &mut self,
        entry: Element<'_>,
        entry_in: i64,
        mut item: AudioItem,
    ) -> Result<AudioItem, Box<dyn Error + Send + Sync>> {
        let ctx = self.effect_context(entry_in);
        for filter in
            xml::children(entry, "filter").filter(|filter| filter.property("disable") != Some("1"))
        {
            match filter_id(filter) {
                "fadein" => {
                    item.transitions.intro = Some(AudioTransition::new(
                        TransitionSide::Intro,
                        filter_duration(filter, item.start, item.end, self.fps),
                    ));
                }
                "fadeout" => {
                    item.transitions.outro = Some(AudioTransition::new(
                        TransitionSide::Outro,
                        filter_duration(filter, item.start, item.end, self.fps),
                    ));
                }
                "gain" => {
                    let gain = filter.property("gain").unwrap_or("1").parse::<f32>()?;
                    item.modifiers
                        .push(AudioModifier::new(AudioModifierEffect::Gain(
                            GainModifier {
                                decibels: TimelineValue::new_const(
                                    20.0 * gain.max(f32::MIN_POSITIVE).log10(),
                                ),
                            },
                        )));
                }
                "volume" => {
                    let decibels = ctx.scalar(filter, "level", "0=0", |v| v)?;
                    item.modifiers
                        .push(AudioModifier::new(AudioModifierEffect::Gain(
                            GainModifier { decibels },
                        )));
                }
                "" => {}
                unsupported => {
                    self.warnings.insert(format!(
                        "Kdenlive audio effect {unsupported} is unsupported and was skipped."
                    ));
                }
            }
        }
        fit_transition_durations(
            item.transitions.intro.as_mut().map(|t| &mut t.duration),
            item.transitions.outro.as_mut().map(|t| &mut t.duration),
            item.start,
            item.end,
        );
        Ok(item)
    }
}

fn alpha_spot_mask(
    filter: Element<'_>,
    ctx: EffectContext,
) -> Result<Option<VisualAlphaMask>, Box<dyn Error + Send + Sync>> {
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
    let operation = math::frei0r_parameter_index(
        filter.property("filter.Operation").unwrap_or("0").parse()?,
        ALPHA_SPOT_OPERATION_COUNT,
    );
    let invert = match operation {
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

fn fit_transition_durations(
    intro: Option<&mut Time>,
    outro: Option<&mut Time>,
    start: Time,
    end: Time,
) {
    if let (Some(intro), Some(outro)) = (intro, outro) {
        (intro.seconds, outro.seconds) = fit_nonnegative_fraction_pair(
            end.seconds - start.seconds,
            intro.seconds,
            outro.seconds,
        );
    }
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
) -> Result<Vec<QtblendGeometry>, Box<dyn Error + Send + Sync>> {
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
                |value| math::rect_animation(value, fps, canvas_size).map_err(invalid),
            )?;
            let rotations =
                math::scalar_animation(filter.property("rotation").unwrap_or("0=0"), fps)
                    .map_err(invalid)?;
            let default_anchor = if filter
                .property("rotate_center")
                .is_some_and(|value| value != "0")
            {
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
    let step = math::qtblend_transform(
        input_size,
        rect.rect,
        rotation,
        geometry.distort,
        rotation_anchor,
    );
    (step, rotation, rect.opacity)
}

fn qtblend_matrix_at(
    geometries: &[QtblendGeometry],
    source: SourceGeometry,
    canvas_size: Vec2,
    frame: i64,
) -> (Mat3, f32, f32) {
    let mut matrix = source.orientation;
    let mut rotation_degrees = source.rotation_degrees;
    let mut opacity = 1.0;
    for (index, geometry) in geometries.iter().enumerate() {
        let (step, rotation, step_opacity) =
            qtblend_step(geometry, index == 0, source, canvas_size, frame);
        matrix = step * matrix;
        rotation_degrees += rotation;
        opacity *= step_opacity;
    }
    (matrix, rotation_degrees, opacity)
}

fn transparent_color_animation(value: &str) -> bool {
    value
        .split(';')
        .filter(|keyframe| !keyframe.trim().is_empty())
        .all(|keyframe| {
            let value = keyframe
                .rsplit_once('=')
                .map_or(keyframe, |(_, value)| value)
                .trim()
                .trim_start_matches("0x")
                .trim_start_matches('#');
            value.len() == 8 && value[6..].eq_ignore_ascii_case("00")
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

fn exact_interpolation<T>(keyframes: &[math::Keyframe<T>], frame: i64) -> Option<Interpolation> {
    keyframes
        .iter()
        .find(|keyframe| keyframe.frame == frame)
        .map(|keyframe| keyframe.interpolation)
}

fn interpolation_at<T>(keyframes: &[math::Keyframe<T>], frame: i64) -> Interpolation {
    keyframes
        .iter()
        .rev()
        .find(|keyframe| keyframe.frame <= frame)
        .unwrap_or(&keyframes[0])
        .interpolation
}

fn timeline_value<T: TimelineValueType<Keyframe = TimelineCurveKeyframe<T>>>(
    mut values: Vec<(Time, T, Interpolation)>,
) -> TimelineValue<T> {
    if values.len() == 1 {
        return TimelineValue::new_const(values.pop().expect("single keyframe").1);
    }
    TimelineValue::new(TimelineBase::Keyframes(
        values
            .into_iter()
            .map(
                |(time, value, interpolation_to_next)| TimelineCurveKeyframe {
                    id: Uuid::new_v4(),
                    time,
                    value,
                    interpolation_to_next,
                },
            )
            .collect(),
    ))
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
            continue;
        }
        if id == "mask_apply" {
            inside_mask = false;
            continue;
        }
        if !inside_mask && filter.property("mlt_service") == Some("qtblend") {
            qtblends.push(filter);
        }
    }
    qtblends
}

fn constant_scalar_animation(value: &str, fps: Fraction) -> Result<Option<f32>, String> {
    let values = math::scalar_animation(value, fps)?;
    let first = values[0].value;
    Ok(values
        .iter()
        .all(|keyframe| keyframe.value == first)
        .then_some(first))
}

fn push_raster(item: &mut VideoItem, effect: RasterModifierEffect) {
    item.modifiers
        .push(VisualModifier::new(ModifierEffect::Raster(Box::new(
            effect,
        ))));
}

fn push_color_correction(item: &mut VideoItem, effect: ColorCorrectionModifier) {
    push_raster(
        item,
        RasterModifierEffect::ColorCorrection(Box::new(effect)),
    );
}

fn filter_duration(filter: Element<'_>, start: Time, end: Time, fps: Fraction) -> Time {
    let Some(filter_end) = filter.attribute("out") else {
        return Time {
            seconds: end.seconds - start.seconds,
        };
    };
    match (
        math::parse_frame(filter.attribute("in").unwrap_or("0"), fps),
        math::parse_frame(filter_end, fps),
    ) {
        (Ok(filter_start), Ok(filter_end)) => math::time(filter_end - filter_start + 1, fps),
        _ => Time {
            seconds: end.seconds - start.seconds,
        },
    }
}
