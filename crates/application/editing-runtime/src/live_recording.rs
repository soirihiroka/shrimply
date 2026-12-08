//! Shared live video/audio preview, SFU hub streaming, mesh device inventory, and
//! synchronized live clip recording coordinator with warped recording clock.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use panko_core::{
    Fraction, Time, frame_index, live_recording_progress, time_from_signed_frame,
    warped_recording_rate,
};
use shrimply_asset::Asset;
use shrimply_audio_engine::recording::{
    FinishedRecording as FinishedAudioRecording, LiveMicConfig, LiveMicSession,
    clear_live_audio_peak, live_audio_peak_db, set_live_audio_peak_db,
};
use shrimply_editor_state::live_state::{self, ActiveRecording, LiveCommand};
use shrimply_editor_state::player_state::{self, ProjectChange, SharedPlayerState};
use shrimply_project_document::project::{
    ItemAddress, ItemKind, ItemRef, LiveAutomation, LiveClip, LiveClipPlacement, LiveDeviceRef,
    Project, commit_edit_checked,
};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation, resolve};
use shrimply_project_protocol::{
    LiveFrame, LiveRecordingClip, LiveRecordingRequest, LiveRecordingSessionState,
    LiveSessionSummary, LiveStreamKind, MAX_LIVE_FRAME_BYTES,
};
use shrimply_project_service::ProjectClient;
use shrimply_project_types::{DeviceFeatureValue, LiveMediaKind, LiveTelemetryMap};
use shrimply_property_model::timeline_value::TimelineValue;
use shrimply_timeline_edit::selection_state::{self, SharedSelectionState};
use shrimply_video_recording::live_preview::{self, CapturedFrame};
use shrimply_video_recording::live_stream::{
    LiveVideoDecoder, LiveVideoEncoder, STREAM_MAX_LONG_EDGE, stream_dimensions,
};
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
const LIVE_VIDEO_PACKET_POLL: Duration = Duration::from_millis(3);
const LIVE_VIDEO_FALLBACK_LONG_EDGE: u32 = 1280;
const LIVE_VIDEO_FRAME_BUDGET: Duration = Duration::from_nanos(1_000_000_000 / 45);
const LIVE_VIDEO_SLOW_FRAME_LIMIT: u8 = 8;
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
    streaming: Arc<AtomicBool>,
    pick_epoch: Arc<AtomicU64>,
    last_handled_pick_epoch: u64,
}

impl Drop for SfuPublishBridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

enum RecordedMedia {
    Video(FinishedVideoRecording),
    Audio(FinishedAudioRecording),
}

enum RecordingPhase {
    Waiting(Instant),
    Starting(Instant),
    Capturing(Instant),
    StopRequested,
    FinalizingVideo,
    Finished(Result<Option<RecordedMedia>, String>),
}

struct RecordingPass {
    address: ItemAddress,
    range: std::ops::Range<Time>,
    source_offset: Time,
    speed: Fraction,
    playhead: Time,
    shared_id: Option<Uuid>,
    manual: bool,
    phase: RecordingPhase,
}

impl RecordingPass {
    fn new(clip: LiveClipPlacement<'_>, shared_id: Option<Uuid>, manual: bool) -> Self {
        let skipped = clip
            .visible_start
            .saturating_sub(clip.start)
            .scaled(clip.speed);
        Self {
            address: clip.address,
            range: clip.visible_start..clip.visible_end,
            source_offset: Time::ZERO.signed_sub(skipped),
            speed: clip.speed,
            playhead: clip.visible_start,
            shared_id,
            manual,
            phase: RecordingPhase::Waiting(Instant::now()),
        }
    }

    fn stop(&mut self) {
        match self.phase {
            RecordingPhase::Waiting(_) => self.phase = RecordingPhase::Finished(Ok(None)),
            RecordingPhase::Starting(_) | RecordingPhase::Capturing(_) => {
                self.phase = RecordingPhase::StopRequested
            }
            _ => (),
        }
    }

    fn started(&self) -> bool {
        matches!(
            self.phase,
            RecordingPhase::Starting(_)
                | RecordingPhase::Capturing(_)
                | RecordingPhase::StopRequested
                | RecordingPhase::FinalizingVideo
        )
    }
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
    recordings: HashMap<Uuid, RecordingPass>,
    #[cfg(not(target_os = "android"))]
    last_mesh_publish: Option<Instant>,
    #[cfg(not(target_os = "android"))]
    mesh_publish_in_flight: Arc<AtomicBool>,
    seen_recordings: HashSet<Uuid>,
    device_revision: u64,
    expression_cache: TransformExpressionCache,
    expression_audio: shrimply_audio_engine::streaming::FrameAudioSampler,
    #[cfg(target_os = "android")]
    microphone_permission: MicrophonePermission,
    #[cfg(target_os = "android")]
    microphone_needed: bool,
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
    pub fn is_streaming_video(&self) -> bool {
        self.video_sessions.values().any(|entry| {
            entry
                .sfu
                .as_ref()
                .is_some_and(|bridge| bridge.streaming.load(Ordering::Acquire))
        })
    }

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
            recordings: HashMap::new(),
            #[cfg(not(target_os = "android"))]
            last_mesh_publish: None,
            #[cfg(not(target_os = "android"))]
            mesh_publish_in_flight: Arc::new(AtomicBool::new(false)),
            seen_recordings: HashSet::new(),
            device_revision: 0,
            expression_cache: TransformExpressionCache::default(),
            expression_audio: Default::default(),
            #[cfg(target_os = "android")]
            microphone_permission: MicrophonePermission::Unknown,
            #[cfg(target_os = "android")]
            microphone_needed: false,
            #[cfg(target_os = "android")]
            quick_video_active: false,
            #[cfg(any(target_os = "android", target_os = "macos"))]
            denied_previews: HashMap::new(),
        }
    }

    #[cfg(target_os = "android")]
    pub fn is_recording(&self) -> bool {
        !self.recordings.is_empty()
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
    pub fn microphone_in_use(&self) -> bool {
        self.microphone_needed
            || self
                .recordings
                .values()
                .any(|pass| pass.address.kind() == ItemKind::Audio)
    }

    #[cfg(target_os = "android")]
    pub fn set_microphone_permission(&mut self, granted: Option<bool>) {
        self.microphone_permission = match granted {
            Some(true) => MicrophonePermission::Granted,
            Some(false) => MicrophonePermission::Denied,
            None => MicrophonePermission::Unknown,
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

        if mesh.connected {
            for pass in self.recordings.values_mut() {
                if let Some(id) = pass.shared_id
                    && mesh
                        .live_recordings
                        .iter()
                        .find(|recording| recording.recording_id == id)
                        .is_none_or(|recording| recording.stopping)
                {
                    pass.stop();
                }
            }
            self.seen_recordings.retain(|id| {
                mesh.live_recordings
                    .iter()
                    .any(|recording| recording.recording_id == *id)
            });
            for recording in &mesh.live_recordings {
                if recording.clip.source_host_id == self.local_host_id
                    && !self.recordings.contains_key(&recording.clip.item_id)
                    && self.seen_recordings.insert(recording.recording_id)
                {
                    self.accept_recording(&project_cell.borrow(), recording);
                }
            }
        }

        for command in live_state::drain_commands() {
            match command {
                LiveCommand::ToggleRecord { address, manual } => {
                    if let Err(error) =
                        self.toggle_recording(&project_cell.borrow(), &mesh, &address, manual)
                    {
                        live_state::finish_with_error(error);
                    }
                }
                LiveCommand::PickScreen(item_id) => {
                    let project = project_cell.borrow();
                    self.handle_pick_screen(&project, &mesh, item_id);
                }
                LiveCommand::VideoSourceChanged(item_id) => {
                    if let Some(pass) = self.recordings.get_mut(&item_id) {
                        pass.stop();
                    } else {
                        self.reset_local_video_session(item_id);
                    }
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

        let selected: HashSet<ItemAddress> =
            selection_state::selected_item_addresses(selection_state, &project_cell.borrow())
                .into_iter()
                .collect();
        // Synchronize active live preview sessions (local capture + remote SFU streams).
        {
            let project = project_cell.borrow();
            #[cfg(target_os = "android")]
            if self.microphone_permission == MicrophonePermission::Unknown
                && self
                    .recordings
                    .values()
                    .any(|pass| pass.address.kind() == ItemKind::Audio)
            {
                self.microphone_permission = MicrophonePermission::Requested;
            }
            self.sync_live_sessions(&project, &selected, player_state, &mesh);
        }
        let mut active: HashMap<_, _> = mesh
            .live_recordings
            .iter()
            .map(|recording| {
                (
                    recording.clip.item_id,
                    ActiveRecording {
                        sequence_path: recording.clip.sequence_path.clone(),
                        manual: recording.manual,
                    },
                )
            })
            .collect();
        active.extend(self.recordings.iter().map(|(&id, pass)| {
            (
                id,
                ActiveRecording {
                    sequence_path: pass.address.sequence_path().to_vec(),
                    manual: pass.manual,
                },
            )
        }));
        live_preview::set_recording_items(self.preview_owner, active.keys().copied().collect());
        if live_state::set_recordings(active) {
            player_state::refresh_project(
                player_state,
                ProjectChange {
                    inspector: true,
                    ..Default::default()
                },
            );
        }
        self.step_recordings(project_cell, player_state);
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
        if !live.source.is_screen()
            || self.recordings.contains_key(&item_id)
            || mesh
                .live_recordings
                .iter()
                .any(|recording| recording.clip.item_id == item_id)
        {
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
        selected: &HashSet<ItemAddress>,
        player_state: &SharedPlayerState,
        mesh: &shrimply_project_service::live::MeshSnapshot,
    ) {
        let player = player_state::snapshot(player_state);
        let current_time = player.position;
        self.capture_retry
            .retain(|_, failed_at| failed_at.elapsed() < REMOTE_STREAM_RETRY_DELAY);
        let mut desired_local_videos = HashSet::new();
        let mut desired_video_publishers = HashSet::new();
        let mut desired_remote_streams = HashMap::new();
        let mut desired_local_mics = HashSet::new();

        let mut active = HashSet::new();
        for clip in project.live_clip_placements() {
            let item_id = clip.address.item_id();
            let local_pass = self.recordings.get(&item_id);
            if local_pass.is_some_and(|pass| pass.address != clip.address) {
                continue;
            }
            let recording_target =
                local_pass.is_some_and(|pass| !matches!(pass.phase, RecordingPhase::Finished(_)));
            let peer_recording = mesh.live_recordings.iter().any(|recording| {
                recording.clip.item_id == item_id
                    && recording.clip.sequence_path == clip.address.sequence_path()
            });
            if !(recording_target || peer_recording || clip.state.needs_recording()) {
                continue;
            }
            let owner = mesh.playback_owner(item_id);
            let visible = selected.contains(&clip.address)
                || (clip.visible_start <= current_time && current_time < clip.visible_end);
            let media = if clip.address.kind() == ItemKind::Video {
                LiveMediaKind::Video
            } else {
                LiveMediaKind::Audio
            };
            let device = &clip.live.source.device;
            if device.targets_host(&self.local_host_id, mesh.project_id.is_some()) {
                if !(recording_target || peer_recording)
                    && owner.is_some_and(|owner| {
                        owner.clip.sequence_path != clip.address.sequence_path()
                    })
                {
                    continue;
                }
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
                    || owner.is_some()
                    || peer_viewing
                    || recording_target
                    || self.screen_pick_pending.contains(&item_id))
                    || !active.insert(item_id)
                {
                    continue;
                }
                let playhead = local_pass
                    .map(|pass| pass.playhead)
                    .or_else(|| {
                        let owner =
                            owner.filter(|owner| owner.participant != mesh.local_participant)?;
                        time_from_signed_frame(owner.clip.frame, project.fps)
                    })
                    .unwrap_or(current_time);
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
                                let audio = self.expression_audio.sample(
                                    project,
                                    playhead,
                                    player.revision,
                                );
                                VisualEvaluation::for_item_local_time_with_audio(
                                    project, item, time, &audio,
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
                        let is_screen = clip.live.source.is_screen();
                        desired_local_videos.insert(item_id);
                        self.ensure_local_video_session(
                            item_id,
                            VideoSessionKey {
                                is_screen,
                                device_id: descriptor.id.clone(),
                                config: LiveVideoConfig::from_features(
                                    item_id,
                                    project.fps,
                                    &overrides,
                                    is_screen,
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
                                    && let Some(pass) = self.recordings.get_mut(&item_id)
                                {
                                    pass.phase = RecordingPhase::Finished(Err(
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
                && (visible || peer_recording)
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
            if let Some(pass) = self.recordings.get_mut(&id)
                && pass.started()
            {
                pass.phase =
                    RecordingPhase::Finished(Err("The video source was disconnected".into()));
            }
            self.reset_local_video_session(id);
        }
        self.pending_video_publishers.retain(|id, _| {
            desired_video_publishers.contains(id) && !self.video_sessions.contains_key(id)
        });
        #[cfg(any(target_os = "android", target_os = "macos"))]
        self.denied_previews
            .retain(|id, _| desired_local_videos.contains(id));

        #[cfg(target_os = "android")]
        {
            self.microphone_needed = !desired_local_mics.is_empty();
        }
        // Tear down obsolete local mic sessions.
        let stale_mics: Vec<Uuid> = self
            .mic_sessions
            .keys()
            .copied()
            .filter(|id| !desired_local_mics.contains(id))
            .collect();
        for id in stale_mics {
            if let Some(pass) = self.recordings.get_mut(&id)
                && pass.started()
            {
                pass.phase =
                    RecordingPhase::Finished(Err("The audio source was disconnected".into()));
            }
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
            #[cfg(target_os = "linux")]
            if key.is_screen
                && let Some(entry) = self.video_sessions.get_mut(&item_id)
                && entry.key.device_id == key.device_id
                && let LiveVideoSession::Screen(screen) = &mut entry.session
            {
                // The current portal stream belongs to the recording until finalization.
                if !self
                    .recordings
                    .get(&item_id)
                    .is_some_and(RecordingPass::started)
                    && screen.reconfigure(config)
                {
                    entry.key = key;
                    entry.capture_size = None;
                    entry.sfu = None;
                }
                return;
            }
            if let Some(pass) = self.recordings.get_mut(&item_id)
                && pass.started()
            {
                pass.stop();
                return;
            }
            if let Some(entry) = self.video_sessions.get_mut(&item_id)
                && entry.key != key
            {
                // The old channel retains a keyframe from the previous capture format.
                entry.sfu = None;
            }
            self.reset_local_video_session(item_id);
            #[cfg(target_os = "android")]
            if self.quick_video_active
                || self.microphone_permission == MicrophonePermission::Requested
                || (!recording_target
                    && (self
                        .recordings
                        .values()
                        .any(|pass| pass.address.kind() == ItemKind::Video)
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
                    if let Some(pass) = self.recordings.get_mut(&item_id) {
                        pass.phase = RecordingPhase::Finished(Err(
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
                        #[cfg(target_os = "android")]
                        if recording_target
                            && let Some(pass) = self.recordings.get_mut(&item_id)
                            && matches!(pass.phase, RecordingPhase::Waiting(_))
                        {
                            pass.phase = RecordingPhase::Starting(Instant::now());
                        }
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
            if let Some(pass) = self.recordings.get_mut(&item_id)
                && pass.started()
            {
                pass.stop();
                return;
            }
            self.mic_sessions.remove(&item_id);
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
                    tracing::warn!(%item_id, %error, "could not start live microphone session");
                    if let Some(pass) = self.recordings.get_mut(&item_id) {
                        pass.phase = RecordingPhase::Finished(Err(error));
                    } else {
                        live_state::set_last_error(Some(error));
                    }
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
                        #[cfg(target_os = "android")]
                        if let Some(pass) = self.recordings.get_mut(&item_id)
                            && matches!(pass.phase, RecordingPhase::Starting(_))
                        {
                            pass.phase = RecordingPhase::Capturing(Instant::now());
                        }
                    }
                    Ok(LiveSessionEvent::Telemetry(values)) => {
                        live_state::set_telemetry(item_id, values)
                    }
                    #[cfg(not(target_os = "android"))]
                    Ok(LiveSessionEvent::RecordingStarted) => {
                        if let Some(pass) = self.recordings.get_mut(&item_id)
                            && matches!(pass.phase, RecordingPhase::Starting(_))
                        {
                            pass.phase = RecordingPhase::Capturing(Instant::now());
                        }
                    }
                    Ok(LiveSessionEvent::Cancelled) => {
                        drop_sessions.push((item_id, !entry.key.is_screen, None));
                        break;
                    }
                    #[cfg(any(target_os = "android", target_os = "macos"))]
                    Ok(LiveSessionEvent::PermissionDenied(error)) => {
                        drop_sessions.push((item_id, false, Some(error)));
                        break;
                    }
                    Ok(LiveSessionEvent::Recorded(result)) => match result {
                        Ok(finished) => {
                            if let Some(pass) = self.recordings.get_mut(&item_id) {
                                pass.phase = RecordingPhase::Finished(Ok(Some(
                                    RecordedMedia::Video(finished),
                                )));
                            }
                            #[cfg(target_os = "android")]
                            {
                                drop_sessions.push((item_id, false, None));
                                break;
                            }
                        }
                        Err(error) => {
                            tracing::error!(%item_id, %error, "live video recording failed");
                            drop_sessions.push((item_id, true, Some(error)));
                            break;
                        }
                    },
                    Ok(LiveSessionEvent::Error(error)) => {
                        tracing::error!(%item_id, %error, "live video session error");
                        drop_sessions.push((item_id, true, Some(error)));
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        drop_sessions.push((item_id, true, None));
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
        for (id, retry, error) in drop_sessions {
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
                live_state::set_last_error(error);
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
            if let Some(pass) = self.recordings.get_mut(&id) {
                if !matches!(pass.phase, RecordingPhase::Finished(_)) {
                    pass.phase = RecordingPhase::Finished(error.map_or(Ok(None), Err));
                }
            } else if error.is_some() {
                live_state::set_last_error(error);
            }
            self.video_sessions.remove(&id);
            live_preview::clear_item(id);
            live_state::clear_telemetry(id);
        }
        for id in pick_triggered {
            if self.recordings.contains_key(&id) {
                continue;
            }
            #[cfg(target_os = "android")]
            self.denied_previews.remove(&id);
            self.reset_local_video_session(id);
            self.capture_retry.remove(&id);
            self.screen_pick_pending.insert(id);
        }
    }

    fn toggle_recording(
        &mut self,
        project: &Project,
        mesh: &shrimply_project_service::live::MeshSnapshot,
        address: &ItemAddress,
        manual: bool,
    ) -> Result<(), String> {
        let item_id = address.item_id();
        if let Some(pass) = self.recordings.get_mut(&item_id) {
            if &pass.address == address && pass.manual == manual {
                pass.stop();
            }
            return Ok(());
        }
        if let Some(recording) = mesh
            .live_recordings
            .iter()
            .find(|recording| recording.clip.item_id == item_id)
        {
            if recording.clip.sequence_path == address.sequence_path() && recording.manual == manual
            {
                shrimply_project_service::live::queue_recording_request(
                    LiveRecordingRequest::Stop(recording.recording_id),
                );
            }
            return Ok(());
        }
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
            shrimply_project_service::live::queue_recording_request(LiveRecordingRequest::Start(
                LiveRecordingSessionState {
                    recording_id: Uuid::new_v4(),
                    start_frame,
                    end_frame,
                    manual,
                    stopping: false,
                    clip: LiveRecordingClip {
                        item_id,
                        sequence_path: address.sequence_path().to_vec(),
                        source_host_id,
                        source_device_id: device.device_id.clone(),
                    },
                },
            ));
        } else {
            self.start_recording(clip, None, manual)?;
        }
        Ok(())
    }

    fn accept_recording(&mut self, project: &Project, recording: &LiveRecordingSessionState) {
        if recording.stopping {
            finish_shared_recording(recording.recording_id);
            return;
        }
        let target = &recording.clip;
        let result = project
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
            .ok_or_else(|| "The recording clip changed before capture started".into())
            .and_then(|clip| {
                self.start_recording(clip, Some(recording.recording_id), recording.manual)
            });
        if let Err(error) = result {
            live_state::finish_with_error(error);
            finish_shared_recording(recording.recording_id);
        }
    }

    fn start_recording(
        &mut self,
        clip: LiveClipPlacement<'_>,
        id: Option<Uuid>,
        manual: bool,
    ) -> Result<(), String> {
        #[cfg(target_os = "android")]
        {
            if clip.address.kind() == ItemKind::Video
                && (self.quick_video_active
                    || self
                        .recordings
                        .values()
                        .any(|pass| pass.address.kind() == ItemKind::Video))
            {
                return Err("Android can record one video source at a time.".into());
            }
            if clip.address.kind() == ItemKind::Audio
                && self.microphone_permission == MicrophonePermission::Denied
            {
                self.microphone_permission = MicrophonePermission::Unknown;
            }
        }
        self.recordings
            .insert(clip.address.item_id(), RecordingPass::new(clip, id, manual));
        Ok(())
    }

    fn step_recordings(
        &mut self,
        project_cell: &RefCell<Project>,
        player_state: &SharedPlayerState,
    ) {
        if self.recordings.is_empty() {
            return;
        }
        let now = Instant::now();
        let fps = project_cell.borrow().fps;
        let mut finished = Vec::new();
        for (&id, pass) in &mut self.recordings {
            let video = self.video_sessions.get(&id);
            let mic = self.mic_sessions.get(&id);
            match pass.phase {
                RecordingPhase::Waiting(requested) => {
                    let ready = match pass.address.kind() {
                        ItemKind::Video => video.is_some_and(|entry| entry.capture_size.is_some()),
                        ItemKind::Audio => mic.is_some(),
                        _ => false,
                    };
                    if ready {
                        #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
                        if let Some(entry) = video {
                            entry.session.begin_recording(entry.key.config.fps);
                            pass.phase = RecordingPhase::Starting(now);
                            continue;
                        }
                        if let Some(entry) = mic {
                            entry.session.begin_recording();
                        }
                        pass.phase = RecordingPhase::Capturing(now);
                    } else if now.duration_since(requested) >= INPUT_READY_TIMEOUT {
                        pass.phase = RecordingPhase::Finished(Err(
                            "The recording input did not become ready".into(),
                        ));
                    }
                }
                RecordingPhase::Starting(requested) => {
                    if now.duration_since(requested) >= INPUT_READY_TIMEOUT {
                        pass.stop();
                    }
                }
                RecordingPhase::Capturing(started) => {
                    let elapsed = Time::from_nanos(
                        u64::try_from(now.duration_since(started).as_nanos()).unwrap_or(u64::MAX),
                    );
                    pass.playhead = pass
                        .range
                        .start
                        .saturating_add(elapsed.scaled(warped_recording_rate(&[pass.speed])));
                    if !pass.manual {
                        pass.playhead = pass.playhead.min(pass.range.end);
                        live_state::set_recording_progress(
                            id,
                            live_recording_progress(
                                elapsed,
                                pass.range.end.saturating_sub(pass.range.start),
                                pass.speed,
                                fps,
                            ),
                        );
                        if pass.playhead >= pass.range.end {
                            pass.stop();
                        }
                    }
                }
                _ => (),
            }
            if matches!(pass.phase, RecordingPhase::StopRequested) {
                pass.phase = if let Some(entry) = video {
                    #[cfg(any(
                        target_os = "linux",
                        windows,
                        target_os = "macos",
                        target_os = "android"
                    ))]
                    entry.session.stop_recording();
                    RecordingPhase::FinalizingVideo
                } else {
                    RecordingPhase::Finished(
                        mic.ok_or_else(|| "The recording input disconnected".to_owned())
                            .and_then(|entry| entry.session.finish_recording())
                            .map(|media| Some(RecordedMedia::Audio(media))),
                    )
                };
            }
            if matches!(pass.phase, RecordingPhase::Finished(_)) {
                finished.push(id);
            }
        }
        if finished.is_empty() {
            return;
        }
        let mut video = false;
        let mut audio = false;
        {
            let mut project = project_cell.borrow_mut();
            let mesh = shrimply_project_service::live::snapshot();
            for id in finished {
                let completed = self.recordings.remove(&id).expect("finished recording");
                let device = match project.item(&completed.address) {
                    Some(ItemRef::Video(item)) => {
                        item.live_item().map(|live| (LiveMediaKind::Video, live))
                    }
                    Some(ItemRef::Audio(item)) => {
                        item.live_item().map(|live| (LiveMediaKind::Audio, live))
                    }
                    _ => None,
                }
                .and_then(|(media, live)| {
                    mesh.device(
                        media,
                        live.source.device.host_id.as_deref(),
                        live.source.device.device_id.as_deref(),
                    )
                });
                let features = device.map_or(&[][..], |device| device.features.as_slice());
                let mut candidate = project.clone();
                let mut recorded_video = false;
                let mut recorded_audio = false;
                let applied = match completed.phase {
                    RecordingPhase::Finished(Ok(Some(RecordedMedia::Video(mut media)))) => {
                        candidate.video_item_mut(&completed.address).map(|item| {
                            item.file = Asset::from(media.path());
                            item.source_duration = media.duration;
                            item.source_width = media.width;
                            item.source_height = media.height;
                            item.alpha_mask_video = media.alpha_track_id;
                            if media.rotation_degrees != 0 {
                                item.transform.rotation_degrees =
                                    TimelineValue::new_const(media.rotation_degrees as f32);
                            }
                            item.time_offset = completed.source_offset;
                            item.mark_live_recorded(
                                std::mem::take(&mut media.recorded_telemetry),
                                features,
                            );
                            media.keep();
                            recorded_video = true;
                        })
                    }
                    RecordingPhase::Finished(Ok(Some(RecordedMedia::Audio(media)))) => {
                        candidate.audio_item_mut(&completed.address).map(|item| {
                            item.file = Asset::from(media.path.as_path());
                            item.source_duration = media.duration;
                            item.time_offset = completed.source_offset;
                            item.mark_live_recorded(media.recorded_telemetry, features);
                            recorded_audio = true;
                        })
                    }
                    RecordingPhase::Finished(Err(error)) => {
                        live_state::finish_with_error(error);
                        None
                    }
                    RecordingPhase::Finished(Ok(None)) => None,
                    _ => unreachable!("completed recording must have an outcome"),
                };
                if applied.is_some() {
                    match commit_edit_checked(&candidate, "record-live-clip") {
                        Ok(()) => {
                            *project = candidate;
                            video |= recorded_video;
                            audio |= recorded_audio;
                        }
                        Err(error) => live_state::finish_with_error(error),
                    }
                }
                if let Some(id) = completed.shared_id {
                    finish_shared_recording(id);
                }
            }
        }
        player_state::refresh_project(
            player_state,
            ProjectChange {
                video,
                audio,
                audio_waveforms: audio,
                asset_contents: video || audio,
                inspector: true,
                ..Default::default()
            },
        );
    }
}

fn finish_shared_recording(id: Uuid) {
    shrimply_project_service::live::queue_recording_request(LiveRecordingRequest::Finish(id));
}

impl Drop for LiveRecordingCoordinator {
    fn drop(&mut self) {
        live_preview::set_recording_items(self.preview_owner, HashSet::new());
        live_state::set_recordings(HashMap::new());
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
    let streaming = Arc::new(AtomicBool::new(false));
    let pick_epoch = Arc::new(AtomicU64::new(0));

    let worker_stop = stop.clone();
    let worker_demand = demand.clone();
    let worker_streaming = streaming.clone();
    let worker_pick = pick_epoch.clone();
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
                    ));
                }
                worker_streaming.store(
                    active_stream.as_ref().is_some_and(|stream| {
                        stream.sent_frame.load(Ordering::Acquire) && !stream.worker.is_finished()
                    }),
                    Ordering::Release,
                );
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
                    Err(error) if error.live_publisher_replaced() => {
                        worker_demand.store(false, Ordering::Release);
                        worker_streaming.store(false, Ordering::Release);
                        return;
                    }
                    Err(_) => break,
                }
            }
            worker_demand.store(false, Ordering::Release);
            worker_streaming.store(false, Ordering::Release);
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
        streaming,
        pick_epoch,
        last_handled_pick_epoch: 0,
    })
}

struct ActivePublishStream {
    stop: Arc<AtomicBool>,
    force_keyframe: Arc<AtomicBool>,
    sent_frame: Arc<AtomicBool>,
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
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let force_keyframe = Arc::new(AtomicBool::new(false));
        let wire_capacity = match kind {
            LiveStreamKind::Video => 1,
            LiveStreamKind::Audio => 16,
        };
        let (wire_tx, wire_rx) = tokio::sync::mpsc::channel(wire_capacity);

        let tap = match kind {
            LiveStreamKind::Video => {
                let (frame_tx, frame_rx) = async_channel::bounded::<(u64, CapturedFrame)>(1);
                let start = Instant::now();
                let tap: Arc<live_preview::FrameTap> = Arc::new(move |frame| {
                    let _ = frame_tx.force_send((start.elapsed().as_micros() as u64, frame));
                });
                live_preview::register_tap(item_id, Arc::downgrade(&tap));

                let enc_stop = stop.clone();
                let enc_kf = force_keyframe.clone();
                thread::spawn(move || {
                    let Ok(runtime) = shrimply_rpc::client_runtime() else {
                        return;
                    };
                    let mut encoder: Option<LiveVideoEncoder> = None;
                    let mut allow_hardware = true;
                    let mut last_format = ((0, 0), (0, 0));
                    let mut long_edge = STREAM_MAX_LONG_EDGE;
                    let mut slow_frames = 0_u8;
                    let mut seq = 1_u64;
                    while !enc_stop.load(Ordering::Acquire) {
                        let frame = runtime.block_on(async {
                            tokio::time::timeout(LIVE_VIDEO_PACKET_POLL, frame_rx.recv()).await
                        });
                        let packets = match frame {
                            Ok(Ok((capture_us, frame))) => {
                                let (w, h) = frame.dimensions();
                                let format = ((w, h), frame.display_dimensions());
                                if last_format != format {
                                    long_edge = STREAM_MAX_LONG_EDGE;
                                    slow_frames = 0;
                                }
                                if encoder.is_none() || last_format != format {
                                    let (width, height) = stream_dimensions(w, h, long_edge);
                                    match LiveVideoEncoder::new(width, height, None, allow_hardware)
                                    {
                                        Ok(enc) => {
                                            last_format = format;
                                            encoder = Some(enc);
                                        }
                                        Err(error) => {
                                            tracing::warn!(%item_id, %error, "could not initialize live stream encoder");
                                            break;
                                        }
                                    }
                                }
                                let started = Instant::now();
                                let encoded = encoder
                                    .as_mut()
                                    .expect("initialized live stream encoder")
                                    .encode_frame(
                                        &frame,
                                        capture_us,
                                        enc_kf.swap(false, Ordering::AcqRel),
                                    );
                                if encoded.as_ref().is_ok_and(|packets| {
                                    packets.iter().any(|packet| {
                                        packet.width.max(packet.height)
                                            > LIVE_VIDEO_FALLBACK_LONG_EDGE
                                    })
                                }) {
                                    slow_frames = if started.elapsed() > LIVE_VIDEO_FRAME_BUDGET {
                                        slow_frames.saturating_add(1)
                                    } else {
                                        slow_frames.saturating_sub(1)
                                    };
                                }
                                encoded
                            }
                            Err(_) => {
                                let Some(encoder) = &mut encoder else {
                                    continue;
                                };
                                encoder.drain_packets()
                            }
                            Ok(Err(_)) => break,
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
                        let exceeds_packet_limit = packets.iter().any(|packet| {
                            packet.data.len() + packet.alpha_zlib.len() > MAX_LIVE_FRAME_BYTES
                        });
                        if exceeds_packet_limit || slow_frames >= LIVE_VIDEO_SLOW_FRAME_LIMIT {
                            if long_edge == LIVE_VIDEO_FALLBACK_LONG_EDGE {
                                tracing::warn!(%item_id, "live preview packet exceeds server size limit");
                                break;
                            }
                            tracing::debug!(%item_id, exceeds_packet_limit, slow_frames, "reducing live preview resolution");
                            long_edge = LIVE_VIDEO_FALLBACK_LONG_EDGE;
                            slow_frames = 0;
                            encoder = None;
                            continue;
                        }
                        let (_, (capture_width, capture_height)) = last_format;
                        for pkt in packets {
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
                                alpha_zlib: pkt.alpha_zlib.into(),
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

        let sent_frame = Arc::new(AtomicBool::new(false));
        let outgoing = sent_frame.clone();
        let worker = thread::spawn(move || {
            let _ = client.publish_live_stream(project_id, item_id, publisher, wire_rx, outgoing);
        });

        Self {
            stop,
            force_keyframe,
            sent_frame,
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
            let mut last_sequence: Option<u64> = None;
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
                    let dims = (frame.width, frame.height);
                    let capture_size = if frame.capture_width > 0 && frame.capture_height > 0 {
                        Some((frame.capture_width, frame.capture_height))
                    } else {
                        None
                    };
                    let frame_format = (codec, dims, capture_size);
                    let discontinuous = last_sequence
                        .replace(frame.sequence)
                        .is_some_and(|sequence| sequence.wrapping_add(1) != frame.sequence);
                    if format != Some(frame_format) || decoder.is_none() {
                        decoder = LiveVideoDecoder::new(codec, dims).ok();
                        format = Some(frame_format);
                    } else if discontinuous && let Some(decoder) = decoder.as_mut() {
                        decoder.reset_sync();
                    }
                    if let Some(decoder) = decoder.as_mut()
                        && let Ok(Some((w, h, rgba))) = decoder.decode(
                            &frame.data,
                            &frame.alpha_zlib,
                            frame.keyframe,
                            frame.pts_us,
                        )
                        && let Some(preview) = preview
                    {
                        preview.publish_rgba((w, h), capture_size.unwrap_or((w, h)), rgba);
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
