#[cfg(not(target_arch = "wasm32"))]
use std::{fs, path::PathBuf};

use hashbrown::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use panko_core::time_from_sample_frame;
use panko_core::{Fraction, fraction_denominator, fraction_numerator};
use shrimply_audio_modifiers::AudioModifierEffect;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::Time;
use shrimply_project_document::project::{AudioItem, AudioSource};
use shrimply_resource_pipeline::fingerprint;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_rpc::waveform::MAX_BINS;
use std::sync::Arc;

use super::CHANNELS;
#[cfg(not(target_arch = "wasm32"))]
use super::streaming::OfflineAudioRenderer;

const SAMPLE_RATE: u32 = 48_000;

pub type WaveformMap = HashMap<uuid::Uuid, Option<Waveform>>;

#[derive(Clone, Debug)]
pub struct Waveform {
    pub peaks: Arc<[u8]>,
    pub max_peak: u8,
    peak_pyramid: Arc<[Vec<u8>]>,
}

pub fn chunks_per_second(fps: Fraction) -> u32 {
    const CHUNKS_PER_FRAME: i128 = 8;
    let numerator = i128::from(fraction_numerator(fps));
    let denominator = i128::from(fraction_denominator(fps)).max(1);
    ((numerator * CHUNKS_PER_FRAME + denominator / 2) / denominator)
        .clamp(1, i128::from(SAMPLE_RATE)) as u32
}

pub fn supports(item: &AudioItem) -> bool {
    matches!(&item.source, AudioSource::Generator(_))
        || item.uses_file_asset() && !item.file.as_os_str().is_empty()
}

pub fn key(item: &AudioItem, density: u32) -> String {
    let generator = match &item.source {
        AudioSource::Generator(generator) => Some(generator),
        _ => None,
    };
    let input = serde_json::to_vec(&(
        "waveform-v1",
        density,
        item.end.saturating_sub(item.start),
        item.time_offset,
        item.source_duration,
        item.playback_speed.to_string(),
        item.repeat_strategy,
        item.speed_method,
        generator,
        item.file.path(),
        item.track_id,
        &item.gain,
        &item.modifiers,
    ))
    .expect("waveform inputs must serialize");
    fingerprint::digest(&input)
}

/// Results from local caches or the configured voice server are device-specific.
pub fn is_portable(item: &AudioItem) -> bool {
    item.modifiers.iter().all(|modifier| {
        !modifier.enabled
            || !matches!(
                modifier.effect,
                AudioModifierEffect::Cache(_) | AudioModifierEffect::VoiceChange(_)
            )
    })
}

// Keep browser memory bounded by the same per-clip limit as the waveform service.
#[cfg(target_arch = "wasm32")]
const MAX_BINS: usize = 4 * 1024 * 1024;

pub fn bin_count(item: &AudioItem, density: u32) -> Result<usize, String> {
    let bins = item
        .end
        .saturating_sub(item.start)
        .as_frame_ceil(Fraction::from(density))
        .max(1);
    if bins > MAX_BINS as u64 {
        return Err("Audio clip exceeds the waveform size limit".into());
    }
    Ok(bins as usize)
}

/// Read or render the complete clip. Only complete, current results enter the cache.
#[cfg(not(target_arch = "wasm32"))]
pub fn load(
    item: &AudioItem,
    density: u32,
    cancelled: impl Fn() -> bool + Clone + Send + 'static,
) -> Result<Vec<u8>, String> {
    let bins = bin_count(item, density)?;
    let source = item
        .uses_file_asset()
        .then(|| item.file.snapshot())
        .transpose()?;
    let cache = is_portable(item).then(|| {
        let key = key(item, density);
        let key = match &source {
            Some(source) if !item.file.has_bound_reader() => {
                fingerprint::digest(format!("{key}:{}", source.cache_key()).as_bytes())
            }
            _ => key,
        };
        shrimply_path_core::project_cache_directory()
            .join("waveforms")
            .join(key)
    });
    if let Some(peaks) = cache
        .as_ref()
        .and_then(|path| fs::read(path).ok())
        .filter(|peaks| peaks.len() == bins)
    {
        if let Some(source) = source {
            source.ensure_current()?;
        }
        return Ok(peaks);
    }
    let mut clip = item.clone();
    clip.end = clip.end.saturating_sub(clip.start);
    clip.start = Time::ZERO;
    clip.transitions = Default::default();

    let mut peaks = vec![0; bins];
    let mut renderer =
        OfflineAudioRenderer::new_with_interrupt(&clip, SAMPLE_RATE, cancelled.clone())?;
    let frames = clip.end.as_sample_frame(SAMPLE_RATE);
    for start in (0..frames).step_by(SAMPLE_RATE as usize) {
        if cancelled() {
            return Err("Waveform generation canceled".into());
        }
        let length = (frames - start).min(u64::from(SAMPLE_RATE));
        let samples = renderer.render(
            &clip,
            time_from_sample_frame(start, SAMPLE_RATE),
            time_from_sample_frame(length, SAMPLE_RATE),
        )?;
        accumulate_peaks(
            &mut peaks,
            stereo_peaks(&samples),
            start,
            SAMPLE_RATE,
            density,
        );
    }
    if cancelled() {
        return Err("Waveform generation canceled".into());
    }
    if let Some(source) = source {
        source.ensure_current()?;
    }
    if let Some(path) = cache
        && let Err(error) = store_peaks(path, &peaks)
    {
        tracing::debug!(%error, "Could not cache waveform");
    }
    Ok(peaks)
}

#[cfg(not(target_arch = "wasm32"))]
fn store_peaks(path: PathBuf, peaks: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let directory = path.parent().expect("waveform cache directory");
    fs::create_dir_all(directory)?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    file.write_all(peaks)?;
    file.persist(path)?;
    Ok(())
}

use math::stereo_peaks;
pub use math::{accumulate_peaks, peak_count};

pub fn from_stereo_samples(samples: &[f32], sample_rate: u32, density: u32) -> Waveform {
    let rate = sample_rate.max(1);
    let density = density.min(rate);
    let frames = samples.len() / CHANNELS;
    let bins = peak_count(frames as u64, rate, density);
    let mut peaks = vec![0; bins];
    accumulate_peaks(&mut peaks, stereo_peaks(samples), 0, rate, density);
    Waveform::new(peaks)
}

impl Waveform {
    pub fn new(peaks: Vec<u8>) -> Self {
        Self {
            max_peak: peaks.iter().copied().max().unwrap_or(0),
            peak_pyramid: math::peak_pyramid(&peaks).into(),
            peaks: peaks.into(),
        }
    }

    /// A whole source with no time remapping uses its existing bins directly.
    pub fn unmodified(&self, item: &AudioItem, track_gain_db: f32, length: usize) -> bool {
        use shrimply_property_model::timeline_value::TimelineBase;
        item.time_offset == panko_core::Time::ZERO
            && item.playback_speed == shrimply_project_document::project::default_playback_speed()
            && self.peaks.len() == length
            && item.transitions.intro.is_none()
            && item.transitions.outro.is_none()
            && item.transitions.to_next.is_none()
            && item.gain.decibels.expression_source().is_none()
            && matches!(item.gain.decibels.base, TimelineBase::Const(gain) if gain + track_gain_db == 0.)
    }

    pub fn range(&self, left: f64, right: f64) -> f64 {
        f64::from(math::peak_in_range(
            &self.peaks,
            &self.peak_pyramid,
            left,
            right,
        ))
    }
}

mod math {
    use super::CHANNELS;
    pub fn peak_count(frames: u64, rate: u32, density: u32) -> usize {
        (frames * u64::from(density))
            .div_ceil(u64::from(rate))
            .max(1) as usize
    }

    pub fn accumulate_peaks(
        peaks: &mut [u8],
        samples: impl Iterator<Item = f32>,
        start: u64,
        rate: u32,
        density: u32,
    ) {
        for (index, amplitude) in samples.enumerate() {
            let bin = ((start + index as u64) * u64::from(density) / u64::from(rate)) as usize;
            let peak = amplitude.clamp(0.0, 1.0);
            peaks[bin] = peaks[bin].max((peak * f32::from(u8::MAX)).round() as u8);
        }
    }

    pub(super) fn stereo_peaks(samples: &[f32]) -> impl Iterator<Item = f32> {
        samples
            .as_chunks::<CHANNELS>()
            .0
            .iter()
            .map(|[l, r]| l.abs().max(r.abs()))
    }

    pub(super) fn peak_in_range(peaks: &[u8], pyramid: &[Vec<u8>], left: f64, right: f64) -> u8 {
        let last = peaks.len().saturating_sub(1);
        let mut first = (left.floor() as usize).min(last);
        let end = (right.ceil() as usize).min(last) + usize::from(!peaks.is_empty());
        let mut peak = 0;
        while first < end {
            let remaining_level = (end - first).ilog2();
            let level = remaining_level.min(first.trailing_zeros()) as usize;
            let value = if level == 0 {
                peaks[first]
            } else {
                pyramid[level - 1][first >> level]
            };
            peak = peak.max(value);
            first += 1 << level;
        }
        peak
    }

    pub(super) fn peak_pyramid(peaks: &[u8]) -> Vec<Vec<u8>> {
        let mut pyramid = Vec::new();
        let mut previous = peaks;
        while previous.len() > 1 {
            let level = previous
                .chunks(2)
                .map(|pair| pair[0].max(pair.get(1).copied().unwrap_or(0)))
                .collect::<Vec<_>>();
            pyramid.push(level);
            previous = pyramid.last().expect("waveform peak pyramid level");
        }
        pyramid
    }
}
