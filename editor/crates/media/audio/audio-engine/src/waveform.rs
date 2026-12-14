#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use hashbrown::HashMap;
use panko_core::{Fraction, fraction_denominator, fraction_numerator};
use shrimply_audio_modifiers::AudioModifierEffect;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::Time;
use shrimply_project_document::project::{AudioItem, AudioSource};
use shrimply_resource_pipeline::fingerprint;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_rpc::waveform::MAX_BINS;

use super::CHANNELS;
#[cfg(not(target_arch = "wasm32"))]
use super::streaming::OfflineAudioRenderer;

const SAMPLE_RATE: u32 = 48_000;

pub type WaveformMap = HashMap<uuid::Uuid, Option<Waveform>>;

type GpuPyramid = (Arc<str>, Arc<[f32]>);
static NEXT_WAVEFORM_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug)]
pub struct Waveform {
    id: u64,
    pub peaks: Arc<[u8]>,
    pub max_peak: u8,
    peak_pyramid: Arc<[Vec<u8>]>,
    gpu_pyramid: Arc<OnceLock<GpuPyramid>>,
}

pub fn chunks_per_second(fps: Fraction) -> u32 {
    const CHUNKS_PER_FRAME: i128 = 8;
    let num = i128::from(fraction_numerator(fps));
    let den = i128::from(fraction_denominator(fps)).max(1);
    ((num * CHUNKS_PER_FRAME + den / 2) / den).clamp(1, i128::from(SAMPLE_RATE)) as u32
}

pub fn supports(item: &AudioItem) -> bool {
    matches!(&item.source, AudioSource::Generator(_))
        || item.uses_file_asset() && !item.file.as_os_str().is_empty()
}

pub fn key(item: &AudioItem, density: u32) -> String {
    let generator = match &item.source {
        AudioSource::Generator(g) => Some(g),
        _ => None,
    };
    let mut writer = fingerprint::Writer::default();
    serde_json::to_writer(
        &mut writer,
        &(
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
        ),
    )
    .expect("waveform inputs must serialize");
    writer.finish()
}

/// Results from local caches or the configured voice server are device-specific.
pub fn is_portable(item: &AudioItem) -> bool {
    item.modifiers.iter().all(|m| {
        !m.enabled
            || !matches!(
                m.effect,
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
        let base = key(item, density);
        let key = match &source {
            Some(s) if !item.file.has_bound_reader() => {
                fingerprint::digest(format!("{base}:{}", s.cache_key()).as_bytes())
            }
            _ => base,
        };
        shrimply_path_core::project_cache_directory()
            .join("waveforms")
            .join(key)
    });
    if let Some(peaks) = cache
        .as_ref()
        .and_then(|p| fs::read(p).ok())
        .filter(|p| p.len() == bins)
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
        let length = (frames - start).min(u64::from(SAMPLE_RATE)) as usize;
        let samples = renderer.render_frames(&clip, start, length)?;
        accumulate_peaks(
            &mut peaks,
            stereo_peaks(samples),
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
        && let Err(error) = crate::write_atomic(&path, &peaks)
    {
        tracing::debug!(%error, "Could not cache waveform");
    }
    Ok(peaks)
}

pub fn from_stereo_samples(samples: &[f32], sample_rate: u32, density: u32) -> Waveform {
    let rate = sample_rate.max(1);
    let density = density.min(rate);
    let mut peaks = vec![0; peak_count((samples.len() / CHANNELS) as u64, rate, density)];
    accumulate_peaks(&mut peaks, stereo_peaks(samples), 0, rate, density);
    Waveform::new(peaks)
}

impl Waveform {
    pub fn new(peaks: Vec<u8>) -> Self {
        Self {
            id: NEXT_WAVEFORM_ID.fetch_add(1, Ordering::Relaxed),
            max_peak: peaks.iter().copied().max().unwrap_or(0),
            peak_pyramid: peak_pyramid(&peaks).into(),
            peaks: peaks.into(),
            gpu_pyramid: Arc::new(OnceLock::new()),
        }
    }

    /// Flattened 1D max-mip pyramid normalized to `0.0..=1.0` for the GPU waveform shader.
    pub fn gpu_pyramid(&self) -> (&Arc<str>, &Arc<[f32]>) {
        let (key, samples) = self.gpu_pyramid.get_or_init(|| {
            let total = self.peaks.len() + self.peak_pyramid.iter().map(Vec::len).sum::<usize>();
            let inv = 1.0 / f32::from(u8::MAX);
            let mut flat = Vec::with_capacity(total);
            flat.extend(self.peaks.iter().map(|&p| f32::from(p) * inv));
            for level in self.peak_pyramid.iter() {
                flat.extend(level.iter().map(|&p| f32::from(p) * inv));
            }
            (format!("wave:{}", self.id).into(), flat.into())
        });
        (key, samples)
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
            && matches!(item.gain.decibels.base, TimelineBase::Const(g) if g + track_gain_db == 0.0)
    }

    pub fn range(&self, left: f64, right: f64) -> f64 {
        f64::from(peak_in_range(&self.peaks, &self.peak_pyramid, left, right))
    }
}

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
    let flush = |peaks: &mut [u8], bin: usize, amp: f32| {
        peaks[bin] = peaks[bin].max((amp.clamp(0.0, 1.0) * f32::from(u8::MAX)).round() as u8);
    };
    let mut current: Option<(usize, f32)> = None;
    for (i, amp) in samples.enumerate() {
        let bin = ((start + i as u64) * u64::from(density) / u64::from(rate)) as usize;
        match &mut current {
            Some((cur_bin, cur_amp)) if *cur_bin == bin => *cur_amp = cur_amp.max(amp),
            Some((prev_bin, prev_amp)) => {
                flush(peaks, *prev_bin, *prev_amp);
                current = Some((bin, 0.0_f32.max(amp)));
            }
            None => current = Some((bin, 0.0_f32.max(amp))),
        }
    }
    if let Some((bin, amp)) = current {
        flush(peaks, bin, amp);
    }
}

fn stereo_peaks(samples: &[f32]) -> impl Iterator<Item = f32> {
    samples
        .as_chunks::<CHANNELS>()
        .0
        .iter()
        .map(|[l, r]| l.abs().max(r.abs()))
}

fn peak_in_range(peaks: &[u8], pyramid: &[Vec<u8>], left: f64, right: f64) -> u8 {
    let last = peaks.len().saturating_sub(1);
    let mut first = (left.floor() as usize).min(last);
    let end = (right.ceil() as usize).min(last) + usize::from(!peaks.is_empty());
    let mut peak = 0;
    while first < end {
        let level = (end - first).ilog2().min(first.trailing_zeros()) as usize;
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

fn peak_pyramid(peaks: &[u8]) -> Vec<Vec<u8>> {
    let mut pyramid = Vec::with_capacity(peaks.len().checked_ilog2().unwrap_or(0) as usize);
    let mut prev = peaks;
    while prev.len() > 1 {
        let level: Vec<u8> = prev
            .chunks(2)
            .map(|pair| pair[0].max(pair.get(1).copied().unwrap_or(0)))
            .collect();
        pyramid.push(level);
        prev = pyramid.last().expect("waveform peak pyramid level");
    }
    pyramid
}
