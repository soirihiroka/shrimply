//! Camera2 supplies one MediaCodec stream to the recorder and project server.
//! A bounded local decoder keeps preview work off the camera callback thread.
use super::*;
use shrimply_project_types::LiveVideoCodec;
use std::{
    path::PathBuf,
    sync::{LazyLock, Mutex, Weak, atomic::AtomicU64},
};

type Frames = tokio::sync::mpsc::Sender<LiveFrame>;

pub(super) struct Publisher {
    wire: Frames,
    keyframe: Arc<AtomicBool>,
}

static PUBLISHERS: LazyLock<Mutex<HashMap<Uuid, Weak<Publisher>>>> =
    LazyLock::new(Default::default);
static CAMERA: Mutex<Option<Camera>> = Mutex::new(None);
static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

struct Camera {
    token: u64,
    item: Uuid,
    device: String,
    events: mpsc::Sender<LiveSessionEvent>,
    preview: mpsc::SyncSender<LiveFrame>,
    sequence: u64,
    size: [u32; 2],
    rotation: u32,
    recording: Option<PathBuf>,
}

pub(super) struct LiveVideoSession {
    token: u64,
    events: mpsc::Receiver<LiveSessionEvent>,
}

pub fn register_devices() {
    let devices = nori_sys::android::call("cameraList", "").and_then(|s| {
        serde_json::from_str::<Vec<(String, String)>>(&s.unwrap_or_default())
            .map_err(|e| e.to_string())
    });
    let cameras = match devices {
        Ok(list) => list,
        Err(error) => {
            tracing::warn!(%error, "Camera discovery failed");
            return;
        }
    };
    mesh_live::set_local_devices(
        cameras
            .into_iter()
            .map(|(id, name)| LiveDeviceDescriptor {
                id,
                name,
                media: LiveMediaKind::Video,
                device_type: "android_camera".into(),
                features: Vec::new(),
            })
            .collect::<Vec<_>>()
            .into(),
    );
}

pub(super) fn subscribe(item: Uuid, wire: Frames, keyframe: Arc<AtomicBool>) -> Arc<Publisher> {
    let publisher = Arc::new(Publisher { wire, keyframe });
    let mut subscribers = PUBLISHERS.lock().unwrap();
    subscribers.retain(|_, entry| entry.strong_count() > 0);
    subscribers.insert(item, Arc::downgrade(&publisher));
    publisher
}

fn command(token: u64, action: &str, value: &str) -> Result<(), String> {
    let data = serde_json::json!({"token": token, "action": action, "value": value});
    nori_sys::android::call("camera", &data.to_string()).map(drop)
}

impl LiveVideoSession {
    pub(super) fn start_screen(_: LiveVideoConfig) -> Result<Self, String> {
        Err("Choose an Android camera for live capture".into())
    }

    pub(super) fn start_camera(
        device: &str,
        config: LiveVideoConfig,
        _: LiveTelemetryMap,
    ) -> Result<Self, String> {
        let mut slot = CAMERA.lock().unwrap();
        if slot.is_some() {
            return Err("Another camera is active".into());
        }
        let token = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
        let item = config.item_id;
        let (events, receiver) = mpsc::channel();
        let (preview, packets) = mpsc::sync_channel(2);
        command(token, "open", device)?;
        *slot = Some(Camera {
            token,
            item,
            device: device.into(),
            events,
            preview,
            sequence: 0,
            size: [0, 0],
            rotation: 0,
            recording: None,
        });
        let capture = live_preview::ItemCapture::start(item);
        thread::spawn(move || {
            let mut decoder = None;
            let mut last = 0;
            while let Ok(packet) = packets.recv() {
                let size = (packet.width, packet.height);
                if decoder.is_none() {
                    decoder = LiveVideoDecoder::new(LiveVideoCodec::H264, size).ok();
                }
                let Some(decoder) = &mut decoder else { break };
                if packet.sequence != last + 1 {
                    decoder.reset_sync();
                }
                last = packet.sequence;
                if let Ok(Some((w, h, rgba))) =
                    decoder.decode(&packet.data, &[], packet.keyframe, packet.pts_us)
                {
                    capture.publish_rgba((w, h), size, rgba, packet.rotation_degrees as i32);
                }
            }
            capture.finish();
        });
        Ok(Self {
            token,
            events: receiver,
        })
    }

    pub(super) fn begin_recording(&self, _: Fraction) {
        let mut slot = CAMERA.lock().unwrap();
        let Some(camera) = slot.as_mut().filter(|c| c.token == self.token) else {
            return;
        };
        let result = shrimply_path_core::recording_directory().and_then(|dir| {
            let path = dir.join(format!("video-{}.mp4", Uuid::new_v4()));
            command(self.token, "record", &path.to_string_lossy())?;
            camera.recording = Some(path);
            Ok(())
        });
        if let Err(error) = result {
            let _ = camera.events.send(LiveSessionEvent::Error(error));
        }
    }

    pub(super) fn stop_recording(&self) {
        if let Err(error) = command(self.token, "finish", "") {
            fail(self.token, error);
        }
    }

    pub(super) fn try_event(&self) -> Result<LiveSessionEvent, mpsc::TryRecvError> {
        self.events.try_recv()
    }

    pub(super) fn stop(self) {
        let mut slot = CAMERA.lock().unwrap();
        if slot.as_ref().is_some_and(|c| c.token == self.token) {
            *slot = None;
            let _ = command(self.token, "close", "");
        }
    }
}

fn fail(token: u64, error: String) {
    if let Some(camera) = CAMERA.lock().unwrap().as_mut().filter(|c| c.token == token) {
        live_state::set_camera(None);
        let _ = camera.events.send(LiveSessionEvent::Error(error));
    }
}

pub fn event(token: u64, message: &str, value: i64) {
    if let Some(error) = message.strip_prefix("error:") {
        fail(token, error.into());
        return;
    }
    let mut slot = CAMERA.lock().unwrap();
    let Some(camera) = slot.as_mut().filter(|c| c.token == token) else {
        return;
    };
    let event = match message {
        "ready" => {
            let width = (value >> 32) as u32;
            let height = (value & 0xffff_ffff) as u32;
            camera.size = [width, height];
            LiveSessionEvent::Ready { width, height }
        }
        "started" => LiveSessionEvent::RecordingStarted,
        "finished" => {
            let Some(path) = camera.recording.take() else {
                return;
            };
            let [width, height] = camera.size;
            let mut recording = FinishedVideoRecording::new(
                path,
                Time::from_fraction(value, 1_000_000),
                width,
                height,
                None,
            );
            recording.rotation_degrees = camera.rotation as i32;
            live_state::set_camera(None);
            LiveSessionEvent::Recorded(Ok(recording))
        }
        _ => return,
    };
    let _ = camera.events.send(event);
}

pub fn packet(token: u64, pts_us: u64, rotation: u32, keyframe: bool, bytes: Vec<u8>) -> bool {
    let mut slot = CAMERA.lock().unwrap();
    let Some(camera) = slot.as_mut().filter(|c| c.token == token) else {
        return false;
    };
    if !live_state::camera_enabled(camera.item, &camera.device) {
        return false;
    }
    camera.sequence += 1;
    camera.rotation = rotation;
    let [width, height] = camera.size;
    let frame = LiveFrame {
        codec: LiveVideoCodec::H264.wire_id().into(),
        keyframe,
        sequence: camera.sequence,
        pts_us,
        width,
        height,
        capture_width: width,
        capture_height: height,
        rotation_degrees: rotation,
        data: bytes.into(),
        ..Default::default()
    };
    let _ = camera.preview.try_send(frame.clone());
    let publisher = PUBLISHERS
        .lock()
        .unwrap()
        .get(&camera.item)
        .and_then(Weak::upgrade);
    if let Some(publisher) = publisher {
        return frame.data.len() > MAX_LIVE_FRAME_BYTES
            || publisher.wire.try_send(frame).is_err()
            || publisher.keyframe.swap(false, Ordering::AcqRel);
    }
    false
}
