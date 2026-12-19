use panko_core::Time;
use shrimply_project_document::project::{ItemAddress, LiveClipPlacement};
use shrimply_project_types::LiveTelemetryMap;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, OnceLock};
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
    #[cfg(target_os = "android")]
    camera: Option<(Uuid, String)>,
    commands: Vec<LiveCommand>,
    recording_error: Option<String>,
}

fn lock() -> MutexGuard<'static, LiveRuntimeState> {
    static STATE: OnceLock<Mutex<LiveRuntimeState>> = OnceLock::new();
    STATE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

pub fn recording_source_offset(clip: &LiveClipPlacement<'_>) -> Time {
    Time::ZERO.signed_sub(
        clip.visible_start
            .saturating_sub(clip.start)
            .scaled(clip.speed),
    )
}

pub fn is_recording() -> bool {
    !lock().recordings.is_empty()
}

pub fn recording(item_id: Uuid) -> Option<ActiveRecording> {
    lock().recordings.get(&item_id).cloned()
}

pub fn set_recordings(recordings: HashMap<Uuid, ActiveRecording>) -> bool {
    let mut state = lock();
    if state.recordings == recordings {
        return false;
    }
    state
        .progress
        .retain(|item, _| recordings.contains_key(item));
    state.recordings = recordings;
    true
}

pub fn recording_progress(item_id: Uuid) -> Option<f64> {
    lock().progress.get(&item_id).copied()
}

pub fn set_recording_progress(item_id: Uuid, progress: f64) {
    lock().progress.insert(item_id, progress);
}

pub fn is_mic_monitored(item_id: Uuid) -> bool {
    lock().monitored_mics.contains(&item_id)
}

pub fn set_mic_monitored(item_id: Uuid, enabled: bool) {
    let mut state = lock();
    if enabled {
        state.monitored_mics.insert(item_id);
    } else {
        state.monitored_mics.remove(&item_id);
    }
}

pub fn push_command(command: LiveCommand) {
    lock().commands.push(command);
}

pub fn drain_commands() -> Vec<LiveCommand> {
    std::mem::take(&mut lock().commands)
}

pub fn finish_with_error(error: String) {
    lock().recording_error = Some(error);
}

pub fn take_recording_error() -> Option<String> {
    lock().recording_error.take()
}

pub fn telemetry(item: Uuid) -> LiveTelemetryMap {
    lock().telemetry.get(&item).cloned().unwrap_or_default()
}

pub fn set_telemetry(item: Uuid, values: LiveTelemetryMap) {
    lock().telemetry.insert(item, values);
}

pub fn clear_telemetry(item: Uuid) {
    lock().telemetry.remove(&item);
}

// Permission to share a phone camera is local to this editor. Never serialize
// it in a project or accept it from a remote participant.
#[cfg(target_os = "android")]
pub fn camera_enabled(item: Uuid, device: &str) -> bool {
    lock()
        .camera
        .as_ref()
        .is_some_and(|(id, name)| *id == item && name == device)
}

#[cfg(target_os = "android")]
pub fn set_camera(camera: Option<(Uuid, String)>) {
    lock().camera = camera;
}
