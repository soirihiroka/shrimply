use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, mpsc};
use std::time::Duration;

use hashbrown::{HashMap, HashSet};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use shrimply_asset::Asset;
use shrimply_path_core::project_cache_directory;
use shrimply_project_document::project::{
    AudioItem, AudioSource, Project, RepeatStrategy, Time, scaled_time_delta, unscaled_time_delta,
};
use shrimply_resource_pipeline::fingerprint;
use uuid::Uuid;

pub(super) const SAMPLE_RATE: u32 = 22_050;
const ANALYSIS_CHUNK_SECONDS: i64 = 30;
const MIN_CONFIDENCE: f32 = 0.35;
const CACHE_VERSION: u32 = 2;

pub type BeatMap = HashMap<Uuid, BeatState>;
static LOADING: LazyLock<Mutex<HashMap<Uuid, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn enabled_beat_items(project: &Project) -> impl Iterator<Item = &AudioItem> {
    crate::project_audio_items(project).filter(|item| {
        item.beat_detection
            && matches!(&item.source, AudioSource::Media | AudioSource::Tts(_))
            && !item.file.as_os_str().is_empty()
    })
}

pub fn begin_loading(project: &Project) {
    if let Ok(mut loading) = LOADING.lock() {
        for item in enabled_beat_items(project) {
            *loading.entry(item.id).or_default() += 1;
        }
    }
}

pub fn is_loading(id: Uuid) -> bool {
    LOADING
        .lock()
        .is_ok_and(|loading| loading.get(&id).is_some_and(|&count| count > 0))
}

fn finish_loading(id: Uuid) {
    if let Ok(mut loading) = LOADING.lock()
        && let Some(count) = loading.get_mut(&id)
    {
        *count = count.saturating_sub(1);
        if *count == 0 {
            loading.remove(&id);
        }
    }
}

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

#[derive(Clone)]
pub enum BeatUpdate {
    Replace(BeatState),
}

pub fn apply_update(beats: &mut BeatMap, id: Uuid, update: BeatUpdate) {
    let BeatUpdate::Replace(state) = update;
    beats.insert(id, state);
}

pub fn retain_enabled(beats: &mut BeatMap, project: &Project) {
    let enabled: HashSet<_> = enabled_beat_items(project).map(|item| item.id).collect();
    beats.retain(|id, _| enabled.contains(id));
}

pub fn load_project_beats_cancellable(
    project: &Project,
    is_cancelled: impl Fn() -> bool + Sync,
    mut on_beat: impl FnMut(Uuid, BeatUpdate),
) {
    let mut groups: HashMap<(Asset, u32), Vec<AudioItem>> = HashMap::new();
    for item in enabled_beat_items(project) {
        on_beat(item.id, BeatUpdate::Replace(BeatState::Loading));
        groups
            .entry((item.file.clone(), item.track_id))
            .or_default()
            .push(item.clone());
    }
    if groups.is_empty() {
        return;
    }
    let mut pending: HashSet<_> = groups.values().flatten().map(|item| item.id).collect();
    let groups: Vec<_> = groups.into_values().collect();
    let cancelled = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    rayon::scope(|scope| {
        let cancelled_ref = &cancelled;
        let is_cancelled_ref = &is_cancelled;
        scope.spawn(move |_| {
            groups.into_par_iter().for_each_with(tx, |tx, group| {
                if is_cancelled_ref() {
                    cancelled_ref.store(true, Ordering::Relaxed);
                    return;
                }
                let state =
                    match load_or_analyze(&group[0], is_cancelled_ref, Arc::clone(cancelled_ref)) {
                        Ok(Some(a)) if a.confidence >= MIN_CONFIDENCE => BeatState::Ready(a),
                        Ok(_) => BeatState::LowConfidence,
                        Err(e) => BeatState::Failed(e),
                    };
                if is_cancelled_ref() {
                    cancelled_ref.store(true, Ordering::Relaxed);
                    return;
                }
                for item in group {
                    let _ = tx.send((item.id, state.clone()));
                }
            });
        });
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok((id, state)) => {
                    on_beat(id, BeatUpdate::Replace(state));
                    finish_loading(id);
                    pending.remove(&id);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if is_cancelled() {
                        cancelled.store(true, Ordering::Relaxed);
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    for id in pending {
        finish_loading(id);
    }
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
    if analysis.sample_rate == 0 || timeline_end <= timeline_start || source_duration <= 0 {
        return Vec::new();
    }
    let raw_at = |t: Time| {
        item.time_offset
            .saturating_add(scaled_time_delta(
                t.signed_sub(item.start),
                item.playback_speed,
            ))
            .as_nanos_i128()
    };
    let (raw_start, raw_end) = (raw_at(timeline_start), raw_at(timeline_end));
    let (raw_min, raw_max) = (raw_start.min(raw_end), raw_start.max(raw_end));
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
            let time = item
                .start
                .saturating_add(unscaled_time_delta(delta, item.playback_speed));
            if time >= timeline_start && time <= timeline_end {
                markers.push(Marker { time, kind });
            }
        }
    };
    for beat_index in first_beat..last_beat {
        let frame = analysis.beat_frames[beat_index];
        let source_nanos = Time::from_fraction(
            frame.min(i64::MAX as u64) as i64,
            i64::from(analysis.sample_rate),
        )
        .as_nanos_i128();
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

fn cache_path(item: &AudioItem) -> Result<PathBuf, String> {
    let snapshot = item.file.snapshot()?;
    let key = fingerprint::digest(
        format!(
            "v{CACHE_VERSION}:{}#{}:{}:{}:{}",
            item.file.display(),
            item.track_id,
            snapshot.cache_key(),
            snapshot.len(),
            snapshot.modified_ns(),
        )
        .as_bytes(),
    );
    Ok(project_cache_directory()
        .join("beats")
        .join(format!("{key}.json")))
}

fn load_cached(path: &Path) -> Option<Option<BeatAnalysis>> {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

fn load_or_analyze(
    item: &AudioItem,
    is_cancelled: &impl Fn() -> bool,
    cancelled_flag: Arc<AtomicBool>,
) -> Result<Option<BeatAnalysis>, String> {
    let path = cache_path(item)?;
    if let Some(analysis) = load_cached(&path) {
        return Ok(analysis);
    }
    let analysis = analyze(item, is_cancelled, cancelled_flag)?;
    if let Ok(bytes) = serde_json::to_vec(&analysis)
        && let Err(e) = crate::write_atomic(&path, &bytes)
    {
        tracing::warn!("Could not cache beat analysis: {e}");
    }
    Ok(analysis)
}

fn analyze(
    item: &AudioItem,
    is_cancelled: &impl Fn() -> bool,
    cancelled_flag: Arc<AtomicBool>,
) -> Result<Option<BeatAnalysis>, String> {
    let source = item.source_builder().build();
    let mut renderer = super::streaming::OfflineAudioRenderer::new_with_interrupt(
        &source,
        SAMPLE_RATE,
        move || cancelled_flag.load(Ordering::Relaxed),
    )?;
    let mut mono = Vec::with_capacity(source.source_duration.as_sample_frame(SAMPLE_RATE) as usize);
    let mut start = Time::ZERO;
    while start < source.source_duration {
        if is_cancelled() {
            return Err("beat analysis cancelled".to_string());
        }
        let duration = source
            .source_duration
            .saturating_sub(start)
            .min(Time::from_seconds(ANALYSIS_CHUNK_SECONDS));
        if duration <= Time::ZERO {
            break;
        }
        let samples = renderer.render(&source, start, duration)?;
        mono.extend(
            samples
                .as_chunks::<2>()
                .0
                .iter()
                .map(|ch| (ch[0] + ch[1]) * 0.5),
        );
        start = start.saturating_add(duration);
    }
    if is_cancelled() {
        return Err("beat analysis cancelled".to_string());
    }
    Ok(super::beat_math::detect_beats(&mono, SAMPLE_RATE))
}
