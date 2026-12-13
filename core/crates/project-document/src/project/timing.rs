use super::*;
use panko_core::{fraction_floor_i64, fraction_rem_euclid};

pub fn default_playback_speed() -> Fraction {
    fraction_from_integer(1)
}

pub fn native_playback_fps() -> Fraction {
    FRACTION_ZERO
}

pub fn playback_speed_or_default(value: Fraction) -> Fraction {
    match value {
        GenericFraction::Rational(_, _) => value,
        _ => default_playback_speed(),
    }
}

pub fn playback_speed_is_zero(value: Fraction) -> bool {
    matches!(playback_speed_or_default(value), GenericFraction::Rational(_, ratio) if *ratio.numer() == 0)
}

pub fn playback_speed_is_negative(value: Fraction) -> bool {
    fraction_numerator(playback_speed_or_default(value)) < 0
}

pub fn scaled_time_delta(delta: Time, playback_speed: Fraction) -> Time {
    Time {
        seconds: delta.seconds * playback_speed_or_default(playback_speed),
    }
}

pub fn unscaled_time_delta(delta: Time, playback_speed: Fraction) -> Time {
    if playback_speed_is_zero(playback_speed) {
        return Time::ZERO;
    }
    Time {
        seconds: delta.seconds / playback_speed_or_default(playback_speed),
    }
}

impl VideoItem {
    pub fn frame_rate_limit(&self) -> Fraction {
        if let Some(limit) = self.frame_rate_limit {
            return limit.0;
        }
        if self.legacy_fps_is_source_rate() {
            native_playback_fps()
        } else {
            self.playback_fps
        }
    }

    pub fn evaluation_frame_rate(&self, project_fps: Fraction) -> Fraction {
        let limit = self.frame_rate_limit();
        let rate = if limit == native_playback_fps() && self.legacy_fps_is_source_rate() {
            self.playback_fps
        } else {
            limit
        };
        if rate > FRACTION_ZERO && panko_core::fraction_is_finite(rate) {
            rate
        } else {
            project_fps
        }
    }

    fn legacy_fps_is_source_rate(&self) -> bool {
        // Importers also used playback_fps to record the nominal rate of footage.
        matches!(
            self.content,
            VideoItemContent::Media | VideoItemContent::Gif | VideoItemContent::AnimatedImage
        )
    }

    pub fn playback_sample_time(&self, position: Time) -> Time {
        let rate = self.frame_rate_limit();
        if rate == native_playback_fps() {
            return position;
        }
        let elapsed = position.signed_sub(self.start);
        panko_core::frame_index(elapsed, rate)
            .and_then(|frame| panko_core::time_from_signed_frame(frame, rate))
            .map_or(position, |elapsed| self.start.saturating_add(elapsed))
    }

    pub fn playback_repeat_strategy(&self) -> RepeatStrategy {
        if matches!(self.content, VideoItemContent::Ebi(_)) {
            RepeatStrategy::Hold
        } else {
            self.repeat_strategy
        }
    }
}

pub fn video_source_time_at(item: &VideoItem, position: Time) -> Option<Time> {
    if playback_speed_is_zero(item.playback_speed) {
        return None;
    }
    repeat_source_time(
        Time::ZERO,
        item.source_duration,
        item.time_offset.saturating_add(scaled_time_delta(
            position.signed_sub(item.start),
            item.playback_speed,
        )),
        item.playback_repeat_strategy(),
    )
}

/// External clip duration expressed on the generated source clock; offsets are a crop.
pub fn generated_time_viewport(item: &VideoItem) -> Time {
    let mut duration = scaled_time_delta(item.end.signed_sub(item.start), item.playback_speed);
    if duration.seconds < FRACTION_ZERO {
        duration.seconds = -duration.seconds;
    }
    duration
}

pub fn generated_source_time_at(item: &VideoItem, position: Time) -> Option<Time> {
    generated_source_time_with_duration(item, position, item.source_duration)
}

pub fn generated_source_time_with_duration(
    item: &VideoItem,
    position: Time,
    duration: Time,
) -> Option<Time> {
    generated_source_time_with_extent(item, position, Some(duration))
}

/// Adjacent compiled events without expanding repeated clips into per-cycle arrays.
/// Lookup is O(log events), including reverse playback and ping-pong repeats.
#[derive(Clone, Copy)]
pub struct GeneratedEventTiming {
    pub start: Time,
    pub end: Time,
    pub animation_time_offset: Time,
    pub playback_speed: Fraction,
    pub repeat_strategy: RepeatStrategy,
}
impl From<&VideoItem> for GeneratedEventTiming {
    fn from(item: &VideoItem) -> Self {
        Self {
            start: item.start,
            end: item.end,
            animation_time_offset: item.animation_time_offset,
            playback_speed: item.playback_speed,
            repeat_strategy: item.playback_repeat_strategy(),
        }
    }
}
pub fn generated_event_neighbors(
    item: GeneratedEventTiming,
    index: &panko_core::events::Index,
    duration: Time,
    position: Time,
) -> [Option<Time>; 2] {
    if index.is_empty() || playback_speed_is_zero(item.playback_speed) || item.end < item.start {
        return [None, None];
    }
    let position = position.max(item.start).min(item.end);
    let elapsed = item
        .animation_time_offset
        .saturating_add(scaled_time_delta(
            position.signed_sub(item.start),
            item.playback_speed,
        ))
        .seconds;
    let mut neighbors = [None::<Time>; 2];
    let mut branch = |base: Fraction, reverse: bool, period: Option<Fraction>| {
        let wanted = if reverse {
            base - elapsed
        } else {
            elapsed - base
        };
        let adjacent = index.neighbors_in(wanted, FRACTION_ZERO, duration.seconds);
        for (boundary, base) in [
            adjacent[0].map(|boundary| (boundary, base)).or_else(|| {
                period
                    .zip(index.neighbors_in(duration.seconds, FRACTION_ZERO, duration.seconds)[0])
                    .map(|(period, boundary)| (boundary, base - period))
            }),
            adjacent[1].map(|boundary| (boundary, base)).or_else(|| {
                period
                    .zip(index.neighbors_in(FRACTION_ZERO, FRACTION_ZERO, duration.seconds)[1])
                    .map(|(period, boundary)| (boundary, base + period))
            }),
        ]
        .into_iter()
        .flatten()
        {
            let source = if reverse {
                base - boundary
            } else {
                base + boundary
            };
            let at = item.start.saturating_add(unscaled_time_delta(
                Time { seconds: source }.signed_sub(item.animation_time_offset),
                item.playback_speed,
            ));
            if at < item.start || at > item.end {
                continue;
            }
            if at <= position {
                neighbors[0] = Some(neighbors[0].map_or(at, |previous| previous.max(at)));
            }
            if at >= position {
                neighbors[1] = Some(neighbors[1].map_or(at, |next| next.min(at)));
            }
        }
    };
    let repeating = matches!(
        item.repeat_strategy,
        RepeatStrategy::Repeat | RepeatStrategy::PingPong
    );
    if !repeating || duration <= Time::ZERO {
        branch(FRACTION_ZERO, false, None);
    } else {
        let period = duration.seconds
            * fraction_from_integer(if item.repeat_strategy == RepeatStrategy::PingPong {
                2
            } else {
                1
            });
        if let Some(cycle) = fraction_floor_i64(elapsed / period) {
            if item.repeat_strategy == RepeatStrategy::Repeat {
                branch(fraction_from_integer(cycle) * period, false, Some(period));
            } else {
                for cycle in [cycle.checked_sub(1), Some(cycle), cycle.checked_add(1)]
                    .into_iter()
                    .flatten()
                {
                    let base = fraction_from_integer(cycle) * period;
                    branch(base, false, None);
                    if item.repeat_strategy == RepeatStrategy::PingPong {
                        branch(base + period, true, None);
                    }
                }
            }
        }
    }
    neighbors
}

/// None is an explicitly indefinite source, so its source clock keeps advancing.
pub fn generated_source_time_with_extent(
    item: &VideoItem,
    position: Time,
    duration: Option<Time>,
) -> Option<Time> {
    if playback_speed_is_zero(item.playback_speed) {
        return None;
    }
    let elapsed = item.animation_time_offset.saturating_add(scaled_time_delta(
        position.signed_sub(item.start),
        item.playback_speed,
    ));
    match duration {
        Some(duration) => repeat_source_time(
            Time::ZERO,
            duration,
            elapsed,
            item.playback_repeat_strategy(),
        ),
        None => Some(elapsed),
    }
}

pub fn audio_source_time_at(item: &AudioItem, position: Time) -> Option<Time> {
    if playback_speed_is_zero(item.playback_speed) {
        return None;
    }
    repeat_source_time(
        Time::ZERO,
        item.source_duration,
        item.time_offset.saturating_add(scaled_time_delta(
            position.signed_sub(item.start),
            item.playback_speed,
        )),
        item.repeat_strategy,
    )
}

pub fn repeat_source_time(
    start: Time,
    end: Time,
    elapsed: Time,
    strategy: RepeatStrategy,
) -> Option<Time> {
    let span = end.seconds - start.seconds;
    if span == FRACTION_ZERO {
        return (strategy != RepeatStrategy::Empty).then_some(start);
    }
    repeat_span_time(
        start.seconds,
        end.seconds,
        start.seconds + elapsed.seconds,
        strategy,
    )
    .map(|seconds| Time { seconds })
}

pub fn generated_item_time(item: &VideoItem, position: Time) -> Option<Time> {
    let local = generated_item_animation_time(item, position);
    let Some((start, end)) = generated_item_keyframe_span(item) else {
        return Some(local);
    };
    repeat_local_time(start, end, local, item.repeat_strategy)
}

/// Unclamped animation time for authoring generated content at the playhead.
pub fn generated_item_animation_time(item: &VideoItem, position: Time) -> Time {
    position
        .signed_sub(item.start)
        .saturating_add(item.animation_time_offset)
}

macro_rules! tv_keyframe_span {
    ($($value:expr),+ $(,)?) => {
        keyframe_span_from_iter([$(timeline_value_keyframe_span(&$value)),+].into_iter())
    };
}

pub fn generated_item_keyframe_span(item: &VideoItem) -> Option<(Time, Time)> {
    let content_span = match &item.content {
        VideoItemContent::Text(t) => tv_keyframe_span!(
            t.text, t.font_style, t.h_align, t.v_align, t.direction, t.font_size, t.font_weight,
            t.tracking, t.line_height, t.color, t.background_color, t.background_roundness,
            t.background_padding, t.outline_width, t.outline_color, t.shadow_color,
            t.shadow_distance, t.shadow_direction_degrees, t.shadow_width, t.shadow_blur,
        ),
        VideoItemContent::Shape(s) => tv_keyframe_span!(
            s.shape, s.rounding_strategy, s.size, s.star_points, s.star_inner_radius_percent,
            s.arrow_shaft_width_percent, s.arrow_head_length_percent,
            s.cross_arm_thickness_percent, s.fill, s.outline_color, s.outline_width,
            s.corner_radius, s.shadow_color, s.shadow_distance, s.shadow_direction_degrees,
            s.shadow_width, s.shadow_blur,
        ),
        VideoItemContent::Paint(paint) => paint::keyframe_span(paint),
        VideoItemContent::Obj(scene) => obj_scene_keyframe_span(scene),
        VideoItemContent::Gaussian(scene) => gaussian_scene_keyframe_span(scene),
        VideoItemContent::Background(background) => background.generator.keyframe_span(),
        VideoItemContent::LayeredImage(image) => keyframe_span_from_iter(
            image
                .layers
                .iter()
                .map(|layer| layer.visibility.as_ref().and_then(timeline_value_keyframe_span)),
        ),
        VideoItemContent::Media
        | VideoItemContent::Image
        | VideoItemContent::Gif
        | VideoItemContent::AnimatedImage
        | VideoItemContent::Svg
        | VideoItemContent::Pdf(_)
        | VideoItemContent::Manim(_)
        | VideoItemContent::Ebi(_)
        | VideoItemContent::Blender(_)
        | VideoItemContent::FoldedSequence(_)
        | VideoItemContent::Live(_) => None,
    };
    let transform_span = (!matches!(
        item.content,
        VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_)
    ))
    .then(|| {
        tv_keyframe_span!(
            item.transform.position,
            item.transform.anchor,
            item.transform.scale,
            item.transform.shear,
            item.transform.rotation_degrees,
        )
    })
    .flatten();
    keyframe_span_from_iter(
        [
            transform_span,
            timeline_value_keyframe_span(&item.compositing.opacity),
            timeline_value_keyframe_span(&item.compositing.blend_mode),
            item.compositing
                .alpha_mask
                .as_ref()
                .filter(|mask| mask.enabled)
                .and_then(alpha_mask_keyframe_span),
            timeline_value_keyframe_span(&item.visibility),
            content_span,
            keyframe_span_from_iter(item.modifiers.iter().filter(|m| m.enabled).map(|modifier| {
                keyframe_span_from_iter(
                    [
                        modifier.effect.keyframe_span(),
                        modifier
                            .alpha_mask
                            .as_ref()
                            .filter(|mask| mask.enabled)
                            .and_then(alpha_mask_keyframe_span),
                    ]
                    .into_iter(),
                )
            })),
        ]
        .into_iter(),
    )
}

fn alpha_mask_keyframe_span(mask: &VisualAlphaMask) -> Option<(Time, Time)> {
    tv_keyframe_span!(
        mask.center,
        mask.size,
        mask.rotation_degrees,
        mask.feather,
        mask.rounding,
    )
}

fn obj_scene_keyframe_span(scene: &ObjScene) -> Option<(Time, Time)> {
    let (m, c, mat, sr, env) = (
        &scene.model,
        &scene.camera,
        &scene.material,
        &scene.shadow_receiver,
        &scene.environment,
    );
    let (toon, out) = (&mat.toon, &mat.toon.outline);
    tv_keyframe_span!(
        m.position, m.anchor, m.rotation_degrees, m.rotation_order, m.scale,
        c.position, c.rotation_degrees, c.vertical_fov_degrees, c.orthographic_height,
        c.focus_distance, c.background_distance, c.f_stop, c.exposure_ev,
        mat.base_color, mat.metallic, mat.roughness, mat.subsurface, mat.clearcoat,
        mat.sheen, mat.transmission, mat.ior,
        toon.bands, toon.color_levels, toon.shadow_color, toon.shadow_strength,
        toon.rim_color, toon.rim_strength, toon.rim_power, toon.specular_size, toon.specular_strength,
        out.color, out.width, out.opacity, out.depth_threshold, out.normal_angle_degrees,
        out.dog_inner_radius, out.dog_radius_ratio, out.dog_threshold, out.dog_sharpness,
        out.offset_variation, out.width_variation, out.offset_frequency, out.width_frequency,
        out.aggressiveness, out.noise_seed, out.noise_evolution,
        sr.enabled, sr.position, sr.rotation_degrees, sr.opacity,
        env.rotation_degrees, env.intensity,
    )
}

fn gaussian_scene_keyframe_span(scene: &shrimply_3dgs_core::GaussianScene) -> Option<(Time, Time)> {
    let (m, c) = (&scene.model, &scene.camera);
    tv_keyframe_span!(
        m.position, m.anchor, m.rotation_degrees, m.rotation_order, m.scale,
        c.position, c.rotation_degrees, c.vertical_fov_degrees, c.orthographic_height,
        c.focus_distance, c.f_stop, c.exposure_ev,
    )
}

pub fn generated_item_natural_end_position(item: &VideoItem) -> Option<Time> {
    let (_, end) = generated_item_keyframe_span(item)?;
    let delta = next_natural_end_delta(
        end,
        item.animation_time_offset,
        item.playback_repeat_strategy(),
    )?;
    if delta <= Time::ZERO {
        return None;
    }
    Some(item.start.saturating_add(delta))
}

pub fn generated_item_natural_span(item: &VideoItem) -> Option<(Time, Time)> {
    let end = generated_item_natural_end_position(item)?;
    Some((
        end.saturating_sub(generated_item_keyframe_span(item)?.1),
        end,
    ))
}

pub fn media_real_span(
    start: Time,
    time_offset: Time,
    source_duration: Time,
    playback_speed: Fraction,
    repeat_strategy: RepeatStrategy,
) -> Option<(Time, Time)> {
    let end = media_item_natural_end_position(
        start,
        time_offset,
        source_duration,
        playback_speed,
        repeat_strategy,
    )?;
    Some((
        end.saturating_sub(
            unscaled_time_delta(source_duration, playback_speed).abs_diff(Time::ZERO),
        ),
        end,
    ))
}

pub fn media_natural_end_interval(
    source_duration: Time,
    playback_speed: Fraction,
    repeat_strategy: RepeatStrategy,
) -> Option<Time> {
    matches!(
        repeat_strategy,
        RepeatStrategy::Repeat | RepeatStrategy::PingPong
    )
    .then(|| unscaled_time_delta(source_duration, playback_speed).abs_diff(Time::ZERO))
    .filter(|interval| *interval > Time::ZERO)
}

pub fn video_natural_end_interval(item: &VideoItem) -> Option<Time> {
    let repeat = item.playback_repeat_strategy();
    if item.repeats_keyframes()
        && matches!(repeat, RepeatStrategy::Repeat | RepeatStrategy::PingPong)
    {
        generated_item_keyframe_span(item).map(|(_, end)| end)
    } else {
        media_natural_end_interval(item.source_duration, item.playback_speed, repeat)
    }
}

pub fn video_natural_end_position(item: &VideoItem, source_duration: Time) -> Option<Time> {
    if item.repeats_keyframes() {
        generated_item_natural_end_position(item)
    } else {
        media_item_natural_end_position(
            item.start,
            item.source_time_offset(),
            source_duration,
            item.playback_speed,
            item.playback_repeat_strategy(),
        )
    }
}

pub fn video_media_span(item: &VideoItem, source_duration: Time) -> Option<(Time, Time)> {
    media_real_span(
        item.start,
        item.source_time_offset(),
        source_duration,
        item.playback_speed,
        item.playback_repeat_strategy(),
    )
}

impl VideoItem {
    pub fn source_time_offset(&self) -> Time {
        if matches!(self.content, VideoItemContent::Ebi(_)) {
            self.animation_time_offset
        } else {
            self.time_offset
        }
    }
}

pub fn media_item_natural_end_position(
    start: Time,
    time_offset: Time,
    source_duration: Time,
    playback_speed: Fraction,
    repeat_strategy: RepeatStrategy,
) -> Option<Time> {
    let speed = playback_speed_or_default(playback_speed);
    if playback_speed_is_zero(speed) {
        return None;
    }
    let delta = if playback_speed_is_negative(speed) {
        previous_natural_start_delta(source_duration, time_offset, repeat_strategy)?
    } else {
        next_natural_end_delta(source_duration, time_offset, repeat_strategy)?
    };
    let timeline_delta = unscaled_time_delta(delta, speed);
    (timeline_delta > Time::ZERO).then(|| start.saturating_add(timeline_delta))
}

fn next_natural_end_delta(
    natural_duration: Time,
    offset: Time,
    repeat_strategy: RepeatStrategy,
) -> Option<Time> {
    let duration = natural_duration.seconds;
    if duration <= FRACTION_ZERO {
        return None;
    }
    let offset = offset.seconds;
    let target = if offset < duration {
        duration
    } else {
        match repeat_strategy {
            RepeatStrategy::Repeat | RepeatStrategy::PingPong => {
                duration
                    * fraction_from_integer(fraction_floor_i64(offset / duration)?.checked_add(1)?)
            }
            RepeatStrategy::Hold | RepeatStrategy::Empty => return None,
        }
    };
    let delta = target - offset;
    (delta > FRACTION_ZERO).then_some(Time { seconds: delta })
}

fn previous_natural_start_delta(
    natural_duration: Time,
    offset: Time,
    repeat_strategy: RepeatStrategy,
) -> Option<Time> {
    let duration = natural_duration.seconds;
    if duration <= FRACTION_ZERO {
        return None;
    }
    let offset = offset.seconds;
    let target = match repeat_strategy {
        RepeatStrategy::Repeat | RepeatStrategy::PingPong => {
            let boundary = duration * fraction_from_integer(fraction_floor_i64(offset / duration)?);
            if boundary == offset {
                boundary - duration
            } else {
                boundary
            }
        }
        RepeatStrategy::Hold | RepeatStrategy::Empty if offset > FRACTION_ZERO => FRACTION_ZERO,
        RepeatStrategy::Hold | RepeatStrategy::Empty => return None,
    };
    let delta = target - offset;
    (delta < FRACTION_ZERO).then_some(Time { seconds: delta })
}

fn repeat_local_time(start: Time, end: Time, time: Time, strategy: RepeatStrategy) -> Option<Time> {
    repeat_span_time(start.seconds, end.seconds, time.seconds, strategy)
        .map(|seconds| Time { seconds })
}

fn repeat_span_time(
    start: Fraction,
    end: Fraction,
    time: Fraction,
    strategy: RepeatStrategy,
) -> Option<Fraction> {
    if end <= start {
        return (strategy != RepeatStrategy::Empty).then_some(start);
    }
    if time >= start && time < end {
        return Some(time);
    }
    let span = end - start;
    match strategy {
        RepeatStrategy::Repeat => Some(start + fraction_rem_euclid(time - start, span)?),
        RepeatStrategy::PingPong => {
            let cycle = span * fraction_from_integer(2);
            let offset = fraction_rem_euclid(time - start, cycle)?;
            if offset <= span {
                Some(start + offset)
            } else {
                Some(end - (offset - span))
            }
        }
        RepeatStrategy::Hold => Some(if time < start { start } else { end }),
        RepeatStrategy::Empty => None,
    }
}

pub(super) fn keyframe_span_from_iter(
    spans: impl Iterator<Item = Option<(Time, Time)>>,
) -> Option<(Time, Time)> {
    let mut end = None::<Time>;
    for (_, span_end) in spans.flatten() {
        end = Some(end.map_or(span_end, |current| current.max(span_end)));
    }
    let end = end?;
    (end > Time::ZERO).then_some((Time::ZERO, end))
}

pub(super) fn timeline_value_keyframe_span<T: TimelineValueType>(
    value: &TimelineValue<T>,
) -> Option<(Time, Time)> {
    let TimelineBase::Keyframes(keyframes) = &value.base else {
        return None;
    };
    keyframe_times(keyframes.iter().map(TimelineKeyframe::time))
}

fn keyframe_times(times: impl Iterator<Item = Time>) -> Option<(Time, Time)> {
    let mut start = None::<Time>;
    let mut end = None::<Time>;
    for time in times {
        start = Some(start.map_or(time, |current| current.min(time)));
        end = Some(end.map_or(time, |current| current.max(time)));
    }
    let start = start?;
    let end = end?;
    (end > start).then_some((start, end))
}
