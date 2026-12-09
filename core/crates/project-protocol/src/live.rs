//! Protocol types for stateful SFU live streaming and mesh device discovery.
use serde::{Deserialize, Serialize};
pub use shrimply_project_types::LiveMediaKind as LiveStreamKind;
use shrimply_project_types::{LiveDeviceDescriptor, LiveVideoCodec};
use uuid::Uuid;

pub const MAX_LIVE_FRAME_BYTES: usize = 2 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshHostDevices {
    pub host_id: String,
    pub host_name: String,
    #[serde(default)]
    pub supports_recording_finalization: bool,
    #[serde(default)]
    pub supports_manual_recording: bool,
    #[serde(default)]
    pub devices: Vec<LiveDeviceDescriptor>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiveSessionSummary {
    pub item_id: Uuid,
    pub host_id: String,
    pub host_name: String,
    pub kind: LiveStreamKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codec: Option<LiveVideoCodec>,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub capture_width: u32,
    #[serde(default)]
    pub capture_height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak_db: Option<f32>,
    #[serde(default)]
    pub subscriber_count: u32,
}

impl LiveSessionSummary {
    pub fn capture_size(&self) -> Option<[u32; 2]> {
        (self.capture_width > 0 && self.capture_height > 0)
            .then_some([self.capture_width, self.capture_height])
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveRecordingClip {
    pub item_id: Uuid,
    pub sequence_path: Vec<Uuid>,
    pub source_host_id: String,
    pub source_device_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivePlaybackClaim {
    pub item_id: Uuid,
    pub sequence_path: Vec<Uuid>,
    pub frame: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LivePlaybackOwner {
    pub participant: Uuid,
    pub clip: LivePlaybackClaim,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveRecordingSessionState {
    pub recording_id: Uuid,
    pub start_frame: i64,
    pub end_frame: i64,
    pub clip: LiveRecordingClip,
    #[serde(default)]
    pub manual: bool,
    #[serde(default)]
    pub stopping: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum LiveRecordingRequest {
    Start(LiveRecordingSessionState),
    Stop(Uuid),
    Finish(Uuid),
}
