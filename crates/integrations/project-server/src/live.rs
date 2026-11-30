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
};
use shrimply_project_types::LiveVideoCodec;
use shrimply_rpc::project::LiveFrame;
use tokio::sync::{broadcast, watch};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::store::Failure;

const NODE_TTL: Duration = Duration::from_secs(6);
const CHANNEL_TTL: Duration = Duration::from_secs(30);
const BROADCAST_CAPACITY: usize = 64;
const MAX_GOP_FRAMES: usize = 120;
const MAX_GOP_BYTES: usize = 2 * 1024 * 1024;
const CONTROL_POLL_TIMEOUT: Duration = Duration::from_secs(20);

struct LiveFramePacket {
    frame: LiveFrame,
    seq: u64,
}

#[derive(Default)]
struct GopBuffer {
    frames: Vec<Arc<LiveFramePacket>>,
    bytes: usize,
}

impl GopBuffer {
    fn push(&mut self, packet: Arc<LiveFramePacket>) {
        if packet.frame.keyframe {
            self.frames.clear();
            self.bytes = 0;
        }
        if self.frames.is_empty() && !packet.frame.keyframe {
            return;
        }
        if self.frames.len() >= MAX_GOP_FRAMES
            || self.bytes.saturating_add(packet.frame.data.len()) > MAX_GOP_BYTES
        {
            *self = Self::default();
            return;
        }
        self.bytes += packet.frame.data.len();
        self.frames.push(packet);
    }

    fn snapshot(&self) -> Vec<Arc<LiveFramePacket>> {
        self.frames.clone()
    }
}

#[derive(Default)]
struct Relay {
    gop: GopBuffer,
    generation: u64,
    has_keyframe: bool,
    delivery_sequence: u64,
}

pub(super) struct LiveChannel {
    pub(super) publisher: Uuid,
    summary: Mutex<LiveSessionSummary>,
    last_seen: Mutex<Instant>,
    relay: Mutex<Relay>,
    closed: CancellationToken,
    superseded: AtomicBool,
    tx: broadcast::Sender<Arc<LiveFramePacket>>,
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
        let count = self.tx.receiver_count() as u32;
        if let Ok(mut summary) = self.summary.lock() {
            summary.subscriber_count = count;
        }
        self.control_tx.send_modify(|state| {
            state.streaming_needed = count > 0;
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

    pub(super) fn push_frame(&self, generation: u64, frame: LiveFrame) -> bool {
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
            if let Some(codec) = u8::try_from(frame.codec)
                .ok()
                .and_then(LiveVideoCodec::from_wire_id)
            {
                summary.codec = Some(codec);
            }
            if frame.width > 0 && frame.height > 0 {
                summary.width = frame.width;
                summary.height = frame.height;
            }
            if frame.audio {
                summary.peak_db = Some(frame.peak_db);
            }
        }
        relay.delivery_sequence += 1;
        let packet = Arc::new(LiveFramePacket {
            frame,
            seq: relay.delivery_sequence,
        });
        relay.gop.push(packet.clone());
        let _ = self.tx.send(packet);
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
    recordings: HashMap<Uuid, LiveRecordingSessionState>,
}

#[derive(Default)]
pub(super) struct LiveHub {
    inner: Mutex<HubInner>,
}

impl LiveHub {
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
        inner.recordings.remove(&project);
    }

    pub(super) fn snapshot(
        &self,
        project: Uuid,
    ) -> (
        Vec<MeshHostDevices>,
        Vec<LiveSessionSummary>,
        Option<LiveRecordingSessionState>,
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

        let recording = inner.recordings.get(&project).cloned();
        (nodes, sessions, recording)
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
    ) -> LiveRecordingSessionState {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        let next_epoch = inner
            .recordings
            .get(&project)
            .map_or(1, |prev| prev.epoch.saturating_add(1));
        state.active = true;
        state.epoch = next_epoch;
        inner.recordings.insert(project, state.clone());
        state
    }

    pub(super) fn stop_recording(
        &self,
        project: Uuid,
        initiator_host_id: String,
    ) -> LiveRecordingSessionState {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        let next_epoch = inner
            .recordings
            .get(&project)
            .map_or(1, |prev| prev.epoch.saturating_add(1));
        let state = LiveRecordingSessionState {
            active: false,
            epoch: next_epoch,
            initiator_host_id,
            start_frame: 0,
            end_frame: 0,
        };
        inner.recordings.insert(project, state.clone());
        state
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
        let gop = relay.gop.snapshot();
        drop(relay);
        let last_seq = gop.last().map(|packet| packet.seq);
        let await_keyframe = gop.is_empty();
        self.refresh_subscribers();
        if await_keyframe {
            self.request_keyframe();
        }
        struct Subscription {
            // The receiver must drop before the guard updates the subscriber count.
            rx: broadcast::Receiver<Arc<LiveFramePacket>>,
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
            (gop.into_iter(), subscription, last_seq, await_keyframe),
            |(mut gop, mut sub, mut seen, mut wait)| async move {
                if sub.guard.0.closed.is_cancelled() {
                    return None;
                }
                if let Some(packet) = gop.next() {
                    return Some((packet.frame.clone(), (gop, sub, seen, wait)));
                }
                loop {
                    let result = tokio::select! {
                        _ = sub.guard.0.closed() => return None,
                        result = sub.rx.recv() => result,
                    };
                    match result {
                        Ok(packet) => {
                            if seen.is_some_and(|sequence| packet.seq <= sequence)
                                || (wait && !packet.frame.keyframe)
                            {
                                continue;
                            }
                            seen = Some(packet.seq);
                            wait = false;
                            return Some((packet.frame.clone(), (gop, sub, seen, wait)));
                        }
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
