use crate::{LiveControlState, LiveWireFrame, MAX_LIVE_FRAME_BYTES};
use shrimply_project_types::LiveVideoCodec;
use shrimply_rpc::project;

pub const MAX_DOCUMENT_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_RPC_BYTES: usize = MAX_DOCUMENT_BYTES + 1024 * 1024;
pub const TRANSFER_CHUNK_BYTES: usize = 1024 * 1024;
pub const REVISION_METADATA: &str = "shrimply-revision";

impl From<LiveControlState> for project::Control {
    fn from(state: LiveControlState) -> Self {
        Self {
            streaming_needed: state.streaming_needed,
            keyframe_epoch: state.keyframe_epoch,
            pick_screen_epoch: state.pick_screen_epoch,
            session: state.session,
        }
    }
}

impl From<project::Control> for LiveControlState {
    fn from(state: project::Control) -> Self {
        Self {
            streaming_needed: state.streaming_needed,
            keyframe_epoch: state.keyframe_epoch,
            pick_screen_epoch: state.pick_screen_epoch,
            session: state.session,
        }
    }
}

impl From<LiveWireFrame> for project::LiveFrame {
    fn from(frame: LiveWireFrame) -> Self {
        Self {
            codec: frame.codec.map_or(0, |codec| u32::from(codec.wire_id())),
            keyframe: frame.keyframe,
            audio: frame.is_audio,
            sequence: frame.seq,
            pts_us: frame.pts_us,
            width: frame.width.into(),
            height: frame.height.into(),
            peak_db: frame.peak_db,
            data: frame.payload.into(),
        }
    }
}

impl TryFrom<project::LiveFrame> for LiveWireFrame {
    type Error = &'static str;

    fn try_from(frame: project::LiveFrame) -> Result<Self, Self::Error> {
        validate_live_frame(&frame)?;
        Ok(Self {
            codec: LiveVideoCodec::from_wire_id(frame.codec as u8),
            keyframe: frame.keyframe,
            is_audio: frame.audio,
            seq: frame.sequence,
            pts_us: frame.pts_us,
            width: frame.width as u16,
            height: frame.height as u16,
            peak_db: frame.peak_db,
            payload: frame.data.into(),
        })
    }
}

pub fn validate_live_frame(frame: &project::LiveFrame) -> Result<(), &'static str> {
    if frame.codec != 0
        && u8::try_from(frame.codec)
            .ok()
            .and_then(LiveVideoCodec::from_wire_id)
            .is_none()
    {
        return Err("invalid live video codec");
    }
    if u16::try_from(frame.width).is_err() || u16::try_from(frame.height).is_err() {
        return Err("invalid live video dimensions");
    }
    if frame.data.len() > MAX_LIVE_FRAME_BYTES {
        return Err("live frame exceeds the maximum size");
    }
    Ok(())
}
