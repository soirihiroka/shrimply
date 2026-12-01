//! Shared live video/audio preview, SFU hub streaming, mesh device inventory, and
//! synchronized live clip recording coordinator with warped recording clock.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use shrimply_asset::Asset;
use shrimply_audio_engine::recording::{
    FinishedRecording as FinishedAudioRecording, LiveMicConfig, LiveMicSession,
    clear_live_audio_peak, live_audio_peak_db, set_live_audio_peak_db,
};
use shrimply_editor_state::live_state::{self, LiveCommand};
use shrimply_editor_state::player_state::{self, ProjectChange, SharedPlayerState};
use shrimply_math_core::{
    Fraction, Time, frame_index, live_recording_progress, warped_recording_rate,
};
use shrimply_project_document::project::{
    ItemAddress, ItemKind, ItemRef, LiveAutomation, LiveClip, LiveClipPlacement, LiveDeviceRef,
    Project, commit_edit,
};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation, resolve};
use shrimply_project_protocol::{
    LiveFrame, LiveRecordingClip, LiveRecordingSessionState, LiveSessionSummary, LiveStreamKind,
};
use shrimply_project_service::ProjectClient;
use shrimply_project_types::{DeviceFeatureValue, LiveMediaKind, LiveTelemetryMap};
use shrimply_property_model::timeline_value::TimelineValue;
use shrimply_timeline_edit::selection_state::{self, SharedSelectionState};
use shrimply_video_recording::live_preview::{self, CapturedFrame};
use shrimply_video_recording::live_stream::{LiveVideoDecoder, LiveVideoEncoder};
use shrimply_video_recording::{FinishedVideoRecording, LiveVideoConfig};
use uuid::Uuid;

#[cfg(not(target_os = "android"))]
use shrimply_audio_engine::recording::local_audio_devices;
#[cfg(any(
    target_os = "linux",
    windows,
    target_os = "macos",
    target_os = "android"
))]
use shrimply_video_recording::LiveSessionEvent;
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
use shrimply_video_recording::LiveVideoSession;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::AndroidCapture;

#[cfg(target_os = "android")]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MicrophonePermission {
    Unknown,
    Requested,
    Granted,
    Denied,
}

#[cfg(not(target_os = "android"))]
const DEVICE_DISCOVERY_INTERVAL: Duration = Duration::from_secs(2);
const LIVE_STREAM_CANCEL_POLL: Duration = Duration::from_millis(100);
const REMOTE_STREAM_RETRY_DELAY: Duration = Duration::from_millis(500);
const INPUT_READY_TIMEOUT: Duration = Duration::from_secs(60);
const AUDIO_PEAK_PUBLISH_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Clone, Eq, PartialEq)]
struct VideoSessionKey {
    is_screen: bool,
    device_id: String,
    config: LiveVideoConfig,
}

#[derive(Clone, Eq, PartialEq)]
struct MicSessionKey {
    device_id: Option<String>,
    sample_rate: Option<u32>,
}

struct ActiveVideoEntry {
    key: VideoSessionKey,
    overrides: LiveTelemetryMap,
    capture_size: Option<[u32; 2]>,
    #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
    session: LiveVideoSession,
    #[cfg(target_os = "android")]
    session: AndroidCapture,
    sfu: Option<SfuPublishBridge>,
}

struct ActiveMicEntry {
    key: MicSessionKey,
    session: LiveMicSession,
    sfu: Option<SfuPublishBridge>,
}

struct RemoteStreamHandle {
    stop: Arc<AtomicBool>,
    source: LiveDeviceRef,
    kind: LiveStreamKind,
    preview: Option<live_preview::ItemCapture>,
}

impl Drop for RemoteStreamHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(preview) = self.preview {
            preview.finish();
        }
    }
}

struct SfuPublishBridge {
    stop: Arc<AtomicBool>,
    demand: Arc<AtomicBool>,
    pick_epoch: Arc<AtomicU64>,
    last_handled_pick_epoch: u64,
    capture_size: Arc<Mutex<Option<[u32; 2]>>>,
}

impl Drop for SfuPublishBridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

struct RecordingPass {
    address: ItemAddress,
    started_videos: HashMap<Uuid, Instant>,
    stopped_videos: HashSet<Uuid>,
    failed_inputs: HashSet<Uuid>,
    waiting_for_input: Option<Instant>,
    started_audios: HashMap<Uuid, Instant>,
    stopped_audios: HashSet<Uuid>,
    finished_videos: HashMap<Uuid, FinishedVideoRecording>,
    finished_audios: HashMap<Uuid, FinishedAudioRecording>,
    range: std::ops::Range<Time>,
    source_offset: Time,
    playhead: Time,
    last_tick: Instant,
    finishing: bool,
    coordinated_recording: Option<Uuid>,
}

pub struct LiveRecordingCoordinator {
    preview_owner: Uuid,
    local_host_id: String,
    video_sessions: HashMap<Uuid, ActiveVideoEntry>,
    pending_video_publishers: HashMap<Uuid, SfuPublishBridge>,
    mic_sessions: HashMap<Uuid, ActiveMicEntry>,
    remote_streams: HashMap<Uuid, RemoteStreamHandle>,
    capture_retry: HashMap<Uuid, Instant>,
    screen_pick_pending: HashSet<Uuid>,
    recording: Option<RecordingPass>,
    #[cfg(not(target_os = "android"))]
    last_mesh_publish: Option<Instant>,
    #[cfg(not(target_os = "android"))]
    mesh_publish_in_flight: Arc<AtomicBool>,
    last_remote_recording: Option<Uuid>,
    device_revision: u64,
    expression_cache: TransformExpressionCache,
    expression_audio: shrimply_audio_engine::streaming::FrameAudioSampler,
    #[cfg(target_os = "android")]
    microphone_permission: MicrophonePermission,
    #[cfg(target_os = "android")]
    quick_video_active: bool,
    #[cfg(any(target_os = "android", target_os = "macos"))]
    denied_previews: HashMap<Uuid, VideoSessionKey>,
}

impl Default for LiveRecordingCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveRecordingCoordinator {
    pub fn new() -> Self {
        Self {
            preview_owner: Uuid::new_v4(),
            local_host_id: shrimply_project_service::live::local_host_id(),
            video_sessions: HashMap::new(),
            pending_video_publishers: HashMap::new(),
            mic_sessions: HashMap::new(),
            remote_streams: HashMap::new(),
            capture_retry: HashMap::new(),
            screen_pick_pending: HashSet::new(),
            recording: None,
            #[cfg(not(target_os = "android"))]
            last_mesh_publish: None,
            #[cfg(not(target_os = "android"))]
            mesh_publish_in_flight: Arc::new(AtomicBool::new(false)),
            last_remote_recording: None,
            device_revision: 0,
            expression_cache: TransformExpressionCache::default(),
            expression_audio: Default::default(),
            #[cfg(target_os = "android")]
            microphone_permission: MicrophonePermission::Unknown,
            #[cfg(target_os = "android")]
            quick_video_active: false,
            #[cfg(any(target_os = "android", target_os = "macos"))]
            denied_previews: HashMap::new(),
        }
    }

    #[cfg(target_os = "android")]
    pub fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    #[cfg(target_os = "android")]
    pub fn set_quick_video_active(&mut self, active: bool) {
        self.quick_video_active = active;
        if active
            && let Some(id) = self
                .video_sessions
                .iter()
                .find_map(|(&id, entry)| entry.session.preview_only.then_some(id))
        {
            self.reset_local_video_session(id);
        }
    }

    #[cfg(target_os = "android")]
    pub fn android_capture(&self) -> Option<&AndroidCapture> {
        self.video_sessions
            .values()
            .next()
            .map(|entry| &entry.session)
    }

    #[cfg(target_os = "android")]
    pub fn deliver_android_capture(&self, id: Uuid, event: LiveSessionEvent) {
        if let Some(capture) = self.android_capture().filter(|capture| capture.id == id) {
            capture.deliver(event);
        }
    }

    #[cfg(target_os = "android")]
    pub fn microphone_permission(&self) -> MicrophonePermission {
        self.microphone_permission
    }

    #[cfg(target_os = "android")]
    pub fn set_microphone_permission(&mut self, granted: bool) {
        self.microphone_permission = if granted {
            MicrophonePermission::Granted
        } else {
            MicrophonePermission::Denied
        };
    }

    pub fn poll(
        &mut self,
        project_cell: &RefCell<Project>,
        player_state: &SharedPlayerState,
        selection_state: &SharedSelectionState,
    ) {
        let mesh = shrimply_project_service::live::snapshot();

        #[cfg(not(target_os = "android"))]
        self.refresh_device_inventory(&mesh);
        if self.device_revision != mesh.device_revision {
            self.device_revision = mesh.device_revision;
            player_state::refresh_project(
                player_state,
                ProjectChange {
                    inspector: true,
                    ..Default::default()
                },
            );
        }

        if mesh.connected
            && let Some(recording) = &mesh.live_recording
        {
            if let Some(pass) = &mut self.recording
                && pass
                    .coordinated_recording
                    .is_some_and(|id| !recording.active || id != recording.recording_id)
            {
                pass.finishing = true;
            }
            if recording.active
                && self.recording.is_none()
                && self.last_remote_recording != Some(recording.recording_id)
            {
                self.last_remote_recording = Some(recording.recording_id);
                self.accept_recording(project_cell, player_state, recording);
            }
        }
        let active = self
            .recording
            .as_ref()
            .map(|pass| {
                (
                    pass.address.item_id(),
                    pass.address.sequence_path().to_vec(),
                )
            })
            .or_else(|| {
                mesh.live_recording
                    .as_ref()
                    .filter(|recording| recording.active)
                    .and_then(|recording| recording.clip.as_ref())
                    .map(|clip| (clip.item_id, clip.sequence_path.clone()))
            });
        if live_state::recording_item() != active {
            live_state::set_recording(active);
            player_state::refresh_project(
                player_state,
                ProjectChange {
                    inspector: true,
                    ..Default::default()
                },
            );
        }

        for command in live_state::drain_commands() {
            match command {
                LiveCommand::ToggleRecord(address) => {
                    if let Err(error) =
                        self.toggle_recording(project_cell, player_state, &mesh, &address)
                    {
                        live_state::finish_with_error(error);
                    }
                }
                LiveCommand::PickScreen(item_id) => {
                    let project = project_cell.borrow();
                    self.handle_pick_screen(&project, &mesh, item_id);
                }
                LiveCommand::VideoSourceChanged(item_id) => {
                    self.reset_local_video_session(item_id);
                    self.pending_video_publishers.remove(&item_id);
                    self.remote_streams.remove(&item_id);
                    self.capture_retry.remove(&item_id);
                    self.screen_pick_pending.remove(&item_id);
                    #[cfg(any(target_os = "android", target_os = "macos"))]
                    self.denied_previews.remove(&item_id);
                }
            }
        }

        // Apply terminal events before deciding whether a capture needs to be replaced.
        self.poll_video_events();

        // Synchronize active live preview sessions (local capture + remote SFU streams).
        {
            let project = project_cell.borrow();
            #[cfg(target_os = "android")]
            if self.microphone_permission == MicrophonePermission::Unknown
                && let Some(pass) = &self.recording
                && project.live_clip_placements().iter().any(|clip| {
                    let id = clip.address.item_id();
                    clip.address.kind() == ItemKind::Audio
                        && pass.address == clip.address
                        && !pass.failed_inputs.contains(&id)
                        && clip
                            .live
                            .source
                            .device
                            .targets_host(&self.local_host_id, mesh.project_id.is_some())
                        && mesh
                            .device(
                                LiveMediaKind::Audio,
                                None,
                                clip.live.source.device.device_id.as_deref(),
                            )
                            .is_some()
                })
            {
                // Obtain permission before the native video encoder can begin the pass.
                self.microphone_permission = MicrophonePermission::Requested;
            }
            self.sync_live_sessions(&project, selection_state, player_state, &mesh);
        }

        // Drive the recording clock and commit finished media.
        if self.recording.is_some() {
            self.step_recording(project_cell, player_state, &mesh);
        }
    }

    #[cfg(not(target_os = "android"))]
    fn refresh_device_inventory(&mut self, mesh: &shrimply_project_service::live::MeshSnapshot) {
        #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
        let _ = mesh;
        if self
            .last_mesh_publish
            .is_some_and(|t| t.elapsed() < DEVICE_DISCOVERY_INTERVAL)
        {
            return;
        }
        if self
            .mesh_publish_in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        self.last_mesh_publish = Some(Instant::now());
        let in_flight = self.mesh_publish_in_flight.clone();
        #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
        let previous = Arc::clone(&mesh.local_devices);
        thread::spawn(move || {
            let devices = local_audio_devices();
            #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
            let devices = devices
                .into_iter()
                .chain(shrimply_video_recording::local_video_devices(&previous))
                .collect::<Vec<_>>();
            let devices: Arc<[_]> = devices.into();
            shrimply_project_service::live::set_local_devices(devices);
            in_flight.store(false, Ordering::Release);
        });
    }

    fn handle_pick_screen(
        &mut self,
        project: &Project,
        mesh: &shrimply_project_service::live::MeshSnapshot,
        item_id: Uuid,
    ) {
        let Some(live) = find_live_video(project, item_id) else {
            return;
        };
        if !live.source.is_screen() {
            return;
        }
        if live
            .source
            .device
            .targets_host(&self.local_host_id, mesh.project_id.is_some())
        {
            #[cfg(target_os = "android")]
            self.denied_previews.remove(&item_id);
            self.reset_local_video_session(item_id);
            self.capture_retry.remove(&item_id);
            self.screen_pick_pending.insert(item_id);
        } else if mesh.connected
            && let (Some(project_id), Some(client)) = (mesh.project_id, mesh.client.clone())
        {
            thread::spawn(move || {
                if let Err(error) = client.request_remote_screen_pick(project_id, item_id) {
                    tracing::warn!(%error, "could not request remote screen picker");
                }
            });
        }
    }

    fn sync_live_sessions(
        &mut self,
        project: &Project,
        selection_state: &SharedSelectionState,
        player_state: &SharedPlayerState,
        mesh: &shrimply_project_service::live::MeshSnapshot,
    ) {
        let player = player_state::snapshot(player_state);
        let current_time = player.position;
        self.capture_retry
            .retain(|_, failed_at| failed_at.elapsed() < REMOTE_STREAM_RETRY_DELAY);
        let selected: HashSet<ItemAddress> =
            selection_state::selected_item_addresses(selection_state, project)
                .into_iter()
                .collect();

        let mut desired_local_videos = HashSet::new();
        let mut desired_video_publishers = HashSet::new();
        let mut desired_remote_streams = HashMap::new();
        let mut desired_local_mics = HashSet::new();

        let mut active = HashSet::new();
        for clip in project.live_clip_placements() {
            let item_id = clip.address.item_id();
            let recording_target = self
                .recording
                .as_ref()
                .and_then(|pass| (pass.address.item_id() == item_id).then_some(&pass.address));
            if recording_target.is_some_and(|address| *address != clip.address) {
                continue;
            }
            let recording_target = recording_target.is_some();
            if recording_target
                && self.recording.as_ref().is_some_and(|pass| {
                    pass.failed_inputs.contains(&item_id)
                        || pass.finished_videos.contains_key(&item_id)
                        || pass.playhead < clip.start
                })
            {
                continue;
            }
            if !recording_target
                && clip.has_recording
                && !project
                    .video_item(&clip.address)
                    .and_then(|item| item.live_state())
                    .is_some_and(|state| state.needs_recording())
            {
                continue;
            }
            let visible = selected.contains(&clip.address)
                || (clip.visible_start <= current_time && current_time < clip.visible_end);
            let media = if clip.address.kind() == ItemKind::Video {
                LiveMediaKind::Video
            } else {
                LiveMediaKind::Audio
            };
            let device = &clip.live.source.device;
            if device.targets_host(&self.local_host_id, mesh.project_id.is_some()) {
                let Some(descriptor) = mesh.device(media, None, device.device_id.as_deref()) else {
                    continue;
                };
                let mut peer_viewing = false;
                if media == LiveMediaKind::Video && mesh.connected {
                    desired_video_publishers.insert(item_id);
                    if !self.video_sessions.contains_key(&item_id)
                        && !self.pending_video_publishers.contains_key(&item_id)
                        && let Some(publisher) =
                            maybe_spawn_sfu_publisher(mesh, &self.local_host_id, item_id, media)
                    {
                        self.pending_video_publishers.insert(item_id, publisher);
                    }
                    peer_viewing = self
                        .video_sessions
                        .get(&item_id)
                        .and_then(|entry| entry.sfu.as_ref())
                        .or_else(|| self.pending_video_publishers.get(&item_id))
                        .is_some_and(|publisher| publisher.demand.load(Ordering::Acquire));
                }
                if !(visible
                    || peer_viewing
                    || recording_target
                    || self.screen_pick_pending.contains(&item_id))
                    || !active.insert(item_id)
                {
                    continue;
                }
                let playhead = self
                    .recording
                    .as_ref()
                    .filter(|_| recording_target)
                    .map_or(current_time, |pass| pass.playhead);
                let time = project
                    .keyframe_time(&clip.address, playhead)
                    .unwrap_or(Time::ZERO);
                let mut evaluation = None;
                let overrides = clip.live.source.overrides(descriptor, |curve, kind| {
                    let expression = match curve {
                        LiveAutomation::Number(curve) => &curve.expression,
                        LiveAutomation::Boolean(curve) => &curve.expression,
                    };
                    if !expression
                        .as_ref()
                        .is_some_and(|expression| expression.enabled)
                    {
                        return curve.value_at(kind, time);
                    }
                    let evaluation =
                        evaluation.get_or_insert_with(|| match project.item(&clip.address) {
                            Some(ItemRef::Video(item)) => {
                                let position = project
                                    .timeline_time_to_sequence(&clip.address.track(), playhead)
                                    .unwrap_or(playhead);
                                let audio = self.expression_audio.sample(
                                    project,
                                    playhead,
                                    player.revision,
                                );
                                VisualEvaluation::for_item_at_local_time_with_audio(
                                    project, item, position, time, &audio,
                                )
                            }
                            Some(ItemRef::Audio(item)) => {
                                VisualEvaluation::for_audio_item_local_time(project, item, time)
                            }
                            _ => unreachable!("automation requires a live audio or video item"),
                        });
                    match curve {
                        LiveAutomation::Number(curve) => DeviceFeatureValue::from_f32_for_kind(
                            kind,
                            resolve(curve, evaluation, &mut self.expression_cache),
                        ),
                        LiveAutomation::Boolean(curve) => DeviceFeatureValue::Bool(
                            resolve(curve, evaluation, &mut self.expression_cache).get(),
                        )
                        .validated_for(kind),
                    }
                });
                match media {
                    LiveMediaKind::Video => {
                        desired_local_videos.insert(item_id);
                        self.ensure_local_video_session(
                            item_id,
                            VideoSessionKey {
                                is_screen: clip.live.source.is_screen(),
                                device_id: descriptor.id.clone(),
                                config: LiveVideoConfig::from_features(
                                    item_id,
                                    project.fps,
                                    &overrides,
                                ),
                            },
                            overrides,
                            recording_target,
                            mesh,
                        );
                    }
                    LiveMediaKind::Audio => {
                        desired_local_mics.insert(item_id);
                        #[cfg(target_os = "android")]
                        {
                            if self.microphone_permission == MicrophonePermission::Unknown
                                && live_state::is_mic_monitored(item_id)
                            {
                                self.microphone_permission = MicrophonePermission::Requested;
                            }
                            if self.microphone_permission != MicrophonePermission::Granted {
                                if self.microphone_permission == MicrophonePermission::Denied
                                    && let Some(pass) = self.recording.as_mut()
                                {
                                    pass.failed_inputs.insert(item_id);
                                    live_state::set_last_error(Some(
                                        "Microphone permission is required to record audio.".into(),
                                    ));
                                }
                                continue;
                            }
                        }
                        self.ensure_local_mic_session(
                            item_id,
                            device.device_id.clone(),
                            &overrides,
                            mesh,
                        );
                    }
                }
            } else if mesh.connected
                && device.host_id.is_some()
                && (visible || recording_target)
                && mesh
                    .device(
                        media,
                        device.host_id.as_deref(),
                        device.device_id.as_deref(),
                    )
                    .is_some()
            {
                desired_remote_streams.insert(item_id, (device.clone(), media));
            }
        }

        // Tear down obsolete local video sessions & pending screen announcements.
        let stale_videos: Vec<Uuid> = self
            .video_sessions
            .keys()
            .copied()
            .filter(|id| !desired_local_videos.contains(id))
            .collect();
        for id in stale_videos {
            if let Some(pass) = self.recording.as_mut()
                && pass.started_videos.contains_key(&id)
                && !pass.finished_videos.contains_key(&id)
            {
                pass.failed_inputs.insert(id);
            }
            self.reset_local_video_session(id);
        }
        self.pending_video_publishers.retain(|id, _| {
            desired_video_publishers.contains(id) && !self.video_sessions.contains_key(id)
        });
        #[cfg(any(target_os = "android", target_os = "macos"))]
        self.denied_previews
            .retain(|id, _| desired_local_videos.contains(id));

        // Tear down obsolete local mic sessions.
        let stale_mics: Vec<Uuid> = self
            .mic_sessions
            .keys()
            .copied()
            .filter(|id| !desired_local_mics.contains(id))
            .collect();
        for id in stale_mics {
            self.mic_sessions.remove(&id);
            clear_live_audio_peak(id);
            live_state::clear_telemetry(id);
        }

        // Sync remote SFU subscriber streams.
        let stale_remote: Vec<Uuid> = self
            .remote_streams
            .iter()
            .filter_map(|(&id, handle)| {
                desired_remote_streams
                    .get(&id)
                    .is_none_or(|(source, kind)| handle.source != *source || handle.kind != *kind)
                    .then_some(id)
            })
            .collect();
        for id in stale_remote {
            self.remote_streams.remove(&id);
            clear_live_audio_peak(id);
        }
        if mesh.connected
            && let (Some(project_id), Some(client)) = (mesh.project_id, mesh.client.as_ref())
        {
            for (item_id, (source, kind)) in desired_remote_streams {
                self.remote_streams.entry(item_id).or_insert_with(|| {
                    spawn_remote_subscriber(client.clone(), project_id, item_id, source, kind)
                });
            }
        }
    }

    fn reset_local_video_session(&mut self, item_id: Uuid) {
        if let Some(mut entry) = self.video_sessions.remove(&item_id) {
            if let Some(publisher) = entry.sfu.take() {
                self.pending_video_publishers.insert(item_id, publisher);
            }
            live_preview::clear_item(item_id);
            live_state::clear_telemetry(item_id);
        }
    }

    fn ensure_local_video_session(
        &mut self,
        item_id: Uuid,
        key: VideoSessionKey,
        overrides: LiveTelemetryMap,
        recording_target: bool,
        mesh: &shrimply_project_service::live::MeshSnapshot,
    ) {
        #[cfg(any(
            target_os = "linux",
            windows,
            target_os = "macos",
            target_os = "android"
        ))]
        let config = key.config;
        let needs_restart = self.video_sessions.get(&item_id).is_none_or(|existing| {
            #[cfg(target_os = "android")]
            if existing.session.preview_only == recording_target {
                return true;
            }
            existing.key != key
        });

        if needs_restart {
            if self.capture_retry.contains_key(&item_id) {
                return;
            }
            if let Some(entry) = self.video_sessions.get_mut(&item_id)
                && entry.key != key
            {
                // The old channel retains a keyframe from the previous capture format.
                entry.sfu = None;
            }
            self.reset_local_video_session(item_id);
            if let Some(pass) = self.recording.as_mut()
                && pass.started_videos.contains_key(&item_id)
            {
                pass.failed_inputs.insert(item_id);
                return;
            }
            #[cfg(target_os = "android")]
            if self.quick_video_active
                || self.microphone_permission == MicrophonePermission::Requested
                || (!recording_target
                    && (self.recording.is_some()
                        || self.denied_previews.get(&item_id) == Some(&key)))
                || self
                    .android_capture()
                    .is_some_and(|capture| capture.stopping.get())
            {
                return;
            }
            #[cfg(target_os = "android")]
            if !self.video_sessions.is_empty() {
                let preview = self
                    .video_sessions
                    .iter()
                    .find_map(|(&id, entry)| entry.session.preview_only.then_some(id));
                if let Some(preview) = preview
                    .filter(|_| recording_target || self.screen_pick_pending.contains(&item_id))
                {
                    self.reset_local_video_session(preview);
                } else {
                    if let Some(pass) = self.recording.as_mut() {
                        pass.failed_inputs.insert(item_id);
                        live_state::set_last_error(Some(
                            "Android can record one video source at a time.".into(),
                        ));
                    }
                    return;
                }
            }
            #[cfg(target_os = "macos")]
            if !recording_target && self.denied_previews.get(&item_id) == Some(&key) {
                return;
            }
            // Only the owning device can authorize screen capture.
            let can_capture_screen =
                !key.is_screen || self.screen_pick_pending.remove(&item_id) || recording_target;
            #[cfg(not(any(
                target_os = "linux",
                windows,
                target_os = "macos",
                target_os = "android"
            )))]
            let _ = can_capture_screen;
            #[cfg(any(
                target_os = "linux",
                windows,
                target_os = "macos",
                target_os = "android"
            ))]
            if can_capture_screen {
                #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
                let started = if key.is_screen {
                    LiveVideoSession::start_screen(config)
                } else {
                    LiveVideoSession::start_camera(&key.device_id, config, overrides.clone())
                };
                #[cfg(target_os = "android")]
                let started: Result<_, String> = Ok(AndroidCapture::new(
                    (!key.is_screen).then(|| key.device_id.clone()),
                    config,
                    overrides.clone(),
                    !recording_target,
                ));
                match started {
                    Ok(session) => {
                        let sfu = self.pending_video_publishers.remove(&item_id).or_else(|| {
                            maybe_spawn_sfu_publisher(
                                mesh,
                                &self.local_host_id,
                                item_id,
                                LiveStreamKind::Video,
                            )
                        });
                        self.video_sessions.insert(
                            item_id,
                            ActiveVideoEntry {
                                key,
                                overrides,
                                capture_size: None,
                                session,
                                sfu,
                            },
                        );
                    }
                    Err(error) => {
                        tracing::warn!(%item_id, %error, "could not start live video session");
                        live_state::set_last_error(Some(error));
                        self.capture_retry.insert(item_id, Instant::now());
                    }
                }
            }
        } else if let Some(entry) = self.video_sessions.get_mut(&item_id) {
            if !entry.key.is_screen && entry.overrides != overrides {
                #[cfg(any(
                    target_os = "linux",
                    windows,
                    target_os = "macos",
                    target_os = "android"
                ))]
                entry.session.apply_features(overrides.clone());
                entry.overrides = overrides;
            }
            if entry.sfu.is_none() && mesh.connected {
                entry.sfu = maybe_spawn_sfu_publisher(
                    mesh,
                    &self.local_host_id,
                    item_id,
                    LiveStreamKind::Video,
                );
                if let Some(publisher) = &entry.sfu {
                    *publisher.capture_size.lock().expect("live capture size") = entry.capture_size;
                }
            }
        }
    }

    fn ensure_local_mic_session(
        &mut self,
        item_id: Uuid,
        device_id: Option<String>,
        overrides: &LiveTelemetryMap,
        mesh: &shrimply_project_service::live::MeshSnapshot,
    ) {
        let config = LiveMicConfig::from_features(overrides);
        let key = MicSessionKey {
            device_id: device_id.clone(),
            sample_rate: config.sample_rate(),
        };
        let needs_restart = self
            .mic_sessions
            .get(&item_id)
            .is_none_or(|existing| existing.key != key || existing.session.input_failed());
        if needs_restart {
            if self.capture_retry.contains_key(&item_id) {
                return;
            }
            self.mic_sessions.remove(&item_id);
            if let Some(pass) = self.recording.as_mut()
                && pass.started_audios.contains_key(&item_id)
            {
                pass.failed_inputs.insert(item_id);
                return;
            }
            match LiveMicSession::start(item_id, device_id.as_deref(), &config) {
                Ok(session) => {
                    session.set_monitor(live_state::is_mic_monitored(item_id));
                    let sfu = maybe_spawn_sfu_publisher(
                        mesh,
                        &self.local_host_id,
                        item_id,
                        LiveStreamKind::Audio,
                    );
                    self.mic_sessions
                        .insert(item_id, ActiveMicEntry { key, session, sfu });
                }
                Err(error) => {
                    if let Some(pass) = self.recording.as_mut() {
                        pass.failed_inputs.insert(item_id);
                    }
                    tracing::warn!(%item_id, %error, "could not start live microphone session");
                    live_state::set_last_error(Some(error));
                    self.capture_retry.insert(item_id, Instant::now());
                }
            }
        } else if let Some(entry) = self.mic_sessions.get_mut(&item_id) {
            entry.session.apply_config(&config);
            live_state::set_telemetry(item_id, entry.session.current_telemetry());
            entry
                .session
                .set_monitor(live_state::is_mic_monitored(item_id));
            if entry.sfu.is_none() && mesh.connected {
                entry.sfu = maybe_spawn_sfu_publisher(
                    mesh,
                    &self.local_host_id,
                    item_id,
                    LiveStreamKind::Audio,
                );
            }
        }
    }

    fn poll_video_events(&mut self) {
        let mut pick_triggered = Vec::new();
        #[cfg(any(
            target_os = "linux",
            windows,
            target_os = "macos",
            target_os = "android"
        ))]
        let mut drop_sessions = Vec::new();

        for (&item_id, sfu) in &mut self.pending_video_publishers {
            let epoch = sfu.pick_epoch.load(Ordering::Acquire);
            if epoch > sfu.last_handled_pick_epoch {
                sfu.last_handled_pick_epoch = epoch;
                pick_triggered.push(item_id);
            }
        }

        #[cfg(any(
            target_os = "linux",
            windows,
            target_os = "macos",
            target_os = "android"
        ))]
        for (&item_id, entry) in &mut self.video_sessions {
            if let Some(sfu) = &mut entry.sfu {
                let epoch = sfu.pick_epoch.load(Ordering::Acquire);
                if epoch > sfu.last_handled_pick_epoch {
                    sfu.last_handled_pick_epoch = epoch;
                    if entry.key.is_screen {
                        pick_triggered.push(item_id);
                    }
                }
            }
            loop {
                match entry.session.try_event() {
                    Ok(LiveSessionEvent::Ready { width, height }) => {
                        entry.capture_size = Some([width, height]);
                        if let Some(publisher) = &entry.sfu {
                            *publisher.capture_size.lock().expect("live capture size") =
                                entry.capture_size;
                        }
                    }
                    Ok(LiveSessionEvent::Telemetry(values)) => {
                        live_state::set_telemetry(item_id, values)
                    }
                    #[cfg(target_os = "macos")]
                    Ok(LiveSessionEvent::RecordingStarted) => (),
                    Ok(LiveSessionEvent::Cancelled) => {
                        drop_sessions.push((item_id, !entry.key.is_screen));
                        break;
                    }
                    #[cfg(any(target_os = "android", target_os = "macos"))]
                    Ok(LiveSessionEvent::PermissionDenied(error)) => {
                        live_state::set_last_error(Some(error));
                        drop_sessions.push((item_id, false));
                        break;
                    }
                    Ok(LiveSessionEvent::Recorded(result)) => match result {
                        Ok(finished) => {
                            if let Some(pass) = &mut self.recording {
                                pass.finished_videos.insert(item_id, finished);
                            }
                            #[cfg(target_os = "android")]
                            {
                                drop_sessions.push((item_id, false));
                                break;
                            }
                        }
                        Err(error) => {
                            tracing::error!(%item_id, %error, "live video recording failed");
                            live_state::set_last_error(Some(error));
                            drop_sessions.push((item_id, true));
                            break;
                        }
                    },
                    Ok(LiveSessionEvent::Error(error)) => {
                        tracing::error!(%item_id, %error, "live video session error");
                        live_state::set_last_error(Some(error));
                        drop_sessions.push((item_id, true));
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        drop_sessions.push((item_id, true));
                        break;
                    }
                }
            }
        }
        #[cfg(any(
            target_os = "linux",
            windows,
            target_os = "macos",
            target_os = "android"
        ))]
        for (id, retry) in drop_sessions {
            if retry {
                self.capture_retry.insert(id, Instant::now());
            }
            #[cfg(target_os = "android")]
            if let Some(entry) = self.video_sessions.get(&id)
                && entry.session.preview_only
            {
                if !retry {
                    self.denied_previews.insert(id, entry.key.clone());
                }
                self.reset_local_video_session(id);
                continue;
            }
            #[cfg(target_os = "macos")]
            if !retry
                && let Some(entry) = self.video_sessions.get(&id)
                && !entry.key.is_screen
            {
                self.denied_previews.insert(id, entry.key.clone());
            }
            if let Some(pass) = self.recording.as_mut()
                && !pass.finished_videos.contains_key(&id)
            {
                pass.failed_inputs.insert(id);
            }
            self.video_sessions.remove(&id);
            live_preview::clear_item(id);
            live_state::clear_telemetry(id);
        }
        for id in pick_triggered {
            #[cfg(target_os = "android")]
            self.denied_previews.remove(&id);
            self.reset_local_video_session(id);
            self.capture_retry.remove(&id);
            self.screen_pick_pending.insert(id);
        }
    }

    fn toggle_recording(
        &mut self,
        project_cell: &RefCell<Project>,
        player_state: &SharedPlayerState,
        mesh: &shrimply_project_service::live::MeshSnapshot,
        address: &ItemAddress,
    ) -> Result<(), String> {
        if let Some(pass) = &mut self.recording {
            if &pass.address == address {
                pass.finishing = true;
            }
            return Ok(());
        }
        if let Some(recording) = mesh
            .live_recording
            .as_ref()
            .filter(|recording| recording.active)
        {
            if recording.clip.as_ref().is_some_and(|clip| {
                clip.item_id == address.item_id() && clip.sequence_path == address.sequence_path()
            }) {
                self.stop_shared_recording(recording.recording_id);
            }
            return Ok(());
        }
        let project = project_cell.borrow();
        let clip = project
            .live_clip_placements()
            .into_iter()
            .find(|clip| &clip.address == address && clip.forward)
            .ok_or("Recording requires an enabled live clip with forward playback")?;
        let device = &clip.live.source.device;
        let media = if address.kind() == ItemKind::Video {
            LiveMediaKind::Video
        } else {
            LiveMediaKind::Audio
        };
        if mesh
            .device(
                media,
                device.host_id.as_deref(),
                device.device_id.as_deref(),
            )
            .is_none()
        {
            return Err("The recording source is unavailable".into());
        }
        if mesh.project_id.is_some() {
            if !mesh.connected {
                return Err("Connect to the project server before recording".into());
            }
            let source_host_id = device.host_id.clone().ok_or("Select a recording source")?;
            let (start_frame, end_frame) = recording_frames(&clip, project.fps);
            shrimply_project_service::live::queue_recording_request(LiveRecordingSessionState {
                active: true,
                recording_id: Uuid::new_v4(),
                initiator_host_id: self.local_host_id.clone(),
                start_frame,
                end_frame,
                clip: Some(LiveRecordingClip {
                    item_id: address.item_id(),
                    sequence_path: address.sequence_path().to_vec(),
                    source_host_id,
                    source_device_id: device.device_id.clone(),
                }),
            });
        } else {
            let (range, source_offset) = recording_range(&clip);
            drop(project);
            self.start_recording(address.clone(), range, source_offset, player_state, None);
        }
        Ok(())
    }

    fn accept_recording(
        &mut self,
        project_cell: &RefCell<Project>,
        player_state: &SharedPlayerState,
        recording: &LiveRecordingSessionState,
    ) {
        let Some(target) = &recording.clip else {
            if recording.initiator_host_id == self.local_host_id {
                live_state::finish_with_error(
                    "The project server does not support clip recording".into(),
                );
            }
            return;
        };
        if target.source_host_id != self.local_host_id || self.recording.is_some() {
            return;
        }
        let capture = {
            let project = project_cell.borrow();
            project
                .live_clip_placements()
                .into_iter()
                .find(|clip| {
                    clip.address.item_id() == target.item_id
                        && clip.address.sequence_path() == target.sequence_path
                        && clip.forward
                        && clip
                            .live
                            .source
                            .device
                            .targets_host(&self.local_host_id, true)
                        && clip.live.source.device.device_id == target.source_device_id
                        && recording_frames(clip, project.fps)
                            == (recording.start_frame, recording.end_frame)
                })
                .map(|clip| {
                    let (range, offset) = recording_range(&clip);
                    (clip.address, range, offset)
                })
        };
        let Some((address, range, offset)) = capture else {
            live_state::finish_with_error(
                "The recording clip changed before capture started".into(),
            );
            self.stop_shared_recording(recording.recording_id);
            return;
        };
        self.start_recording(
            address,
            range,
            offset,
            player_state,
            Some(recording.recording_id),
        );
    }

    fn start_recording(
        &mut self,
        address: ItemAddress,
        range: std::ops::Range<Time>,
        source_offset: Time,
        player_state: &SharedPlayerState,
        coordinated_recording: Option<Uuid>,
    ) {
        #[cfg(target_os = "android")]
        if self.microphone_permission == MicrophonePermission::Denied {
            self.microphone_permission = MicrophonePermission::Unknown;
        }
        let item_id = address.item_id();
        live_state::set_last_error(None);
        player_state::set_playing(player_state, false);
        player_state::seek_time(player_state, range.start);
        live_state::set_recording(Some((item_id, address.sequence_path().to_vec())));
        live_preview::set_recording_items(
            self.preview_owner,
            (address.kind() == ItemKind::Video)
                .then_some(item_id)
                .into_iter()
                .collect(),
        );
        self.recording = Some(RecordingPass {
            address,
            started_videos: HashMap::new(),
            stopped_videos: HashSet::new(),
            failed_inputs: HashSet::new(),
            waiting_for_input: None,
            started_audios: HashMap::new(),
            stopped_audios: HashSet::new(),
            finished_videos: HashMap::new(),
            finished_audios: HashMap::new(),
            playhead: range.start,
            range,
            source_offset,
            last_tick: Instant::now(),
            finishing: false,
            coordinated_recording,
        });
        player_state::refresh_project(
            player_state,
            ProjectChange {
                inspector: true,
                ..Default::default()
            },
        );
    }

    fn stop_shared_recording(&self, recording_id: Uuid) {
        shrimply_project_service::live::queue_recording_request(LiveRecordingSessionState {
            active: false,
            recording_id,
            initiator_host_id: self.local_host_id.clone(),
            start_frame: 0,
            end_frame: 0,
            clip: None,
        });
    }

    fn step_recording(
        &mut self,
        project_cell: &RefCell<Project>,
        player_state: &SharedPlayerState,
        mesh: &shrimply_project_service::live::MeshSnapshot,
    ) {
        let now = Instant::now();
        let seek_to = {
            let project = project_cell.borrow();
            let Some(pass) = self.recording.as_mut() else {
                return;
            };
            let dt_micros = now.duration_since(pass.last_tick).as_micros().min(100_000) as i64;
            pass.last_tick = now;

            if !pass.finishing {
                let id = pass.address.item_id();
                let Some(clip) = project.live_clip_placements().into_iter().find(|clip| {
                    clip.address == pass.address
                        && clip
                            .live
                            .source
                            .device
                            .targets_host(&self.local_host_id, mesh.project_id.is_some())
                }) else {
                    pass.finishing = true;
                    return;
                };
                if pass.failed_inputs.contains(&id) {
                    pass.finishing = true;
                    return;
                }
                let started =
                    pass.started_videos.contains_key(&id) || pass.started_audios.contains_key(&id);
                if started {
                    let rate = warped_recording_rate(&[clip.speed]);
                    let wall_dt = Time::from_fraction(dt_micros, 1_000_000);
                    pass.playhead = pass
                        .playhead
                        .saturating_add(wall_dt.scaled(rate))
                        .min(pass.range.end);
                } else {
                    let ready = if clip.address.kind() == ItemKind::Video {
                        self.video_sessions
                            .get(&id)
                            .is_some_and(|entry| entry.capture_size.is_some())
                    } else {
                        self.mic_sessions.contains_key(&id)
                    };
                    if !ready {
                        let requested = pass.waiting_for_input.get_or_insert(now);
                        if now.duration_since(*requested) >= INPUT_READY_TIMEOUT {
                            live_state::set_last_error(Some(
                                "The recording input did not become ready".into(),
                            ));
                            pass.finishing = true;
                        }
                        return;
                    }
                }
                let start_time = match clip.address.kind() {
                    ItemKind::Video => {
                        #[cfg(any(
                            target_os = "linux",
                            windows,
                            target_os = "macos",
                            target_os = "android"
                        ))]
                        if let Some(entry) = self.video_sessions.get(&id) {
                            pass.started_videos.entry(id).or_insert_with(|| {
                                #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
                                entry.session.begin_recording(entry.key.config.fps);
                                now
                            });
                        }
                        pass.started_videos.get(&id)
                    }
                    ItemKind::Audio => {
                        if let Some(entry) = self.mic_sessions.get(&id) {
                            pass.started_audios.entry(id).or_insert_with(|| {
                                entry.session.begin_recording();
                                now
                            });
                        }
                        pass.started_audios.get(&id)
                    }
                    _ => unreachable!(),
                };
                let recorded = start_time.map_or(Time::ZERO, |started| {
                    Time::from_nanos(
                        u64::try_from(now.duration_since(*started).as_nanos()).unwrap_or(u64::MAX),
                    )
                });
                let progress = live_recording_progress(
                    recorded,
                    pass.range.end.saturating_sub(pass.range.start),
                    clip.speed,
                    project.fps,
                );
                live_state::set_recording_progress(HashMap::from([(id, progress)]));

                if pass.playhead >= pass.range.end {
                    pass.finishing = true;
                }
                Some(pass.playhead)
            } else {
                None
            }
        };

        if let Some(playhead) = seek_to {
            player_state::seek_time(player_state, playhead);
        }

        let ready_to_commit = {
            let Some(pass) = self.recording.as_mut() else {
                return;
            };
            if !pass.finishing {
                return;
            }
            let pending_videos: Vec<Uuid> = pass
                .started_videos
                .keys()
                .copied()
                .filter(|id| !pass.stopped_videos.contains(id))
                .collect();
            for id in pending_videos {
                #[cfg(any(
                    target_os = "linux",
                    windows,
                    target_os = "macos",
                    target_os = "android"
                ))]
                if let Some(entry) = self.video_sessions.get(&id) {
                    entry.session.stop_recording();
                }
                pass.stopped_videos.insert(id);
            }

            let pending_audios: Vec<Uuid> = pass
                .started_audios
                .keys()
                .copied()
                .filter(|id| !pass.stopped_audios.contains(id))
                .collect();
            for id in pending_audios {
                pass.stopped_audios.insert(id);
                if let Some(entry) = self.mic_sessions.get(&id) {
                    match entry.session.finish_recording() {
                        Ok(finished) => {
                            pass.finished_audios.insert(id, finished);
                        }
                        Err(error) => {
                            tracing::warn!(%id, %error, "live audio finalize failed");
                        }
                    }
                }
            }

            pass.started_videos.keys().all(|id| {
                pass.finished_videos.contains_key(id)
                    || pass.failed_inputs.contains(id)
                    || !self.video_sessions.contains_key(id)
            })
        };

        if !ready_to_commit {
            return;
        }

        let Some(mut completed) = self.recording.take() else {
            return;
        };
        let id = completed.address.item_id();
        let lost_input = !completed.finished_videos.contains_key(&id)
            && !completed.finished_audios.contains_key(&id);
        if lost_input {
            let error = live_state::take_last_error().unwrap_or_else(|| {
                "An input did not produce a recording. Check the selected recording devices.".into()
            });
            live_state::finish_with_error(error);
        }
        let (any_video, any_audio) = {
            let mut project = project_cell.borrow_mut();
            let mut any_video = false;
            let mut any_audio = false;

            let address = &completed.address;
            if let Some(mut finished) = completed.finished_videos.remove(&id)
                && let Some(item) = project.video_item_mut(address)
            {
                let path = finished.path().to_path_buf();
                item.file = Asset::from(path.as_path());
                item.source_duration = finished.duration;
                item.source_width = finished.width;
                item.source_height = finished.height;
                item.alpha_mask_video = finished.alpha_track_id;
                if finished.rotation_degrees != 0 {
                    item.transform.rotation_degrees =
                        TimelineValue::new_const(finished.rotation_degrees as f32);
                }
                item.time_offset = completed.source_offset;
                item.mark_live_recorded(std::mem::take(&mut finished.recorded_telemetry));
                finished.keep();
                any_video = true;
            }
            if let Some(finished) = completed.finished_audios.remove(&id)
                && let Some(item) = project.audio_item_mut(address)
            {
                item.file = Asset::from(finished.path.as_path());
                item.source_duration = finished.duration;
                item.time_offset = completed.source_offset;
                item.mark_live_recorded(finished.recorded_telemetry);
                any_audio = true;
            }

            if any_video || any_audio {
                commit_edit(&project, "record-live-clips");
            }
            (any_video, any_audio)
        };

        live_preview::set_recording_items(self.preview_owner, HashSet::new());
        if let Some(recording_id) = completed.coordinated_recording {
            self.stop_shared_recording(recording_id);
        }
        live_state::set_recording(None);
        player_state::refresh_project(
            player_state,
            ProjectChange {
                video: any_video,
                audio: any_audio,
                audio_waveforms: any_audio,
                asset_contents: any_video || any_audio,
                inspector: true,
                ..Default::default()
            },
        );
    }
}

impl Drop for LiveRecordingCoordinator {
    fn drop(&mut self) {
        live_preview::set_recording_items(self.preview_owner, HashSet::new());
        live_state::set_recording(None);
        self.pending_video_publishers.clear();
        for (id, entry) in self.video_sessions.drain() {
            #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
            entry.session.stop();
            drop(entry);
            live_preview::clear_item(id);
        }
        for (id, _) in self.mic_sessions.drain() {
            clear_live_audio_peak(id);
        }
        for (id, _) in self.remote_streams.drain() {
            clear_live_audio_peak(id);
        }
    }
}

fn recording_frames(clip: &LiveClipPlacement<'_>, fps: Fraction) -> (i64, i64) {
    let start = frame_index(clip.visible_start, fps).unwrap_or(0);
    let end = frame_index(clip.visible_end, fps)
        .unwrap_or(start)
        .max(start.saturating_add(1));
    (start, end)
}

fn recording_range(clip: &LiveClipPlacement<'_>) -> (std::ops::Range<Time>, Time) {
    let skipped = clip
        .visible_start
        .saturating_sub(clip.start)
        .scaled(clip.speed);
    (
        clip.visible_start..clip.visible_end,
        Time::ZERO.signed_sub(skipped),
    )
}

fn find_live_video(project: &Project, item_id: Uuid) -> Option<&LiveClip> {
    project
        .live_clip_placements()
        .into_iter()
        .find(|clip| clip.address.kind() == ItemKind::Video && clip.address.item_id() == item_id)
        .map(|clip| clip.live)
}

fn maybe_spawn_sfu_publisher(
    mesh: &shrimply_project_service::live::MeshSnapshot,
    local_host_id: &str,
    item_id: Uuid,
    kind: LiveStreamKind,
) -> Option<SfuPublishBridge> {
    if !mesh.connected {
        return None;
    }
    let project_id = mesh.project_id?;
    let worker_client = mesh.client.clone()?;
    let stop = Arc::new(AtomicBool::new(false));
    let demand = Arc::new(AtomicBool::new(false));
    let pick_epoch = Arc::new(AtomicU64::new(0));
    let capture_size = Arc::new(Mutex::new(None));

    let worker_stop = stop.clone();
    let worker_demand = demand.clone();
    let worker_pick = pick_epoch.clone();
    let worker_size = capture_size.clone();
    let host_id = local_host_id.to_owned();
    let host_name = mesh.local_host_name.clone();

    thread::spawn(move || {
        let summary = LiveSessionSummary {
            item_id,
            host_id,
            host_name,
            kind,
            codec: None,
            width: 0,
            height: 0,
            capture_width: 0,
            capture_height: 0,
            peak_db: None,
            subscriber_count: 0,
        };
        let publisher = Uuid::new_v4();
        let mut last_pick = (0, 0);
        while !worker_stop.load(Ordering::Acquire) {
            let opened = worker_client
                .announce_live_session(project_id, publisher, &summary)
                .and_then(|control| {
                    worker_client
                        .watch_live_control(project_id, item_id, publisher)
                        .map(|stream| (control, stream))
                });
            let (mut control, mut controls) = match opened {
                Ok(opened) => opened,
                Err(error) if error.live_publisher_replaced() => return,
                Err(error) => {
                    tracing::debug!(%item_id, %error, "could not watch live SFU session");
                    thread::sleep(REMOTE_STREAM_RETRY_DELAY);
                    continue;
                }
            };
            let mut active_stream: Option<ActivePublishStream> = None;
            let mut last_keyframe_epoch = control.keyframe_epoch;
            while !worker_stop.load(Ordering::Acquire) {
                worker_demand.store(control.streaming_needed, Ordering::Release);
                if !control.streaming_needed
                    || active_stream
                        .as_ref()
                        .is_some_and(|stream| stream.worker.is_finished())
                {
                    active_stream = None;
                }
                if control.streaming_needed && active_stream.is_none() {
                    active_stream = Some(ActivePublishStream::start(
                        worker_client.clone(),
                        project_id,
                        item_id,
                        publisher,
                        kind,
                        worker_size.clone(),
                    ));
                }
                if control.keyframe_epoch > last_keyframe_epoch {
                    last_keyframe_epoch = control.keyframe_epoch;
                    if let Some(stream) = &active_stream {
                        stream.force_keyframe.store(true, Ordering::Release);
                    }
                }
                let pick = (control.session, control.pick_screen_epoch);
                if pick.1 > 0 && pick != last_pick {
                    worker_pick.fetch_add(1, Ordering::AcqRel);
                }
                last_pick = pick;
                match controls.next(LIVE_STREAM_CANCEL_POLL) {
                    Ok(Some(next)) => control = next,
                    Ok(None) => (),
                    Err(error) if error.live_publisher_replaced() => return,
                    Err(_) => break,
                }
            }
            worker_demand.store(false, Ordering::Release);
            drop(active_stream);
            if !worker_stop.load(Ordering::Acquire) {
                thread::sleep(REMOTE_STREAM_RETRY_DELAY);
            }
        }
        let _ = worker_client.close_live_session(project_id, item_id, publisher);
    });

    Some(SfuPublishBridge {
        stop,
        demand,
        pick_epoch,
        last_handled_pick_epoch: 0,
        capture_size,
    })
}

struct ActivePublishStream {
    stop: Arc<AtomicBool>,
    force_keyframe: Arc<AtomicBool>,
    _tap: Option<Arc<live_preview::FrameTap>>,
    worker: thread::JoinHandle<()>,
}

impl ActivePublishStream {
    fn start(
        client: ProjectClient,
        project_id: Uuid,
        item_id: Uuid,
        publisher: Uuid,
        kind: LiveStreamKind,
        capture_size: Arc<Mutex<Option<[u32; 2]>>>,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let force_keyframe = Arc::new(AtomicBool::new(false));
        let (wire_tx, wire_rx) = tokio::sync::mpsc::channel(16);

        let tap = match kind {
            LiveStreamKind::Video => {
                let (frame_tx, frame_rx) = mpsc::sync_channel::<CapturedFrame>(1);
                let tap: Arc<live_preview::FrameTap> = Arc::new(move |frame| {
                    let _ = frame_tx.try_send(frame);
                });
                live_preview::register_tap(item_id, Arc::downgrade(&tap));

                let enc_stop = stop.clone();
                let enc_kf = force_keyframe.clone();
                thread::spawn(move || {
                    let mut encoder: Option<LiveVideoEncoder> = None;
                    let mut allow_hardware = true;
                    let mut last_dims = (0_u32, 0_u32);
                    let mut seq = 1_u64;
                    let start = Instant::now();
                    while !enc_stop.load(Ordering::Acquire) {
                        let packets = match frame_rx.recv_timeout(Duration::from_millis(16)) {
                            Ok(frame) => {
                                let (w, h) = frame.dimensions();
                                if encoder.is_none() || last_dims != (w, h) {
                                    match LiveVideoEncoder::new(w, h, None, allow_hardware) {
                                        Ok(enc) => {
                                            last_dims = (w, h);
                                            encoder = Some(enc);
                                        }
                                        Err(error) => {
                                            tracing::warn!(%item_id, %error, "could not initialize live stream encoder");
                                            break;
                                        }
                                    }
                                }
                                encoder
                                    .as_mut()
                                    .expect("initialized live stream encoder")
                                    .encode_frame(
                                        &frame,
                                        start.elapsed().as_micros() as u64,
                                        enc_kf.swap(false, Ordering::AcqRel),
                                    )
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                let Some(encoder) = &mut encoder else {
                                    continue;
                                };
                                encoder.drain_packets()
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        };
                        let packets = match packets {
                            Ok(packets) => packets,
                            Err(error) => {
                                tracing::warn!(%item_id, %error, "could not encode live preview");
                                if encoder
                                    .as_ref()
                                    .is_some_and(LiveVideoEncoder::uses_hardware)
                                {
                                    allow_hardware = false;
                                    encoder = None;
                                    continue;
                                }
                                break;
                            }
                        };
                        for pkt in packets {
                            let [capture_width, capture_height] = capture_size
                                .lock()
                                .expect("live capture size")
                                .unwrap_or([last_dims.0, last_dims.1]);
                            let wire = LiveFrame {
                                codec: pkt.codec.wire_id().into(),
                                keyframe: pkt.keyframe,
                                audio: false,
                                sequence: seq,
                                pts_us: pkt.pts_us,
                                width: pkt.width.min(u32::from(u16::MAX)),
                                height: pkt.height.min(u32::from(u16::MAX)),
                                capture_width,
                                capture_height,
                                peak_db: f32::NEG_INFINITY,
                                data: pkt.data.into(),
                            };
                            seq = seq.wrapping_add(1);
                            if wire_tx.blocking_send(wire).is_err() {
                                return;
                            }
                        }
                    }
                });
                Some(tap)
            }
            LiveStreamKind::Audio => {
                let enc_stop = stop.clone();
                thread::spawn(move || {
                    let mut seq = 1_u64;
                    let start = Instant::now();
                    while !enc_stop.load(Ordering::Acquire) {
                        let peak_db = live_audio_peak_db(item_id).unwrap_or(-100.0);
                        let wire = LiveFrame {
                            keyframe: true,
                            audio: true,
                            sequence: seq,
                            pts_us: start.elapsed().as_micros() as u64,
                            peak_db,
                            ..LiveFrame::default()
                        };
                        seq = seq.wrapping_add(1);
                        if wire_tx.blocking_send(wire).is_err() {
                            return;
                        }
                        thread::sleep(AUDIO_PEAK_PUBLISH_INTERVAL);
                    }
                });
                None
            }
        };

        let worker = thread::spawn(move || {
            let _ = client.publish_live_stream(project_id, item_id, publisher, wire_rx);
        });

        Self {
            stop,
            force_keyframe,
            _tap: tap,
            worker,
        }
    }
}

impl Drop for ActivePublishStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn spawn_remote_subscriber(
    client: ProjectClient,
    project_id: Uuid,
    item_id: Uuid,
    source: LiveDeviceRef,
    kind: LiveStreamKind,
) -> RemoteStreamHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = stop.clone();
    let preview =
        (kind == LiveStreamKind::Video).then(|| live_preview::ItemCapture::start(item_id));

    thread::spawn(move || {
        while !worker_stop.load(Ordering::Acquire) {
            let Ok(mut response) = client.open_live_stream(project_id, item_id) else {
                thread::sleep(REMOTE_STREAM_RETRY_DELAY);
                continue;
            };
            let mut decoder: Option<LiveVideoDecoder> = None;
            let mut format = None;
            while !worker_stop.load(Ordering::Acquire) {
                let frame = match response.next(LIVE_STREAM_CANCEL_POLL) {
                    Ok(Some(frame)) => frame,
                    Ok(None) => continue,
                    Err(_) => break,
                };
                let Ok(codec) = shrimply_project_protocol::grpc::validate_live_frame(&frame) else {
                    break;
                };
                if frame.audio {
                    set_live_audio_peak_db(item_id, frame.peak_db);
                } else if let Some(codec) = codec {
                    let frame_format = (codec, frame.width, frame.height);
                    if format != Some(frame_format) || decoder.is_none() {
                        decoder = LiveVideoDecoder::new(codec).ok();
                        format = Some(frame_format);
                    }
                    if let Some(decoder) = decoder.as_mut()
                        && let Ok(Some((w, h, rgba))) =
                            decoder.decode(&frame.data, frame.keyframe, frame.pts_us)
                        && let Some(preview) = preview
                    {
                        preview.publish_rgba(w, h, rgba);
                    }
                }
            }
            if let Some(preview) = preview {
                preview.clear();
            }
            thread::sleep(REMOTE_STREAM_RETRY_DELAY);
        }
    });

    RemoteStreamHandle {
        stop,
        source,
        kind,
        preview,
    }
}
