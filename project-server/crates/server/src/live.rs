//! In-memory SFU live stream relay, active mesh device registry, and coordinated recording hub.
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use shrimply_project_protocol::{
    LiveControlState, LiveRecordingSessionState, LiveSessionSummary, MeshHostDevices,
    grpc::live_frame_payload_bytes,
};
use shrimply_project_types::LiveVideoCodec;
use shrimply_rpc::project::LiveFrame;
use tokio::sync::{broadcast, watch};
use tokio_util::sync::CancellationToken;
use tonic::Status;
use uuid::Uuid;

use crate::store::Failure;

const NODE_TTL: Duration = Duration::from_secs(6);
const CHANNEL_TTL: Duration = Duration::from_secs(30);
const BROADCAST_CAPACITY: usize = 64;
const MAX_GOP_FRAMES: usize = 120;
const MAX_GOP_BYTES: usize = 2 * 1024 * 1024;
const CONTROL_POLL_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Default)]
struct GopBuffer {
    frames: Vec<LiveFrame>,
    bytes: usize,
}

impl GopBuffer {
    fn push(&mut self, frame: LiveFrame) {
        if frame.keyframe {
            self.frames.clear();
            self.bytes = 0;
        }
        if self.frames.is_empty() && !frame.keyframe {
            return;
        }
        let payload_bytes = live_frame_payload_bytes(&frame);
        if self.frames.len() >= MAX_GOP_FRAMES
            || self.bytes.saturating_add(payload_bytes) > MAX_GOP_BYTES
        {
            *self = Self::default();
            return;
        }
        self.bytes += payload_bytes;
        self.frames.push(frame);
    }
}

#[derive(Default)]
struct Relay {
    gop: GopBuffer,
    generation: u64,
    has_keyframe: bool,
}

pub(super) struct LiveChannel {
    pub(super) publisher: Uuid,
    summary: Mutex<LiveSessionSummary>,
    last_seen: Mutex<Instant>,
    relay: Mutex<Relay>,
    closed: CancellationToken,
    superseded: AtomicBool,
    tx: broadcast::Sender<LiveFrame>,
    control_tx: watch::Sender<LiveControlState>,
}

impl LiveChannel {
    fn new(publisher: Uuid, summary: LiveSessionSummary) -> Self {
        let (tx, _) = broadcast::channel(BROADCAST_CAPACITY);
        let (control_tx, _) = watch::channel(LiveControlState {
            session: Uuid::new_v4().as_u64_pair().1,
            ..LiveControlState::default()
        });
        Self {
            publisher,
            summary: Mutex::new(summary),
            last_seen: Mutex::new(Instant::now()),
            relay: Mutex::new(Relay::default()),
            closed: CancellationToken::new(),
            superseded: AtomicBool::new(false),
            tx,
            control_tx,
        }
    }

    fn touch(&self) {
        *self.last_seen.lock().expect("live channel clock poisoned") = Instant::now();
    }

    fn refresh_subscribers(&self) {
        let mut summary = self.summary.lock().expect("live summary poisoned");
        let count = self.tx.receiver_count() as u32;
        summary.subscriber_count = count;
        self.control_tx.send_if_modified(|state| {
            let needed = count > 0;
            let changed = state.streaming_needed != needed;
            state.streaming_needed = needed;
            changed
        });
    }

    fn request_keyframe(&self) {
        self.control_tx.send_modify(|state| {
            state.keyframe_epoch = state.keyframe_epoch.saturating_add(1);
        });
    }

    fn request_screen_pick(&self) {
        self.control_tx.send_modify(|state| {
            state.pick_screen_epoch = state.pick_screen_epoch.saturating_add(1);
        });
    }

    pub(super) fn begin_publish(&self) -> u64 {
        let mut relay = self.relay.lock().expect("live relay poisoned");
        relay.generation += 1;
        relay.gop = GopBuffer::default();
        relay.has_keyframe = false;
        self.request_keyframe();
        relay.generation
    }

    pub(super) fn push_frame(
        &self,
        generation: u64,
        frame: LiveFrame,
        codec: Option<LiveVideoCodec>,
    ) -> bool {
        let mut relay = self.relay.lock().expect("live relay poisoned");
        if self.closed.is_cancelled() || relay.generation != generation {
            return false;
        }
        relay.has_keyframe |= frame.keyframe;
        if !relay.has_keyframe {
            return true;
        }
        self.touch();
        if let Ok(mut summary) = self.summary.lock() {
            if codec.is_some() {
                summary.codec = codec;
            }
            if frame.width > 0 && frame.height > 0 {
                summary.width = frame.width;
                summary.height = frame.height;
            }
            if frame.capture_width > 0 && frame.capture_height > 0 {
                summary.capture_width = frame.capture_width;
                summary.capture_height = frame.capture_height;
            }
            if frame.audio {
                summary.peak_db = Some(frame.peak_db);
            }
        }
        relay.gop.push(frame.clone());
        let _ = self.tx.send(frame);
        true
    }

    pub(super) fn superseded(&self) -> bool {
        self.superseded.load(Ordering::Acquire)
    }

    pub(super) async fn closed(&self) {
        self.closed.cancelled().await;
    }
}

#[derive(Default)]
struct HubInner {
    nodes: HashMap<(Uuid, String), (MeshHostDevices, Instant)>,
    channels: HashMap<(Uuid, Uuid), Arc<LiveChannel>>,
    recordings: HashMap<(Uuid, Uuid), LiveRecordingSessionState>,
    maintenance_until: Option<Instant>,
}

#[derive(Default)]
pub(super) struct LiveHub {
    inner: Mutex<HubInner>,
}

impl LiveHub {
    pub(super) fn begin_maintenance(&self) -> Result<(), Status> {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        if !inner.recordings.is_empty() {
            return Err(Status::failed_precondition(
                "Finish active recordings before restarting",
            ));
        }
        if inner
            .maintenance_until
            .is_some_and(|until| until > Instant::now())
        {
            return Err(Status::failed_precondition(
                "Server maintenance is already in progress",
            ));
        }
        inner.maintenance_until = Some(Instant::now() + Duration::from_secs(60));
        Ok(())
    }

    pub(super) fn cancel_maintenance(&self) {
        self.inner
            .lock()
            .expect("live hub poisoned")
            .maintenance_until = None;
    }

    pub(super) fn upsert_node(&self, project: Uuid, node: MeshHostDevices) {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        let host_id = node.host_id.clone();
        inner
            .nodes
            .insert((project, host_id), (node, Instant::now()));
    }

    pub(super) fn remove_node(&self, project: Uuid, host_id: &str) {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        inner.nodes.remove(&(project, host_id.to_owned()));
        inner.recordings.retain(|(id, _), recording| {
            *id != project || recording.clip.source_host_id != host_id
        });
        inner.channels.retain(|(proj, _), channel| {
            let keep = *proj != project
                || channel
                    .summary
                    .lock()
                    .ok()
                    .is_none_or(|s| s.host_id != host_id);
            if !keep {
                channel.closed.cancel();
            }
            keep
        });
    }

    pub(super) fn remove_project(&self, project: Uuid) {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        inner.nodes.retain(|(proj, _), _| *proj != project);
        inner.channels.retain(|(proj, _), channel| {
            if *proj == project {
                channel.closed.cancel();
                false
            } else {
                true
            }
        });
        inner.recordings.retain(|(id, _), _| *id != project);
    }

    pub(super) fn snapshot(
        &self,
        project: Uuid,
    ) -> (
        Vec<MeshHostDevices>,
        Vec<LiveSessionSummary>,
        Vec<LiveRecordingSessionState>,
    ) {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        let now = Instant::now();
        inner
            .nodes
            .retain(|_, (_, seen)| now.duration_since(*seen) <= NODE_TTL);
        inner.channels.retain(|_, channel| {
            let age = channel
                .last_seen
                .lock()
                .map(|t| now.duration_since(*t))
                .unwrap_or(CHANNEL_TTL);
            if age > CHANNEL_TTL {
                channel.closed.cancel();
                false
            } else {
                true
            }
        });

        let mut nodes: Vec<MeshHostDevices> = inner
            .nodes
            .iter()
            .filter(|((proj, _), _)| *proj == project)
            .map(|(_, (devices, _))| devices.clone())
            .collect();
        nodes.sort_by(|a, b| a.host_id.cmp(&b.host_id));

        let mut sessions: Vec<LiveSessionSummary> = inner
            .channels
            .iter()
            .filter(|((proj, _), _)| *proj == project)
            .filter_map(|(_, ch)| ch.summary.lock().ok().map(|s| s.clone()))
            .collect();
        sessions.sort_by_key(|s| s.item_id);

        inner.recordings.retain(|(id, _), recording| {
            *id != project
                || nodes
                    .iter()
                    .any(|node| node.host_id == recording.clip.source_host_id)
        });
        let mut recordings: Vec<_> = inner
            .recordings
            .iter()
            .filter(|((id, _), _)| *id == project)
            .map(|(_, recording)| recording.clone())
            .collect();
        recordings.sort_by_key(|recording| recording.clip.item_id);
        (nodes, sessions, recordings)
    }

    pub(super) fn announce(
        &self,
        project: Uuid,
        publisher: Uuid,
        summary: LiveSessionSummary,
    ) -> LiveControlState {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        let key = (project, summary.item_id);
        let channel = inner
            .channels
            .entry(key)
            .or_insert_with(|| Arc::new(LiveChannel::new(publisher, summary.clone())));
        if channel.publisher != publisher {
            channel.superseded.store(true, Ordering::Release);
            channel.closed.cancel();
            *channel = Arc::new(LiveChannel::new(publisher, summary.clone()));
        }
        if let Ok(mut current) = channel.summary.lock() {
            let subscribers = current.subscriber_count;
            *current = summary;
            current.subscriber_count = subscribers;
        }
        channel.touch();
        channel.refresh_subscribers();
        *channel.control_tx.borrow()
    }

    pub(super) fn close_channel(&self, project: Uuid, item_id: Uuid, publisher: Uuid) {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        if let std::collections::hash_map::Entry::Occupied(channel) =
            inner.channels.entry((project, item_id))
            && channel.get().publisher == publisher
        {
            channel.remove().closed.cancel();
        }
    }

    pub(super) fn request_screen_pick(&self, project: Uuid, item_id: Uuid) {
        let inner = self.inner.lock().expect("live hub poisoned");
        if let Some(channel) = inner.channels.get(&(project, item_id)) {
            channel.request_screen_pick();
        }
    }

    pub(super) fn start_recording(
        &self,
        project: Uuid,
        mut state: LiveRecordingSessionState,
    ) -> Result<LiveRecordingSessionState, Status> {
        if state.start_frame >= state.end_frame {
            return Err(Status::invalid_argument("a recording range is required"));
        }
        let mut inner = self.inner.lock().expect("live hub poisoned");
        if inner
            .maintenance_until
            .is_some_and(|until| until > Instant::now())
        {
            return Err(Status::failed_precondition(
                "Server maintenance is in progress",
            ));
        }
        let key = (project, state.recording_id);
        if let Some(prior) = inner.recordings.get(&key) {
            return Ok(prior.clone());
        }
        let clip = &state.clip;
        let (source, _) = inner
            .nodes
            .get(&(project, clip.source_host_id.clone()))
            .filter(|(_, seen)| seen.elapsed() <= NODE_TTL)
            .ok_or_else(|| Status::failed_precondition("the source device is offline"))?;
        if !source.supports_recording_finalization
            || (state.manual && !source.supports_manual_recording)
        {
            return Err(Status::failed_precondition(
                "the source device needs a Shrimply build with clip recording support",
            ));
        }
        if let Some((_, prior)) = inner
            .recordings
            .iter()
            .find(|((id, _), prior)| *id == project && prior.clip.item_id == clip.item_id)
        {
            if !prior.stopping
                && prior.clip == state.clip
                && prior.start_frame == state.start_frame
                && prior.end_frame == state.end_frame
                && prior.manual == state.manual
            {
                return Ok(prior.clone());
            }
            return Err(Status::failed_precondition(
                "this clip is already recording",
            ));
        }
        state.stopping = false;
        inner.recordings.insert(key, state.clone());
        Ok(state)
    }

    pub(super) fn stop_recording(&self, project: Uuid, recording_id: Uuid, finalized: bool) {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        let key = (project, recording_id);
        if finalized {
            inner.recordings.remove(&key);
        } else if let Some(recording) = inner.recordings.get_mut(&key) {
            recording.stopping = true;
        }
    }

    pub(super) fn channel(
        &self,
        project: Uuid,
        item_id: Uuid,
    ) -> Result<Arc<LiveChannel>, Failure> {
        self.inner
            .lock()
            .expect("live hub poisoned")
            .channels
            .get(&(project, item_id))
            .cloned()
            .ok_or(Failure::Missing)
    }
}

impl LiveChannel {
    pub(super) fn controls(self: Arc<Self>) -> impl futures_util::Stream<Item = LiveControlState> {
        let rx = self.control_tx.subscribe();
        futures_util::stream::unfold((self, rx, true), |(channel, mut rx, initial)| async move {
            if !initial {
                loop {
                    tokio::select! {
                        _ = channel.closed() => return None,
                        changed = rx.changed() => {
                            changed.ok()?;
                            break;
                        }
                        _ = tokio::time::sleep(CONTROL_POLL_TIMEOUT) => channel.touch(),
                    }
                }
            }
            channel.touch();
            let state = *rx.borrow_and_update();
            Some((state, (channel, rx, false)))
        })
    }

    pub(super) fn subscribe(self: Arc<Self>) -> impl futures_util::Stream<Item = LiveFrame> {
        // Take the snapshot and attach to the relay atomically.
        let relay = self.relay.lock().expect("live relay poisoned");
        let rx = self.tx.subscribe();
        let gop = relay.gop.frames.clone();
        drop(relay);
        let await_keyframe = gop.is_empty();
        self.refresh_subscribers();
        if await_keyframe {
            self.request_keyframe();
        }
        struct Subscription {
            // The receiver must drop before the guard updates the subscriber count.
            rx: broadcast::Receiver<LiveFrame>,
            guard: SubscriberGuard,
        }
        struct SubscriberGuard(Arc<LiveChannel>);
        impl Drop for SubscriberGuard {
            fn drop(&mut self) {
                self.0.refresh_subscribers();
            }
        }
        let subscription = Subscription {
            rx,
            guard: SubscriberGuard(self),
        };
        futures_util::stream::unfold(
            (gop.into_iter(), subscription, await_keyframe),
            |(mut gop, mut sub, mut wait)| async move {
                if sub.guard.0.closed.is_cancelled() {
                    return None;
                }
                if let Some(frame) = gop.next() {
                    return Some((frame, (gop, sub, wait)));
                }
                loop {
                    let frame = tokio::select! {
                        _ = sub.guard.0.closed() => return None,
                        result = sub.rx.recv() => result,
                    };
                    match frame {
                        Ok(frame) if !wait || frame.keyframe => {
                            return Some((frame, (gop, sub, false)));
                        }
                        Ok(_) => (),
                        Err(broadcast::error::RecvError::Lagged(_)) => {
                            wait = true;
                            sub.guard.0.request_keyframe();
                        }
                        Err(broadcast::error::RecvError::Closed) => return None,
                    }
                }
            },
        )
    }
}
