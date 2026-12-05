#[cfg(feature = "shaders")]
pub mod effects;
pub mod math;
pub const PREVIEW_FRAMES_IN_FLIGHT: usize = 2;

pub use panko::{Color, ColorCorrectionParams, LayerBlendMode};

pub use ika_compositing::VideoSampleMethod;
#[cfg(feature = "shaders")]
pub use ika_compositing::native::*;
#[cfg(feature = "shaders")]
include!(concat!(env!("OUT_DIR"), "/background.rs"));
#[cfg(feature = "webgpu")]
pub use ika_compositing as webgpu;
