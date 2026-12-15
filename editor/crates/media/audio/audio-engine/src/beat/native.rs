use super::*;
use hashbrown::HashSet;
use shrimply_project_document::project::{AudioSource, Project};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, mpsc};
use std::time::Duration;

use rayon::prelude::*;
use shrimply_asset::Asset;
use shrimply_path_core::project_cache_directory;
use shrimply_resource_pipeline::fingerprint;

const SAMPLE_RATE: u32 = 22_050;
const ANALYSIS_CHUNK_FRAMES: u64 = 30 * SAMPLE_RATE as u64;
const CACHE_VERSION: u32 = 2;

static LOADING: LazyLock<Mutex<HashMap<Uuid, usize>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn enabled_beat_items(project: &Project) -> impl Iterator<Item = &AudioItem> {
    project.audio_items().filter(|item| {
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
    std::thread::scope(|scope| {
        let cancelled_ref = &cancelled;
        let is_cancelled_ref = &is_cancelled;
        scope.spawn(move || {
            groups.into_par_iter().for_each_with(tx, |tx, group| {
                if is_cancelled_ref() {
                    cancelled_ref.store(true, Ordering::Relaxed);
                    return;
                }
                let state = BeatState::from(load_or_analyze(
                    &group[0],
                    is_cancelled_ref,
                    Arc::clone(cancelled_ref),
                ));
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

fn load_or_analyze(
    item: &AudioItem,
    is_cancelled: &impl Fn() -> bool,
    cancelled_flag: Arc<AtomicBool>,
) -> Result<Option<BeatAnalysis>, String> {
    let path = cache_path(item)?;
    if let Some(analysis) = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
    {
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
    let mut renderer = crate::streaming::OfflineAudioRenderer::new_with_interrupt(
        &source,
        SAMPLE_RATE,
        move || cancelled_flag.load(Ordering::Relaxed),
    )?;
    let start_frame = source.start.as_sample_frame(SAMPLE_RATE);
    let total_frames = source.source_duration.as_sample_frame(SAMPLE_RATE);
    let end_frame = start_frame.saturating_add(total_frames);
    let mut mono = Vec::with_capacity(total_frames as usize);
    let mut cursor = start_frame;
    while cursor < end_frame {
        if is_cancelled() {
            return Err("beat analysis cancelled".to_string());
        }
        let count = (end_frame - cursor).min(ANALYSIS_CHUNK_FRAMES) as usize;
        let samples = renderer.render_frames(&source, cursor, count)?;
        mono.extend(
            samples
                .as_chunks::<2>()
                .0
                .iter()
                .map(|ch| (ch[0] + ch[1]) * 0.5),
        );
        cursor += count as u64;
    }
    if is_cancelled() {
        return Err("beat analysis cancelled".to_string());
    }
    Ok(crate::beat_math::detect_beats(&mono, SAMPLE_RATE))
}
