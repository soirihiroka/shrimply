#[cfg(feature = "shaders")]
pub mod effects;
pub mod math;
pub const PREVIEW_FRAMES_IN_FLIGHT: usize = 2;
extern crate self as shrimply_render_core;

pub use panko::{Color, ColorCorrectionParams, LayerBlendMode};

#[repr(u8)]
#[derive(
    Clone, Copy, Debug, Default, Eq, Hash, PartialEq, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "snake_case")]
pub enum VideoSampleMethod {
    #[default]
    Bicubic = 2,
    Nearest = 0,
    Bilinear = 1,
    Mitchell = 3,
    Lanczos2 = 4,
    Fsr1Easu = 5,
    NvidiaImageScaling = 6,
    Anime4k = 7,
    Anime4kSrgan = 8,
    Xbrz = 9,
    Lanczos3 = 10,
}

#[cfg(feature = "shaders")]
include!(concat!(env!("OUT_DIR"), "/abi.rs"));
#[cfg(feature = "shaders")]
include!(concat!(env!("OUT_DIR"), "/background.rs"));

#[cfg(all(feature = "cuda", target_os = "linux"))]
unsafe impl shrimply_gpu_cuda::DeviceCopy for VideoSampleMethod {}

#[cfg(all(feature = "cuda", windows))]
unsafe impl shrimply_gpu_cuda::DeviceCopy for ConvolutionTerm {}
#[cfg(feature = "webgpu")]
pub use ika_compositing as webgpu;
