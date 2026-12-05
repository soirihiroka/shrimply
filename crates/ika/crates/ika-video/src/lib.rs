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
pub use backend::{DecoderBackend, HardwareDevice};
#[cfg(not(target_arch = "wasm32"))]
mod math;
#[cfg(not(target_arch = "wasm32"))]
mod rgb;
#[cfg(not(target_arch = "wasm32"))]
pub use rgb::RgbFrameConverter;
#[cfg(not(target_arch = "wasm32"))]
mod session;
#[cfg(not(target_arch = "wasm32"))]
pub use session::{
    DecodeControl, DecodeControls, DecodeMode, DecodeOutcome, DecodedVisual, NextFrame,
    VideoDecoderSession,
};

#[cfg(feature = "cuda")]
mod cuda;
#[cfg(feature = "cuda")]
#[doc(hidden)]
pub mod lifecycle;
#[cfg(feature = "cuda")]
mod scrub;
#[cfg(feature = "cuda")]
pub use scrub::{
    ExactScrubBackend, MAX_SCRUB_CACHE_BYTES, ScrubTelemetry, exact_scrub_backend,
    exact_scrub_budget_bytes, exact_scrub_enabled, reset_scrub_telemetry, scrub_telemetry,
};

#[cfg(not(target_arch = "wasm32"))]
const LOCAL_FORWARD_DECODE_SECONDS: i64 = 1;
#[cfg(not(target_arch = "wasm32"))]
const MAX_NONADVANCING_FRAMES: usize = 32;
#[cfg(feature = "cuda")]
const DECODER_FREE_MEMORY_RESERVE_DIVISOR: usize = 16;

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
pub use browser::{BrowserDecoder, BrowserFrame, BrowserSample, Source, configure_worker};
