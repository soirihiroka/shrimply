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

    pub fn source_time_offset(&self) -> Time {
        if matches!(self.content, VideoItemContent::Ebi(_)) {
            self.animation_time_offset
        } else {
            self.time_offset
        }
    }
}

fn media_source_time_at(
    start: Time,
    time_offset: Time,
    source_duration: Time,
    playback_speed: Fraction,
    repeat_strategy: RepeatStrategy,
    position: Time,
) -> Option<Time> {
    repeat_source_time(
        Time::ZERO,
        source_duration,
        time_offset.saturating_add(scaled_time_delta(
            position.signed_sub(start),
            playback_speed,
        )),
        repeat_strategy,
    )
}

pub fn video_source_time_at(item: &VideoItem, position: Time) -> Option<Time> {
    video_source_time_with_duration(item, position, item.source_duration)
}

pub fn video_source_time_with_duration(
    item: &VideoItem,
    position: Time,
    duration: Time,
) -> Option<Time> {
    media_source_time_at(
        item.start,
        item.time_offset,
        duration,
        item.playback_speed,
        item.playback_repeat_strategy(),
        position,
    )
}

pub fn audio_source_time_at(item: &AudioItem, position: Time) -> Option<Time> {
    audio_source_time_with_duration(item, position, item.source_duration)
}

pub fn audio_source_time_with_duration(
    item: &AudioItem,
    position: Time,
    duration: Time,
) -> Option<Time> {
    if playback_speed_is_zero(item.playback_speed) {
        return None;
    }
    media_source_time_at(
        item.start,
        item.time_offset,
        duration,
        item.playback_speed,
        item.repeat_strategy,
        position,
    )
}

/// External clip duration expressed on the generated source clock; offsets are a crop.
pub fn generated_time_viewport(item: &VideoItem) -> Time {
    if playback_speed_is_zero(item.playback_speed) {
        return item
            .source_duration
            .max(item.end.saturating_sub(item.start))
            .max(item.animation_time_offset);
    }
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

impl GeneratedEventTiming {
    /// Exact source clock before any repeat or end-of-clip mapping.
    pub fn elapsed(self, position: Time) -> Time {
        self.animation_time_offset.saturating_add(scaled_time_delta(
            position.signed_sub(self.start),
            self.playback_speed,
        ))
    }

    pub fn timeline_position(self, elapsed: Time) -> Time {
        self.start.saturating_add(unscaled_time_delta(
            elapsed.signed_sub(self.animation_time_offset),
            self.playback_speed,
        ))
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
    let position = position.clamp(item.start, item.end);
    let elapsed = item.elapsed(position).seconds;
    let mut neighbors = [None::<Time>; 2];
    let mut branch = |base: Fraction, reverse: bool, period: Option<Fraction>| {
        let wanted = if reverse {
            base - elapsed
        } else {
            elapsed - base
        };
        let adjacent = index.neighbors_in(wanted, FRACTION_ZERO, duration.seconds);
        let candidates = [
            adjacent[0].map(|b| (b, base)).or_else(|| {
                period
                    .zip(index.neighbors_in(duration.seconds, FRACTION_ZERO, duration.seconds)[0])
                    .map(|(p, b)| (b, base - p))
            }),
            adjacent[1].map(|b| (b, base)).or_else(|| {
                period
                    .zip(index.neighbors_in(FRACTION_ZERO, FRACTION_ZERO, duration.seconds)[1])
                    .map(|(p, b)| (b, base + p))
            }),
        ];
        for (boundary, base) in candidates.into_iter().flatten() {
            let source = if reverse {
                base - boundary
            } else {
                base + boundary
            };
            let at = item.timeline_position(Time { seconds: source });
            if at < item.start || at > item.end {
                continue;
            }
            if at <= position {
                neighbors[0] = Some(neighbors[0].map_or(at, |prev| prev.max(at)));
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
        let mult = if item.repeat_strategy == RepeatStrategy::PingPong {
            2
        } else {
            1
        };
        let period = duration.seconds * fraction_from_integer(mult);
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
                    branch(base + period, true, None);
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
    let elapsed = GeneratedEventTiming::from(item).elapsed(position);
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
    repeat_span_time(
        start.seconds,
        end.seconds,
        local.seconds,
        item.repeat_strategy,
    )
    .map(|seconds| Time { seconds })
}

/// Unclamped animation time for authoring generated content at the playhead.
pub fn generated_item_animation_time(item: &VideoItem, position: Time) -> Time {
    position
        .signed_sub(item.start)
        .saturating_add(item.animation_time_offset)
}

pub fn generated_item_keyframe_span(item: &VideoItem) -> Option<(Time, Time)> {
    let mask_span = |mask: Option<&VisualAlphaMask>| {
        mask.filter(|m| m.enabled)
            .and_then(VisitTimelines::keyframe_span)
    };
    let end = [
        (!matches!(
            item.content,
            VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_)
        ))
        .then(|| item.transform.keyframe_span())
        .flatten(),
        item.compositing.opacity.keyframe_span(),
        item.compositing.blend_mode.keyframe_span(),
        mask_span(item.compositing.alpha_mask.as_ref()),
        item.visibility.keyframe_span(),
        item.content.keyframe_span(),
    ]
    .into_iter()
    .chain(
        item.modifiers
            .iter()
            .filter(|m| m.enabled)
            .flat_map(|m| [m.effect.keyframe_span(), mask_span(m.alpha_mask.as_ref())]),
    )
    .flatten()
    .map(|(_, end)| end)
    .max()?;
    (end > Time::ZERO).then_some((Time::ZERO, end))
}

pub fn generated_item_natural_end_position(item: &VideoItem) -> Option<Time> {
    generated_item_natural_span(item).map(|(_, end)| end)
}

pub fn generated_item_natural_span(item: &VideoItem) -> Option<(Time, Time)> {
    let (_, span_end) = generated_item_keyframe_span(item)?;
    let delta = next_natural_end_delta(
        span_end,
        item.animation_time_offset,
        item.playback_repeat_strategy(),
    )?;
    if delta <= Time::ZERO {
        return None;
    }
    let end = item.start.saturating_add(delta);
    Some((end.saturating_sub(span_end), end))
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
            let offset = fraction_rem_euclid(time - start, span * fraction_from_integer(2))?;
            Some(if offset <= span {
                start + offset
            } else {
                end - (offset - span)
            })
        }
        RepeatStrategy::Hold => Some(if time < start { start } else { end }),
        RepeatStrategy::Empty => None,
    }
}

/// Project a source-time `ClipMarker` position onto the clip's timeline span `[start, end]`.
pub fn clip_marker_timeline_time(
    start: Time,
    end: Time,
    time_offset: Time,
    playback_speed: Fraction,
    marker_at: Time,
) -> Option<Time> {
    if playback_speed_is_zero(playback_speed) || start >= end {
        return None;
    }
    let offset = unscaled_time_delta(marker_at.signed_sub(time_offset), playback_speed);
    let at = start.saturating_add(offset);
    (at >= start && at <= end).then_some(at)
}
