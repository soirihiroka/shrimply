pub(crate) use super::mixer::MixScratch;
use super::mixer::{ItemProcessor, Sources, contiguous_source_range, mix_tracks_into};
use std::collections::VecDeque;

use ffmpeg_next as ffmpeg;
use hashbrown::{HashMap, HashSet, hash_map::Entry};
use libc::EAGAIN;
use panko_core::{Fraction, time_from_sample_frame};
use shrimply_asset::AssetSnapshot;
use shrimply_project_document::project::{
    AudioItem, AudioSource, AudioSpeedMethod, AudioTrack, Project, SpeedCurve, Time,
    audio_source_time_at, default_playback_speed, fraction_denominator, fraction_numerator,
    playback_speed_const, playback_speed_is_negative, playback_speed_is_zero,
    playback_speed_or_default, repeat_source_secs,
};

use super::{CHANNELS, codec};

mod analysis;
pub use analysis::{EXPRESSION_SAMPLE_RATE_HZ, FrameAudioSampler};

const AV_TIME_BASE: u128 = 1_000_000;
const BUFFER_LOOKBEHIND_FRAMES: u64 = 48_000;
const OFFLINE_MIX_CHUNK_FRAMES: u64 = 48_000;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct AudioSourceKey {
    item_id: uuid::Uuid,
    source: Option<AssetSnapshot>,
    track_id: u32,
}

impl AudioSourceKey {
    fn new(item: &AudioItem) -> Self {
        Self {
            item_id: item.id,
            source: item
                .uses_file_asset()
                .then(|| item.file.snapshot().ok())
                .flatten(),
            track_id: item.track_id,
        }
    }
}

pub struct AudioRenderSession {
    source: SessionSource,
    processor: ItemProcessor,
    sample_rate: u32,
}

enum SessionSource {
    Decoder(Box<AudioDecoderSession>),
    Generator {
        settings: Box<crate::project::AudioGenerator>,
        state: super::Generator,
    },
}

#[derive(Default)]
struct SampleBuffer {
    start_frame: u64,
    samples: VecDeque<f32>,
}

impl SampleBuffer {
    fn end_frame(&self) -> u64 {
        self.start_frame
            .saturating_add((self.samples.len() / CHANNELS) as u64)
    }

    fn clear_at(&mut self, frame: u64) {
        self.start_frame = frame;
        self.samples.clear();
    }

    fn append_frame(&mut self, start_frame: u64, frame: &ffmpeg::frame::Audio) -> usize {
        let count = frame.samples();
        if count == 0 {
            return 0;
        }
        if frame.format() != codec::F32_PLANAR || frame.planes() < CHANNELS {
            tracing::warn!(
                "Skipping resampled audio frame: format={:?}, planes={}",
                frame.format(),
                frame.planes()
            );
            return 0;
        }
        let skip = if self.samples.is_empty() {
            self.start_frame = start_frame;
            0
        } else {
            let buffer_end = self.end_frame();
            if start_frame > buffer_end {
                self.samples.extend(std::iter::repeat_n(
                    0.0,
                    start_frame.saturating_sub(buffer_end) as usize * CHANNELS,
                ));
                0
            } else {
                buffer_end.saturating_sub(start_frame).min(count as u64) as usize
            }
        };
        let _ = codec::append_frame_f32(frame, skip, true, &mut self.samples);
        count
    }

    fn trim_before(&mut self, frame: u64) {
        if frame <= self.start_frame {
            return;
        }
        let drain = frame
            .saturating_sub(self.start_frame)
            .min((self.samples.len() / CHANNELS) as u64) as usize;
        self.samples.drain(..drain * CHANNELS);
        self.start_frame = self.start_frame.saturating_add(drain as u64);
    }
}

struct AudioDecoderSession {
    source: AssetSnapshot,
    backend: AudioDecoderBackend,
    sample_rate: u32,
    buffer: SampleBuffer,
    eof: bool,
}

struct FfmpegState {
    input: ffmpeg::format::context::Input,
    stream_index: usize,
    stream_time_base: ffmpeg::Rational,
    stream_start_time: i64,
    decoder: ffmpeg::decoder::Audio,
    resampler: ffmpeg::software::resampling::Context,
    next_resampled_frame: Option<u64>,
    scratch: codec::ResampleScratch,
}

enum AudioDecoderBackend {
    Libcodec {
        decoder: Box<shrimply_audio::AudioDecoder>,
        scratch: Vec<f32>,
    },
    Ffmpeg(Box<FfmpegState>),
}

pub fn mix_project_range(
    project: &Project,
    sessions: &mut HashMap<AudioSourceKey, AudioRenderSession>,
    start_frame: u64,
    frame_count: usize,
    sample_rate: u32,
) -> Vec<f32> {
    let mut scratch = MixScratch::default();
    mix_project_range_result(
        project,
        sessions,
        start_frame,
        frame_count,
        sample_rate,
        &mut scratch,
    )
    .unwrap_or_else(|error| {
        tracing::warn!("Could not mix project audio: {error}");
        vec![0.0; frame_count * CHANNELS]
    })
}

pub(crate) fn mix_project_range_result(
    project: &Project,
    sessions: &mut HashMap<AudioSourceKey, AudioRenderSession>,
    start_frame: u64,
    frame_count: usize,
    sample_rate: u32,
    scratch: &mut MixScratch,
) -> Result<Vec<f32>, String> {
    let mut mixed = vec![0.0; frame_count * CHANNELS];
    if frame_count > 0 && !project.audio_tracks.is_empty() {
        mix_tracks_into(
            project,
            project.audio_tracks.iter(),
            sessions,
            &mut mixed,
            start_frame,
            sample_rate,
            scratch,
        )?;
    }
    Ok(mixed)
}

pub(super) fn mix_project_selected_into(
    project: &Project,
    sessions: &mut HashMap<AudioSourceKey, AudioRenderSession>,
    indices: &[usize],
    (start_frame, frame_count): (u64, usize),
    sample_rate: u32,
    out: &mut Vec<f32>,
    scratch: &mut MixScratch,
) -> Result<(), String> {
    out.resize(frame_count * CHANNELS, 0.0);
    out.fill(0.0);
    mix_tracks_into(
        project,
        indices.iter().map(|&i| &project.audio_tracks[i]),
        sessions,
        out,
        start_frame,
        sample_rate,
        scratch,
    )
}

pub(crate) struct InterruptibleSessions<F> {
    sessions: HashMap<AudioSourceKey, AudioRenderSession>,
    cancelled: F,
}

impl<F> InterruptibleSessions<F> {
    pub(crate) fn new(cancelled: F) -> Self {
        Self {
            sessions: HashMap::new(),
            cancelled,
        }
    }
}

fn render_session_with_interrupt(
    sessions: &mut HashMap<AudioSourceKey, AudioRenderSession>,
    item: &AudioItem,
    overlap_start: u64,
    needed: usize,
    sample_rate: u32,
    item_buf: &mut Vec<f32>,
    cancelled: impl FnMut() -> bool + Clone + Send + 'static,
) -> Result<std::ops::Range<usize>, String> {
    let session = match sessions.entry(AudioSourceKey::new(item)) {
        Entry::Occupied(entry) => {
            shrimply_profiling::increment("Volume decoder cache / Hit");
            entry.into_mut()
        }
        Entry::Vacant(entry) => {
            shrimply_profiling::increment("Volume decoder cache / Miss");
            let _m = shrimply_profiling::measure("Volume sampling / Open decoder");
            let session = AudioRenderSession::new_with_interrupt(item, sample_rate, cancelled)
                .map_err(|e| format!("could not open audio item {}: {e}", item.id))?;
            entry.insert(session)
        }
    };

    let _m = shrimply_profiling::measure("Volume sampling / Decode item");
    let rendered = session
        .render_processed_item_frames(item, overlap_start, needed, item_buf)
        .map_err(|e| format!("could not render audio item {}: {e}", item.id));
    if shrimply_dependency_queue::pending() {
        // Discard a decoder that observed WouldBlock, including its EOF flag.
        sessions.remove(&AudioSourceKey::new(item));
        return Err(crate::spectrogram::LOADING_ERROR.into());
    }
    rendered
}

impl<F: Fn() -> bool + Clone + Send + 'static> Sources for InterruptibleSessions<F> {
    fn render(
        &mut self,
        item: &AudioItem,
        overlap_start: u64,
        needed: usize,
        sample_rate: u32,
        item_buf: &mut Vec<f32>,
    ) -> Result<std::ops::Range<usize>, String> {
        render_session_with_interrupt(
            &mut self.sessions,
            item,
            overlap_start,
            needed,
            sample_rate,
            item_buf,
            self.cancelled.clone(),
        )
    }
}

impl Sources for HashMap<AudioSourceKey, AudioRenderSession> {
    fn render(
        &mut self,
        item: &AudioItem,
        overlap_start: u64,
        needed: usize,
        sample_rate: u32,
        item_buf: &mut Vec<f32>,
    ) -> Result<std::ops::Range<usize>, String> {
        render_session_with_interrupt(
            self,
            item,
            overlap_start,
            needed,
            sample_rate,
            item_buf,
            || false,
        )
    }
}

/// Prepare a private export snapshot. Retain one seekable temporary file per
/// remote source so synchronous codecs never have to wait for missing ranges.
pub async fn prepare_offline(
    project: &mut Project,
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<(), String> {
    use super::pneuma;
    use std::sync::atomic::Ordering;
    let pending: HashSet<_> = project
        .all_audio_tracks()
        .filter(|track| track.enabled)
        .flat_map(|track| &track.items)
        .filter(|item| item.enabled && item.uses_file_asset() && !item.file.as_os_str().is_empty())
        .filter(|item| {
            item.file.remote() || item.modifiers.iter().any(|m| pneuma::enabled(m).is_some())
        })
        .map(|item| item.id)
        .collect();
    if pending.is_empty() {
        return Ok(());
    }
    let mut copies = HashMap::<_, std::sync::Arc<tempfile::NamedTempFile>>::new();
    for item in project
        .audio_items_mut()
        .filter(|item| pending.contains(&item.id))
    {
        if cancelled.load(Ordering::Acquire) {
            return Err("Export cancelled".into());
        }
        let clip = item.clone();
        let stop = cancelled.clone();
        let (effective, converted) = shrimply_dependency_queue::prepare(move || {
            let cached = super::modifier_cache::effective_item(&clip)?;
            let source = cached.as_ref().unwrap_or(&clip);
            let stop = stop.clone();
            let converted = pneuma::source(source, &source.file.snapshot()?, move || {
                stop.load(Ordering::Acquire)
            })?;
            Ok::<_, String>((cached, converted))
        })
        .await?;
        if let Some(cached) = effective {
            *item = cached;
        }
        if let Some(path) = converted {
            item.file = path.into();
            item.track_id = 0;
            item.modifiers
                .retain(|modifier| pneuma::enabled(modifier).is_none());
        } else if item.file.remote() {
            let snapshot = item.file.snapshot()?;
            let length = snapshot.len();
            let temp = match copies.entry(snapshot) {
                Entry::Occupied(entry) => entry.get().clone(),
                Entry::Vacant(entry) => {
                    let (temp, _) = entry
                        .key()
                        .stage_copy_async(tempfile::NamedTempFile::new, || {
                            cancelled.load(Ordering::Acquire)
                        })
                        .await?;
                    entry.insert(std::sync::Arc::new(temp)).clone()
                }
            };
            item.file
                .bind_reader(length, move || Ok(Box::new(temp.reopen()?)));
        }
    }
    Ok(())
}

pub fn mix_project_offline(
    project: &Project,
    sample_rate: u32,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> Result<Vec<f32>, String> {
    let mut source = OfflineProjectMix::new(project, sample_rate);
    if !progress(0, source.total_work) {
        return Err("Export cancelled".to_string());
    }
    let sample_count = usize::try_from(source.total_frames)
        .ok()
        .and_then(|frames| frames.checked_mul(CHANNELS))
        .ok_or("Audio mix exceeds the supported length")?;
    let mut mixed = Vec::new();
    mixed
        .try_reserve_exact(sample_count)
        .map_err(|error| format!("Allocate audio mix: {error}"))?;
    while let Some(samples) = source.next_chunk(&mut progress)? {
        mixed.extend(samples);
    }
    Ok(mixed)
}

pub struct OfflineProjectMix<'a> {
    project: &'a Project,
    tracks: Vec<(&'a AudioTrack, HashMap<AudioSourceKey, AudioRenderSession>)>,
    scratch: MixScratch,
    sample_rate: u32,
    timeline_start: u64,
    total_frames: u64,
    completed: u64,
    total_work: u64,
}

impl<'a> OfflineProjectMix<'a> {
    pub fn new(project: &'a Project, sample_rate: u32) -> Self {
        let total_frames = project.duration().as_sample_frame(sample_rate);
        // Folded sequences may share inner items across top-level tracks.
        let tracks: Vec<_> = project
            .audio_tracks
            .iter()
            .filter(|track| track.enabled)
            .map(|track| (track, HashMap::new()))
            .collect();
        Self {
            project,
            total_work: total_frames.saturating_mul(tracks.len() as u64),
            tracks,
            scratch: MixScratch::default(),
            sample_rate,
            timeline_start: 0,
            total_frames,
            completed: 0,
        }
    }

    pub fn total_frames(&self) -> u64 {
        self.total_frames
    }

    pub fn next_chunk(
        &mut self,
        mut progress: impl FnMut(u64, u64) -> bool,
    ) -> Result<Option<Vec<f32>>, String> {
        if self.timeline_start == self.total_frames {
            return Ok(None);
        }
        let frames = (self.total_frames - self.timeline_start).min(OFFLINE_MIX_CHUNK_FRAMES);
        let end = self.timeline_start + frames;
        let mut mixed = vec![0.0; frames as usize * CHANNELS];
        for (track, sessions) in &mut self.tracks {
            mix_tracks_into(
                self.project,
                std::iter::once(*track),
                sessions,
                &mut mixed,
                self.timeline_start,
                self.sample_rate,
                &mut self.scratch,
            )?;
            self.completed = self.completed.saturating_add(frames);
            if !progress(self.completed, self.total_work) {
                return Err("Export cancelled".to_string());
            }
        }
        self.timeline_start = end;
        Ok(Some(mixed))
    }
}

pub(crate) struct OfflineAudioRenderer {
    session: AudioRenderSession,
    cached_item: Option<AudioItem>,
    buf: Vec<f32>,
}

impl OfflineAudioRenderer {
    pub(crate) fn new_with_interrupt(
        item: &AudioItem,
        sample_rate: u32,
        cancelled: impl FnMut() -> bool + Clone + Send + 'static,
    ) -> Result<Self, String> {
        let cached_item = super::modifier_cache::effective_item(item)?;
        let render_item = cached_item.as_ref().unwrap_or(item);
        Ok(Self {
            session: AudioRenderSession::new_with_interrupt(render_item, sample_rate, cancelled)?,
            cached_item,
            buf: Vec::new(),
        })
    }

    pub(crate) fn render_frames(
        &mut self,
        item: &AudioItem,
        timeline_start: u64,
        count: usize,
    ) -> Result<&[f32], String> {
        let item = self.cached_item.as_ref().unwrap_or(item);
        let range = self.session.render_processed_item_frames(
            item,
            timeline_start,
            count,
            &mut self.buf,
        )?;
        Ok(&self.buf[range])
    }
}

pub(crate) fn retain_project_sessions(
    project: &Project,
    sessions: &mut HashMap<AudioSourceKey, AudioRenderSession>,
) {
    let active: HashSet<_> = project
        .audio_tracks
        .iter()
        .flat_map(|track| track.items.iter().map(AudioSourceKey::new))
        .collect();
    sessions.retain(|key, _| active.contains(key));
}

impl AudioRenderSession {
    fn new_with_interrupt(
        item: &AudioItem,
        sample_rate: u32,
        cancelled: impl FnMut() -> bool + Clone + Send + 'static,
    ) -> Result<Self, String> {
        let source = match &item.source {
            AudioSource::Generator(generator) => SessionSource::Generator {
                settings: generator.clone(),
                state: super::Generator::default(),
            },
            AudioSource::Media | AudioSource::Tts(_) | AudioSource::Live(_) => {
                SessionSource::Decoder(Box::new(AudioDecoderSession::new(
                    item,
                    sample_rate,
                    cancelled,
                )?))
            }
            AudioSource::FoldedSequence(_) => {
                return Err("folded sequences are mixed recursively".to_string());
            }
        };
        Ok(Self {
            source,
            sample_rate,
            processor: ItemProcessor::new(item, sample_rate)?,
        })
    }

    fn render_processed_item_frames(
        &mut self,
        item: &AudioItem,
        timeline_start_frame: u64,
        frame_count: usize,
        samples: &mut Vec<f32>,
    ) -> Result<std::ops::Range<usize>, String> {
        let compatible = matches!(
            (&self.source, &item.source),
            (SessionSource::Generator { .. }, AudioSource::Generator(_))
                | (
                    SessionSource::Decoder(_),
                    AudioSource::Media | AudioSource::Tts(_) | AudioSource::Live(_)
                )
        );
        if !compatible {
            *self = Self::new_with_interrupt(item, self.sample_rate, || false)?;
        }
        if let SessionSource::Decoder(dec) = &self.source {
            dec.source.ensure_current()?;
        }

        let source_changed = matches!(
            (&self.source, &item.source),
            (SessionSource::Generator { settings, .. }, AudioSource::Generator(next)) if settings != next
        );

        self.processor.render(
            item,
            timeline_start_frame,
            frame_count,
            samples,
            source_changed,
            |input_start, input_frames, samples, discontinuous| {
                match (&mut self.source, &item.source) {
                    (
                        SessionSource::Generator { state, settings },
                        AudioSource::Generator(generator),
                    ) => {
                        if source_changed {
                            settings.clone_from(generator);
                        }
                        if discontinuous {
                            *state = super::Generator::default();
                        }
                        state.render::<CHANNELS>(
                            generator,
                            item,
                            self.sample_rate,
                            input_start,
                            input_frames,
                            samples,
                        )
                    }
                    (SessionSource::Decoder(dec), _) => {
                        let _m = shrimply_profiling::measure("Volume sampling / Decode samples");
                        dec.decode_item_frames_padded(item, input_start, input_frames, samples)?;
                    }
                    _ => return Err("audio render session source changed unexpectedly".to_string()),
                }

                Ok(())
            },
        )
    }
}

impl AudioDecoderSession {
    fn new(
        item: &AudioItem,
        sample_rate: u32,
        cancelled: impl FnMut() -> bool + Clone + Send + 'static,
    ) -> Result<Self, String> {
        let source = item.file.snapshot()?;
        let pneuma_source = super::pneuma::source(item, &source, cancelled.clone())?;
        let track_id = if pneuma_source.is_some() {
            0
        } else {
            item.track_id
        };

        // Prefer pure-Rust `shrimply-audio` for fast sample-accurate random seek decoding;
        // automatically fall back to FFmpeg for unsupported containers or codecs.
        let libcodec_result = {
            let builder = shrimply_audio::AudioDecoder::builder()
                .track_index(track_id as usize)
                .output_sample_rate(sample_rate);
            match &pneuma_source {
                Some(path) => builder.open_file(path),
                None => match source.seekable_reader() {
                    Ok(Some(reader)) => builder.open_reader(Box::new(reader)),
                    Ok(None) => builder.open_file(source.path()),
                    Err(error) => Err(shrimply_audio::Error::Io(error)),
                },
            }
        };

        let backend = match libcodec_result {
            Ok(decoder) => AudioDecoderBackend::Libcodec {
                decoder: Box::new(decoder),
                scratch: vec![0.0; 4096 * CHANNELS],
            },
            Err(error) => {
                tracing::debug!(
                    path = %source.path().display(),
                    track_id,
                    "shrimply-audio falling back to FFmpeg: {error}"
                );
                ffmpeg::init().map_err(|e| e.to_string())?;
                let input = match &pneuma_source {
                    Some(path) => shrimply_media_info::demux::open_with_interrupt(path, cancelled)
                        .map_err(|e| e.to_string())?,
                    None => {
                        shrimply_media_info::demux::open_asset_with_interrupt(&source, cancelled)?
                    }
                };
                let opened = codec::open_audio_decoder(
                    &input,
                    track_id as usize,
                    codec::F32_PLANAR,
                    Some(sample_rate),
                )?;
                AudioDecoderBackend::Ffmpeg(Box::new(FfmpegState {
                    input,
                    stream_index: opened.stream_index,
                    stream_time_base: opened.time_base,
                    stream_start_time: opened.start_time,
                    decoder: opened.decoder,
                    resampler: opened.resampler,
                    next_resampled_frame: None,
                    scratch: codec::ResampleScratch::new(),
                }))
            }
        };

        Ok(Self {
            source,
            backend,
            sample_rate,
            buffer: SampleBuffer::default(),
            eof: false,
        })
    }

    fn decode_item_frames_padded(
        &mut self,
        item: &AudioItem,
        timeline_start_frame: u64,
        frame_count: usize,
        samples: &mut Vec<f32>,
    ) -> Result<(), String> {
        let available = item
            .end
            .as_sample_frame(self.sample_rate)
            .saturating_sub(timeline_start_frame) as usize;
        let decoded = frame_count.min(available);
        if decoded == 0 {
            samples.clear();
        } else {
            self.decode_item_frames(item, timeline_start_frame, decoded, samples)?;
        }
        samples.resize(frame_count * CHANNELS, 0.0);
        Ok(())
    }

    fn decode_item_frames(
        &mut self,
        item: &AudioItem,
        timeline_start_frame: u64,
        frame_count: usize,
        samples: &mut Vec<f32>,
    ) -> Result<(), String> {
        let Some(playback_speed) = playback_speed_const(&item.playback_speed) else {
            *samples = self.decode_remapped_item_frames(item, timeline_start_frame, frame_count)?;
            return Ok(());
        };
        if playback_speed_is_zero(playback_speed) {
            samples.clear();
            samples.resize(frame_count * CHANNELS, 0.0);
            return Ok(());
        }
        let timeline_start = time_from_sample_frame(timeline_start_frame, self.sample_rate);
        let timeline_end = time_from_sample_frame(
            timeline_start_frame.saturating_add(frame_count as u64),
            self.sample_rate,
        );
        let Some((source_start_time, source_end_time)) =
            contiguous_source_range(item, timeline_start, timeline_end)
        else {
            *samples = self.decode_repeated_item_frames(item, timeline_start_frame, frame_count)?;
            return Ok(());
        };
        let source_start = source_start_time.as_sample_frame(self.sample_rate);
        let source_end = source_end_time.as_sample_frame(self.sample_rate);
        let backwards = playback_speed_is_negative(playback_speed);
        let (decode_start, source_frames) = if backwards {
            let start = source_end.saturating_sub(2);
            (
                start,
                source_start.saturating_sub(start).saturating_add(1).max(1) as usize,
            )
        } else {
            (
                source_start,
                source_end
                    .saturating_add(2)
                    .saturating_sub(source_start)
                    .max(1) as usize,
            )
        };
        samples.resize(source_frames * CHANNELS, 0.0);
        self.decode_frames_into(decode_start, samples.as_chunks_mut::<CHANNELS>().0)?;
        if backwards {
            reverse_stereo_frames(samples);
        }
        let processing_speed = playback_speed.abs();
        if processing_speed == default_playback_speed() {
            samples.resize(frame_count * CHANNELS, 0.0);
            return Ok(());
        }
        if item.speed_method == AudioSpeedMethod::PreservePitch
            && let Some(adjusted) = try_tempo_adjust(
                item,
                samples,
                processing_speed,
                self.sample_rate,
                frame_count,
            )
        {
            *samples = adjusted;
            return Ok(());
        }
        *samples = naive_speed_samples(samples, processing_speed, frame_count);
        Ok(())
    }

    fn decode_frames_into(
        &mut self,
        start_frame: u64,
        output: &mut [[f32; CHANNELS]],
    ) -> Result<(), String> {
        if output.is_empty() {
            return Ok(());
        }
        let buffer_end = self.buffer.end_frame();
        let can_continue = start_frame >= self.buffer.start_frame
            && start_frame <= buffer_end
            && (matches!(self.backend, AudioDecoderBackend::Libcodec { .. })
                || !self.buffer.samples.is_empty());
        if !can_continue {
            self.seek(start_frame)?;
        }

        let end_frame = start_frame.saturating_add(output.len() as u64);
        if end_frame > self.buffer.end_frame() && !self.eof {
            self.decode_until(end_frame)?;
        }
        let first = start_frame.max(self.buffer.start_frame);
        let limit = end_frame.min(self.buffer.end_frame());
        if first >= limit {
            output.fill([0.0; CHANNELS]);
        } else {
            let dst_start = (first - start_frame) as usize;
            let count = (limit - first) as usize;
            output[..dst_start].fill([0.0; CHANNELS]);
            output[dst_start + count..].fill([0.0; CHANNELS]);
            let dst = output[dst_start..dst_start + count].as_flattened_mut();
            let src_offset = (first - self.buffer.start_frame) as usize * CHANNELS;
            let (front, back) = self.buffer.samples.as_slices();
            if src_offset >= front.len() {
                let b_off = src_offset - front.len();
                dst.copy_from_slice(&back[b_off..b_off + dst.len()]);
            } else {
                let first_len = (front.len() - src_offset).min(dst.len());
                dst[..first_len].copy_from_slice(&front[src_offset..src_offset + first_len]);
                let tail = &mut dst[first_len..];
                tail.copy_from_slice(&back[..tail.len()]);
            }
        }
        self.buffer
            .trim_before(start_frame.saturating_sub(BUFFER_LOOKBEHIND_FRAMES));
        Ok(())
    }

    fn decode_repeated_item_frames(
        &mut self,
        item: &AudioItem,
        timeline_start_frame: u64,
        frame_count: usize,
    ) -> Result<Vec<f32>, String> {
        if item.speed_method == AudioSpeedMethod::PreservePitch
            && let Some(playback_speed) = playback_speed_const(&item.playback_speed)
        {
            let num = fraction_numerator(playback_speed).unsigned_abs().max(1);
            let den = fraction_denominator(playback_speed).unsigned_abs().max(1);
            let source_frames = scaled_frame_count(frame_count, playback_speed);
            let timeline_start = time_from_sample_frame(timeline_start_frame, self.sample_rate);
            let delta_den = u64::from(self.sample_rate)
                .saturating_mul(num)
                .min(i64::MAX as u64) as i64;
            let samples = self.decode_sampled_item_frames(item, source_frames, |frame| {
                let delta_num = (frame as u64).saturating_mul(den).min(i64::MAX as u64) as i64;
                timeline_start.saturating_add(Time::from_fraction(delta_num, delta_den))
            })?;
            if let Some(adjusted) = try_tempo_adjust(
                item,
                &samples,
                playback_speed.abs(),
                self.sample_rate,
                frame_count,
            ) {
                return Ok(adjusted);
            }
        }
        let sr = self.sample_rate;
        self.decode_sampled_item_frames(item, frame_count, |frame| {
            time_from_sample_frame(timeline_start_frame.saturating_add(frame as u64), sr)
        })
    }

    fn decode_remapped_item_frames(
        &mut self,
        item: &AudioItem,
        timeline_start_frame: u64,
        frame_count: usize,
    ) -> Result<Vec<f32>, String> {
        let source_end_frame = item.source_duration.as_sample_frame(self.sample_rate);
        if frame_count == 0 || source_end_frame == 0 {
            return Ok(vec![0.0; frame_count * CHANNELS]);
        }
        let curve = SpeedCurve::new(&item.playback_speed);
        let sr = f64::from(self.sample_rate);
        let item_start_secs = item.start.as_secs_f64();
        let offset_secs = item.time_offset.as_secs_f64();
        let source_dur_secs = item.source_duration.as_secs_f64();
        let last_src = (source_end_frame - 1) as f64;
        let sample_at = |local_secs: f64| -> Option<(f64, f32)> {
            let speed = curve.speed_at_secs(local_secs).abs();
            if speed < 1e-4 {
                return None;
            }
            let elapsed = offset_secs + curve.integrate_secs(0.0, local_secs);
            let src_secs = repeat_source_secs(source_dur_secs, elapsed, item.repeat_strategy)?;
            let gain = (speed / 0.02).min(1.0) as f32;
            Some(((src_secs * sr).clamp(0.0, last_src), gain))
        };

        if item.speed_method == AudioSpeedMethod::PreservePitch {
            const BLOCK: usize = 2400;
            let mut output = vec![0.0; frame_count * CHANNELS];
            let mut cursor = 0;
            while cursor < frame_count {
                let len = (frame_count - cursor).min(BLOCK);
                let t0 = (timeline_start_frame + cursor as u64) as f64 / sr - item_start_secs;
                let t1 =
                    (timeline_start_frame + (cursor + len) as u64) as f64 / sr - item_start_secs;
                let dt = t1 - t0;
                let avg = if dt > 0.0 {
                    curve.integrate_secs(t0, t1) / dt
                } else {
                    0.0
                };
                let avg_abs = avg.abs();
                let sign_consistent = curve.sign_consistent(t0, t1);
                let block_out = if sign_consistent && (0.05..=100.0).contains(&avg_abs) {
                    let avg_frac =
                        shrimply_property_model::timeline_value::bounded_fraction_from_f64(avg_abs);
                    let src_count = scaled_frame_count(len, avg_frac).max(1);
                    let positions: Vec<_> = (0..src_count)
                        .map(|i| {
                            let u = i as f64 / src_count as f64;
                            sample_at(t0 + dt * u)
                        })
                        .collect();
                    let raw = self.decode_windowed_interpolated(&positions, source_end_frame)?;
                    try_tempo_adjust(item, &raw, avg_frac, self.sample_rate, len)
                        .unwrap_or_else(|| naive_speed_samples(&raw, avg_frac, len))
                } else {
                    let positions: Vec<_> = (0..len)
                        .map(|i| {
                            sample_at(
                                (timeline_start_frame + (cursor + i) as u64) as f64 / sr
                                    - item_start_secs,
                            )
                        })
                        .collect();
                    self.decode_windowed_interpolated(&positions, source_end_frame)?
                };
                let dst = &mut output[cursor * CHANNELS..(cursor + len) * CHANNELS];
                let copy_len = dst.len().min(block_out.len());
                dst[..copy_len].copy_from_slice(&block_out[..copy_len]);
                cursor += len;
            }
            return Ok(output);
        }

        let positions: Vec<_> = (0..frame_count)
            .map(|i| sample_at((timeline_start_frame + i as u64) as f64 / sr - item_start_secs))
            .collect();
        self.decode_windowed_interpolated(&positions, source_end_frame)
    }

    fn decode_windowed_interpolated(
        &mut self,
        positions: &[Option<(f64, f32)>],
        source_end_frame: u64,
    ) -> Result<Vec<f32>, String> {
        let count = positions.len();
        let mut output = vec![0.0; count * CHANNELS];
        if count == 0 || source_end_frame == 0 {
            return Ok(output);
        }
        let max_span = (count as u64).saturating_mul(16).max(65_536);
        let max_idx = source_end_frame - 1;
        let mut window: Vec<[f32; CHANNELS]> = Vec::new();
        let mut cursor = 0;
        while cursor < count {
            let Some((pos, _)) = positions[cursor] else {
                cursor += 1;
                continue;
            };
            let first = (pos.floor() as u64).min(max_idx);
            let (mut low, mut high) = (first, (first + 1).min(max_idx));
            let begin = cursor;
            while let Some(&Some((p, _))) = positions.get(cursor) {
                let idx = (p.floor() as u64).min(max_idx);
                let next_low = low.min(idx);
                let next_high = high.max((idx + 1).min(max_idx));
                if next_high - next_low > max_span {
                    break;
                }
                low = next_low;
                high = next_high;
                cursor += 1;
            }
            let win_len = (high - low + 1) as usize;
            window.resize(win_len, [0.0; CHANNELS]);
            self.decode_frames_into(low, &mut window)?;
            let out_chunks = &mut output.as_chunks_mut::<CHANNELS>().0[begin..cursor];
            for (dst, slot) in out_chunks.iter_mut().zip(&positions[begin..cursor]) {
                let Some((p, gain)) = *slot else {
                    continue;
                };
                let left_abs = (p.floor() as u64).min(max_idx);
                let right_abs = (left_abs + 1).min(max_idx);
                let frac = (p - left_abs as f64).clamp(0.0, 1.0) as f32;
                let l = window[(left_abs - low) as usize];
                let r = window[(right_abs - low) as usize];
                dst[0] = (l[0] + (r[0] - l[0]) * frac) * gain;
                dst[1] = (l[1] + (r[1] - l[1]) * frac) * gain;
            }
        }
        Ok(output)
    }

    fn decode_sampled_item_frames(
        &mut self,
        item: &AudioItem,
        frame_count: usize,
        position: impl Fn(usize) -> Time,
    ) -> Result<Vec<f32>, String> {
        let mut output = vec![0.0; frame_count * CHANNELS];
        let source_end_frame = item.source_duration.as_sample_frame(self.sample_rate);
        if source_end_frame == 0 {
            return Ok(output);
        }
        let mut cached_source = None;
        let mut cached_samples = [[0.0; CHANNELS]];
        for (frame, dst) in output.as_chunks_mut::<CHANNELS>().0.iter_mut().enumerate() {
            let Some(source_time) = audio_source_time_at(item, position(frame)) else {
                continue;
            };
            let source_frame = source_time
                .as_sample_frame(self.sample_rate)
                .min(source_end_frame.saturating_sub(1));
            if cached_source != Some(source_frame) {
                self.decode_frames_into(source_frame, &mut cached_samples)?;
                cached_source = Some(source_frame);
            }
            *dst = cached_samples[0];
        }
        Ok(output)
    }

    fn seek(&mut self, frame: u64) -> Result<(), String> {
        shrimply_profiling::increment("Volume decoder / Seek");
        let _m = shrimply_profiling::measure("Volume sampling / Seek");
        assert!(self.sample_rate > 0, "decoder sample rate must be positive");
        match &mut self.backend {
            AudioDecoderBackend::Libcodec { decoder, .. } => {
                decoder.seek(frame).map_err(|e| e.to_string())?;
            }
            AudioDecoderBackend::Ffmpeg(ff) => {
                let ts = (u128::from(frame) * AV_TIME_BASE / u128::from(self.sample_rate))
                    .min(i64::MAX as u128) as i64;
                ff.input.seek(ts, ..ts).map_err(|e| e.to_string())?;
                ff.decoder.flush();
                ff.resampler =
                    codec::stereo_resampler(&ff.decoder, codec::F32_PLANAR, self.sample_rate)?;
                ff.next_resampled_frame = None;
            }
        }
        self.buffer.clear_at(frame);
        self.eof = false;
        Ok(())
    }

    fn decode_until(&mut self, end_frame: u64) -> Result<(), String> {
        let _m = shrimply_profiling::measure("Audio decode / Read packets");
        match &mut self.backend {
            AudioDecoderBackend::Libcodec { decoder, scratch } => {
                while !self.eof && self.buffer.end_frame() < end_frame {
                    let needed = end_frame.saturating_sub(self.buffer.end_frame()) as usize;
                    let req = needed.clamp(1024, scratch.len() / CHANNELS);
                    let got = decoder
                        .read_stereo_into(&mut scratch[..req * CHANNELS])
                        .map_err(|e| e.to_string())?;
                    if got == 0 {
                        self.eof = true;
                        break;
                    }
                    self.buffer.samples.extend(&scratch[..got * CHANNELS]);
                }
                Ok(())
            }
            AudioDecoderBackend::Ffmpeg(ff) => {
                while self.buffer.end_frame() < end_frame && !self.eof {
                    if receive_available(ff, &mut self.buffer, self.sample_rate)? > 0 {
                        continue;
                    }
                    let packet = ff.input.packets().next();
                    let Some((stream, packet)) = packet else {
                        ff.decoder.send_eof().map_err(|e| e.to_string())?;
                        receive_available(ff, &mut self.buffer, self.sample_rate)?;
                        codec::flush_resampler(
                            &mut ff.resampler,
                            codec::F32_PLANAR,
                            self.sample_rate,
                            |frame| {
                                let start = ff
                                    .next_resampled_frame
                                    .unwrap_or_else(|| self.buffer.end_frame());
                                let count = self.buffer.append_frame(start, frame);
                                if count > 0 {
                                    ff.next_resampled_frame =
                                        Some(start.saturating_add(count as u64));
                                }
                                Ok(true)
                            },
                        )?;
                        self.eof = true;
                        break;
                    };
                    if stream.index() == ff.stream_index {
                        ff.decoder.send_packet(&packet).map_err(|e| e.to_string())?;
                    }
                }
                Ok(())
            }
        }
    }
}

fn receive_available(
    ff: &mut FfmpegState,
    buffer: &mut SampleBuffer,
    sample_rate: u32,
) -> Result<usize, String> {
    let _m = shrimply_profiling::measure("Audio decode / Receive frames");
    let mut received = 0;
    while ff.decoder.receive_frame(&mut ff.scratch.decoded).is_ok() {
        codec::ensure_frame_layout(&mut ff.scratch.decoded);
        let ts_frame = decoded_start_frame(
            ff.stream_time_base,
            ff.stream_start_time,
            sample_rate,
            &ff.scratch.decoded,
        );
        let resampled = ff.scratch.resample_decoded(&mut ff.resampler)?;
        let start = ff
            .next_resampled_frame
            .or(ts_frame)
            .unwrap_or_else(|| buffer.end_frame());
        let count = buffer.append_frame(start, resampled);
        if count > 0 {
            ff.next_resampled_frame = Some(start.saturating_add(count as u64));
            received += count;
        }
    }
    Ok(received)
}

fn decoded_start_frame(
    time_base: ffmpeg::Rational,
    start_time: i64,
    sample_rate: u32,
    frame: &ffmpeg::frame::Audio,
) -> Option<u64> {
    let ts = frame.timestamp()?.saturating_sub(start_time.max(0)).max(0) as u128;
    let num = u128::try_from(time_base.numerator()).ok()?;
    let den = u128::try_from(time_base.denominator())
        .ok()
        .filter(|&d| d != 0)?;
    let total = ts.checked_mul(num)?.checked_mul(u128::from(sample_rate))?;
    u64::try_from(total.saturating_add(den / 2).checked_div(den)?).ok()
}

pub(crate) fn scaled_frame_count(frames: usize, playback_speed: Fraction) -> usize {
    let num = u128::from(fraction_numerator(playback_speed).unsigned_abs().max(1));
    let den = u128::from(fraction_denominator(playback_speed).unsigned_abs().max(1));
    (frames as u128)
        .saturating_mul(num)
        .div_ceil(den)
        .min(usize::MAX as u128) as usize
}

fn naive_speed_samples(
    samples: &[f32],
    playback_speed: Fraction,
    output_frames: usize,
) -> Vec<f32> {
    let mut output = vec![0.0; output_frames * CHANNELS];
    let input_frames = samples.len() / CHANNELS;
    if input_frames == 0 || output_frames == 0 {
        return output;
    }
    let speed = playback_speed_or_default(playback_speed);
    let num = u128::from(fraction_numerator(speed).unsigned_abs());
    let den = u128::from(fraction_denominator(speed).unsigned_abs().max(1));
    let inv_den = 1.0 / den as f64;
    let last = input_frames - 1;
    for (frame, dst) in output.as_chunks_mut::<CHANNELS>().0.iter_mut().enumerate() {
        let scaled = (frame as u128) * num;
        let left = (scaled / den).min(last as u128) as usize;
        let right = (left + 1).min(last);
        let mix = ((scaled % den) as f64 * inv_den) as f32;
        let (l, r) = (left * CHANNELS, right * CHANNELS);
        dst[0] = samples[l] + (samples[r] - samples[l]) * mix;
        dst[1] = samples[l + 1] + (samples[r + 1] - samples[l + 1]) * mix;
    }
    output
}

fn try_tempo_adjust(
    item: &AudioItem,
    samples: &[f32],
    speed: Fraction,
    sample_rate: u32,
    output_frames: usize,
) -> Option<Vec<f32>> {
    match tempo_adjust_samples(samples, speed, sample_rate, output_frames) {
        Ok(adjusted) => Some(adjusted),
        Err(error) => {
            tracing::warn!(
                "Could not preserve audio pitch for {} audio {}: {error}; falling back to naive speed",
                item.file.display(),
                item.track_id
            );
            None
        }
    }
}

fn tempo_adjust_samples(
    samples: &[f32],
    playback_speed: Fraction,
    sample_rate: u32,
    output_frames: usize,
) -> Result<Vec<f32>, String> {
    let _m = shrimply_profiling::measure("Audio decode / Preserve pitch");
    if samples.len() < CHANNELS || output_frames == 0 {
        return Ok(vec![0.0; output_frames * CHANNELS]);
    }
    let mut output = if playback_speed_or_default(playback_speed) == default_playback_speed() {
        samples.to_vec()
    } else {
        TempoFilter::new(playback_speed, sample_rate)?.process(samples, true)?
    };
    output.resize(output_frames * CHANNELS, 0.0);
    Ok(output)
}

pub(super) struct TempoFilter {
    graph: ffmpeg::filter::Graph,
    sample_rate: u32,
    next_sample: i64,
    speed: Fraction,
    until_first_output: Option<Vec<f32>>,
    out_frame: ffmpeg::frame::Audio,
}

impl TempoFilter {
    pub(super) fn new(playback_speed: Fraction, sample_rate: u32) -> Result<Self, String> {
        let mut graph = ffmpeg::filter::Graph::new();
        let layout = ffmpeg::channel_layout::ChannelLayout::STEREO;
        let args = format!(
            "time_base=1/{sample_rate}:sample_rate={sample_rate}:sample_fmt={}:channel_layout=0x{:x}",
            codec::F32_PLANAR.name(),
            layout.bits()
        );
        graph
            .add(
                &ffmpeg::filter::find("abuffer").ok_or("FFmpeg abuffer filter not found")?,
                "in",
                &args,
            )
            .map_err(|e| e.to_string())?;
        graph
            .add(
                &ffmpeg::filter::find("abuffersink")
                    .ok_or("FFmpeg abuffersink filter not found")?,
                "out",
                "",
            )
            .map_err(|e| e.to_string())?;
        let spec = format!(
            "{},aformat=sample_fmts={}:sample_rates={sample_rate}:channel_layouts=stereo",
            super::atempo_spec(playback_speed),
            codec::F32_PLANAR.name()
        );
        graph
            .output("in", 0)
            .map_err(|e| e.to_string())?
            .input("out", 0)
            .map_err(|e| e.to_string())?
            .parse(&spec)
            .map_err(|e| e.to_string())?;
        graph.validate().map_err(|e| e.to_string())?;
        Ok(Self {
            graph,
            sample_rate,
            next_sample: 0,
            speed: playback_speed,
            until_first_output: Some(Vec::new()),
            out_frame: ffmpeg::frame::Audio::empty(),
        })
    }

    pub(super) fn process(&mut self, samples: &[f32], end: bool) -> Result<Vec<f32>, String> {
        let frames = samples.len() / CHANNELS;
        let mut input = ffmpeg::frame::Audio::new(
            codec::F32_PLANAR,
            frames,
            ffmpeg::channel_layout::ChannelLayout::STEREO,
        );
        input.set_rate(self.sample_rate);
        input.set_pts(Some(self.next_sample));
        self.next_sample = self.next_sample.saturating_add(frames as i64);
        for c in 0..CHANNELS {
            for (dst, src) in input
                .plane_mut::<f32>(c)
                .iter_mut()
                .zip(samples.as_chunks::<CHANNELS>().0)
            {
                *dst = src[c];
            }
        }
        let mut source = self.graph.get("in").expect("validated audio source");
        source.source().add(&input).map_err(|e| e.to_string())?;
        if end {
            source.source().flush().map_err(|e| e.to_string())?;
        }
        let mut sink = self.graph.get("out").expect("validated audio sink");
        let mut output = Vec::new();
        loop {
            match sink.sink().frame(&mut self.out_frame) {
                Ok(()) => {
                    if let Err(error) =
                        codec::append_frame_f32(&self.out_frame, 0, true, &mut output)
                    {
                        tracing::warn!("Skipping resampled audio frame: {error}");
                    }
                }
                Err(ffmpeg::Error::Eof) => break,
                Err(ffmpeg::Error::Other { errno }) if errno == EAGAIN => break,
                Err(error) => return Err(error.to_string()),
            }
        }
        if output.is_empty() {
            if let Some(first) = &mut self.until_first_output {
                first.extend_from_slice(samples);
                if end {
                    let duration =
                        time_from_sample_frame((first.len() / CHANNELS) as u64, self.sample_rate);
                    let frames = shrimply_project_document::project::unscaled_time_delta(
                        duration, self.speed,
                    )
                    .as_frame_ceil(Fraction::from(self.sample_rate));
                    output = naive_speed_samples(first, self.speed, frames as usize);
                }
            }
        } else {
            self.until_first_output = None;
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tempo_tests {
    use super::*;

    #[test]
    fn playback_tempo_keeps_audio_contiguous_across_input_batches() {
        ffmpeg::init().expect("FFmpeg");
        let sample_rate = 48_000;
        let input = (0..sample_rate)
            .flat_map(|frame| {
                let phase = std::f32::consts::TAU * 440.0 * frame as f32 / sample_rate as f32;
                [phase.sin() * 0.5; CHANNELS]
            })
            .collect::<Vec<_>>();
        for speed in [Fraction::new_raw(3, 4), Fraction::new_raw(3, 2)] {
            let mut short = TempoFilter::new(speed, sample_rate).expect("pitch filter");
            let short = short.process(&input[..960 * CHANNELS], true).unwrap();
            assert!(short.iter().any(|sample| sample.abs() >= 0.1));
            let mut tempo = TempoFilter::new(speed, sample_rate).expect("pitch filter");
            let mut chunks = input.chunks(3840 * CHANNELS).peekable();
            let mut output = Vec::new();
            while let Some(chunk) = chunks.next() {
                output.extend(tempo.process(chunk, chunks.peek().is_none()).unwrap());
            }
            let expected = shrimply_project_document::project::unscaled_time_delta(
                Time::from_seconds(1),
                speed,
            )
            .as_sample_frame(sample_rate) as usize;
            let frames = output.len() / CHANNELS;
            assert!(
                frames.abs_diff(expected) < 1600,
                "tempo output length at {speed}"
            );
            for window in output.as_chunks::<{ 128 * CHANNELS }>().0 {
                assert!(
                    window.iter().any(|sample| sample.abs() >= 0.1),
                    "silent block at {speed}"
                );
            }
        }
    }
}

pub(crate) fn reverse_stereo_frames(samples: &mut [f32]) {
    samples.as_chunks_mut::<CHANNELS>().0.reverse();
}
