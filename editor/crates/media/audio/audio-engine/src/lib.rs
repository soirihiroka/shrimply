#[cfg(not(target_arch = "wasm32"))]
use panko_media as math;
pub use shrimply_project_document::project;

#[cfg(not(target_arch = "wasm32"))]
pub mod beat;
#[cfg(not(target_arch = "wasm32"))]
mod beat_cache;
#[cfg(not(target_arch = "wasm32"))]
mod beat_math;
#[cfg(not(target_arch = "wasm32"))]
mod effects;
#[cfg(not(target_arch = "wasm32"))]
pub mod modifier_cache;
#[cfg(not(target_arch = "wasm32"))]
mod opus_cache;
#[cfg(not(target_arch = "wasm32"))]
pub mod pneuma;
#[cfg(not(target_arch = "wasm32"))]
pub mod spectrogram;
#[cfg(not(target_arch = "wasm32"))]
pub mod streaming;
pub mod waveform;

const CHANNELS: usize = 2;

#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
mod device;
#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
mod host;
#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
mod output;
#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
pub mod recording;
#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
pub use recording::GeneratedOpus as GeneratedAudio;
#[cfg(target_arch = "wasm32")]
mod generated;
#[cfg(target_arch = "wasm32")]
pub use generated::GeneratedAudio;
#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
mod runtime;
#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
mod worker;

#[cfg(all(feature = "devices", target_os = "android"))]
pub use device::initialize_android_context;
#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
pub use device::{AudioLevels, AudioPlayer, SharedAudioLevels};
