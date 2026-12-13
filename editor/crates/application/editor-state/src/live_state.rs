use panko_core::Time;
use shrimply_project_document::project::{ItemAddress, LiveClipPlacement};
use shrimply_project_types::LiveTelemetryMap;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use uuid::Uuid;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LiveCommand {
    ToggleRecord { address: ItemAddress, manual: bool },
    PickScreen(Uuid),
    VideoSourceChanged(Uuid),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActiveRecording {
    pub sequence_path: Vec<Uuid>,
    pub manual: bool,
}

#[derive(Default)]
struct LiveRuntimeState {
    recordings: HashMap<Uuid, ActiveRecording>,
    progress: HashMap<Uuid, f64>,
    telemetry: HashMap<Uuid, LiveTelemetryMap>,
    monitored_mics: HashSet<Uuid>,
    commands: Vec<LiveCommand>,
    last_error: Option<String>,
    recording_error: Option<String>,
}

fn state() -> &'static Mutex<LiveRuntimeState> {
    static STATE: OnceLock<Mutex<LiveRuntimeState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(LiveRuntimeState::default()))
}

/// The first sample of a new take corresponds to the first visible frame,
/// including trims in enclosing sequences.
pub fn recording_source_offset(clip: &LiveClipPlacement<'_>) -> Time {
    let skipped = clip
        .visible_start
        .saturating_sub(clip.start)
        .scaled(clip.speed);
    Time::ZERO.signed_sub(skipped)
}

pub fn is_recording() -> bool {
    state()
        .lock()
        .is_ok_and(|guard| !guard.recordings.is_empty())
}

pub fn recording(item_id: Uuid) -> Option<ActiveRecording> {
    state()
        .lock()
        .ok()
        .and_then(|guard| guard.recordings.get(&item_id).cloned())
}

pub fn set_recordings(recordings: HashMap<Uuid, ActiveRecording>) -> bool {
    let Ok(mut guard) = state().lock() else {
        return false;
    };
    if guard.recordings == recordings {
        return false;
    }
    guard
        .progress
        .retain(|item, _| recordings.contains_key(item));
    guard.recordings = recordings;
    true
}

pub fn recording_progress(item_id: Uuid) -> Option<f64> {
    state()
        .lock()
        .ok()
        .and_then(|guard| guard.progress.get(&item_id).copied())
}

pub fn set_recording_progress(item_id: Uuid, progress: f64) {
    if let Ok(mut guard) = state().lock() {
        guard.progress.insert(item_id, progress);
    }
}

pub fn is_mic_monitored(item_id: Uuid) -> bool {
    state()
        .lock()
        .map(|guard| guard.monitored_mics.contains(&item_id))
        .unwrap_or(false)
}

pub fn set_mic_monitored(item_id: Uuid, enabled: bool) {
    if let Ok(mut guard) = state().lock() {
        if enabled {
            guard.monitored_mics.insert(item_id);
        } else {
            guard.monitored_mics.remove(&item_id);
        }
    }
}

pub fn push_command(command: LiveCommand) {
    if let Ok(mut guard) = state().lock() {
        guard.commands.push(command);
    }
}

pub fn drain_commands() -> Vec<LiveCommand> {
    state()
        .lock()
        .map(|mut guard| std::mem::take(&mut guard.commands))
        .unwrap_or_default()
}

pub fn take_last_error() -> Option<String> {
    state()
        .lock()
        .ok()
        .and_then(|mut guard| guard.last_error.take())
}

pub fn set_last_error(error: Option<String>) {
    if let Ok(mut guard) = state().lock() {
        guard.last_error = error;
    }
}

pub fn finish_with_error(error: String) {
    if let Ok(mut guard) = state().lock() {
        guard.recording_error = Some(error);
    }
}

pub fn take_recording_error() -> Option<String> {
    state()
        .lock()
        .ok()
        .and_then(|mut guard| guard.recording_error.take())
}

pub fn telemetry(item: Uuid) -> LiveTelemetryMap {
    state()
        .lock()
        .ok()
        .and_then(|state| state.telemetry.get(&item).cloned())
        .unwrap_or_default()
}

pub fn set_telemetry(item: Uuid, values: LiveTelemetryMap) {
    if let Ok(mut state) = state().lock() {
        state.telemetry.insert(item, values);
    }
}

pub fn clear_telemetry(item: Uuid) {
    if let Ok(mut state) = state().lock() {
        state.telemetry.remove(&item);
    }
}
