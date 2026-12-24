//! Timeline-driven video sampling. A presentation request never runs a codec
//! on the calling thread.
use panko_core::Time;

const FRAME_PIXEL_BUDGET: u64 = 32 * 1024 * 1024;

fn reserve_frame(used: &mut u64, metadata: Metadata) -> Result<(), String> {
    let [width, height] = metadata.coded_size.map(u64::from);
    let total = used.saturating_add(width * height);
    if total > FRAME_PIXEL_BUDGET {
        return Err("visible video frames exceed Ika's decoded pixel budget".into());
    }
    *used = total;
    Ok(())
}

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::initialize_java_vm;
#[cfg(not(target_arch = "wasm32"))]
mod backend;
#[cfg(not(target_arch = "wasm32"))]
mod braw;
#[cfg(not(target_arch = "wasm32"))]
pub use backend::{DecoderBackend, HardwareDevice};
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_video_codec::{RgbFrameConverter, VideoEncoder, open_video_encoder};
#[cfg(any(target_os = "linux", windows))]
pub mod cuda;
#[cfg(not(target_arch = "wasm32"))]
mod math;
#[cfg(not(target_arch = "wasm32"))]
mod session;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod vendor;
#[cfg(target_os = "linux")]
mod vendor_cuda;
#[cfg(not(target_arch = "wasm32"))]
pub use session::{
    DecodeControl, DecodeControls, DecodeMode, DecodeOutcome, DecodedVisual, NextFrame,
    VideoDecoderSession, braw_uses_sdk_sidecar, hw_fallback_generation,
};

pub const LOCAL_FORWARD_DECODE_SECONDS: i64 = 1;
#[cfg(not(target_arch = "wasm32"))]
const MAX_NONADVANCING_FRAMES: usize = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Scrub,
    Playback,
    Export,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Metadata {
    pub coded_size: [u32; 2],
    pub rotation: i32,
    pub duration: Time,
}

impl Metadata {
    pub fn display_size(self) -> [u32; 2] {
        let [width, height] = self.coded_size;
        if self.rotation.rem_euclid(180) == 90 {
            [height, width]
        } else {
            [width, height]
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
pub use native::{Decoder, Sample, Source, Wake};
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_visual_frame::VideoFrame;

#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(target_arch = "wasm32")]
pub use browser::{
    BrowserDecoder, BrowserFrame, BrowserSample, BrowserVideo, Source, WORKER_LANES, Wake,
    configure_worker, set_decoder_limit,
};
