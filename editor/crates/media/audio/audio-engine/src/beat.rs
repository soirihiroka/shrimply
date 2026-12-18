use hashbrown::HashMap;
use serde::{Deserialize, Serialize};
use shrimply_project_document::project::{
    AudioItem, RepeatStrategy, SpeedCurve, Time, playback_speed_const,
    playback_speed_is_const_zero, safe_add_time, scaled_time_delta, unscaled_time_delta,
};
use uuid::Uuid;

const MIN_CONFIDENCE: f32 = 0.35;

pub type BeatMap = HashMap<Uuid, BeatState>;

#[derive(Clone, Debug)]
pub enum BeatState {
    Loading,
    Ready(BeatAnalysis),
    LowConfidence,
    Failed(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BeatAnalysis {
    pub sample_rate: u32,
    pub beat_frames: Vec<u64>,
    pub period_frames: u64,
    pub bar_phase: Option<u8>,
    pub confidence: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarkerKind {
    Beat,
    Bar,
}

#[derive(Clone, Copy, Debug)]
pub struct Marker {
    pub time: Time,
    pub kind: MarkerKind,
}

pub fn timeline_markers(
    item: &AudioItem,
    analysis: &BeatAnalysis,
    visible_start: Time,
    visible_end: Time,
) -> Vec<Marker> {
    let timeline_start = item.start.max(visible_start);
    let timeline_end = item.end.min(visible_end);
    let source_duration = item.source_duration.as_nanos_i128();
    if analysis.sample_rate == 0
        || timeline_end <= timeline_start
        || source_duration <= 0
        || playback_speed_is_const_zero(&item.playback_speed)
    {
        return Vec::new();
    }
    let const_speed = playback_speed_const(&item.playback_speed);
    let curve = const_speed
        .is_none()
        .then(|| SpeedCurve::new(&item.playback_speed));
    let k_start = timeline_start.signed_sub(item.start).as_secs_f64();
    let k_end = timeline_end.signed_sub(item.start).as_secs_f64();
    let offset_secs = item.time_offset.as_secs_f64();
    let (raw_min, raw_max) = if let Some(speed) = const_speed {
        let raw_at = |t: Time| {
            item.time_offset
                .saturating_add(scaled_time_delta(t.signed_sub(item.start), speed))
                .as_nanos_i128()
        };
        let (a, b) = (raw_at(timeline_start), raw_at(timeline_end));
        (a.min(b), a.max(b))
    } else {
        let (min_d, max_d) = curve.as_ref().unwrap().range_bounds(0.0, k_start, k_end);
        (
            Time::from_seconds_f64(offset_secs + min_d).as_nanos_i128(),
            Time::from_seconds_f64(offset_secs + max_d).as_nanos_i128(),
        )
    };
    let raw_anchor = item.time_offset.as_nanos_i128();
    let (first_beat, last_beat) = match item.repeat_strategy {
        RepeatStrategy::Empty | RepeatStrategy::Hold => (
            analysis
                .beat_frames
                .partition_point(|&f| frame_nanos(f, analysis.sample_rate) < raw_min),
            analysis
                .beat_frames
                .partition_point(|&f| frame_nanos(f, analysis.sample_rate) <= raw_max),
        ),
        _ => (0, analysis.beat_frames.len()),
    };

    let mut markers = Vec::new();
    let mut push_marker = |base: i128, period: Option<i128>, kind: MarkerKind| {
        let (first, last, step) = match period {
            Some(p) if p > 0 => (
                (raw_min - base).div_euclid(p),
                (raw_max - base).div_euclid(p),
                p,
            ),
            Some(_) => return,
            None => (0, 0, 0),
        };
        for cycle in first..=last {
            let source_nanos = base.saturating_add(cycle.saturating_mul(step));
            if !(raw_min..=raw_max).contains(&source_nanos) {
                continue;
            }
            let delta = Time::from_nanos_i128(source_nanos - raw_anchor);
            if let Some(speed) = const_speed {
                let time = item.start.saturating_add(unscaled_time_delta(delta, speed));
                if time >= timeline_start && time <= timeline_end {
                    markers.push(Marker { time, kind });
                }
            } else {
                for k in curve
                    .as_ref()
                    .unwrap()
                    .crossings(0.0, delta.as_secs_f64(), k_start, k_end)
                {
                    let time = safe_add_time(item.start, Time::from_seconds_f64(k));
                    if time >= timeline_start && time <= timeline_end {
                        markers.push(Marker { time, kind });
                    }
                }
            }
        }
    };
    for beat_index in first_beat..last_beat {
        let source_nanos = frame_nanos(analysis.beat_frames[beat_index], analysis.sample_rate);
        let kind = if analysis.bar_phase == Some((beat_index % 4) as u8) {
            MarkerKind::Bar
        } else {
            MarkerKind::Beat
        };
        match item.repeat_strategy {
            RepeatStrategy::Empty | RepeatStrategy::Hold => push_marker(source_nanos, None, kind),
            RepeatStrategy::Repeat => push_marker(source_nanos, Some(source_duration), kind),
            RepeatStrategy::PingPong => {
                let cycle = source_duration.saturating_mul(2);
                push_marker(source_nanos, Some(cycle), kind);
                let reflected = cycle.saturating_sub(source_nanos);
                if reflected != source_nanos && reflected != cycle {
                    push_marker(reflected, Some(cycle), kind);
                }
            }
        }
    }
    markers.sort_by_key(|m| m.time);
    markers
}

fn frame_nanos(frame: u64, sample_rate: u32) -> i128 {
    i128::from(frame).saturating_mul(1_000_000_000) / i128::from(sample_rate.max(1))
}

impl From<Result<Option<BeatAnalysis>, String>> for BeatState {
    fn from(result: Result<Option<BeatAnalysis>, String>) -> Self {
        match result {
            Ok(Some(a)) if a.confidence >= MIN_CONFIDENCE => Self::Ready(a),
            Ok(_) => Self::LowConfidence,
            Err(e) => Self::Failed(e),
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn analyze_pcm(mono: &[f32], rate: u32) -> BeatState {
    Ok(crate::beat_math::detect_beats(mono, rate)).into()
}

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
