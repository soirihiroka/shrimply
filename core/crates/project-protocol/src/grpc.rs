use crate::{LiveFrame, MAX_LIVE_FRAME_BYTES};
use shrimply_project_types::LiveVideoCodec;

pub const MAX_DOCUMENT_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_RPC_BYTES: usize = MAX_DOCUMENT_BYTES + 1024 * 1024;
pub const TRANSFER_CHUNK_BYTES: usize = 1024 * 1024;
// The adaptive window starts smaller than a typical encoded frame.
pub const STREAM_WINDOW_BYTES: u32 = 2 * MAX_LIVE_FRAME_BYTES as u32;
pub const CONNECTION_WINDOW_BYTES: u32 = 2 * STREAM_WINDOW_BYTES;
pub const REVISION_METADATA: &str = "shrimply-revision";

pub fn live_frame_payload_bytes(frame: &LiveFrame) -> usize {
    frame.data.len().saturating_add(frame.alpha_zlib.len())
}

pub fn validate_live_frame(frame: &LiveFrame) -> Result<Option<LiveVideoCodec>, &'static str> {
    let codec = match frame.codec {
        0 => None,
        id => Some(
            u8::try_from(id)
                .ok()
                .and_then(LiveVideoCodec::from_wire_id)
                .ok_or("invalid live video codec")?,
        ),
    };
    if [
        frame.width,
        frame.height,
        frame.capture_width,
        frame.capture_height,
    ]
    .into_iter()
    .any(|dimension| u16::try_from(dimension).is_err())
    {
        return Err("invalid live video dimensions");
    }
    if !matches!(frame.rotation_degrees, 0 | 90 | 180 | 270) {
        return Err("invalid live video rotation");
    }
    if live_frame_payload_bytes(frame) > MAX_LIVE_FRAME_BYTES {
        return Err("live frame exceeds the maximum size");
    }
    if !frame.alpha_zlib.is_empty()
        && (frame.audio
            || codec.is_none()
            || frame.width == 0
            || frame.height == 0
            || frame.data.is_empty())
    {
        return Err("live alpha requires an encoded video frame");
    }
    Ok(codec)
}
