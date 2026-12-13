#[cfg(not(target_arch = "wasm32"))]
use panko_media as math;
pub use shrimply_project_document::project;

#[cfg(not(target_arch = "wasm32"))]
pub mod beat;
#[cfg(not(target_arch = "wasm32"))]
mod beat_math;
#[cfg(not(target_arch = "wasm32"))]
mod codec;
#[cfg(not(target_arch = "wasm32"))]
mod effects;
#[cfg(not(target_arch = "wasm32"))]
pub mod modifier_cache;
#[cfg(not(target_arch = "wasm32"))]
pub mod pneuma;
pub mod spectrogram;
#[cfg(not(target_arch = "wasm32"))]
pub mod streaming;
pub mod waveform;

const CHANNELS: usize = 2;

/// Keep each FFmpeg tempo stage within the pitch-preserving 0.5–2× range.
pub fn atempo_spec(playback_speed: panko_core::Fraction) -> String {
    use std::fmt::Write;
    let mut speed = project::fraction_as_f64(project::playback_speed_or_default(playback_speed))
        .max(f64::EPSILON);
    let mut spec = String::new();
    while speed > 2.0 {
        spec.push_str("atempo=2,");
        speed *= 0.5;
    }
    while speed < 0.5 {
        spec.push_str("atempo=0.5,");
        speed *= 2.0;
    }
    let _ = write!(spec, "atempo={speed:.6}");
    spec
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_json_hash(
    hasher: &mut impl std::hash::Hasher,
    value: &impl serde::Serialize,
) {
    struct HashWriter<'a, H>(&'a mut H);
    impl<H: std::hash::Hasher> std::io::Write for HashWriter<'_, H> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.write(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    serde_json::to_writer(HashWriter(hasher), value).expect("audio settings must serialize");
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn json_hash(value: &impl serde::Serialize) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    write_json_hash(&mut hasher, value);
    std::hash::Hasher::finish(&hasher)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "missing parent directory",
        )
    })?;
    std::fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    file.persist(path)?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn project_audio_items(
    project: &project::Project,
) -> impl Iterator<Item = &project::AudioItem> {
    project
        .audio_tracks
        .iter()
        .chain(
            project
                .folded_sequences
                .iter()
                .flat_map(|sequence| &sequence.audio_tracks),
        )
        .flat_map(|track| &track.items)
}

#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
#[derive(Default)]
pub(crate) struct AtomicF32(std::sync::atomic::AtomicU32);

#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
impl AtomicF32 {
    pub(crate) fn new(value: f32) -> Self {
        Self(std::sync::atomic::AtomicU32::new(value.to_bits()))
    }

    pub(crate) fn load(&self, ordering: std::sync::atomic::Ordering) -> f32 {
        f32::from_bits(self.0.load(ordering))
    }

    pub(crate) fn store(&self, value: f32, ordering: std::sync::atomic::Ordering) {
        self.0.store(value.to_bits(), ordering);
    }

    pub(crate) fn swap(&self, value: f32, ordering: std::sync::atomic::Ordering) -> f32 {
        f32::from_bits(self.0.swap(value.to_bits(), ordering))
    }

    pub(crate) fn fetch_max_nonneg(&self, value: f32, ordering: std::sync::atomic::Ordering) {
        self.0.fetch_max(value.to_bits(), ordering);
    }
}

#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
pub(crate) fn frames_for_ms(sample_rate: u32, milliseconds: u64) -> usize {
    (u64::from(sample_rate) * milliseconds / 1_000) as usize
}

#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
mod device;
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
mod worker;

#[cfg(all(feature = "devices", target_os = "android"))]
pub use device::initialize_android_context;
#[cfg(all(feature = "devices", not(target_arch = "wasm32")))]
pub use device::{AudioLevels, AudioPlayer, SharedAudioLevels};
