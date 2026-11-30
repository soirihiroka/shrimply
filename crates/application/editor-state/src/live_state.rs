use shrimply_project_document::project::Project;
use shrimply_project_types::LiveTelemetryMap;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RecordButtonStyle {
    #[default]
    Hidden,
    Primary,
    Flat,
    Recording,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LiveCommand {
    ToggleRecord,
    PickScreen(Uuid),
}

#[derive(Default)]
struct LiveRuntimeState {
    recording: bool,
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

pub fn is_recording() -> bool {
    state().lock().map(|guard| guard.recording).unwrap_or(false)
}

pub fn set_recording(recording: bool) {
    if let Ok(mut guard) = state().lock() {
        guard.recording = recording;
        if !recording {
            guard.progress.clear();
        }
    }
}

pub fn record_button_style(project: &Project) -> RecordButtonStyle {
    if is_recording() {
        return RecordButtonStyle::Recording;
    }
    let summary = project.live_clip_summary();
    if summary.total == 0 {
        RecordButtonStyle::Hidden
    } else if summary.needs_recording() {
        RecordButtonStyle::Primary
    } else {
        RecordButtonStyle::Flat
    }
}

pub fn recording_progress(item_id: Uuid) -> Option<f64> {
    state()
        .lock()
        .ok()
        .and_then(|guard| guard.progress.get(&item_id).copied())
}

pub fn set_recording_progress(progress: HashMap<Uuid, f64>) {
    if let Ok(mut guard) = state().lock() {
        guard.progress = progress;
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
