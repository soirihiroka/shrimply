use panko_media as math;
pub use shrimply_project_document::project;

pub mod beat;
mod beat_cache;
mod beat_math;
mod effects;
pub mod modifier_cache;
mod opus_cache;
pub mod pneuma;
pub mod spectrogram;
pub mod streaming;
pub mod waveform;

const CHANNELS: usize = 2;

#[cfg(feature = "devices")]
mod device;
#[cfg(feature = "devices")]
mod host;
#[cfg(feature = "devices")]
mod output;
#[cfg(feature = "devices")]
pub mod recording;
#[cfg(feature = "devices")]
mod runtime;
#[cfg(feature = "devices")]
mod worker;

#[cfg(all(feature = "devices", target_os = "android"))]
pub use device::initialize_android_context;
#[cfg(feature = "devices")]
pub use device::{AudioLevels, AudioPlayer, SharedAudioLevels};
