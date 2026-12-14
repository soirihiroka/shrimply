use std::collections::VecDeque;

use ffmpeg_next as ffmpeg;
use hashbrown::{HashMap, HashSet, hash_map::Entry};
use libc::EAGAIN;
use panko_core::{Fraction, time_from_sample_frame};
use shrimply_asset::AssetSnapshot;
use shrimply_project_document::project::{
    AUDIO_TRACK_GAIN_MAX_DB, AUDIO_TRACK_GAIN_MIN_DB, AudioClipTransitionCurve, AudioGenerator,
    AudioItem, AudioSource, AudioSpeedMethod, AudioTrack, AudioWaveform, Project, RepeatStrategy,
    SequenceReference, Time, audio_source_time_at, default_playback_speed, fraction_denominator,
    fraction_numerator, playback_speed_is_negative, playback_speed_is_zero,
    playback_speed_or_default, scaled_time_delta,
};
use shrimply_property_model::timeline_value::TimelineBase;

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
    sample_rate: u32,
    modifier_hash: u64,
    effects: super::effects::Processor,
    processed_until_frame: Option<u64>,
    effect_input_until_frame: Option<u64>,
}

enum SessionSource {
    Decoder(Box<AudioDecoderSession>),
    Generator {
        source_hash: u64,
        next_source_frame: Option<u64>,
        phase: f32,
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

#[derive(Default)]
pub(crate) struct MixScratch {
    track: Vec<f32>,
    item: Vec<f32>,
    sequence_stack: Vec<uuid::Uuid>,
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
            false,
        )?;
    }
    Ok(mixed)
}

pub(super) fn mix_project_selected_into(
    project: &Project,
    sessions: &mut HashMap<AudioSourceKey, AudioRenderSession>,
    indices: &[usize],
    start_frame: u64,
    frame_count: usize,
    sample_rate: u32,
    out: &mut Vec<f32>,
    scratch: &mut MixScratch,
) {
    out.resize(frame_count * CHANNELS, 0.0);
    out.fill(0.0);
    let _ = mix_tracks_into(
        project,
        indices.iter().map(|&i| &project.audio_tracks[i]),
        sessions,
        out,
        start_frame,
        sample_rate,
        scratch,
        true,
    );
}

#[allow(clippy::too_many_arguments)]
fn mix_tracks_into<'a>(
    project: &Project,
    tracks: impl Iterator<Item = &'a AudioTrack>,
    sessions: &mut HashMap<AudioSourceKey, AudioRenderSession>,
    mixed: &mut [f32],
    start_frame: u64,
    sample_rate: u32,
    scratch: &mut MixScratch,
    ignore_errors: bool,
) -> Result<(), String> {
    let end_frame = start_frame.saturating_add((mixed.len() / CHANNELS) as u64);
    for track in tracks {
        if !track.enabled {
            continue;
        }
        let gain_db = track
            .gain_db
            .clamp(AUDIO_TRACK_GAIN_MIN_DB, AUDIO_TRACK_GAIN_MAX_DB);
        if gain_db == 0.0 {
            if let Err(error) = mix_track_range(
                project,
                track,
                sessions,
                mixed,
                start_frame,
                end_frame,
                sample_rate,
                scratch,
            ) {
                if ignore_errors {
                    tracing::warn!("Could not mix audio track: {error}");
                } else {
                    return Err(error);
                }
            }
            continue;
        }
        let mut track_buf = std::mem::take(&mut scratch.track);
        track_buf.resize(mixed.len(), 0.0);
        track_buf.fill(0.0);
        let result = mix_track_range(
            project,
            track,
            sessions,
            &mut track_buf,
            start_frame,
            end_frame,
            sample_rate,
            scratch,
        );
        let gain = super::effects::db_gain(gain_db);
        mix_samples_scaled(mixed, 0, &track_buf, gain);
        scratch.track = track_buf;
        if let Err(error) = result {
            if ignore_errors {
                tracing::warn!("Could not mix audio track: {error}");
            } else {
                return Err(error);
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn mix_track_range(
    project: &Project,
    track: &AudioTrack,
    sessions: &mut HashMap<AudioSourceKey, AudioRenderSession>,
    mixed: &mut [f32],
    start_frame: u64,
    end_frame: u64,
    sample_rate: u32,
    scratch: &mut MixScratch,
) -> Result<(), String> {
    if !track.enabled {
        return Ok(());
    }
    for (item_index, item) in track.items.iter().enumerate() {
        if !item.enabled {
            continue;
        }
        let (incoming_tx, outgoing_tx) = audio_clip_transitions_for_item(&track.items, item_index);
        let effective_start = incoming_tx.map_or(item.start, |t| {
            item.start
                .saturating_sub(crate::math::clip_transition_half_duration(t.duration))
        });
        let effective_end = outgoing_tx.map_or(item.end, |t| {
            item.end
                .saturating_add(crate::math::clip_transition_half_duration(t.duration))
        });
        let overlap_start = start_frame.max(effective_start.as_sample_frame(sample_rate));
        let overlap_end = end_frame.min(effective_end.as_sample_frame(sample_rate));
        if overlap_start >= overlap_end {
            continue;
        }
        let extended_item = ((incoming_tx.is_some() || outgoing_tx.is_some())
            && (overlap_start < item.start.as_sample_frame(sample_rate)
                || overlap_end > item.end.as_sample_frame(sample_rate)))
        .then(|| {
            let mut value = item.clone();
            value.repeat_strategy = RepeatStrategy::Empty;
            if overlap_end > item.end.as_sample_frame(sample_rate) {
                value.end = effective_end;
            }
            value
        });
        let render_item = extended_item.as_ref().unwrap_or(item);
        let cached_item = super::modifier_cache::effective_item(render_item)?;
        let render_item = cached_item.as_ref().unwrap_or(render_item);

        let mut item_buf = std::mem::take(&mut scratch.item);
        let range = if let AudioSource::FoldedSequence(reference) = &render_item.source {
            let res = mix_folded_sequence_item(
                project,
                render_item,
                *reference,
                sessions,
                overlap_start,
                overlap_end,
                sample_rate,
                scratch,
                &mut item_buf,
            );
            match res {
                Ok(len) => 0..len,
                Err(e) => {
                    scratch.item = item_buf;
                    return Err(e);
                }
            }
        } else {
            if !matches!(render_item.source, AudioSource::Generator(_))
                && render_item.file.as_os_str().is_empty()
            {
                scratch.item = item_buf;
                continue;
            }
            let session = match sessions.entry(AudioSourceKey::new(render_item)) {
                Entry::Occupied(entry) => {
                    shrimply_profiling::increment("Volume decoder cache / Hit");
                    entry.into_mut()
                }
                Entry::Vacant(entry) => {
                    shrimply_profiling::increment("Volume decoder cache / Miss");
                    let _m = shrimply_profiling::measure("Volume sampling / Open decoder");
                    let session = match AudioRenderSession::new(render_item, sample_rate) {
                        Ok(s) => s,
                        Err(e) => {
                            scratch.item = item_buf;
                            return Err(format!("could not open audio item {}: {e}", item.id));
                        }
                    };
                    entry.insert(session)
                }
            };
            let needed = overlap_end.saturating_sub(overlap_start) as usize;
            let _m = shrimply_profiling::measure("Volume sampling / Decode item");
            match session.render_processed_item_frames(
                render_item,
                overlap_start,
                needed,
                &mut item_buf,
            ) {
                Ok(r) => r,
                Err(e) => {
                    scratch.item = item_buf;
                    return Err(format!("could not render audio item {}: {e}", item.id));
                }
            }
        };

        let slice = &mut item_buf[range];
        for transition in [incoming_tx, outgoing_tx].into_iter().flatten() {
            apply_audio_clip_transition_gain(slice, transition, overlap_start, sample_rate);
        }
        mix_samples_scaled(
            mixed,
            overlap_start.saturating_sub(start_frame) as usize,
            slice,
            1.0,
        );
        scratch.item = item_buf;
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct ActiveAudioClipTransition {
    cut: Time,
    duration: Time,
    curve: AudioClipTransitionCurve,
    incoming: bool,
}

fn audio_clip_transitions_for_item(
    items: &[AudioItem],
    item_index: usize,
) -> (
    Option<ActiveAudioClipTransition>,
    Option<ActiveAudioClipTransition>,
) {
    let item = &items[item_index];
    let link = |from: &AudioItem, to: &AudioItem, incoming: bool| {
        let t = from.transitions.to_next.as_ref()?;
        (t.target_item_id == to.id && from.end == to.start).then_some(ActiveAudioClipTransition {
            cut: to.start,
            duration: t.duration,
            curve: t.curve,
            incoming,
        })
    };
    let incoming = item_index
        .checked_sub(1)
        .and_then(|i| items.get(i))
        .and_then(|prev| link(prev, item, true));
    let outgoing = items
        .get(item_index + 1)
        .and_then(|next| link(item, next, false));
    (incoming, outgoing)
}

fn apply_audio_clip_transition_gain(
    samples: &mut [f32],
    transition: ActiveAudioClipTransition,
    timeline_start_frame: u64,
    sample_rate: u32,
) {
    let half = crate::math::clip_transition_half_duration(transition.duration);
    let transition_start = transition
        .cut
        .saturating_sub(half)
        .as_sample_frame(sample_rate);
    let transition_frames = transition.duration.as_sample_frame(sample_rate).max(1);
    let transition_end = transition_start.saturating_add(transition_frames);
    let chunks = samples.as_chunks_mut::<CHANNELS>().0;
    let skip = transition_start
        .saturating_sub(timeline_start_frame)
        .min(chunks.len() as u64) as usize;
    let end = transition_end
        .saturating_sub(timeline_start_frame)
        .min(chunks.len() as u64) as usize;
    let inv_frames = 1.0 / transition_frames as f32;
    for (offset, ch) in chunks[skip..end].iter_mut().enumerate() {
        let timeline_frame = timeline_start_frame.saturating_add((skip + offset) as u64);
        let progress = timeline_frame.saturating_sub(transition_start) as f32 * inv_frames;
        let (outgoing, incoming) =
            crate::math::audio_clip_transition_gains(transition.curve, progress);
        let gain = if transition.incoming {
            incoming
        } else {
            outgoing
        };
        ch[0] *= gain;
        ch[1] *= gain;
    }
    if !transition.incoming && end < chunks.len() {
        chunks[end..].fill([0.0; CHANNELS]);
    }
}

#[allow(clippy::too_many_arguments)]
fn mix_folded_sequence_item(
    project: &Project,
    item: &AudioItem,
    reference: SequenceReference,
    sessions: &mut HashMap<AudioSourceKey, AudioRenderSession>,
    start_frame: u64,
    end_frame: u64,
    sample_rate: u32,
    scratch: &mut MixScratch,
    output: &mut Vec<f32>,
) -> Result<usize, String> {
    if scratch.sequence_stack.contains(&reference.sequence_id) {
        return Err(format!(
            "cyclic folded sequence reference involving {}",
            reference.sequence_id
        ));
    }
    let sequence = project
        .folded_sequence(reference.sequence_id)
        .ok_or_else(|| format!("missing folded sequence {}", reference.sequence_id))?;
    let frame_count = end_frame.saturating_sub(start_frame) as usize;
    let timeline_start = time_from_sample_frame(start_frame, sample_rate);
    let timeline_end = time_from_sample_frame(end_frame, sample_rate);

    let contiguous_start = (timeline_start >= item.start
        && !playback_speed_is_zero(item.playback_speed)
        && playback_speed_or_default(item.playback_speed) == default_playback_speed())
    .then(|| contiguous_source_range(item, timeline_start, timeline_end))
    .flatten()
    .map(|(start, _)| start.as_sample_frame(sample_rate));

    let (source_start, source_count, remapped) = if let Some(start) = contiguous_start {
        (start, frame_count, None)
    } else {
        let source_frames: Vec<_> = (start_frame..end_frame)
            .map(|frame| {
                audio_source_time_at(item, time_from_sample_frame(frame, sample_rate))
                    .map(|time| time.as_sample_frame(sample_rate))
            })
            .collect();
        let Some(start) = source_frames.iter().flatten().copied().min() else {
            output.resize(frame_count * CHANNELS, 0.0);
            output.fill(0.0);
            return Ok(frame_count * CHANNELS);
        };
        let end = source_frames
            .iter()
            .flatten()
            .copied()
            .max()
            .unwrap_or(start)
            .saturating_add(1);
        (
            start,
            end.saturating_sub(start) as usize,
            Some(source_frames),
        )
    };
    scratch.sequence_stack.push(reference.sequence_id);
    if let Some(source_frames) = remapped {
        let mut nested = vec![0.0; source_count * CHANNELS];
        let res = mix_tracks_into(
            project,
            sequence.audio_tracks.iter(),
            sessions,
            &mut nested,
            source_start,
            sample_rate,
            scratch,
            false,
        );
        scratch.sequence_stack.pop();
        res?;
        output.resize(source_frames.len() * CHANNELS, 0.0);
        output.fill(0.0);
        for (frame, source) in source_frames.into_iter().enumerate() {
            if let Some(src) = source {
                let src = src.saturating_sub(source_start) as usize * CHANNELS;
                if src + 1 < nested.len() {
                    output[frame * CHANNELS..frame * CHANNELS + CHANNELS]
                        .copy_from_slice(&nested[src..src + CHANNELS]);
                }
            }
        }
    } else {
        output.resize(frame_count * CHANNELS, 0.0);
        output.fill(0.0);
        let res = mix_tracks_into(
            project,
            sequence.audio_tracks.iter(),
            sessions,
            output,
            source_start,
            sample_rate,
            scratch,
            false,
        );
        scratch.sequence_stack.pop();
        res?;
    }
    if modifier_hash(item) != 0 {
        let local_start = timeline_start.saturating_sub(item.start);
        super::effects::Processor::new(item, sample_rate)?.process(output, item, local_start)?;
    }
    apply_transition_gain(output, item, start_frame, sample_rate);
    Ok(output.len())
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
            self.scratch.sequence_stack.clear();
            mix_tracks_into(
                self.project,
                std::iter::once(*track),
                sessions,
                &mut mixed,
                self.timeline_start,
                self.sample_rate,
                &mut self.scratch,
                false,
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
        cancelled: impl FnMut() -> bool + Send + 'static,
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

fn modifier_hash(item: &AudioItem) -> u64 {
    if item.modifiers.is_empty()
        && item.gain.decibels.expression.is_none()
        && matches!(item.gain.decibels.base, TimelineBase::Const(db) if db == 0.0)
    {
        0
    } else {
        super::json_hash(&(&item.gain, &item.modifiers)) | 1
    }
}

impl AudioRenderSession {
    fn new(item: &AudioItem, sample_rate: u32) -> Result<Self, String> {
        Self::new_with_interrupt(item, sample_rate, || false)
    }

    fn new_with_interrupt(
        item: &AudioItem,
        sample_rate: u32,
        cancelled: impl FnMut() -> bool + Send + 'static,
    ) -> Result<Self, String> {
        let source = match &item.source {
            AudioSource::Generator(generator) => SessionSource::Generator {
                source_hash: super::json_hash(generator),
                next_source_frame: None,
                phase: 0.0,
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
            modifier_hash: modifier_hash(item),
            effects: super::effects::Processor::new(item, sample_rate)?,
            processed_until_frame: None,
            effect_input_until_frame: None,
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
            *self = Self::new(item, self.sample_rate)?;
        }
        if let SessionSource::Decoder(dec) = &self.source {
            dec.source.ensure_current()?;
        }

        let mod_hash = modifier_hash(item);
        let gen_hash = match &item.source {
            AudioSource::Generator(g) => Some(super::json_hash(g)),
            _ => None,
        };
        let source_changed = matches!(
            (&self.source, gen_hash),
            (SessionSource::Generator { source_hash, .. }, Some(next)) if *source_hash != next
        );
        let discontinuous = source_changed
            || self.modifier_hash != mod_hash
            || self.processed_until_frame != Some(timeline_start_frame);
        if discontinuous {
            shrimply_profiling::increment("Volume sampling / Discontinuity");
            {
                let _m = shrimply_profiling::measure("Volume sampling / Reinitialize effects");
                self.effects = super::effects::Processor::new(item, self.sample_rate)?;
            }
            self.modifier_hash = mod_hash;
            if let (
                SessionSource::Generator {
                    source_hash,
                    next_source_frame,
                    ..
                },
                Some(next),
            ) = (&mut self.source, gen_hash)
            {
                *source_hash = next;
                *next_source_frame = None;
            }
        } else {
            shrimply_profiling::increment("Volume sampling / Continuous");
        }

        let latency = self.effects.latency_frames();
        let item_start = item.start.as_sample_frame(self.sample_rate);
        let warmup = if discontinuous {
            self.effects
                .warmup_frames()
                .min(timeline_start_frame.saturating_sub(item_start) as usize)
        } else {
            0
        };
        let extra_latency = if discontinuous { latency } else { 0 };
        let input_start = if discontinuous {
            timeline_start_frame.saturating_sub(warmup as u64)
        } else {
            self.effect_input_until_frame
                .unwrap_or(timeline_start_frame)
        };
        let input_frames = frame_count
            .saturating_add(warmup)
            .saturating_add(extra_latency);

        match (&mut self.source, &item.source) {
            (
                SessionSource::Generator {
                    next_source_frame,
                    phase,
                    ..
                },
                AudioSource::Generator(generator),
            ) => generate_frames(
                generator,
                item,
                self.sample_rate,
                next_source_frame,
                phase,
                input_start,
                input_frames,
                samples,
            ),
            (SessionSource::Decoder(dec), _) => {
                let _m = shrimply_profiling::measure("Volume sampling / Decode samples");
                dec.decode_item_frames_padded(item, input_start, input_frames, samples)?;
            }
            _ => return Err("audio render session source changed unexpectedly".to_string()),
        }

        let local_start =
            time_from_sample_frame(input_start, self.sample_rate).saturating_sub(item.start);
        {
            let _m = shrimply_profiling::measure("Volume sampling / Apply effects");
            self.effects.process(samples, item, local_start)?;
        }
        apply_transition_gain(samples, item, input_start, self.sample_rate);

        let discard = warmup.saturating_add(extra_latency).saturating_mul(CHANNELS);
        let end = discard.saturating_add(frame_count * CHANNELS);
        if samples.len() < end {
            samples.resize(end, 0.0);
        }
        self.processed_until_frame = Some(timeline_start_frame.saturating_add(frame_count as u64));
        self.effect_input_until_frame = Some(input_start.saturating_add(input_frames as u64));
        Ok(discard..end)
    }
}

#[allow(clippy::too_many_arguments)]
fn generate_frames(
    generator: &AudioGenerator,
    item: &AudioItem,
    sample_rate: u32,
    next_source_frame: &mut Option<u64>,
    phase: &mut f32,
    start_frame: u64,
    frame_count: usize,
    output: &mut Vec<f32>,
) {
    if *next_source_frame != Some(start_frame) {
        *phase = 0.0;
    }
    let item_start = item.start.as_sample_frame(sample_rate);
    let sr = sample_rate.max(1);
    let max_freq = sample_rate as f32 * 0.45;
    let freq_step = |t| generator.frequency_hz.value_at(t).clamp(1.0, max_freq) / sr as f32;
    let seed_at = |t| generator.seed.value_at(t).round().max(0.0) as u32;
    let fixed = [
        &generator.frequency_hz,
        &generator.pulse_width,
        &generator.seed,
    ]
    .into_iter()
    .all(|v| matches!(v.base, TimelineBase::Const(_)) && v.expression.is_none())
    .then(|| {
        (
            freq_step(Time::ZERO),
            generator.pulse_width.value_at(Time::ZERO),
            seed_at(Time::ZERO),
        )
    });
    output.clear();
    output.reserve(frame_count.saturating_mul(CHANNELS));
    macro_rules! fill_wave {
        ($eval:expr) => {
            for frame in 0..frame_count {
                let timeline_frame = start_frame.saturating_add(frame as u64);
                let local_frame = (i128::from(timeline_frame) - i128::from(item_start))
                    .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
                let (step, pulse_width, seed) = fixed.unwrap_or_else(|| {
                    let t = Time::from_fraction(local_frame, i64::from(sr));
                    (freq_step(t), generator.pulse_width.value_at(t), seed_at(t))
                });
                let sample = $eval(*phase, step, pulse_width, seed, local_frame);
                *phase = (*phase + step).fract();
                output.extend([sample, sample]);
            }
        };
    }
    match generator.waveform {
        AudioWaveform::Sine => fill_wave!(|p, _, _, _, _| crate::math::audio_sine_sample(p)),
        AudioWaveform::SquarePulse => {
            fill_wave!(|p, s, pw, _, _| crate::math::audio_square_pulse_sample(p, s, pw));
        }
        AudioWaveform::Triangle => {
            fill_wave!(|p, _, _, _, _| crate::math::audio_triangle_sample(p));
        }
        AudioWaveform::Sawtooth => {
            fill_wave!(|p, s, _, _, _| crate::math::audio_sawtooth_sample(p, s));
        }
        AudioWaveform::WhiteNoise => {
            fill_wave!(|_, _, _, seed, f| crate::math::audio_white_noise_sample(seed, f));
        }
        AudioWaveform::PinkNoise => {
            fill_wave!(|_, _, _, seed, f| crate::math::audio_pink_noise_sample(seed, f));
        }
        AudioWaveform::BrownNoise => {
            fill_wave!(|_, _, _, seed, f| crate::math::audio_brown_noise_sample(seed, f));
        }
    }
    *next_source_frame = Some(start_frame.saturating_add(frame_count as u64));
}

impl AudioDecoderSession {
    fn new(
        item: &AudioItem,
        sample_rate: u32,
        mut cancelled: impl FnMut() -> bool + Send + 'static,
    ) -> Result<Self, String> {
        let source = item.file.snapshot()?;
        let pneuma_source = super::pneuma::source(item, &source, &mut cancelled)?;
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
        if playback_speed_is_zero(item.playback_speed) {
            samples.clear();
            samples.resize(frame_count * CHANNELS, 0.0);
            return Ok(());
        }
        let playback_speed = playback_speed_or_default(item.playback_speed);
        let timeline_start = time_from_sample_frame(timeline_start_frame, self.sample_rate);
        let timeline_end = time_from_sample_frame(
            timeline_start_frame.saturating_add(frame_count as u64),
            self.sample_rate,
        );
        let Some((source_start_time, source_end_time)) =
            contiguous_source_range(item, timeline_start, timeline_end)
        else {
            *samples =
                self.decode_repeated_item_frames(item, timeline_start_frame, frame_count)?;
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
            samples.reverse();
            for frame in samples.as_chunks_mut::<CHANNELS>().0 {
                frame.swap(0, 1);
            }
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
                if first_len < dst.len() {
                    dst[first_len..].copy_from_slice(&back[..dst.len() - first_len]);
                }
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
        if item.speed_method == AudioSpeedMethod::PreservePitch {
            let playback_speed = playback_speed_or_default(item.playback_speed);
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

fn mix_samples_scaled(mixed: &mut [f32], destination_frame: usize, samples: &[f32], gain: f32) {
    let dst = destination_frame * CHANNELS;
    let len = mixed.len().saturating_sub(dst).min(samples.len()) / CHANNELS * CHANNELS;
    if gain == 1.0 {
        for (d, &s) in mixed[dst..dst + len].iter_mut().zip(&samples[..len]) {
            *d += s;
        }
    } else {
        for (d, &s) in mixed[dst..dst + len].iter_mut().zip(&samples[..len]) {
            *d += s * gain;
        }
    }
}

fn apply_transition_gain(
    samples: &mut [f32],
    item: &AudioItem,
    timeline_start_frame: u64,
    sample_rate: u32,
) {
    let chunks = samples.as_chunks_mut::<CHANNELS>().0;
    if chunks.is_empty() {
        return;
    }
    let chunk_end_frame = timeline_start_frame.saturating_add(chunks.len() as u64);
    let mut apply_range = |start: Time, end: Time| {
        let s = start
            .as_sample_frame(sample_rate)
            .max(timeline_start_frame)
            .min(chunk_end_frame);
        let e = end
            .as_sample_frame(sample_rate)
            .saturating_add(1)
            .max(timeline_start_frame)
            .min(chunk_end_frame);
        let lo = (s - timeline_start_frame) as usize;
        let hi = (e - timeline_start_frame) as usize;
        for (i, ch) in chunks[lo..hi].iter_mut().enumerate() {
            let pos = time_from_sample_frame(s + i as u64, sample_rate);
            let gain = item.transition_gain(pos);
            ch[0] *= gain;
            ch[1] *= gain;
        }
    };
    if let Some(t) = item
        .transitions
        .intro
        .as_ref()
        .filter(|t| t.duration > Time::ZERO)
    {
        apply_range(item.start, item.start.saturating_add(t.duration));
    }
    if let Some(t) = item
        .transitions
        .outro
        .as_ref()
        .filter(|t| t.duration > Time::ZERO)
    {
        apply_range(item.end.saturating_sub(t.duration), item.end);
    }
}

pub(crate) fn scaled_frame_count(frames: usize, playback_speed: Fraction) -> usize {
    let num = u128::from(fraction_numerator(playback_speed).unsigned_abs().max(1));
    let den = u128::from(fraction_denominator(playback_speed).unsigned_abs().max(1));
    (frames as u128)
        .saturating_mul(num)
        .div_ceil(den)
        .min(usize::MAX as u128) as usize
}

fn contiguous_source_range(
    item: &AudioItem,
    timeline_start: Time,
    timeline_end: Time,
) -> Option<(Time, Time)> {
    let map = |t: Time| {
        item.time_offset.saturating_add(scaled_time_delta(
            t.saturating_sub(item.start),
            item.playback_speed,
        ))
    };
    let (start, end) = (map(timeline_start), map(timeline_end));
    let ordered = if playback_speed_is_negative(item.playback_speed) {
        start >= end
    } else {
        start <= end
    };
    (start >= Time::ZERO
        && start < item.source_duration
        && end >= Time::ZERO
        && end <= item.source_duration
        && ordered)
        .then_some((start, end))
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
