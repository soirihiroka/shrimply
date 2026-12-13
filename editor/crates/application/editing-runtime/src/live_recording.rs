//! Shared live video/audio preview, SFU hub streaming, mesh device inventory, and
//! synchronized live clip recording coordinator with warped recording clock.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
use std::sync::mpsc;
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
use shrimply_project_service::{ProjectClient, live as mesh_live};
use shrimply_project_types::{DeviceFeatureValue, LiveMediaKind, LiveTelemetryMap};
use shrimply_property_model::timeline_value::TimelineValue;
use shrimply_resource_pipeline::CancelToken;
use shrimply_timeline_edit::selection_state::{self, SharedSelectionState};
use shrimply_video_recording::live_preview::{self, CapturedFrame};
use shrimply_video_recording::live_stream::{
    LiveVideoDecoder, LiveVideoEncoder, STREAM_MAX_LONG_EDGE, stream_dimensions,
};
use shrimply_video_recording::{FinishedVideoRecording, LiveVideoConfig};
use uuid::Uuid;

#[cfg(not(target_os = "android"))]
use shrimply_audio_engine::recording::local_audio_devices;
#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
use shrimply_video_recording::{LiveSessionEvent, LiveVideoSession};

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

struct CancelOnDrop(CancelToken);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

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

struct VideoExtra {
    overrides: LiveTelemetryMap,
    capture_size: Option<[u32; 2]>,
}

struct LiveSessionSlot<K, S, E = ()> {
    key: K,
    session: S,
    sfu: Option<SfuPublishBridge>,
    extra: E,
}

impl<K, S, E> LiveSessionSlot<K, S, E> {
    fn ensure_sfu(
        &mut self,
        mesh: &mesh_live::MeshSnapshot,
        local_host_id: &str,
        item_id: Uuid,
        kind: LiveStreamKind,
    ) {
        if self.sfu.is_none() && mesh.connected {
            self.sfu = maybe_spawn_sfu_publisher(mesh, local_host_id, item_id, kind);
        }
    }
}

#[cfg(any(target_os = "linux", windows, target_os = "macos"))]
type ActiveVideoEntry = LiveSessionSlot<VideoSessionKey, LiveVideoSession, VideoExtra>;
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
type ActiveVideoEntry = LiveSessionSlot<VideoSessionKey, (), VideoExtra>;

type ActiveMicEntry = LiveSessionSlot<MicSessionKey, LiveMicSession>;

fn media_kind(kind: ItemKind) -> LiveMediaKind {
    if kind == ItemKind::Video {
        LiveMediaKind::Video
    } else {
        LiveMediaKind::Audio
    }
}

fn teardown_stale_sessions<V>(
    sessions: &mut HashMap<Uuid, V>,
    desired: &HashSet<Uuid>,
    recordings: &mut HashMap<Uuid, RecordingPass>,
    disconnect_error: &str,
    mut on_remove: impl FnMut(Uuid, V),
) {
    let stale: Vec<Uuid> = sessions
        .keys()
        .copied()
        .filter(|id| !desired.contains(id))
        .collect();
    for id in stale {
        if let Some(pass) = recordings.get_mut(&id)
            && pass.started()
        {
            pass.phase = RecordingPhase::Finished(Err(disconnect_error.into()));
        }
        if let Some(entry) = sessions.remove(&id) {
            on_remove(id, entry);
        }
    }
}

struct RemoteStreamHandle {
    _cancel: CancelOnDrop,
    source: LiveDeviceRef,
    kind: LiveStreamKind,
    preview: Option<live_preview::ItemCapture>,
}

impl Drop for RemoteStreamHandle {
    fn drop(&mut self) {
        if let Some(preview) = self.preview {
            preview.finish();
        }
    }
}

struct SfuPublishBridge {
    _cancel: CancelOnDrop,
    demand: Arc<AtomicBool>,
    pick_epoch: Arc<AtomicU64>,
    last_handled_pick_epoch: u64,
}

impl SfuPublishBridge {
    fn take_pick_request(&mut self) -> bool {
        let epoch = self.pick_epoch.load(Ordering::Acquire);
        if epoch > self.last_handled_pick_epoch {
            self.last_handled_pick_epoch = epoch;
            true
        } else {
            false
        }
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
        Self {
            source_offset: live_state::recording_source_offset(&clip),
            address: clip.address,
            range: clip.visible_start..clip.visible_end,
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
    #[cfg(target_os = "macos")]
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
            local_host_id: mesh_live::local_host_id(),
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
            #[cfg(target_os = "macos")]
            denied_previews: HashMap::new(),
        }
    }

    pub fn poll(
        &mut self,
        project_cell: &RefCell<Project>,
        player_state: &SharedPlayerState,
        selection_state: &SharedSelectionState,
    ) {
        let mesh = mesh_live::snapshot();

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
                        .find(|r| r.recording_id == id)
                        .is_none_or(|r| r.stopping)
                {
                    pass.stop();
                }
            }
            self.seen_recordings
                .retain(|id| mesh.live_recordings.iter().any(|r| r.recording_id == *id));
            for rec in &mesh.live_recordings {
                if rec.clip.source_host_id == self.local_host_id
                    && !self.recordings.contains_key(&rec.clip.item_id)
                    && self.seen_recordings.insert(rec.recording_id)
                {
                    self.accept_recording(&project_cell.borrow(), rec);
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
                    self.handle_pick_screen(&project_cell.borrow(), &mesh, item_id);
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
                    #[cfg(target_os = "macos")]
                    self.denied_previews.remove(&item_id);
                }
            }
        }

        self.poll_video_events();

        let selected: HashSet<ItemAddress> =
            selection_state::selected_item_addresses(selection_state, &project_cell.borrow())
                .into_iter()
                .collect();
        self.sync_live_sessions(&project_cell.borrow(), &selected, player_state, &mesh);

        let mut active: HashMap<_, _> = mesh
            .live_recordings
            .iter()
            .map(|r| {
                (
                    r.clip.item_id,
                    ActiveRecording {
                        sequence_path: r.clip.sequence_path.clone(),
                        manual: r.manual,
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
    fn refresh_device_inventory(&mut self, mesh: &mesh_live::MeshSnapshot) {
        #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
        let _ = mesh;
        if self
            .last_mesh_publish
            .is_some_and(|t| t.elapsed() < DEVICE_DISCOVERY_INTERVAL)
            || self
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
            let devices: Vec<_> = devices
                .into_iter()
                .chain(shrimply_video_recording::local_video_devices(&previous))
                .collect();
            mesh_live::set_local_devices(devices.into());
            in_flight.store(false, Ordering::Release);
        });
    }

    fn trigger_screen_pick(&mut self, item_id: Uuid) {
        self.reset_local_video_session(item_id);
        self.capture_retry.remove(&item_id);
        self.screen_pick_pending.insert(item_id);
    }

    fn handle_pick_screen(
        &mut self,
        project: &Project,
        mesh: &mesh_live::MeshSnapshot,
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
                .any(|r| r.clip.item_id == item_id)
        {
            return;
        }
        if live
            .source
            .device
            .targets_host(&self.local_host_id, mesh.project_id.is_some())
        {
            self.trigger_screen_pick(item_id);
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

    fn can_restart_capture(&mut self, item_id: Uuid) -> bool {
        if self.capture_retry.contains_key(&item_id) {
            return false;
        }
        if let Some(pass) = self.recordings.get_mut(&item_id)
            && pass.started()
        {
            pass.stop();
            return false;
        }
        true
    }

    fn sync_live_sessions(
        &mut self,
        project: &Project,
        selected: &HashSet<ItemAddress>,
        player_state: &SharedPlayerState,
        mesh: &mesh_live::MeshSnapshot,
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
            let peer_recording = mesh.live_recordings.iter().any(|r| {
                r.clip.item_id == item_id && r.clip.sequence_path == clip.address.sequence_path()
            });
            if !(recording_target || peer_recording || clip.state.needs_recording()) {
                continue;
            }
            let owner = mesh.playback_owner(item_id);
            let visible = selected.contains(&clip.address)
                || (clip.visible_start <= current_time && current_time < clip.visible_end);
            let media = media_kind(clip.address.kind());
            let device = &clip.live.source.device;
            if device.targets_host(&self.local_host_id, mesh.project_id.is_some()) {
                if !(recording_target || peer_recording)
                    && owner.is_some_and(|o| o.clip.sequence_path != clip.address.sequence_path())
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
                        && let Some(pub_bridge) =
                            maybe_spawn_sfu_publisher(mesh, &self.local_host_id, item_id, media)
                    {
                        self.pending_video_publishers.insert(item_id, pub_bridge);
                    }
                    peer_viewing = self
                        .video_sessions
                        .get(&item_id)
                        .and_then(|e| e.sfu.as_ref())
                        .or_else(|| self.pending_video_publishers.get(&item_id))
                        .is_some_and(|p| p.demand.load(Ordering::Acquire));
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
                    .map(|p| p.playhead)
                    .or_else(|| {
                        let o = owner.filter(|o| o.participant != mesh.local_participant)?;
                        time_from_signed_frame(o.clip.frame, project.fps)
                    })
                    .unwrap_or(current_time);
                let time = project
                    .keyframe_time(&clip.address, playhead)
                    .unwrap_or(Time::ZERO);
                let mut evaluation = None;
                let overrides = clip.live.source.overrides(descriptor, |curve, kind| {
                    let expr = match curve {
                        LiveAutomation::Number(c) => &c.expression,
                        LiveAutomation::Boolean(c) => &c.expression,
                    };
                    if !expr.as_ref().is_some_and(|e| e.enabled) {
                        return curve.value_at(kind, time);
                    }
                    let eval =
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
                        LiveAutomation::Number(c) => DeviceFeatureValue::from_f32_for_kind(
                            kind,
                            resolve(c, eval, &mut self.expression_cache),
                        ),
                        LiveAutomation::Boolean(c) => DeviceFeatureValue::Bool(
                            resolve(c, eval, &mut self.expression_cache).get(),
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

        teardown_stale_sessions(
            &mut self.video_sessions,
            &desired_local_videos,
            &mut self.recordings,
            "The video source was disconnected",
            |id, entry| release_local_video_entry(&mut self.pending_video_publishers, id, entry),
        );
        self.pending_video_publishers.retain(|id, _| {
            desired_video_publishers.contains(id) && !self.video_sessions.contains_key(id)
        });
        #[cfg(target_os = "macos")]
        self.denied_previews
            .retain(|id, _| desired_local_videos.contains(id));

        teardown_stale_sessions(
            &mut self.mic_sessions,
            &desired_local_mics,
            &mut self.recordings,
            "The audio source was disconnected",
            |id, _| {
                clear_live_audio_peak(id);
                live_state::clear_telemetry(id);
            },
        );

        let stale_remote: Vec<Uuid> = self
            .remote_streams
            .iter()
            .filter_map(|(&id, h)| {
                desired_remote_streams
                    .get(&id)
                    .is_none_or(|(src, kind)| h.source != *src || h.kind != *kind)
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
        if let Some(entry) = self.video_sessions.remove(&item_id) {
            release_local_video_entry(&mut self.pending_video_publishers, item_id, entry);
        }
    }

    fn ensure_local_video_session(
        &mut self,
        item_id: Uuid,
        key: VideoSessionKey,
        overrides: LiveTelemetryMap,
        recording_target: bool,
        mesh: &mesh_live::MeshSnapshot,
    ) {
        #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
        let config = key.config;
        let needs_restart = self
            .video_sessions
            .get(&item_id)
            .is_none_or(|e| e.key != key);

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
                if !self
                    .recordings
                    .get(&item_id)
                    .is_some_and(RecordingPass::started)
                    && screen.reconfigure(config)
                {
                    entry.key = key;
                    entry.extra.capture_size = None;
                    entry.sfu = None;
                }
                return;
            }
            if !self.can_restart_capture(item_id) {
                return;
            }
            if let Some(entry) = self.video_sessions.get_mut(&item_id)
                && entry.key != key
            {
                entry.sfu = None;
            }
            self.reset_local_video_session(item_id);
            #[cfg(target_os = "macos")]
            if !recording_target && self.denied_previews.get(&item_id) == Some(&key) {
                return;
            }
            let can_capture_screen =
                !key.is_screen || self.screen_pick_pending.remove(&item_id) || recording_target;
            #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
            let _ = (can_capture_screen, overrides, mesh);
            #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
            if can_capture_screen {
                let started = if key.is_screen {
                    LiveVideoSession::start_screen(config)
                } else {
                    LiveVideoSession::start_camera(&key.device_id, config, overrides.clone())
                };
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
                                session,
                                sfu,
                                extra: VideoExtra {
                                    overrides,
                                    capture_size: None,
                                },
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
            if !entry.key.is_screen && entry.extra.overrides != overrides {
                #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
                entry.session.apply_features(overrides.clone());
                entry.extra.overrides = overrides;
            }
            entry.ensure_sfu(mesh, &self.local_host_id, item_id, LiveStreamKind::Video);
        }
    }

    fn ensure_local_mic_session(
        &mut self,
        item_id: Uuid,
        device_id: Option<String>,
        overrides: &LiveTelemetryMap,
        mesh: &mesh_live::MeshSnapshot,
    ) {
        let config = LiveMicConfig::from_features(overrides);
        let key = MicSessionKey {
            device_id: device_id.clone(),
            sample_rate: config.sample_rate(),
        };
        let needs_restart = self
            .mic_sessions
            .get(&item_id)
            .is_none_or(|e| e.key != key || e.session.input_failed());
        if needs_restart {
            if !self.can_restart_capture(item_id) {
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
                    self.mic_sessions.insert(
                        item_id,
                        ActiveMicEntry {
                            key,
                            session,
                            sfu,
                            extra: (),
                        },
                    );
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
            entry.ensure_sfu(mesh, &self.local_host_id, item_id, LiveStreamKind::Audio);
        }
    }

    fn poll_video_events(&mut self) {
        let mut pick_triggered = Vec::new();
        #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
        let mut drop_sessions = Vec::new();

        for (&item_id, sfu) in &mut self.pending_video_publishers {
            if sfu.take_pick_request() {
                pick_triggered.push(item_id);
            }
        }

        #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
        for (&item_id, entry) in &mut self.video_sessions {
            if entry
                .sfu
                .as_mut()
                .is_some_and(SfuPublishBridge::take_pick_request)
                && entry.key.is_screen
            {
                pick_triggered.push(item_id);
            }
            loop {
                match entry.session.try_event() {
                    Ok(LiveSessionEvent::Ready { width, height }) => {
                        entry.extra.capture_size = Some([width, height]);
                    }
                    Ok(LiveSessionEvent::Telemetry(values)) => {
                        live_state::set_telemetry(item_id, values);
                    }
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
                    #[cfg(target_os = "macos")]
                    Ok(LiveSessionEvent::PermissionDenied(error)) => {
                        drop_sessions.push((item_id, false, Some(error)));
                        break;
                    }
                    Ok(LiveSessionEvent::Recorded(Ok(finished))) => {
                        if let Some(pass) = self.recordings.get_mut(&item_id) {
                            pass.phase =
                                RecordingPhase::Finished(Ok(Some(RecordedMedia::Video(finished))));
                        }
                    }
                    Ok(LiveSessionEvent::Recorded(Err(error))) => {
                        tracing::error!(%item_id, %error, "live video recording failed");
                        drop_sessions.push((item_id, true, Some(error)));
                        break;
                    }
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
        #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
        for (id, retry, error) in drop_sessions {
            if retry {
                self.capture_retry.insert(id, Instant::now());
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
            if !self.recordings.contains_key(&id) {
                self.trigger_screen_pick(id);
            }
        }
    }

    fn toggle_recording(
        &mut self,
        project: &Project,
        mesh: &mesh_live::MeshSnapshot,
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
        if let Some(rec) = mesh
            .live_recordings
            .iter()
            .find(|r| r.clip.item_id == item_id)
        {
            if rec.clip.sequence_path == address.sequence_path() && rec.manual == manual {
                mesh_live::queue_recording_request(LiveRecordingRequest::Stop(rec.recording_id));
            }
            return Ok(());
        }
        let clip = project
            .live_clip_placements()
            .into_iter()
            .find(|c| &c.address == address && c.forward)
            .ok_or("Recording requires an enabled live clip with forward playback")?;
        let device = &clip.live.source.device;
        let media = media_kind(address.kind());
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
            mesh_live::queue_recording_request(LiveRecordingRequest::Start(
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
            self.recordings
                .insert(item_id, RecordingPass::new(clip, None, manual));
        }
        Ok(())
    }

    fn accept_recording(&mut self, project: &Project, recording: &LiveRecordingSessionState) {
        if recording.stopping {
            mesh_live::queue_recording_request(LiveRecordingRequest::Finish(
                recording.recording_id,
            ));
            return;
        }
        let target = &recording.clip;
        let matched = project.live_clip_placements().into_iter().find(|clip| {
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
        });
        if let Some(clip) = matched {
            self.recordings.insert(
                clip.address.item_id(),
                RecordingPass::new(clip, Some(recording.recording_id), recording.manual),
            );
        } else {
            live_state::finish_with_error(
                "The recording clip changed before capture started".into(),
            );
            mesh_live::queue_recording_request(LiveRecordingRequest::Finish(
                recording.recording_id,
            ));
        }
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
                        ItemKind::Video => video.is_some_and(|e| e.extra.capture_size.is_some()),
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
                RecordingPhase::Starting(requested)
                    if now.duration_since(requested) >= INPUT_READY_TIMEOUT =>
                {
                    pass.stop();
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
                    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
                    let _ = entry;
                    #[cfg(any(target_os = "linux", windows, target_os = "macos"))]
                    entry.session.stop_recording();
                    RecordingPhase::FinalizingVideo
                } else {
                    RecordingPhase::Finished(
                        mic.ok_or_else(|| "The recording input disconnected".to_owned())
                            .and_then(|e| e.session.finish_recording())
                            .map(|m| Some(RecordedMedia::Audio(m))),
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
        let (mut video, mut audio) = (false, false);
        {
            let mut project = project_cell.borrow_mut();
            let mesh = mesh_live::snapshot();
            for id in finished {
                let completed = self.recordings.remove(&id).expect("finished recording");
                let device = match project.item(&completed.address) {
                    Some(ItemRef::Video(item)) => {
                        item.live_item().map(|l| (LiveMediaKind::Video, l))
                    }
                    Some(ItemRef::Audio(item)) => {
                        item.live_item().map(|l| (LiveMediaKind::Audio, l))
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
                let features = device.map_or(&[][..], |d| d.features.as_slice());
                let mut candidate = project.clone();
                let (mut rec_video, mut rec_audio) = (false, false);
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
                            rec_video = true;
                        })
                    }
                    RecordingPhase::Finished(Ok(Some(RecordedMedia::Audio(media)))) => {
                        candidate.audio_item_mut(&completed.address).map(|item| {
                            item.file = Asset::from(media.path.as_path());
                            item.source_duration = media.duration;
                            item.time_offset = completed.source_offset;
                            item.mark_live_recorded(media.recorded_telemetry, features);
                            rec_audio = true;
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
                            video |= rec_video;
                            audio |= rec_audio;
                        }
                        Err(error) => live_state::finish_with_error(error),
                    }
                }
                if let Some(id) = completed.shared_id {
                    mesh_live::queue_recording_request(LiveRecordingRequest::Finish(id));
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
        for id in self.mic_sessions.drain().map(|(id, _)| id) {
            clear_live_audio_peak(id);
        }
        for id in self.remote_streams.drain().map(|(id, _)| id) {
            clear_live_audio_peak(id);
        }
    }
}

fn release_local_video_entry(
    pending: &mut HashMap<Uuid, SfuPublishBridge>,
    item_id: Uuid,
    mut entry: ActiveVideoEntry,
) {
    if let Some(publisher) = entry.sfu.take() {
        pending.insert(item_id, publisher);
    }
    live_preview::clear_item(item_id);
    live_state::clear_telemetry(item_id);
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
        .find(|c| c.address.kind() == ItemKind::Video && c.address.item_id() == item_id)
        .map(|c| c.live)
}

fn maybe_spawn_sfu_publisher(
    mesh: &mesh_live::MeshSnapshot,
    local_host_id: &str,
    item_id: Uuid,
    kind: LiveStreamKind,
) -> Option<SfuPublishBridge> {
    if !mesh.connected {
        return None;
    }
    let (project_id, worker_client) = (mesh.project_id?, mesh.client.clone()?);
    let cancel = CancelToken::default();
    let demand = Arc::new(AtomicBool::new(false));
    let pick_epoch = Arc::new(AtomicU64::new(0));
    let (worker_cancel, worker_demand, worker_pick) =
        (cancel.clone(), demand.clone(), pick_epoch.clone());
    let summary = LiveSessionSummary {
        item_id,
        host_id: local_host_id.to_owned(),
        host_name: mesh.local_host_name.clone(),
        kind,
        codec: None,
        width: 0,
        height: 0,
        capture_width: 0,
        capture_height: 0,
        peak_db: None,
        subscriber_count: 0,
    };

    thread::spawn(move || {
        let publisher = Uuid::new_v4();
        let mut last_pick = (0, 0);
        while !worker_cancel.is_cancelled() {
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
            while !worker_cancel.is_cancelled() {
                worker_demand.store(control.streaming_needed, Ordering::Release);
                if !control.streaming_needed
                    || active_stream
                        .as_ref()
                        .is_some_and(|s| s.worker.is_finished())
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
                        return;
                    }
                    Err(_) => break,
                }
            }
            worker_demand.store(false, Ordering::Release);
            drop(active_stream);
            if !worker_cancel.is_cancelled() {
                thread::sleep(REMOTE_STREAM_RETRY_DELAY);
            }
        }
        let _ = worker_client.close_live_session(project_id, item_id, publisher);
    });

    Some(SfuPublishBridge {
        _cancel: CancelOnDrop(cancel),
        demand,
        pick_epoch,
        last_handled_pick_epoch: 0,
    })
}

struct ActivePublishStream {
    _cancel: CancelOnDrop,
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
    ) -> Self {
        let cancel = CancelToken::default();
        let force_keyframe = Arc::new(AtomicBool::new(false));
        let (wire_tx, wire_rx) = tokio::sync::mpsc::channel(match kind {
            LiveStreamKind::Video => 1,
            LiveStreamKind::Audio => 16,
        });
        let enc_cancel = cancel.clone();
        let tap = match kind {
            LiveStreamKind::Video => {
                let (frame_tx, frame_rx) = async_channel::bounded::<(u64, CapturedFrame)>(1);
                let start = Instant::now();
                let tap: Arc<live_preview::FrameTap> = Arc::new(move |frame| {
                    let _ = frame_tx.force_send((start.elapsed().as_micros() as u64, frame));
                });
                live_preview::register_tap(item_id, Arc::downgrade(&tap));
                let enc_kf = force_keyframe.clone();
                thread::spawn(move || {
                    encode_video_loop(item_id, enc_cancel, enc_kf, frame_rx, wire_tx)
                });
                Some(tap)
            }
            LiveStreamKind::Audio => {
                thread::spawn(move || {
                    let (mut seq, start) = (1_u64, Instant::now());
                    while !enc_cancel.is_cancelled() {
                        let wire = LiveFrame {
                            keyframe: true,
                            audio: true,
                            sequence: seq,
                            pts_us: start.elapsed().as_micros() as u64,
                            peak_db: live_audio_peak_db(item_id).unwrap_or(-100.0),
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
            let _ = client.publish_live_stream(
                project_id,
                item_id,
                publisher,
                wire_rx,
                Arc::new(AtomicBool::new(false)),
            );
        });
        Self {
            _cancel: CancelOnDrop(cancel),
            force_keyframe,
            _tap: tap,
            worker,
        }
    }
}

fn encode_video_loop(
    item_id: Uuid,
    cancel: CancelToken,
    force_keyframe: Arc<AtomicBool>,
    frame_rx: async_channel::Receiver<(u64, CapturedFrame)>,
    wire_tx: tokio::sync::mpsc::Sender<LiveFrame>,
) {
    let Ok(runtime) = shrimply_rpc::client_runtime() else {
        return;
    };
    let mut encoder: Option<LiveVideoEncoder> = None;
    let mut allow_hardware = true;
    let mut last_format = ((0, 0), (0, 0));
    let mut long_edge = STREAM_MAX_LONG_EDGE;
    let mut slow_frames = 0_u8;
    let mut seq = 1_u64;
    while !cancel.is_cancelled() {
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
                    match LiveVideoEncoder::new(width, height, None, allow_hardware) {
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
                let encoded = encoder.as_mut().expect("initialized encoder").encode_frame(
                    &frame,
                    capture_us,
                    force_keyframe.swap(false, Ordering::AcqRel),
                );
                if encoded.as_ref().is_ok_and(|pkts| {
                    pkts.iter()
                        .any(|p| p.width.max(p.height) > LIVE_VIDEO_FALLBACK_LONG_EDGE)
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
                let Some(enc) = &mut encoder else { continue };
                enc.drain_packets()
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
        let exceeds_limit = packets
            .iter()
            .any(|p| p.data.len() + p.alpha_zlib.len() > MAX_LIVE_FRAME_BYTES);
        if exceeds_limit || slow_frames >= LIVE_VIDEO_SLOW_FRAME_LIMIT {
            if long_edge == LIVE_VIDEO_FALLBACK_LONG_EDGE {
                tracing::warn!(%item_id, "live preview packet exceeds server size limit");
                break;
            }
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
}

fn spawn_remote_subscriber(
    client: ProjectClient,
    project_id: Uuid,
    item_id: Uuid,
    source: LiveDeviceRef,
    kind: LiveStreamKind,
) -> RemoteStreamHandle {
    let cancel = CancelToken::default();
    let worker_cancel = cancel.clone();
    let preview =
        (kind == LiveStreamKind::Video).then(|| live_preview::ItemCapture::start(item_id));

    thread::spawn(move || {
        while !worker_cancel.is_cancelled() {
            let Ok(mut response) = client.open_live_stream(project_id, item_id) else {
                thread::sleep(REMOTE_STREAM_RETRY_DELAY);
                continue;
            };
            let mut decoder: Option<LiveVideoDecoder> = None;
            let mut format = None;
            let mut last_sequence: Option<u64> = None;
            while !worker_cancel.is_cancelled() {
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
                    let capture_size = (frame.capture_width > 0 && frame.capture_height > 0)
                        .then_some((frame.capture_width, frame.capture_height));
                    let frame_format = (codec, dims, capture_size);
                    let discontinuous = last_sequence
                        .replace(frame.sequence)
                        .is_some_and(|s| s.wrapping_add(1) != frame.sequence);
                    if format != Some(frame_format) || decoder.is_none() {
                        decoder = LiveVideoDecoder::new(codec, dims).ok();
                        format = Some(frame_format);
                    } else if discontinuous && let Some(dec) = decoder.as_mut() {
                        dec.reset_sync();
                    }
                    if let Some(dec) = decoder.as_mut()
                        && let Ok(Some((w, h, rgba))) =
                            dec.decode(&frame.data, &frame.alpha_zlib, frame.keyframe, frame.pts_us)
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
        _cancel: CancelOnDrop(cancel),
        source,
        kind,
        preview,
    }
}
