use super::*;
use panko_core::{fraction_floor_i64, fraction_rem_euclid};

pub type PlaybackSpeed = TimelineValue<TimelineFraction>;

const CURVE_BRACKET_SAMPLES: usize = 16;
const BISECT_ITERATIONS: usize = 48;
const ROOT_EPS: f64 = 1e-9;

pub fn default_playback_speed() -> Fraction {
    fraction_from_integer(1)
}

pub fn default_playback_speed_timeline() -> PlaybackSpeed {
    TimelineValue::new_const(TimelineFraction(default_playback_speed()))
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

pub fn playback_speed_const(speed: &PlaybackSpeed) -> Option<Fraction> {
    match &speed.base {
        TimelineBase::Const(value) => Some(playback_speed_or_default(value.0)),
        TimelineBase::Keyframes(kfs) if kfs.is_empty() => Some(default_playback_speed()),
        TimelineBase::Keyframes(kfs) if kfs.len() == 1 => {
            Some(playback_speed_or_default(kfs[0].value.0))
        }
        TimelineBase::Keyframes(_) => None,
    }
}

pub fn playback_speed_at(speed: &PlaybackSpeed, keyframe_time: Time) -> Fraction {
    playback_speed_const(speed)
        .unwrap_or_else(|| playback_speed_or_default(speed.value_at(keyframe_time).0))
}

pub fn playback_speed_is_const_zero(speed: &PlaybackSpeed) -> bool {
    playback_speed_const(speed).is_some_and(playback_speed_is_zero)
}

pub fn playback_speed_is_default(speed: &PlaybackSpeed) -> bool {
    playback_speed_const(speed) == Some(default_playback_speed())
}

pub fn shift_playback_speed_keyframes(speed: &mut PlaybackSpeed, delta: Time) {
    if delta == Time::ZERO {
        return;
    }
    if let TimelineBase::Keyframes(kfs) = &mut speed.base {
        for kf in kfs {
            kf.time = safe_add_time(kf.time, delta);
        }
    }
}

pub fn safe_add_time(left: Time, right: Time) -> Time {
    let sum = left.seconds + right.seconds;
    if panko_core::fraction_is_finite(sum) {
        Time { seconds: sum }
    } else {
        Time::from_seconds_f64(left.as_secs_f64() + right.as_secs_f64())
    }
}

pub fn scaled_time_delta(delta: Time, playback_speed: Fraction) -> Time {
    let speed = playback_speed_or_default(playback_speed);
    let product = delta.seconds * speed;
    if panko_core::fraction_is_finite(product) {
        Time { seconds: product }
    } else {
        delta.scaled(speed)
    }
}

pub fn unscaled_time_delta(delta: Time, playback_speed: Fraction) -> Time {
    if playback_speed_is_zero(playback_speed) {
        return Time::ZERO;
    }
    let speed = playback_speed_or_default(playback_speed);
    let quotient = delta.seconds / speed;
    if panko_core::fraction_is_finite(quotient) {
        Time { seconds: quotient }
    } else {
        Time::from_big_fraction(
            panko_core::BigFraction::from_fraction(delta.seconds)
                / panko_core::BigFraction::from_fraction(speed),
        )
    }
}

#[derive(Clone, Copy, Debug)]
struct SpeedKey {
    t: f64,
    v: f64,
    interp: Interpolation,
}

/// Precomputed f64 integrator for keyframed playback speed (time remapping).
#[derive(Clone, Debug)]
pub struct SpeedCurve(SpeedCurveInner);

#[derive(Clone, Debug)]
enum SpeedCurveInner {
    Const(Fraction),
    Keyframes { keys: Vec<SpeedKey>, cum: Vec<f64> },
}

fn segment_index(keys: &[SpeedKey], k: f64) -> usize {
    keys.partition_point(|key| key.t <= k)
        .saturating_sub(1)
        .min(keys.len() - 2)
}

fn ray_crossing(anchor_t: f64, anchor_cum: f64, speed: f64, target: f64) -> Option<f64> {
    (speed.abs() > ROOT_EPS).then(|| anchor_t + (target - anchor_cum) / speed)
}

impl SpeedCurve {
    pub fn new(speed: &PlaybackSpeed) -> Self {
        if let Some(constant) = playback_speed_const(speed) {
            return Self(SpeedCurveInner::Const(constant));
        }
        let TimelineBase::Keyframes(kfs) = &speed.base else {
            return Self(SpeedCurveInner::Const(default_playback_speed()));
        };
        let mut keys: Vec<_> = kfs
            .iter()
            .map(|kf| SpeedKey {
                t: kf.time.as_secs_f64(),
                v: fraction_as_f64(playback_speed_or_default(kf.value.0)),
                interp: kf.interpolation_to_next,
            })
            .collect();
        keys.sort_by(|a, b| a.t.total_cmp(&b.t));
        let mut cum = Vec::with_capacity(keys.len());
        cum.push(0.0);
        let mut total = 0.0;
        for pair in keys.windows(2) {
            total += segment_integral(pair[0], pair[1], 0.0, 1.0);
            cum.push(total);
        }
        Self(SpeedCurveInner::Keyframes { keys, cum })
    }

    pub fn is_const(&self) -> Option<Fraction> {
        match self.0 {
            SpeedCurveInner::Const(c) => Some(c),
            SpeedCurveInner::Keyframes { .. } => None,
        }
    }

    pub fn speed_at_secs(&self, k: f64) -> f64 {
        match &self.0 {
            SpeedCurveInner::Const(c) => fraction_as_f64(*c),
            SpeedCurveInner::Keyframes { keys, .. } => {
                if k <= keys[0].t {
                    return keys[0].v;
                }
                let last = keys.len() - 1;
                if k >= keys[last].t {
                    return keys[last].v;
                }
                let idx = segment_index(keys, k);
                let (left, right) = (keys[idx], keys[idx + 1]);
                let span = right.t - left.t;
                if span <= 0.0 {
                    return right.v;
                }
                let u = ((k - left.t) / span).clamp(0.0, 1.0);
                if u <= 0.0 {
                    left.v
                } else if u >= 1.0 {
                    right.v
                } else {
                    left.v + (right.v - left.v) * left.interp.value(u)
                }
            }
        }
    }

    /// True if instantaneous speed stays strictly positive or strictly negative across `[a, b]`.
    pub fn sign_consistent(&self, a: f64, b: f64) -> bool {
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        let v_lo = self.speed_at_secs(lo);
        if v_lo.abs() <= ROOT_EPS {
            return false;
        }
        let positive = v_lo > 0.0;
        let same_sign = |v: f64| {
            if positive {
                v > ROOT_EPS
            } else {
                v < -ROOT_EPS
            }
        };
        if !same_sign(self.speed_at_secs(hi)) || !same_sign(self.speed_at_secs(0.5 * (lo + hi))) {
            return false;
        }
        if let SpeedCurveInner::Keyframes { keys, .. } = &self.0 {
            for key in keys {
                if key.t > lo && key.t < hi && !same_sign(key.v) {
                    return false;
                }
            }
        }
        true
    }

    fn antiderivative(&self, k: f64) -> f64 {
        match &self.0 {
            SpeedCurveInner::Const(c) => fraction_as_f64(*c) * k,
            SpeedCurveInner::Keyframes { keys, cum } => {
                if k <= keys[0].t {
                    return keys[0].v * (k - keys[0].t);
                }
                let last = keys.len() - 1;
                if k >= keys[last].t {
                    return cum[last] + keys[last].v * (k - keys[last].t);
                }
                let idx = segment_index(keys, k);
                let (left, right) = (keys[idx], keys[idx + 1]);
                let span = right.t - left.t;
                if span <= 0.0 {
                    return cum[idx];
                }
                let u = ((k - left.t) / span).clamp(0.0, 1.0);
                cum[idx] + segment_integral(left, right, 0.0, u)
            }
        }
    }

    pub fn integrate_secs(&self, from: f64, to: f64) -> f64 {
        if from == to || !from.is_finite() || !to.is_finite() {
            return 0.0;
        }
        match &self.0 {
            SpeedCurveInner::Const(c) => fraction_as_f64(*c) * (to - from),
            SpeedCurveInner::Keyframes { keys, cum } => {
                let (lo, hi, sign) = if from < to {
                    (from, to, 1.0)
                } else {
                    (to, from, -1.0)
                };
                let last = keys.len() - 1;
                if hi <= keys[0].t {
                    return sign * keys[0].v * (hi - lo);
                }
                if lo >= keys[last].t {
                    return sign * keys[last].v * (hi - lo);
                }
                // Direct integration when both endpoints fall inside the keyframe span
                // avoids catastrophic cancellation on long timelines.
                if lo >= keys[0].t && hi <= keys[last].t {
                    let i = segment_index(keys, lo);
                    if hi <= keys[i + 1].t {
                        let span = keys[i + 1].t - keys[i].t;
                        if span <= 0.0 {
                            return 0.0;
                        }
                        let u_lo = ((lo - keys[i].t) / span).clamp(0.0, 1.0);
                        let u_hi = ((hi - keys[i].t) / span).clamp(0.0, 1.0);
                        return sign * segment_integral(keys[i], keys[i + 1], u_lo, u_hi);
                    }
                    let j = segment_index(keys, hi);
                    let mut total = 0.0;
                    let span_i = keys[i + 1].t - keys[i].t;
                    if span_i > 0.0 {
                        let u_lo = ((lo - keys[i].t) / span_i).clamp(0.0, 1.0);
                        total += segment_integral(keys[i], keys[i + 1], u_lo, 1.0);
                    }
                    if j > i + 1 {
                        total += cum[j] - cum[i + 1];
                    }
                    let span_j = keys[j + 1].t - keys[j].t;
                    if span_j > 0.0 {
                        let u_hi = ((hi - keys[j].t) / span_j).clamp(0.0, 1.0);
                        total += segment_integral(keys[j], keys[j + 1], 0.0, u_hi);
                    }
                    return sign * total;
                }
                sign * (self.antiderivative(hi) - self.antiderivative(lo))
            }
        }
    }

    /// Min and max of `integrate_secs(k_origin, k)` over `k in [k_start, k_end]`.
    pub fn range_bounds(&self, k_origin: f64, k_start: f64, k_end: f64) -> (f64, f64) {
        let (lo, hi) = if k_start <= k_end {
            (k_start, k_end)
        } else {
            (k_end, k_start)
        };
        let origin = self.antiderivative(k_origin);
        let d_lo = self.antiderivative(lo) - origin;
        let d_hi = self.antiderivative(hi) - origin;
        let (mut min_v, mut max_v) = (d_lo.min(d_hi), d_lo.max(d_hi));
        if let SpeedCurveInner::Keyframes { keys, .. } = &self.0 {
            for pair in keys.windows(2) {
                let a = lo.max(pair[0].t);
                let b = hi.min(pair[1].t);
                if b <= a {
                    continue;
                }
                for step in 0..=CURVE_BRACKET_SAMPLES {
                    let k = a + (b - a) * (step as f64 / CURVE_BRACKET_SAMPLES as f64);
                    let d = self.antiderivative(k) - origin;
                    min_v = min_v.min(d);
                    max_v = max_v.max(d);
                }
            }
        }
        (min_v, max_v)
    }

    /// Find all keyframe times `k in [k_min, k_max]` (in seconds) where
    /// `integrate_secs(k_origin, k) == target_delta`.
    pub fn crossings(&self, k_origin: f64, target_delta: f64, k_min: f64, k_max: f64) -> Vec<f64> {
        let mut roots = Vec::new();
        if k_max < k_min || !k_origin.is_finite() || !target_delta.is_finite() {
            return roots;
        }
        match &self.0 {
            SpeedCurveInner::Const(c) => {
                if let Some(k) = ray_crossing(k_origin, 0.0, fraction_as_f64(*c), target_delta)
                    && k >= k_min - ROOT_EPS
                    && k <= k_max + ROOT_EPS
                {
                    roots.push(k.clamp(k_min, k_max));
                }
            }
            SpeedCurveInner::Keyframes { keys, cum } => {
                let target = self.antiderivative(k_origin) + target_delta;
                if k_min < keys[0].t
                    && let Some(k) = ray_crossing(keys[0].t, 0.0, keys[0].v, target)
                {
                    let hi = k_max.min(keys[0].t);
                    if k >= k_min - ROOT_EPS && k <= hi + ROOT_EPS {
                        push_unique_root(&mut roots, k.clamp(k_min, hi));
                    }
                }
                for pair in keys.windows(2) {
                    let a = k_min.max(pair[0].t);
                    let b = k_max.min(pair[1].t);
                    if b < a {
                        continue;
                    }
                    self.collect_segment_roots(target, a, b, &mut roots);
                }
                let last = keys.len() - 1;
                if k_max > keys[last].t
                    && let Some(k) = ray_crossing(keys[last].t, cum[last], keys[last].v, target)
                {
                    let lo = k_min.max(keys[last].t);
                    if k >= lo - ROOT_EPS && k <= k_max + ROOT_EPS {
                        push_unique_root(&mut roots, k.clamp(lo, k_max));
                    }
                }
            }
        }
        roots
    }

    /// Find the earliest keyframe time `k > k_after` (in seconds) where
    /// `integrate_secs(k_origin, k) == target_delta`.
    pub fn first_crossing_after(
        &self,
        k_origin: f64,
        target_delta: f64,
        k_after: f64,
    ) -> Option<f64> {
        if !k_origin.is_finite() || !target_delta.is_finite() || !k_after.is_finite() {
            return None;
        }
        let min_k = k_after + ROOT_EPS;
        match &self.0 {
            SpeedCurveInner::Const(c) => {
                ray_crossing(k_origin, 0.0, fraction_as_f64(*c), target_delta)
                    .filter(|&k| k > min_k)
            }
            SpeedCurveInner::Keyframes { keys, cum } => {
                let target = self.antiderivative(k_origin) + target_delta;
                if min_k < keys[0].t
                    && let Some(k) = ray_crossing(keys[0].t, 0.0, keys[0].v, target)
                    && k > min_k
                    && k <= keys[0].t + ROOT_EPS
                {
                    return Some(k.min(keys[0].t));
                }
                let mut roots = Vec::new();
                for pair in keys.windows(2) {
                    let a = min_k.max(pair[0].t);
                    let b = pair[1].t;
                    if b <= a {
                        continue;
                    }
                    roots.clear();
                    self.collect_segment_roots(target, a, b, &mut roots);
                    if let Some(&first) = roots.iter().find(|&&r| r > min_k) {
                        return Some(first);
                    }
                }
                let last = keys.len() - 1;
                ray_crossing(keys[last].t, cum[last], keys[last].v, target)
                    .filter(|&k| k > min_k.max(keys[last].t - ROOT_EPS))
            }
        }
    }

    /// Inverse mapping from `target_delta` back to keyframe time `k` (in seconds).
    pub fn inverse(&self, k_origin: f64, target_delta: f64) -> Option<f64> {
        if !k_origin.is_finite() || !target_delta.is_finite() {
            return None;
        }
        match &self.0 {
            SpeedCurveInner::Const(c) => {
                ray_crossing(k_origin, 0.0, fraction_as_f64(*c), target_delta)
            }
            SpeedCurveInner::Keyframes { keys, cum } => {
                let last = keys.len() - 1;
                if let Some(&k) = self
                    .crossings(k_origin, target_delta, keys[0].t, keys[last].t)
                    .first()
                {
                    return Some(k);
                }
                let target = self.antiderivative(k_origin) + target_delta;
                if let Some(k) = ray_crossing(keys[0].t, 0.0, keys[0].v, target)
                    && k <= keys[0].t + ROOT_EPS
                {
                    return Some(k);
                }
                ray_crossing(keys[last].t, cum[last], keys[last].v, target)
                    .filter(|&k| k >= keys[last].t - ROOT_EPS)
            }
        }
    }

    fn collect_segment_roots(&self, target: f64, a: f64, b: f64, out: &mut Vec<f64>) {
        if (b - a).abs() <= ROOT_EPS {
            if (self.antiderivative(a) - target).abs() <= ROOT_EPS {
                push_unique_root(out, a);
            }
            return;
        }
        let mut x0 = a;
        let mut f0 = self.antiderivative(x0) - target;
        let mut on_zero = f0.abs() <= ROOT_EPS;
        if on_zero {
            push_unique_root(out, x0);
        }
        for step in 1..=CURVE_BRACKET_SAMPLES {
            let x1 = a + (b - a) * (step as f64 / CURVE_BRACKET_SAMPLES as f64);
            let f1 = self.antiderivative(x1) - target;
            let hit_zero = f1.abs() <= ROOT_EPS;
            if hit_zero {
                if !on_zero {
                    push_unique_root(out, x1);
                }
            } else if !on_zero && ((f0 < 0.0 && f1 > 0.0) || (f0 > 0.0 && f1 < 0.0)) {
                let (mut lo, mut hi, mut flo) = (x0, x1, f0);
                for _ in 0..BISECT_ITERATIONS {
                    let mid = 0.5 * (lo + hi);
                    let fmid = self.antiderivative(mid) - target;
                    if (flo < 0.0 && fmid <= 0.0) || (flo > 0.0 && fmid >= 0.0) {
                        lo = mid;
                        flo = fmid;
                    } else {
                        hi = mid;
                    }
                }
                push_unique_root(out, 0.5 * (lo + hi));
            }
            x0 = x1;
            f0 = f1;
            on_zero = hit_zero;
        }
    }
}

fn segment_integral(left: SpeedKey, right: SpeedKey, u_from: f64, u_to: f64) -> f64 {
    let span = right.t - left.t;
    if span <= 0.0 || u_from == u_to {
        return 0.0;
    }
    span * (left.v * (u_to - u_from) + (right.v - left.v) * left.interp.integral(u_from, u_to))
}

fn push_unique_root(out: &mut Vec<f64>, seconds: f64) {
    if out
        .last()
        .is_some_and(|&prev| (prev - seconds).abs() < 1e-6)
    {
        return;
    }
    out.push(seconds);
}

pub fn integrate_playback_speed(speed: &PlaybackSpeed, from: Time, to: Time) -> Time {
    if from == to {
        return Time::ZERO;
    }
    if let Some(constant) = playback_speed_const(speed) {
        return scaled_time_delta(to.signed_sub(from), constant);
    }
    Time::from_seconds_f64(
        SpeedCurve::new(speed).integrate_secs(from.as_secs_f64(), to.as_secs_f64()),
    )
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

pub fn video_unwrapped_source_time(item: &VideoItem, position: Time) -> Time {
    let k0 = item.animation_time_offset;
    let k1 = generated_item_animation_time(item, position);
    safe_add_time(
        item.time_offset,
        integrate_playback_speed(&item.playback_speed, k0, k1),
    )
}

pub fn audio_unwrapped_source_time(item: &AudioItem, position: Time) -> Time {
    safe_add_time(
        item.time_offset,
        integrate_playback_speed(
            &item.playback_speed,
            Time::ZERO,
            position.signed_sub(item.start),
        ),
    )
}

fn mapped_source_time(
    offset: Time,
    k0: Time,
    k1: Time,
    speed: &PlaybackSpeed,
    duration: Option<Time>,
    strategy: RepeatStrategy,
    silence_zero_speed: bool,
) -> Option<Time> {
    if let Some(constant) = playback_speed_const(speed) {
        if silence_zero_speed && playback_speed_is_zero(constant) {
            return None;
        }
        let elapsed = safe_add_time(offset, scaled_time_delta(k1.signed_sub(k0), constant));
        return match duration {
            Some(duration) => repeat_source_time(Time::ZERO, duration, elapsed, strategy),
            None => Some(elapsed),
        };
    }
    let curve = SpeedCurve::new(speed);
    let (k0_secs, k1_secs) = (k0.as_secs_f64(), k1.as_secs_f64());
    if silence_zero_speed && curve.speed_at_secs(k1_secs).abs() <= ROOT_EPS {
        return None;
    }
    let elapsed = offset.as_secs_f64() + curve.integrate_secs(k0_secs, k1_secs);
    match duration {
        Some(duration) => repeat_source_secs(duration.as_secs_f64(), elapsed, strategy)
            .map(Time::from_seconds_f64),
        None => Some(Time::from_seconds_f64(elapsed)),
    }
}

pub fn video_source_time_at(item: &VideoItem, position: Time) -> Option<Time> {
    video_source_time_with_duration(item, position, item.source_duration)
}

pub fn video_source_time_with_duration(
    item: &VideoItem,
    position: Time,
    duration: Time,
) -> Option<Time> {
    mapped_source_time(
        item.time_offset,
        item.animation_time_offset,
        generated_item_animation_time(item, position),
        &item.playback_speed,
        Some(duration),
        item.playback_repeat_strategy(),
        false,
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
    mapped_source_time(
        item.time_offset,
        Time::ZERO,
        position.signed_sub(item.start),
        &item.playback_speed,
        Some(duration),
        item.repeat_strategy,
        true,
    )
}

/// External clip duration expressed on the generated source clock; offsets are a crop.
pub fn generated_time_viewport(item: &VideoItem) -> Time {
    if let Some(speed) = playback_speed_const(&item.playback_speed) {
        if playback_speed_is_zero(speed) {
            return item
                .source_duration
                .max(item.end.saturating_sub(item.start))
                .max(item.animation_time_offset);
        }
        let mut duration = scaled_time_delta(item.end.signed_sub(item.start), speed);
        if duration.seconds < FRACTION_ZERO {
            duration.seconds = -duration.seconds;
        }
        return duration;
    }
    let k0 = item.animation_time_offset.as_secs_f64();
    let k1 = generated_item_animation_time(item, item.end).as_secs_f64();
    let (min_d, max_d) = SpeedCurve::new(&item.playback_speed).range_bounds(k0, k0, k1);
    let extent = max_d.abs().max(min_d.abs()).max(max_d - min_d);
    Time::from_seconds_f64(extent)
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
#[derive(Clone)]
pub struct GeneratedEventTiming {
    pub start: Time,
    pub end: Time,
    pub animation_time_offset: Time,
    pub playback_speed: PlaybackSpeed,
    pub repeat_strategy: RepeatStrategy,
}

impl From<&VideoItem> for GeneratedEventTiming {
    fn from(item: &VideoItem) -> Self {
        Self {
            start: item.start,
            end: item.end,
            animation_time_offset: item.animation_time_offset,
            playback_speed: item.playback_speed.clone(),
            repeat_strategy: item.playback_repeat_strategy(),
        }
    }
}

impl GeneratedEventTiming {
    /// Exact source clock before any repeat or end-of-clip mapping.
    pub fn elapsed(&self, position: Time) -> Time {
        let k0 = self.animation_time_offset;
        let k1 = safe_add_time(k0, position.signed_sub(self.start));
        safe_add_time(
            self.animation_time_offset,
            integrate_playback_speed(&self.playback_speed, k0, k1),
        )
    }

    pub fn timeline_position(&self, elapsed: Time) -> Option<Time> {
        if let Some(speed) = playback_speed_const(&self.playback_speed) {
            if playback_speed_is_zero(speed) {
                return None;
            }
            return Some(safe_add_time(
                self.start,
                unscaled_time_delta(elapsed.signed_sub(self.animation_time_offset), speed),
            ));
        }
        let k0 = self.animation_time_offset.as_secs_f64();
        let delta = elapsed.as_secs_f64() - k0;
        let k = SpeedCurve::new(&self.playback_speed).inverse(k0, delta)?;
        Some(safe_add_time(self.start, Time::from_seconds_f64(k - k0)))
    }
}

pub fn generated_event_neighbors(
    item: &GeneratedEventTiming,
    index: &panko_core::events::Index,
    duration: Time,
    position: Time,
) -> [Option<Time>; 2] {
    if index.is_empty()
        || playback_speed_is_const_zero(&item.playback_speed)
        || item.end < item.start
    {
        return [None, None];
    }
    let position = position.clamp(item.start, item.end);
    let elapsed = item.elapsed(position).seconds;
    let mut neighbors = [None::<Time>; 2];
    let curve = SpeedCurve::new(&item.playback_speed);
    let k0 = item.animation_time_offset.as_secs_f64();
    let k_end = k0 + item.end.signed_sub(item.start).as_secs_f64();
    let mut record = |at: Time| {
        if at < item.start || at > item.end {
            return;
        }
        if at <= position {
            neighbors[0] = Some(neighbors[0].map_or(at, |prev| prev.max(at)));
        }
        if at >= position {
            neighbors[1] = Some(neighbors[1].map_or(at, |next| next.min(at)));
        }
    };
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
            if let Some(speed) = curve.is_const() {
                if !playback_speed_is_zero(speed) {
                    let at = safe_add_time(
                        item.start,
                        unscaled_time_delta(
                            Time { seconds: source }.signed_sub(item.animation_time_offset),
                            speed,
                        ),
                    );
                    record(at);
                }
            } else {
                let delta = fraction_as_f64(source) - k0;
                for k in curve.crossings(k0, delta, k0, k_end) {
                    record(safe_add_time(item.start, Time::from_seconds_f64(k - k0)));
                }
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
    mapped_source_time(
        item.animation_time_offset,
        item.animation_time_offset,
        generated_item_animation_time(item, position),
        &item.playback_speed,
        duration,
        item.playback_repeat_strategy(),
        false,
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

pub fn repeat_source_secs(duration: f64, elapsed: f64, strategy: RepeatStrategy) -> Option<f64> {
    if duration <= 0.0 {
        return (strategy != RepeatStrategy::Empty).then_some(0.0);
    }
    if elapsed >= 0.0 && elapsed < duration {
        return Some(elapsed);
    }
    match strategy {
        RepeatStrategy::Repeat => Some(elapsed.rem_euclid(duration)),
        RepeatStrategy::PingPong => {
            let offset = elapsed.rem_euclid(duration * 2.0);
            Some(if offset <= duration {
                offset
            } else {
                duration * 2.0 - offset
            })
        }
        RepeatStrategy::Hold => Some(elapsed.clamp(0.0, duration)),
        RepeatStrategy::Empty => None,
    }
}

pub fn generated_item_time(item: &VideoItem, position: Time) -> Option<Time> {
    let local = generated_item_animation_time(item, position);
    if !item.repeats_keyframes() {
        return Some(local);
    }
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
    keyframe_origin: Time,
    source_duration: Time,
    playback_speed: &PlaybackSpeed,
    repeat_strategy: RepeatStrategy,
) -> Option<(Time, Time)> {
    let end = media_item_natural_end_position(
        start,
        time_offset,
        keyframe_origin,
        source_duration,
        playback_speed,
        repeat_strategy,
    )?;
    let real_start = if let Some(speed) = playback_speed_const(playback_speed) {
        end.saturating_sub(unscaled_time_delta(source_duration, speed).abs_diff(Time::ZERO))
    } else {
        start
    };
    Some((real_start, end))
}

pub fn media_natural_end_interval(
    source_duration: Time,
    playback_speed: &PlaybackSpeed,
    repeat_strategy: RepeatStrategy,
) -> Option<Time> {
    let speed = playback_speed_const(playback_speed)?;
    matches!(
        repeat_strategy,
        RepeatStrategy::Repeat | RepeatStrategy::PingPong
    )
    .then(|| unscaled_time_delta(source_duration, speed).abs_diff(Time::ZERO))
    .filter(|interval| *interval > Time::ZERO)
}

pub fn video_natural_end_interval(item: &VideoItem) -> Option<Time> {
    let repeat = item.playback_repeat_strategy();
    if item.repeats_keyframes()
        && matches!(repeat, RepeatStrategy::Repeat | RepeatStrategy::PingPong)
    {
        generated_item_keyframe_span(item).map(|(_, end)| end)
    } else {
        media_natural_end_interval(item.source_duration, &item.playback_speed, repeat)
    }
}

pub fn video_natural_end_position(item: &VideoItem, source_duration: Time) -> Option<Time> {
    if item.repeats_keyframes() {
        generated_item_natural_end_position(item)
    } else {
        media_item_natural_end_position(
            item.start,
            item.source_time_offset(),
            item.animation_time_offset,
            source_duration,
            &item.playback_speed,
            item.playback_repeat_strategy(),
        )
    }
}

pub fn video_media_span(item: &VideoItem, source_duration: Time) -> Option<(Time, Time)> {
    media_real_span(
        item.start,
        item.source_time_offset(),
        item.animation_time_offset,
        source_duration,
        &item.playback_speed,
        item.playback_repeat_strategy(),
    )
}

pub fn media_item_natural_end_position(
    start: Time,
    time_offset: Time,
    keyframe_origin: Time,
    source_duration: Time,
    playback_speed: &PlaybackSpeed,
    repeat_strategy: RepeatStrategy,
) -> Option<Time> {
    if let Some(speed) = playback_speed_const(playback_speed) {
        if playback_speed_is_zero(speed) {
            return None;
        }
        let delta = if playback_speed_is_negative(speed) {
            previous_natural_start_delta(source_duration, time_offset, repeat_strategy)?
        } else {
            next_natural_end_delta(source_duration, time_offset, repeat_strategy)?
        };
        let timeline_delta = unscaled_time_delta(delta, speed);
        return (timeline_delta > Time::ZERO).then(|| safe_add_time(start, timeline_delta));
    }
    let curve = SpeedCurve::new(playback_speed);
    let k0 = keyframe_origin.as_secs_f64();
    let fwd = next_natural_end_delta(source_duration, time_offset, repeat_strategy)
        .and_then(|d| curve.first_crossing_after(k0, d.as_secs_f64(), k0));
    let rev = previous_natural_start_delta(source_duration, time_offset, repeat_strategy)
        .and_then(|d| curve.first_crossing_after(k0, d.as_secs_f64(), k0));
    let k = match (fwd, rev) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }?;
    let delta_secs = k - k0;
    (delta_secs > 0.0).then(|| safe_add_time(start, Time::from_seconds_f64(delta_secs)))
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

/// Project a source-time `ClipMarker` position onto the clip\x27s timeline span `[start, end]`.
pub fn clip_marker_timeline_times(
    start: Time,
    end: Time,
    time_offset: Time,
    keyframe_origin: Time,
    playback_speed: &PlaybackSpeed,
    marker_at: Time,
) -> Vec<Time> {
    if start >= end || playback_speed_is_const_zero(playback_speed) {
        return Vec::new();
    }
    if let Some(speed) = playback_speed_const(playback_speed) {
        let offset = unscaled_time_delta(marker_at.signed_sub(time_offset), speed);
        let at = safe_add_time(start, offset);
        return if at >= start && at <= end {
            vec![at]
        } else {
            Vec::new()
        };
    }
    let k0 = keyframe_origin.as_secs_f64();
    let k_end = k0 + end.signed_sub(start).as_secs_f64();
    let delta = marker_at.as_secs_f64() - time_offset.as_secs_f64();
    SpeedCurve::new(playback_speed)
        .crossings(k0, delta, k0, k_end)
        .into_iter()
        .map(|k| safe_add_time(start, Time::from_seconds_f64(k - k0)))
        .filter(|&at| at >= start && at <= end)
        .collect()
}
