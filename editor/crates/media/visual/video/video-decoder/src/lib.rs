#[cfg(target_os = "android")]
pub use ika_video::initialize_java_vm;
pub use ika_video::{
    DecodeControl, DecodeControls, DecodeMode, DecodeOutcome, DecodedVisual, DecoderBackend,
    HardwareDevice, LOCAL_FORWARD_DECODE_SECONDS, NextFrame, RgbFrameConverter,
    VideoDecoderSession, hw_fallback_generation,
};

pub const DEFAULT_VIDEO_DECODER_POOL_SIZE: usize = 16;
