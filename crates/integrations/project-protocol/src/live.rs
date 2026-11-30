//! Protocol types and binary framing for stateful SFU live streaming and mesh device discovery.
use serde::{Deserialize, Serialize};
pub use shrimply_project_types::LiveMediaKind as LiveStreamKind;
use shrimply_project_types::{LiveDeviceDescriptor, LiveVideoCodec};
use std::io::{self, Read};
use uuid::Uuid;

pub const LIVE_STREAM_CONTENT_TYPE: &str = "application/vnd.shrimply.live-stream";
pub const LIVE_FRAME_HEADER_BYTES: usize = 30;
pub const LIVE_FLAG_KEYFRAME: u8 = 1 << 0;
pub const LIVE_FLAG_AUDIO: u8 = 1 << 1;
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

impl LiveWireFrame {
    pub fn encode(&self) -> Vec<u8> {
        let len = u32::try_from(self.payload.len()).expect("live frame exceeds u32");
        let mut out = Vec::with_capacity(LIVE_FRAME_HEADER_BYTES + self.payload.len());
        out.extend_from_slice(&len.to_be_bytes());
        out.push(self.codec.map_or(0, LiveVideoCodec::wire_id));
        let mut flags = 0_u8;
        if self.keyframe {
            flags |= LIVE_FLAG_KEYFRAME;
        }
        if self.is_audio {
            flags |= LIVE_FLAG_AUDIO;
        }
        out.push(flags);
        out.extend_from_slice(&self.seq.to_be_bytes());
        out.extend_from_slice(&self.pts_us.to_be_bytes());
        out.extend_from_slice(&self.width.to_be_bytes());
        out.extend_from_slice(&self.height.to_be_bytes());
        out.extend_from_slice(&self.peak_db.to_be_bytes());
        out.extend_from_slice(&self.payload);
        out
    }

    pub fn decode_header(header: &[u8; LIVE_FRAME_HEADER_BYTES]) -> io::Result<(usize, Self)> {
        let len = u32::from_be_bytes(header[0..4].try_into().unwrap()) as usize;
        if len > MAX_LIVE_FRAME_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "live wire frame exceeds maximum size",
            ));
        }
        let codec = LiveVideoCodec::from_wire_id(header[4]);
        let flags = header[5];
        let seq = u64::from_be_bytes(header[6..14].try_into().unwrap());
        let pts_us = u64::from_be_bytes(header[14..22].try_into().unwrap());
        let width = u16::from_be_bytes(header[22..24].try_into().unwrap());
        let height = u16::from_be_bytes(header[24..26].try_into().unwrap());
        let peak_db = f32::from_be_bytes(header[26..30].try_into().unwrap());
        Ok((
            len,
            Self {
                codec,
                keyframe: (flags & LIVE_FLAG_KEYFRAME) != 0,
                is_audio: (flags & LIVE_FLAG_AUDIO) != 0,
                seq,
                pts_us,
                width,
                height,
                peak_db,
                payload: Vec::new(),
            },
        ))
    }

    pub fn read_from(reader: &mut impl Read) -> io::Result<Option<Self>> {
        let mut header = [0_u8; LIVE_FRAME_HEADER_BYTES];
        match reader.read_exact(&mut header) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(error) => return Err(error),
        }
        let (len, mut frame) = Self::decode_header(&header)?;
        frame.payload = vec![0_u8; len];
        reader.read_exact(&mut frame.payload)?;
        Ok(Some(frame))
    }
}
