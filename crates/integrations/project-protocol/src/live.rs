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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peak_db: Option<f32>,
    #[serde(default)]
    pub subscriber_count: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct LiveControlState {
    pub streaming_needed: bool,
    pub keyframe_epoch: u64,
    pub pick_screen_epoch: u64,
    pub session: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveRecordingSessionState {
    pub active: bool,
    pub epoch: u64,
    pub initiator_host_id: String,
    pub start_frame: i64,
    pub end_frame: i64,
}

#[derive(Clone, Debug)]
pub struct LiveWireFrame {
    pub codec: Option<LiveVideoCodec>,
    pub keyframe: bool,
    pub is_audio: bool,
    pub seq: u64,
    pub pts_us: u64,
    pub width: u16,
    pub height: u16,
    pub peak_db: f32,
    pub payload: Vec<u8>,
}
