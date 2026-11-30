//! Shared live video/audio preview, SFU hub streaming, mesh device inventory, and
//! synchronized multi-clip recording coordinator with warped recording clock.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use shrimply_asset::Asset;
use shrimply_audio_engine::recording::{
    FinishedRecording as FinishedAudioRecording, LiveMicConfig, LiveMicSession,
    clear_live_audio_peak, live_audio_peak_db, local_audio_devices, set_live_audio_peak_db,
};
use shrimply_editor_state::live_state::{self, LiveCommand};
use shrimply_editor_state::player_state::{self, ProjectChange, SharedPlayerState};
use shrimply_math_core::{
    Fraction, Time, frame_index, live_recording_progress, warped_recording_rate,
};
use shrimply_project_document::project::{
    AudioSource, ItemAddress, LiveClip, Project, VideoItemContent, commit_edit,
    playback_speed_or_default,
};
use shrimply_project_protocol::{
    LiveRecordingSessionState, LiveSessionSummary, LiveStreamKind, LiveWireFrame, MeshHostDevices,
};
use shrimply_project_service::ProjectClient;
use shrimply_project_types::{LiveMediaKind, LiveTelemetryMap};
use shrimply_property_model::timeline_value::TimelineValue;
use shrimply_timeline_edit::selection_state::{self, SharedSelectionState};
use shrimply_video_recording::live_preview::{self, PixelFormat};
use shrimply_video_recording::live_stream::{
    LiveEncodedPacket, LiveVideoCodec, LiveVideoDecoder, LiveVideoEncoder, RawVideoFrame,
};
use shrimply_video_recording::{FinishedVideoRecording, LiveVideoConfig};
use uuid::Uuid;

#[cfg(any(target_os = "linux", windows))]
use shrimply_video_recording::{LiveSessionEvent, LiveVideoSession};

const MESH_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(2);
const REMOTE_STREAM_RETRY_DELAY: Duration = Duration::from_millis(500);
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
    #[cfg(any(target_os = "linux", windows))]
    ready: bool,
    #[cfg(any(target_os = "linux", windows))]
    session: LiveVideoSession,
    sfu: Option<SfuPublishBridge>,
}

struct ActiveMicEntry {
    key: MicSessionKey,
    session: LiveMicSession,
    sfu: Option<SfuPublishBridge>,
}

struct RemoteStreamHandle {
    stop: Arc<AtomicBool>,
    kind: LiveStreamKind,
}

impl Drop for RemoteStreamHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

struct SfuPublishBridge {
    stop: Arc<AtomicBool>,
    pick_epoch: Arc<AtomicU64>,
    last_handled_pick_epoch: u64,
    project_id: Uuid,
    item_id: Uuid,
    client: ProjectClient,
}

impl Drop for SfuPublishBridge {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let client = self.client.clone();
        let project_id = self.project_id;
        let item_id = self.item_id;
        thread::spawn(move || {
            let _ = client.close_live_session(project_id, item_id);
        });
    }
}

struct RecordingPass {
    target_videos: HashSet<Uuid>,
    target_audios: HashSet<Uuid>,
    started_videos: HashMap<Uuid, Instant>,
    stopped_videos: HashSet<Uuid>,
    started_audios: HashMap<Uuid, Instant>,
    finished_videos: HashMap<Uuid, FinishedVideoRecording>,
    finished_audios: HashMap<Uuid, FinishedAudioRecording>,
    range_end: Time,
    playhead: Time,
    last_tick: Instant,
    finishing: bool,
    coordinated_start_epoch: Option<u64>,
}

pub struct LiveRecordingCoordinator {
    local_host_id: String,
    video_sessions: HashMap<Uuid, ActiveVideoEntry>,
    pending_screen_sfu: HashMap<Uuid, SfuPublishBridge>,
    mic_sessions: HashMap<Uuid, ActiveMicEntry>,
    remote_streams: HashMap<Uuid, RemoteStreamHandle>,
    screen_pick_pending: HashSet<Uuid>,
    recording: Option<RecordingPass>,
    last_mesh_publish: Option<Instant>,
    mesh_publish_in_flight: Arc<AtomicBool>,
    last_remote_recording_epoch: u64,
    device_revision: u64,
}

impl Default for LiveRecordingCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl LiveRecordingCoordinator {
    pub fn new() -> Self {
        Self {
            local_host_id: shrimply_project_service::live::local_host_id(),
            video_sessions: HashMap::new(),
            pending_screen_sfu: HashMap::new(),
            mic_sessions: HashMap::new(),
            remote_streams: HashMap::new(),
            screen_pick_pending: HashSet::new(),
            recording: None,
            last_mesh_publish: None,
            mesh_publish_in_flight: Arc::new(AtomicBool::new(false)),
            last_remote_recording_epoch: 0,
            device_revision: 0,
        }
    }

    pub fn poll(
        &mut self,
        project_cell: &RefCell<Project>,
        player_state: &SharedPlayerState,
        selection_state: &SharedSelectionState,
    ) {
        let mesh = shrimply_project_service::live::snapshot();

        self.refresh_device_inventory(mesh.project_id.zip(mesh.client.clone()));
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

        // 2. React to remote coordinated recording epochs from other peers.
        if let Some(remote_rec) = &mesh.live_recording
            && remote_rec.initiator_host_id != self.local_host_id
        {
            if remote_rec.active && remote_rec.epoch > self.last_remote_recording_epoch {
                self.last_remote_recording_epoch = remote_rec.epoch;
                if self.recording.is_none() {
                    self.start_recording(project_cell, player_state, &mesh, Some(remote_rec.epoch));
                }
            } else if !remote_rec.active
                && let Some(pass) = &mut self.recording
                && let Some(started_epoch) = pass.coordinated_start_epoch
                && remote_rec.epoch > started_epoch
            {
                self.last_remote_recording_epoch = remote_rec.epoch;
                pass.finishing = true;
            }
        }

        // 3. Process UI / inspector / transport commands.
        for command in live_state::drain_commands() {
            match command {
                LiveCommand::ToggleRecord => {
                    if self.recording.is_some() {
                        self.request_stop_recording(&mesh);
                    } else {
                        self.start_recording(project_cell, player_state, &mesh, None);
                    }
                }
                LiveCommand::PickScreen(item_id) => {
                    let project = project_cell.borrow();
                    self.handle_pick_screen(&project, &mesh, item_id);
                }
            }
        }

        // 4. Synchronize active live preview sessions (local capture + remote SFU streams).
        let current_time = player_state::current_time(player_state);
        {
            let project = project_cell.borrow();
            self.sync_live_sessions(&project, selection_state, current_time, &mesh);
        }

        // 5. Poll active video session events (ready / cancelled / recorded / error) and SFU pick triggers.
        self.poll_video_events();

        // 6. Drive active recording pass (warped clock + per-clip start/stop + commit).
        if self.recording.is_some() {
            self.step_recording(project_cell, player_state);
        }
    }

    fn refresh_device_inventory(&mut self, remote: Option<(Uuid, ProjectClient)>) {
        if self
            .last_mesh_publish
            .is_some_and(|t| t.elapsed() < MESH_HEARTBEAT_INTERVAL)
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
        let host_id = self.local_host_id.clone();
        let in_flight = self.mesh_publish_in_flight.clone();
        thread::spawn(move || {
            let mut devices = local_audio_devices();
            #[cfg(any(target_os = "linux", windows))]
            devices.extend(shrimply_video_recording::local_video_devices());
            let devices: Arc<[_]> = devices.into();
            shrimply_project_service::live::set_local_devices(Arc::clone(&devices));
            if let Some((project_id, client)) = remote {
                let inventory = MeshHostDevices {
                    host_id,
                    host_name: local_host_name(),
                    devices: devices.iter().cloned().collect(),
                };
                if let Err(error) = client.register_mesh_node(project_id, &inventory) {
                    tracing::debug!(%error, "could not register local mesh devices");
                }
            }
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
        if live
            .source
            .device
            .targets_host(&self.local_host_id, mesh.project_id.is_some())
        {
            self.video_sessions.remove(&item_id);
            self.pending_screen_sfu.remove(&item_id);
            live_preview::clear_item(item_id);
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
        current_time: Time,
        mesh: &shrimply_project_service::live::MeshSnapshot,
    ) {
        let selected: HashSet<ItemAddress> =
            selection_state::selected_item_addresses(selection_state, project)
                .into_iter()
                .collect();

        let mut desired_local_videos = HashSet::new();
        let mut desired_remote_streams: HashMap<Uuid, LiveStreamKind> = HashMap::new();
        let mut desired_local_mics = HashSet::new();

        for track in project.video_tracks.iter().filter(|track| track.enabled) {
            for item in &track.items {
                let VideoItemContent::Live(live) = &item.content else {
                    continue;
                };
                let recording_target = self
                    .recording
                    .as_ref()
                    .is_some_and(|pass| pass.target_videos.contains(&item.id));
                if item.has_recorded_live_media() && !recording_target {
                    continue;
                }
                let address = ItemAddress::Video {
                    sequence_path: Vec::new(),
                    track_id: track.id,
                    item_id: item.id,
                };
                let active_at_playhead = current_time >= item.start && current_time < item.end;
                let is_selected = selected.contains(&address);
                let pick_pending = self.screen_pick_pending.contains(&item.id);
                if !active_at_playhead && !is_selected && !recording_target && !pick_pending {
                    continue;
                }
                if live
                    .source
                    .device
                    .targets_host(&self.local_host_id, mesh.project_id.is_some())
                {
                    if mesh
                        .device(
                            LiveMediaKind::Video,
                            None,
                            live.source.device.device_id.as_deref(),
                        )
                        .is_none()
                    {
                        continue;
                    }
                    desired_local_videos.insert(item.id);
                    self.ensure_local_video_session(
                        project.fps,
                        item.id,
                        live,
                        shrimply_project_document::project::generated_item_animation_time(
                            item,
                            current_time,
                        ),
                        recording_target,
                        mesh,
                    );
                } else if mesh.connected {
                    desired_remote_streams.insert(item.id, LiveStreamKind::Video);
                }
            }
        }

        for track in project.audio_tracks.iter().filter(|track| track.enabled) {
            for item in &track.items {
                if !item.enabled {
                    continue;
                }
                let AudioSource::Live(live) = &item.source else {
                    continue;
                };
                let recording_target = self
                    .recording
                    .as_ref()
                    .is_some_and(|pass| pass.target_audios.contains(&item.id));
                if item.has_recorded_live_media() && !recording_target {
                    continue;
                }
                let address = ItemAddress::Audio {
                    sequence_path: Vec::new(),
                    track_id: track.id,
                    item_id: item.id,
                };
                let active_at_playhead = current_time >= item.start && current_time < item.end;
                let is_selected = selected.contains(&address);
                if !active_at_playhead && !is_selected && !recording_target {
                    continue;
                }
                if live
                    .source
                    .device
                    .targets_host(&self.local_host_id, mesh.project_id.is_some())
                {
                    if mesh
                        .device(
                            LiveMediaKind::Audio,
                            None,
                            live.source.device.device_id.as_deref(),
                        )
                        .is_none()
                    {
                        continue;
                    }
                    desired_local_mics.insert(item.id);
                    self.ensure_local_mic_session(
                        item.id,
                        live,
                        current_time.saturating_sub(item.start),
                        mesh,
                    );
                } else if mesh.connected {
                    desired_remote_streams.insert(item.id, LiveStreamKind::Audio);
                }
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
            if let Some(entry) = self.video_sessions.remove(&id) {
                #[cfg(any(target_os = "linux", windows))]
                entry.session.stop();
                drop(entry);
            }
            live_preview::clear_item(id);
            live_state::clear_telemetry(id);
        }
        self.pending_screen_sfu.retain(|id, _| {
            desired_local_videos.contains(id) && !self.video_sessions.contains_key(id)
        });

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
                (desired_remote_streams.get(&id) != Some(&handle.kind)).then_some(id)
            })
            .collect();
        for id in stale_remote {
            self.remote_streams.remove(&id);
            live_preview::clear_item(id);
            clear_live_audio_peak(id);
        }
        if mesh.connected
            && let (Some(project_id), Some(client)) = (mesh.project_id, mesh.client.as_ref())
        {
            for (item_id, kind) in desired_remote_streams {
                self.remote_streams.entry(item_id).or_insert_with(|| {
                    spawn_remote_subscriber(client.clone(), project_id, item_id, kind)
                });
            }
        }
    }

    fn ensure_local_video_session(
        &mut self,
        project_fps: Fraction,
        item_id: Uuid,
        live: &LiveClip,
        time: Time,
        recording_target: bool,
        mesh: &shrimply_project_service::live::MeshSnapshot,
    ) {
        let Some(device) = mesh.device(
            LiveMediaKind::Video,
            None,
            live.source.device.device_id.as_deref(),
        ) else {
            return;
        };
        let overrides = live.source.overrides_at(device, time);
        let config = LiveVideoConfig::from_features(item_id, project_fps, &overrides);
        let key = VideoSessionKey {
            is_screen: live.source.is_screen(),
            device_id: device.id.clone(),
            config,
        };
        let needs_restart = self
            .video_sessions
            .get(&item_id)
            .is_none_or(|existing| existing.key != key);

        if needs_restart {
            // For screen capture, open the OS picker only when explicitly requested or recording.
            // Still announce to SFU when shared so remote peers can request a remote screen pick!
            if key.is_screen && !self.screen_pick_pending.remove(&item_id) && !recording_target {
                if mesh.connected
                    && !self.pending_screen_sfu.contains_key(&item_id)
                    && let Some(sfu) = maybe_spawn_sfu_publisher(
                        mesh,
                        &self.local_host_id,
                        item_id,
                        LiveStreamKind::Video,
                    )
                {
                    self.pending_screen_sfu.insert(item_id, sfu);
                }
                return;
            }
            if let Some(old) = self.video_sessions.remove(&item_id) {
                #[cfg(any(target_os = "linux", windows))]
                old.session.stop();
                drop(old);
            }
            let existing_sfu = self.pending_screen_sfu.remove(&item_id);
            #[cfg(any(target_os = "linux", windows))]
            {
                let started = if key.is_screen {
                    LiveVideoSession::start_screen(config)
                } else {
                    LiveVideoSession::start_camera(&key.device_id, config, overrides.clone())
                };
                match started {
                    Ok(session) => {
                        let sfu = existing_sfu.or_else(|| {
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
                                ready: false,
                                session,
                                sfu,
                            },
                        );
                    }
                    Err(error) => {
                        tracing::warn!(%item_id, %error, "could not start live video session");
                        live_state::set_last_error(Some(error));
                    }
                }
            }
            #[cfg(not(any(target_os = "linux", windows)))]
            {
                let _ = (config, existing_sfu);
            }
        } else if let Some(entry) = self.video_sessions.get_mut(&item_id) {
            if !entry.key.is_screen && entry.overrides != overrides {
                #[cfg(any(target_os = "linux", windows))]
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
        live: &LiveClip,
        time: Time,
        mesh: &shrimply_project_service::live::MeshSnapshot,
    ) {
        let device_id = live.source.device.device_id.clone();
        let Some(device) = mesh.device(LiveMediaKind::Audio, None, device_id.as_deref()) else {
            return;
        };
        let config = LiveMicConfig::from_features(&live.source.overrides_at(device, time));
        let key = MicSessionKey {
            device_id: device_id.clone(),
            sample_rate: config.sample_rate(),
        };
        let needs_restart = self
            .mic_sessions
            .get(&item_id)
            .is_none_or(|existing| existing.key != key);
        if needs_restart {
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
                    live_state::set_last_error(Some(error));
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
        let mut drop_sessions = Vec::new();

        for (&item_id, sfu) in &mut self.pending_screen_sfu {
            let epoch = sfu.pick_epoch.load(Ordering::Acquire);
            if epoch > sfu.last_handled_pick_epoch {
                sfu.last_handled_pick_epoch = epoch;
                pick_triggered.push(item_id);
            }
        }

        #[cfg(any(target_os = "linux", windows))]
        for (&item_id, entry) in &mut self.video_sessions {
            if let Some(sfu) = &mut entry.sfu {
                let epoch = sfu.pick_epoch.load(Ordering::Acquire);
                if epoch > sfu.last_handled_pick_epoch {
                    sfu.last_handled_pick_epoch = epoch;
                    pick_triggered.push(item_id);
                }
            }
            loop {
                match entry.session.try_event() {
                    Ok(LiveSessionEvent::Ready { .. }) => entry.ready = true,
                    Ok(LiveSessionEvent::Telemetry(values)) => {
                        live_state::set_telemetry(item_id, values)
                    }
                    Ok(LiveSessionEvent::Cancelled) => {
                        drop_sessions.push(item_id);
                        break;
                    }
                    Ok(LiveSessionEvent::Recorded(result)) => match result {
                        Ok(finished) => {
                            if let Some(pass) = &mut self.recording {
                                pass.finished_videos.insert(item_id, finished);
                            }
                        }
                        Err(error) => {
                            tracing::error!(%item_id, %error, "live video recording failed");
                            live_state::set_last_error(Some(error));
                            drop_sessions.push(item_id);
                            break;
                        }
                    },
                    Ok(LiveSessionEvent::Error(error)) => {
                        tracing::error!(%item_id, %error, "live video session error");
                        live_state::set_last_error(Some(error));
                        drop_sessions.push(item_id);
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        drop_sessions.push(item_id);
                        break;
                    }
                }
            }
        }
        for id in drop_sessions {
            self.video_sessions.remove(&id);
            live_preview::clear_item(id);
            live_state::clear_telemetry(id);
        }
        for id in pick_triggered {
            self.video_sessions.remove(&id);
            live_preview::clear_item(id);
            self.screen_pick_pending.insert(id);
        }
    }

    fn start_recording(
        &mut self,
        project_cell: &RefCell<Project>,
        player_state: &SharedPlayerState,
        mesh: &shrimply_project_service::live::MeshSnapshot,
        coordinated_start_epoch: Option<u64>,
    ) {
        let (target_videos, target_audios, start, end, project_fps) = {
            let project = project_cell.borrow();
            let any_needs_recording = project.live_clip_summary().needs_recording();
            let mut target_videos = HashSet::new();
            let mut target_audios = HashSet::new();
            let mut earliest: Option<Time> = None;
            let mut latest: Option<Time> = None;

            for track in project.video_tracks.iter().filter(|track| track.enabled) {
                for item in &track.items {
                    let Some(state) = item.live_state() else {
                        continue;
                    };
                    if !any_needs_recording || state.needs_recording() {
                        target_videos.insert(item.id);
                        earliest = Some(earliest.map_or(item.start, |cur| cur.min(item.start)));
                        latest = Some(latest.map_or(item.end, |cur| cur.max(item.end)));
                    }
                }
            }
            for track in project.audio_tracks.iter().filter(|track| track.enabled) {
                for item in &track.items {
                    if !item.enabled {
                        continue;
                    }
                    let Some(state) = item.live_state() else {
                        continue;
                    };
                    if !any_needs_recording || state.needs_recording() {
                        target_audios.insert(item.id);
                        earliest = Some(earliest.map_or(item.start, |cur| cur.min(item.start)));
                        latest = Some(latest.map_or(item.end, |cur| cur.max(item.end)));
                    }
                }
            }
            let (Some(start), Some(end)) = (earliest, latest) else {
                return;
            };
            (target_videos, target_audios, start, end, project.fps)
        };

        let _ = live_state::take_last_error();
        // Borrow is dropped before notifying player_state listeners.
        player_state::set_playing(player_state, false);
        player_state::seek_time(player_state, start);
        live_state::set_recording(true);

        if coordinated_start_epoch.is_none()
            && mesh.connected
            && let (Some(project_id), Some(client)) = (mesh.project_id, mesh.client.clone())
        {
            let state = LiveRecordingSessionState {
                active: true,
                epoch: 0,
                initiator_host_id: self.local_host_id.clone(),
                start_frame: frame_index(start, project_fps).unwrap_or(0),
                end_frame: frame_index(end, project_fps).unwrap_or(0),
            };
            thread::spawn(move || {
                let _ = client.start_coordinated_recording(project_id, &state);
            });
        }

        self.recording = Some(RecordingPass {
            target_videos,
            target_audios,
            started_videos: HashMap::new(),
            stopped_videos: HashSet::new(),
            started_audios: HashMap::new(),
            finished_videos: HashMap::new(),
            finished_audios: HashMap::new(),
            range_end: end,
            playhead: start,
            last_tick: Instant::now(),
            finishing: false,
            coordinated_start_epoch,
        });
    }

    fn request_stop_recording(&mut self, mesh: &shrimply_project_service::live::MeshSnapshot) {
        if let Some(pass) = &mut self.recording {
            pass.finishing = true;
        }
        if mesh.connected
            && let (Some(project_id), Some(client)) = (mesh.project_id, mesh.client.clone())
        {
            let host_id = self.local_host_id.clone();
            thread::spawn(move || {
                let _ = client.stop_coordinated_recording(project_id, &host_id);
            });
        }
    }

    fn step_recording(
        &mut self,
        project_cell: &RefCell<Project>,
        player_state: &SharedPlayerState,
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
                let mut active_speeds = Vec::new();
                for track in project.video_tracks.iter().filter(|track| track.enabled) {
                    for item in &track.items {
                        if pass.target_videos.contains(&item.id)
                            && pass.playhead >= item.start
                            && pass.playhead < item.end
                        {
                            active_speeds.push(playback_speed_or_default(item.playback_speed));
                        }
                    }
                }
                for track in project.audio_tracks.iter().filter(|track| track.enabled) {
                    for item in &track.items {
                        if item.enabled
                            && pass.target_audios.contains(&item.id)
                            && pass.playhead >= item.start
                            && pass.playhead < item.end
                        {
                            active_speeds.push(playback_speed_or_default(item.playback_speed));
                        }
                    }
                }

                let rate = warped_recording_rate(&active_speeds);
                let wall_dt = Time::from_fraction(dt_micros, 1_000_000);
                pass.playhead = pass
                    .playhead
                    .saturating_add(wall_dt.scaled(rate))
                    .min(pass.range_end);

                let mut progress = HashMap::new();

                for track in project.video_tracks.iter().filter(|track| track.enabled) {
                    for item in &track.items {
                        if !pass.target_videos.contains(&item.id) {
                            continue;
                        }
                        if pass.playhead >= item.start
                            && pass.playhead < item.end
                            && !pass.started_videos.contains_key(&item.id)
                        {
                            #[cfg(any(target_os = "linux", windows))]
                            if let Some(entry) = self
                                .video_sessions
                                .get(&item.id)
                                .filter(|entry| entry.ready)
                            {
                                let fps = entry.key.config.fps;
                                entry.session.begin_recording(fps);
                                pass.started_videos.insert(item.id, now);
                            }
                        }
                        if pass.playhead >= item.end
                            && pass.started_videos.contains_key(&item.id)
                            && !pass.stopped_videos.contains(&item.id)
                        {
                            #[cfg(any(target_os = "linux", windows))]
                            if let Some(entry) = self.video_sessions.get(&item.id) {
                                entry.session.stop_recording();
                                pass.stopped_videos.insert(item.id);
                            }
                        }
                        let recorded =
                            pass.started_videos
                                .get(&item.id)
                                .map_or(Time::ZERO, |started| {
                                    Time::from_fraction(
                                        now.duration_since(*started)
                                            .as_micros()
                                            .min(i64::MAX as u128)
                                            as i64,
                                        1_000_000,
                                    )
                                });
                        let speed = playback_speed_or_default(item.playback_speed);
                        progress.insert(
                            item.id,
                            live_recording_progress(
                                recorded,
                                item.end.saturating_sub(item.start),
                                speed,
                                project.fps,
                            ),
                        );
                    }
                }

                for track in project.audio_tracks.iter().filter(|track| track.enabled) {
                    for item in &track.items {
                        if !item.enabled || !pass.target_audios.contains(&item.id) {
                            continue;
                        }
                        if pass.playhead >= item.start
                            && pass.playhead < item.end
                            && !pass.started_audios.contains_key(&item.id)
                            && let Some(entry) = self.mic_sessions.get(&item.id)
                        {
                            entry.session.begin_recording();
                            pass.started_audios.insert(item.id, now);
                        }
                        if pass.playhead >= item.end
                            && pass.started_audios.contains_key(&item.id)
                            && !pass.finished_audios.contains_key(&item.id)
                            && let Some(entry) = self.mic_sessions.get(&item.id)
                        {
                            match entry.session.finish_recording() {
                                Ok(finished) => {
                                    pass.finished_audios.insert(item.id, finished);
                                }
                                Err(error) => {
                                    tracing::warn!(item_id = %item.id, %error, "live audio recording failed");
                                    live_state::set_last_error(Some(error));
                                }
                            }
                        }
                        let recorded =
                            pass.started_audios
                                .get(&item.id)
                                .map_or(Time::ZERO, |started| {
                                    Time::from_fraction(
                                        now.duration_since(*started)
                                            .as_micros()
                                            .min(i64::MAX as u128)
                                            as i64,
                                        1_000_000,
                                    )
                                });
                        let speed = playback_speed_or_default(item.playback_speed);
                        progress.insert(
                            item.id,
                            live_recording_progress(
                                recorded,
                                item.end.saturating_sub(item.start),
                                speed,
                                project.fps,
                            ),
                        );
                    }
                }

                live_state::set_recording_progress(progress);

                if pass.playhead >= pass.range_end {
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
                #[cfg(any(target_os = "linux", windows))]
                if let Some(entry) = self.video_sessions.get(&id) {
                    entry.session.stop_recording();
                }
                pass.stopped_videos.insert(id);
            }

            let pending_audios: Vec<Uuid> = pass
                .started_audios
                .keys()
                .copied()
                .filter(|id| !pass.finished_audios.contains_key(id))
                .collect();
            for id in pending_audios {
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
                pass.finished_videos.contains_key(id) || !self.video_sessions.contains_key(id)
            })
        };

        if !ready_to_commit {
            return;
        }

        let Some(mut completed) = self.recording.take() else {
            return;
        };
        let lost_input = {
            let project = project_cell.borrow();
            let shared = shrimply_project_service::live::snapshot()
                .project_id
                .is_some();
            let local =
                |clip: &LiveClip| clip.source.device.targets_host(&self.local_host_id, shared);
            project
                .video_tracks
                .iter()
                .flat_map(|track| &track.items)
                .any(|item| {
                    completed.target_videos.contains(&item.id)
                        && !completed.finished_videos.contains_key(&item.id)
                        && item.live_item().is_some_and(local)
                })
                || project
                    .audio_tracks
                    .iter()
                    .flat_map(|track| &track.items)
                    .any(|item| {
                        completed.target_audios.contains(&item.id)
                            && !completed.finished_audios.contains_key(&item.id)
                            && item.live_item().is_some_and(local)
                    })
        };
        if lost_input {
            let error = live_state::take_last_error().unwrap_or_else(|| {
                "An input did not produce a recording. Check the selected recording devices.".into()
            });
            live_state::set_last_error(Some(error));
        }
        let (any_video, any_audio) = {
            let mut project = project_cell.borrow_mut();
            let mut any_video = false;
            let mut any_audio = false;

            for track in &mut project.video_tracks {
                for item in &mut track.items {
                    if let Some(mut finished) = completed.finished_videos.remove(&item.id) {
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
                        item.time_offset = Time::ZERO;
                        item.mark_live_recorded(std::mem::take(&mut finished.recorded_telemetry));
                        finished.keep();
                        any_video = true;
                    }
                }
            }

            for track in &mut project.audio_tracks {
                for item in &mut track.items {
                    if let Some(finished) = completed.finished_audios.remove(&item.id) {
                        item.file = Asset::from(finished.path.as_path());
                        item.source_duration = finished.duration;
                        item.time_offset = Time::ZERO;
                        item.mark_live_recorded(finished.recorded_telemetry);
                        any_audio = true;
                    }
                }
            }

            if any_video || any_audio {
                commit_edit(&project, "record-live-clips");
            }
            (any_video, any_audio)
        };

        live_state::set_recording(false);
        if any_video || any_audio {
            player_state::refresh_project(
                player_state,
                ProjectChange {
                    video: any_video,
                    audio: any_audio,
                    audio_waveforms: any_audio,
                    asset_contents: true,
                    inspector: true,
                    ..Default::default()
                },
            );
        }
    }
}

impl Drop for LiveRecordingCoordinator {
    fn drop(&mut self) {
        live_state::set_recording(false);
        self.pending_screen_sfu.clear();
        for (id, entry) in self.video_sessions.drain() {
            #[cfg(any(target_os = "linux", windows))]
            entry.session.stop();
            drop(entry);
            live_preview::clear_item(id);
        }
        for (id, _) in self.mic_sessions.drain() {
            clear_live_audio_peak(id);
        }
        for (id, _) in self.remote_streams.drain() {
            live_preview::clear_item(id);
            clear_live_audio_peak(id);
        }
    }
}

fn find_live_video(project: &Project, item_id: Uuid) -> Option<&LiveClip> {
    project
        .video_tracks
        .iter()
        .flat_map(|track| track.items.iter())
        .find(|item| item.id == item_id)
        .and_then(|item| item.live_item())
}

fn local_host_name() -> String {
    if let Ok(name) = std::env::var("HOSTNAME")
        && !name.trim().is_empty()
    {
        return name.trim().to_owned();
    }
    #[cfg(target_os = "linux")]
    if let Ok(name) = std::fs::read_to_string("/etc/hostname")
        && !name.trim().is_empty()
    {
        return name.trim().to_owned();
    }
    if let Ok(name) = std::env::var("COMPUTERNAME")
        && !name.trim().is_empty()
    {
        return name.trim().to_owned();
    }
    "Local".to_owned()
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
    let client = mesh.client.clone()?;
    let stop = Arc::new(AtomicBool::new(false));
    let pick_epoch = Arc::new(AtomicU64::new(0));

    let worker_stop = stop.clone();
    let worker_pick = pick_epoch.clone();
    let worker_client = client.clone();
    let host_id = local_host_id.to_owned();

    thread::spawn(move || {
        let summary = LiveSessionSummary {
            item_id,
            host_id,
            host_name: local_host_name(),
            kind,
            codec: (kind == LiveStreamKind::Video).then_some(LiveVideoCodec::Hevc),
            width: 0,
            height: 0,
            peak_db: None,
            subscriber_count: 0,
        };
        let mut control = match worker_client.announce_live_session(project_id, &summary) {
            Ok(ctrl) => ctrl,
            Err(error) => {
                tracing::debug!(%item_id, %error, "could not announce live SFU session");
                return;
            }
        };
        worker_pick.store(control.pick_screen_epoch, Ordering::Release);

        let mut active_stream: Option<ActivePublishStream> = None;
        let mut last_keyframe_epoch = control.keyframe_epoch;

        while !worker_stop.load(Ordering::Acquire) {
            if control.streaming_needed && active_stream.is_none() {
                active_stream = Some(ActivePublishStream::start(
                    worker_client.clone(),
                    project_id,
                    item_id,
                    kind,
                ));
            } else if !control.streaming_needed && active_stream.is_some() {
                active_stream = None;
            }

            if control.keyframe_epoch > last_keyframe_epoch {
                last_keyframe_epoch = control.keyframe_epoch;
                if let Some(stream) = &active_stream {
                    stream.force_keyframe.store(true, Ordering::Release);
                }
            }

            if control.pick_screen_epoch > worker_pick.load(Ordering::Acquire) {
                worker_pick.store(control.pick_screen_epoch, Ordering::Release);
            }

            match worker_client.poll_live_control(project_id, item_id, control) {
                Ok(next) => control = next,
                Err(_) => {
                    thread::sleep(REMOTE_STREAM_RETRY_DELAY);
                }
            }
        }
    });

    Some(SfuPublishBridge {
        stop,
        pick_epoch,
        last_handled_pick_epoch: 0,
        project_id,
        item_id,
        client,
    })
}

struct ActivePublishStream {
    stop: Arc<AtomicBool>,
    force_keyframe: Arc<AtomicBool>,
    _tap: Option<Arc<live_preview::FrameTap>>,
}

impl ActivePublishStream {
    fn start(client: ProjectClient, project_id: Uuid, item_id: Uuid, kind: LiveStreamKind) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let force_keyframe = Arc::new(AtomicBool::new(false));
        let (wire_tx, wire_rx) = mpsc::sync_channel::<Vec<u8>>(16);

        let tap = match kind {
            LiveStreamKind::Video => {
                let (frame_tx, frame_rx) =
                    mpsc::sync_channel::<(u32, u32, i32, PixelFormat, Vec<u8>)>(2);
                let tap: Arc<live_preview::FrameTap> =
                    Arc::new(move |w, h, stride, fmt, pixels| {
                        let _ = frame_tx.try_send((w, h, stride, fmt, pixels.to_vec()));
                    });
                live_preview::register_tap(item_id, Arc::downgrade(&tap));

                // Encode thread: HW H.265 -> HW H.264 -> VP9.
                let enc_stop = stop.clone();
                let enc_kf = force_keyframe.clone();
                thread::spawn(move || {
                    let mut encoder: Option<LiveVideoEncoder> = None;
                    let mut last_dims = (0_u32, 0_u32);
                    let mut seq = 1_u64;
                    let start = Instant::now();
                    while !enc_stop.load(Ordering::Acquire) {
                        let Ok((w, h, stride, fmt, pixels)) =
                            frame_rx.recv_timeout(Duration::from_millis(100))
                        else {
                            continue;
                        };
                        if encoder.is_none() || last_dims != (w, h) {
                            match LiveVideoEncoder::new(w, h, None) {
                                Ok(enc) => {
                                    last_dims = (w, h);
                                    encoder = Some(enc);
                                }
                                Err(error) => {
                                    tracing::warn!(
                                        %item_id,
                                        %error,
                                        "could not initialize live stream encoder"
                                    );
                                    break;
                                }
                            }
                        }
                        let force_kf = enc_kf.swap(false, Ordering::AcqRel);
                        if let Some(enc) = encoder.as_mut() {
                            let pts_us = start.elapsed().as_micros() as u64;
                            let raw = RawVideoFrame {
                                width: w,
                                height: h,
                                stride,
                                format: fmt,
                                bytes: &pixels,
                            };
                            if let Ok(packets) = enc.encode_frame(raw, pts_us, force_kf) {
                                for pkt in packets {
                                    let wire = LiveWireFrame {
                                        codec: Some(pkt.codec),
                                        keyframe: pkt.keyframe,
                                        is_audio: false,
                                        seq,
                                        pts_us: pkt.pts_us,
                                        width: pkt.width.min(u32::from(u16::MAX)) as u16,
                                        height: pkt.height.min(u32::from(u16::MAX)) as u16,
                                        peak_db: f32::NEG_INFINITY,
                                        payload: pkt.data,
                                    };
                                    seq = seq.wrapping_add(1);
                                    if wire_tx.send(wire.encode()).is_err() {
                                        return;
                                    }
                                }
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
                        let wire = LiveWireFrame {
                            codec: None,
                            keyframe: true,
                            is_audio: true,
                            seq,
                            pts_us: start.elapsed().as_micros() as u64,
                            width: 0,
                            height: 0,
                            peak_db,
                            payload: Vec::new(),
                        };
                        seq = seq.wrapping_add(1);
                        if wire_tx.send(wire.encode()).is_err() {
                            return;
                        }
                        thread::sleep(AUDIO_PEAK_PUBLISH_INTERVAL);
                    }
                });
                None
            }
        };

        // Upload thread streaming framed packets to SFU hub.
        thread::spawn(move || {
            let reader = ChannelReader::new(wire_rx);
            let _ = client.publish_live_stream(project_id, item_id, reader);
        });

        Self {
            stop,
            force_keyframe,
            _tap: tap,
        }
    }
}

impl Drop for ActivePublishStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

struct ChannelReader {
    rx: mpsc::Receiver<Vec<u8>>,
    buf: Vec<u8>,
    pos: usize,
}

impl ChannelReader {
    fn new(rx: mpsc::Receiver<Vec<u8>>) -> Self {
        Self {
            rx,
            buf: Vec::new(),
            pos: 0,
        }
    }
}

impl Read for ChannelReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.buf.len() {
            match self.rx.recv() {
                Ok(next) => {
                    self.buf = next;
                    self.pos = 0;
                }
                Err(_) => return Ok(0),
            }
        }
        let n = out.len().min(self.buf.len() - self.pos);
        out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

fn spawn_remote_subscriber(
    client: ProjectClient,
    project_id: Uuid,
    item_id: Uuid,
    kind: LiveStreamKind,
) -> RemoteStreamHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = stop.clone();

    thread::spawn(move || {
        while !worker_stop.load(Ordering::Acquire) {
            let Ok(mut response) = client.open_live_stream(project_id, item_id) else {
                thread::sleep(REMOTE_STREAM_RETRY_DELAY);
                continue;
            };
            let mut decoder: Option<(LiveVideoCodec, LiveVideoDecoder)> = None;
            while !worker_stop.load(Ordering::Acquire) {
                let Ok(Some(frame)) = LiveWireFrame::read_from(&mut response) else {
                    break;
                };
                if frame.is_audio {
                    set_live_audio_peak_db(item_id, frame.peak_db);
                } else if let Some(codec) = frame.codec {
                    if decoder.as_ref().is_none_or(|(c, _)| *c != codec) {
                        decoder = LiveVideoDecoder::new(codec).ok().map(|d| (codec, d));
                    }
                    if let Some((_, dec)) = decoder.as_mut() {
                        let pkt = LiveEncodedPacket {
                            codec,
                            keyframe: frame.keyframe,
                            pts_us: frame.pts_us,
                            width: u32::from(frame.width),
                            height: u32::from(frame.height),
                            data: frame.payload,
                        };
                        if let Ok(Some((w, h, rgba))) = dec.decode(&pkt) {
                            live_preview::publish_item_rgba(item_id, w, h, 0, rgba);
                        }
                    }
                }
            }
            thread::sleep(REMOTE_STREAM_RETRY_DELAY);
        }
    });

    RemoteStreamHandle { stop, kind }
}
