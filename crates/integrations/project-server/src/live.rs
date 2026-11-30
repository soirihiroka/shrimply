//! In-memory SFU live stream relay, active mesh device registry, and coordinated recording hub.
use std::{
    collections::HashMap,
    io,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use http_body_util::{BodyExt, StreamBody};
use hyper::{
    Response, StatusCode,
    body::{Bytes, Frame, Incoming},
    header,
};
use shrimply_project_protocol::{
    LIVE_FRAME_HEADER_BYTES, LIVE_STREAM_CONTENT_TYPE, LiveControlState, LiveRecordingSessionState,
    LiveSessionSummary, LiveWireFrame, MeshHostDevices,
};
use tokio::sync::{broadcast, watch};
use uuid::Uuid;

use crate::server::Body;
use crate::store::Failure;

const NODE_TTL: Duration = Duration::from_secs(6);
const CHANNEL_TTL: Duration = Duration::from_secs(30);
const BROADCAST_CAPACITY: usize = 64;
const MAX_GOP_FRAMES: usize = 120;
const MAX_GOP_BYTES: usize = 2 * 1024 * 1024;
const CONTROL_POLL_TIMEOUT: Duration = Duration::from_secs(20);

struct LiveFramePacket {
    wire_bytes: Bytes,
    keyframe: bool,
    seq: u64,
}

#[derive(Default)]
struct GopBuffer {
    frames: Vec<Arc<LiveFramePacket>>,
    bytes: usize,
}

impl GopBuffer {
    fn push(&mut self, packet: Arc<LiveFramePacket>) {
        if packet.keyframe {
            self.frames.clear();
            self.bytes = 0;
        }
        if self.frames.is_empty() && !packet.keyframe {
            return;
        }
        if self.frames.len() >= MAX_GOP_FRAMES
            || self.bytes.saturating_add(packet.wire_bytes.len()) > MAX_GOP_BYTES
        {
            return;
        }
        self.bytes += packet.wire_bytes.len();
        self.frames.push(packet);
    }

    fn snapshot(&self) -> Vec<Arc<LiveFramePacket>> {
        self.frames.clone()
    }
}

struct LiveChannel {
    summary: Mutex<LiveSessionSummary>,
    last_seen: Mutex<Instant>,
    gop: Mutex<GopBuffer>,
    tx: broadcast::Sender<Arc<LiveFramePacket>>,
    control_tx: watch::Sender<LiveControlState>,
}

impl LiveChannel {
    fn new(summary: LiveSessionSummary) -> Self {
        let (tx, _) = broadcast::channel(BROADCAST_CAPACITY);
        let (control_tx, _) = watch::channel(LiveControlState::default());
        Self {
            summary: Mutex::new(summary),
            last_seen: Mutex::new(Instant::now()),
            gop: Mutex::new(GopBuffer::default()),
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

    fn push_frame(&self, frame: LiveWireFrame, wire_bytes: Bytes) {
        self.touch();
        if let Ok(mut summary) = self.summary.lock() {
            if frame.codec.is_some() {
                summary.codec = frame.codec;
            }
            if frame.width > 0 && frame.height > 0 {
                summary.width = u32::from(frame.width);
                summary.height = u32::from(frame.height);
            }
            if frame.is_audio {
                summary.peak_db = Some(frame.peak_db);
            }
        }
        let packet = Arc::new(LiveFramePacket {
            wire_bytes,
            keyframe: frame.keyframe,
            seq: frame.seq,
        });
        self.gop
            .lock()
            .expect("live GOP buffer poisoned")
            .push(packet.clone());
        let _ = self.tx.send(packet);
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
            *proj != project
                || channel
                    .summary
                    .lock()
                    .ok()
                    .is_none_or(|s| s.host_id != host_id)
        });
    }

    pub(super) fn remove_project(&self, project: Uuid) {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        inner.nodes.retain(|(proj, _), _| *proj != project);
        inner.channels.retain(|(proj, _), _| *proj != project);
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
            age <= CHANNEL_TTL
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

    pub(super) fn announce(&self, project: Uuid, summary: LiveSessionSummary) -> LiveControlState {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        let key = (project, summary.item_id);
        let channel = inner
            .channels
            .entry(key)
            .or_insert_with(|| Arc::new(LiveChannel::new(summary.clone())))
            .clone();
        if let Ok(mut current) = channel.summary.lock() {
            let subscribers = current.subscriber_count;
            *current = summary;
            current.subscriber_count = subscribers;
        }
        channel.touch();
        channel.refresh_subscribers();
        *channel.control_tx.borrow()
    }

    pub(super) fn close_channel(&self, project: Uuid, item_id: Uuid) {
        let mut inner = self.inner.lock().expect("live hub poisoned");
        inner.channels.remove(&(project, item_id));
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

    fn channel(&self, project: Uuid, item_id: Uuid) -> Option<Arc<LiveChannel>> {
        self.inner
            .lock()
            .expect("live hub poisoned")
            .channels
            .get(&(project, item_id))
            .cloned()
    }

    pub(super) async fn wait_control(
        &self,
        project: Uuid,
        item_id: Uuid,
        known: LiveControlState,
    ) -> Result<LiveControlState, Failure> {
        let channel = self.channel(project, item_id).ok_or(Failure::Missing)?;
        channel.touch();
        let mut rx = channel.control_tx.subscribe();
        let current = *rx.borrow_and_update();
        if current != known {
            return Ok(current);
        }
        let _ = tokio::time::timeout(CONTROL_POLL_TIMEOUT, rx.changed()).await;
        channel.touch();
        Ok(*rx.borrow())
    }

    pub(super) async fn ingest_publish(
        &self,
        project: Uuid,
        item_id: Uuid,
        mut body: Incoming,
    ) -> Result<(), Failure> {
        let channel = self.channel(project, item_id).ok_or(Failure::Missing)?;
        let mut buffer = Vec::<u8>::new();
        while let Some(chunk) = body.frame().await {
            let chunk = chunk.map_err(|error| Failure::BadRequest(error.to_string()))?;
            let Ok(data) = chunk.into_data() else {
                continue;
            };
            buffer.extend_from_slice(&data);
            loop {
                if buffer.len() < LIVE_FRAME_HEADER_BYTES {
                    break;
                }
                let header: [u8; LIVE_FRAME_HEADER_BYTES] =
                    buffer[..LIVE_FRAME_HEADER_BYTES].try_into().unwrap();
                let (payload_len, frame) = LiveWireFrame::decode_header(&header)
                    .map_err(|error| Failure::BadRequest(error.to_string()))?;
                let total = LIVE_FRAME_HEADER_BYTES + payload_len;
                if buffer.len() < total {
                    break;
                }
                let wire_bytes = Bytes::copy_from_slice(&buffer[..total]);
                buffer.drain(..total);
                channel.push_frame(frame, wire_bytes);
            }
        }
        Ok(())
    }

    pub(super) fn subscribe_stream(
        &self,
        project: Uuid,
        item_id: Uuid,
    ) -> Result<Response<Body>, Failure> {
        let channel = self.channel(project, item_id).ok_or(Failure::Missing)?;
        let rx = channel.tx.subscribe();
        let gop = channel
            .gop
            .lock()
            .expect("live GOP buffer poisoned")
            .snapshot();
        let last_gop_seq = gop.last().map(|p| p.seq);
        channel.refresh_subscribers();
        if gop.is_empty() {
            channel.request_keyframe();
        }

        struct SubscriberGuard {
            channel: Arc<LiveChannel>,
        }
        impl Drop for SubscriberGuard {
            fn drop(&mut self) {
                self.channel.refresh_subscribers();
            }
        }
        let guard = SubscriberGuard {
            channel: channel.clone(),
        };

        let stream = futures_util::stream::unfold(
            (gop.into_iter(), rx, last_gop_seq, false, guard),
            |(mut gop_iter, mut rx, mut last_seq, mut await_keyframe, guard)| async move {
                if let Some(packet) = gop_iter.next() {
                    return Some((
                        Ok::<Frame<Bytes>, io::Error>(Frame::data(packet.wire_bytes.clone())),
                        (gop_iter, rx, last_seq, await_keyframe, guard),
                    ));
                }
                loop {
                    match rx.recv().await {
                        Ok(packet) => {
                            if last_seq.is_some_and(|seen| packet.seq <= seen) {
                                continue;
                            }
                            if await_keyframe {
                                if !packet.keyframe {
                                    continue;
                                }
                                await_keyframe = false;
                            }
                            last_seq = Some(packet.seq);
                            return Some((
                                Ok(Frame::data(packet.wire_bytes.clone())),
                                (gop_iter, rx, last_seq, await_keyframe, guard),
                            ));
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => {
                            await_keyframe = true;
                            guard.channel.request_keyframe();
                        }
                        Err(broadcast::error::RecvError::Closed) => return None,
                    }
                }
            },
        );

        let body: Body = StreamBody::new(stream).boxed_unsync();
        Ok(Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, LIVE_STREAM_CONTENT_TYPE)
            .header(header::CACHE_CONTROL, "no-store")
            .header("X-Accel-Buffering", "no")
            .body(body)
            .expect("static live stream response headers"))
    }
}
