#[cfg(not(target_arch = "wasm32"))]
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use hashbrown::HashMap;
use panko_core::{Fraction, fraction_denominator, fraction_numerator};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_audio_modifiers::AudioModifierEffect;
use shrimply_project_document::project::{AudioItem, AudioSource, AudioTrack, Project, Time};
#[cfg(not(target_arch = "wasm32"))]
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
    matches!(item.source, AudioSource::FoldedSequence(_)) || supports_source(item)
}

pub(crate) fn supports_source(item: &AudioItem) -> bool {
    matches!(&item.source, AudioSource::Generator(_))
        || item.uses_file_asset() && !item.file.as_os_str().is_empty()
}

// Waveforms use clip-local time. The timeline draws the outer fades itself.
fn local_clip(item: &AudioItem) -> AudioItem {
    let mut clip = item.clone();
    clip.end = clip.end.saturating_sub(clip.start);
    clip.start = Time::ZERO;
    clip.enabled = true;
    clip.transitions = Default::default();
    clip
}

pub fn sequence_project(project: &Project, item: &AudioItem) -> Project {
    let mut mix = super::mixer::audio_snapshot(project);
    mix.audio_tracks = vec![AudioTrack {
        items: vec![local_clip(item)].into(),
        ..Default::default()
    }];
    mix.prune_folded_sequences();
    mix
}

#[cfg(not(target_arch = "wasm32"))]
pub struct Clip {
    item: AudioItem,
    density: u32,
    sequence: Option<Box<Project>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Clip {
    pub fn new(project: &Project, item: &AudioItem) -> Self {
        Self {
            item: item.clone(),
            density: chunks_per_second(project.fps),
            sequence: matches!(item.source, AudioSource::FoldedSequence(_))
                .then(|| Box::new(sequence_project(project, item))),
        }
    }

    fn inputs(&self) -> impl Iterator<Item = &AudioItem> {
        std::iter::once(&self.item).chain(self.sequence.iter().flat_map(|mix| {
            mix.folded_sequences
                .iter()
                .flat_map(|s| &s.audio_tracks)
                .filter(|t| t.enabled)
                .flat_map(|t| &t.items)
                .filter(|i| i.enabled)
        }))
    }

    pub fn files(&self) -> impl Iterator<Item = &AudioItem> {
        self.inputs()
            .filter(|item| item.uses_file_asset() && !item.file.as_os_str().is_empty())
    }

    pub fn bin_count(&self) -> Result<usize, String> {
        bin_count(&self.item, self.density)
    }

    pub fn key(&self) -> String {
        let item = &self.item;
        let density = self.density;
        let generator = match &item.source {
            AudioSource::Generator(g) => Some(g),
            _ => None,
        };
        let mut writer = fingerprint::Writer::default();
        serde_json::to_writer(
            &mut writer,
            &(
                "waveform-v2",
                density,
                item.end.saturating_sub(item.start),
                item.time_offset,
                item.source_duration,
                &item.playback_speed,
                item.repeat_strategy,
                item.speed_method,
                generator,
                item.file.path(),
                item.track_id,
                &item.modifiers,
            ),
        )
        .expect("waveform inputs must serialize");
        if let Some(mix) = &self.sequence
            && let AudioSource::FoldedSequence(reference) = item.source
        {
            serde_json::to_writer(&mut writer, &(reference.sequence_id, &mix.folded_sequences))
                .expect("sequence audio must serialize");
            // Serialized project paths may stay the same when media is replaced.
            for input in self.files() {
                serde_json::to_writer(&mut writer, input.file.path())
                    .expect("sequence source path must serialize");
            }
        }
        writer.finish()
    }

    /// Download remote sources once so rendering reads whole local files instead of
    /// waiting on blocks that can evict each other from the bounded block cache.
    pub async fn stage_remote(
        &mut self,
        cancelled: impl Fn() -> bool,
    ) -> Result<Vec<Arc<tempfile::NamedTempFile>>, String> {
        let mut copies = HashMap::new();
        let items = std::iter::once(&mut self.item).chain(
            self.sequence
                .iter_mut()
                .flat_map(|mix| mix.audio_items_mut()),
        );
        for item in items.filter(|item| item.file.remote()) {
            let snapshot = item.file.snapshot()?;
            let length = snapshot.len();
            let temp = match copies.entry(snapshot) {
                hashbrown::hash_map::Entry::Occupied(entry) => Arc::clone(entry.get()),
                hashbrown::hash_map::Entry::Vacant(entry) => {
                    let (temp, _) = entry
                        .key()
                        .stage_copy_async(tempfile::NamedTempFile::new, &cancelled)
                        .await?;
                    Arc::clone(entry.insert(Arc::new(temp)))
                }
            };
            let reader = Arc::clone(&temp);
            item.file
                .bind_reader(length, move || Ok(Box::new(reader.reopen()?)));
        }
        Ok(copies.into_values().collect())
    }

    /// Results from local caches or the configured voice server are device-specific.
    pub fn is_portable(&self) -> bool {
        self.inputs().flat_map(|i| i.modifiers.iter()).all(|m| {
            !m.enabled
                || !matches!(
                    m.effect,
                    AudioModifierEffect::Cache(_) | AudioModifierEffect::VoiceChange(_)
                )
        })
    }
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

#[cfg(not(target_arch = "wasm32"))]
impl Clip {
    fn sources(&self) -> Result<Vec<shrimply_asset::AssetSnapshot>, String> {
        self.files().map(|item| item.file.snapshot()).collect()
    }

    fn cache_path(&self, sources: &[shrimply_asset::AssetSnapshot]) -> Option<std::path::PathBuf> {
        self.is_portable().then(|| {
            let mut key = self.key();
            for (item, source) in self.files().zip(sources) {
                if !item.file.has_bound_reader() {
                    key = fingerprint::digest(format!("{key}:{}", source.cache_key()).as_bytes());
                }
            }
            shrimply_path_core::project_cache_directory()
                .join("waveforms")
                .join(key)
        })
    }

    /// Previously rendered bins, when the sources are unchanged.
    pub fn cached(&self) -> Result<Option<Vec<u8>>, String> {
        let bins = self.bin_count()?;
        let sources = self.sources()?;
        let Some(peaks) = self
            .cache_path(&sources)
            .and_then(|p| fs::read(p).ok())
            .filter(|p| p.len() == bins)
        else {
            return Ok(None);
        };
        sources.iter().try_for_each(|s| s.ensure_current())?;
        Ok(Some(peaks))
    }

    /// Render the complete clip. Only complete, current results enter the cache.
    pub fn load(
        &self,
        cancelled: impl Fn() -> bool + Clone + Send + 'static,
    ) -> Result<Vec<u8>, String> {
        let bins = self.bin_count()?;
        let sources = self.sources()?;
        let cache = self.cache_path(&sources);
        let check_sources = || {
            sources
                .iter()
                .try_for_each(|source| source.ensure_current())
        };
        let mut peaks = vec![0; bins];
        let mut start = 0;
        let mut append = |samples: &[f32]| {
            accumulate_peaks(
                &mut peaks,
                stereo_peaks(samples),
                start,
                SAMPLE_RATE,
                self.density,
            );
            start += (samples.len() / CHANNELS) as u64;
        };
        if let Some(project) = &self.sequence {
            let mut mix = super::streaming::OfflineProjectMix::new(project, SAMPLE_RATE);
            while let Some(samples) = mix.next_chunk(|_, _| !cancelled())? {
                append(&samples);
            }
        } else {
            let clip = local_clip(&self.item);
            let mut renderer =
                OfflineAudioRenderer::new_with_interrupt(&clip, SAMPLE_RATE, cancelled.clone())?;
            let frames = clip.end.as_sample_frame(SAMPLE_RATE);
            for offset in (0..frames).step_by(SAMPLE_RATE as usize) {
                if cancelled() {
                    return Err("Waveform generation canceled".into());
                }
                let length = (frames - offset).min(u64::from(SAMPLE_RATE)) as usize;
                append(renderer.render_frames(&clip, offset, length)?);
            }
        }
        if cancelled() {
            return Err("Waveform generation canceled".into());
        }
        // Inputs still loading must not be cached.
        if shrimply_dependency_queue::pending() {
            return Err(super::spectrogram::LOADING_ERROR.into());
        }
        check_sources()?;
        if let Some(path) = cache
            && let Err(error) = crate::write_atomic(&path, &peaks)
        {
            tracing::debug!(%error, "Could not cache waveform");
        }
        Ok(peaks)
    }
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
        item.time_offset == panko_core::Time::ZERO
            && shrimply_project_document::project::playback_speed_is_default(&item.playback_speed)
            && self.peaks.len() == length
            && item.transitions.intro.is_none()
            && item.transitions.outro.is_none()
            && item.transitions.to_next.is_none()
            && track_gain_db == 0.0
            && item.modifiers.iter().all(|m| !m.affects_audio())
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

pub fn stereo_peaks(samples: &[f32]) -> impl Iterator<Item = f32> {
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
