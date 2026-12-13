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
pub mod spectrogram;
#[cfg(not(target_arch = "wasm32"))]
pub mod streaming;
pub mod waveform;

const CHANNELS: usize = 2;

/// Keep each FFmpeg tempo stage within the pitch-preserving 0.5–2× range.
pub fn atempo_spec(playback_speed: panko_core::Fraction) -> String {
    let mut speed = project::fraction_as_f64(project::playback_speed_or_default(playback_speed))
        .max(f64::EPSILON);
    let mut parts = Vec::new();
    while speed > 2.0 {
        parts.push("atempo=2".to_string());
        speed /= 2.0;
    }
    while speed < 0.5 {
        parts.push("atempo=0.5".to_string());
        speed /= 0.5;
    }
    parts.push(format!("atempo={speed:.6}"));
    parts.join(",")
}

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
