//! Sample-accurate track mixing shared by the native and browser decoders.
use super::{
    CHANNELS,
    project::{
        AUDIO_TRACK_GAIN_MAX_DB, AUDIO_TRACK_GAIN_MIN_DB, AudioClipTransitionCurve, AudioItem,
        AudioRole, AudioSource, AudioTrack, Project, RepeatStrategy, SpeedCurve, Time,
        audio_source_time_at, playback_speed_const, playback_speed_is_default,
        playback_speed_is_negative, repeat_source_secs, scaled_time_delta,
    },
};
use panko_core::time_from_sample_frame;
use panko_media::audio::Ducking;
pub use shrimply_audio_modifiers::dsp::db_gain;
use std::hash::Hasher;

/// Keep shared audio tracks without retaining video or editor state.
pub fn audio_snapshot(project: &Project) -> Project {
    Project {
        fps: project.fps,
        canvas_size: project.canvas_size,
        text_files: project.text_files.clone(),
        asset_files: project.asset_files.clone(),
        project_http_assets: project.project_http_assets.clone(),
        captured_http_assets: project.captured_http_assets.clone(),
        asset_source_revision: project.asset_source_revision,
        audio_tracks: project.audio_tracks.clone(),
        folded_sequences: project
            .folded_sequences
            .iter()
            .map(|s| super::project::FoldedSequence {
                name: Default::default(),
                id: s.id,
                comment_tracks: Vec::new(),
                audio_tracks: s.audio_tracks.clone(),
                video_tracks: Vec::new(),
            })
            .collect(),
        ..Default::default()
    }
}

pub trait Sources {
    fn render(
        &mut self,
        item: &AudioItem,
        start: u64,
        frames: usize,
        rate: u32,
        samples: &mut Vec<f32>,
    ) -> Result<std::ops::Range<usize>, String>;
}

/// Decoder and effect state for one immutable project snapshot. Start with
/// fresh scratch when replacing the project, even if clip IDs are unchanged.
#[derive(Default)]
pub struct MixScratch {
    has_background: Option<bool>,
    background: Vec<f32>,
    envelopes: hashbrown::HashMap<Vec<uuid::Uuid>, (u64, u32, Ducking)>,
    item: Vec<f32>,
    sequence_stack: Vec<uuid::Uuid>,
    parents: hashbrown::HashMap<uuid::Uuid, (ItemProcessor, Option<super::score::Score>)>,
}

pub fn mix_tracks_into<'a>(
    project: &Project,
    tracks: impl Iterator<Item = &'a AudioTrack> + Clone,
    sessions: &mut impl Sources,
    mixed: &mut [f32],
    start_frame: u64,
    sample_rate: u32,
    scratch: &mut MixScratch,
) -> Result<(), String> {
    mix_tracks_with(
        project,
        tracks,
        MixOutput::Combined(mixed),
        start_frame,
        sample_rate,
        scratch,
        |block, _, track| block.add_track(track, sessions),
    )
}

pub enum MixOutput<'a> {
    Combined(&'a mut [f32]),
    /// Web Audio must also include the signal from streaming elements.
    Separate(&'a mut [f32], &'a mut [f32]),
}

pub fn needs_ducking<'a>(tracks: impl Iterator<Item = &'a AudioTrack>) -> bool {
    let mut roles = tracks
        .filter(|t| t.enabled)
        .flat_map(|t| &t.items)
        .filter(|i| i.enabled)
        .map(|i| i.role);
    roles
        .next()
        .is_some_and(|first| roles.any(|role| role != first))
}

/// All tracks contribute to one envelope, including when the caller keeps
/// independent decoder sessions per track.
pub fn mix_tracks_with<'a>(
    project: &Project,
    tracks: impl Iterator<Item = &'a AudioTrack> + Clone,
    output: MixOutput<'_>,
    start: u64,
    rate: u32,
    scratch: &mut MixScratch,
    mut render: impl FnMut(&mut MixBlock<'_>, usize, &'a AudioTrack) -> Result<(), String>,
) -> Result<(), String> {
    let mut render_all = |block: &mut MixBlock<'_>| {
        for (index, track) in tracks.clone().enumerate().filter(|(_, t)| t.enabled) {
            render(block, index, track)?;
        }
        Ok(())
    };
    let (mixed, separate) = match output {
        MixOutput::Combined(mixed) => (mixed, None),
        MixOutput::Separate(primary, background) => (primary, Some(background)),
    };
    // Avoid a second timeline scan per buffer for projects without ducking.
    if separate.is_some()
        || !*scratch.has_background.get_or_insert_with(|| {
            project
                .audio_items()
                .any(|i| i.enabled && i.role == AudioRole::Background)
        })
        || !needs_ducking(tracks.clone())
    {
        return render_all(&mut MixBlock {
            project,
            primary: mixed,
            background: separate.unwrap_or_default(),
            start,
            rate,
            scratch,
        });
    }
    // Distinguish repeated sequence instances and selected-track analysis.
    let key = scratch
        .sequence_stack
        .iter()
        .copied()
        .chain(tracks.clone().map(|t| t.id))
        .collect::<Vec<_>>();
    let (mut envelope, history) = match scratch.envelopes.remove(&key) {
        Some((next, hz, state)) if next == start && hz == rate => (state, 0),
        _ => {
            let state = Ducking::new(rate);
            let history = start.min(state.history());
            (state, history)
        }
    };
    let mut preroll = Vec::new();
    let primary = if history == 0 {
        &mut *mixed
    } else {
        preroll.resize(history as usize * CHANNELS + mixed.len(), 0.);
        &mut preroll[..]
    };
    let mut background = std::mem::take(&mut scratch.background);
    background.resize(primary.len(), 0.);
    background.fill(0.);
    render_all(&mut MixBlock {
        project,
        primary,
        background: &mut background,
        start: start - history,
        rate,
        scratch,
    })?;
    envelope.mix(primary, &background);
    scratch.background = background;
    if history != 0 {
        mixed.copy_from_slice(&preroll[history as usize * CHANNELS..]);
    }
    scratch.envelopes.insert(
        key,
        (start + (mixed.len() / CHANNELS) as u64, rate, envelope),
    );
    Ok(())
}

pub struct MixBlock<'a> {
    project: &'a Project,
    primary: &'a mut [f32],
    background: &'a mut [f32],
    start: u64,
    rate: u32,
    scratch: &'a mut MixScratch,
}

impl MixBlock<'_> {
    pub fn add_track(
        &mut self,
        track: &AudioTrack,
        sessions: &mut impl Sources,
    ) -> Result<(), String> {
        let project = self.project;
        let scratch = &mut *self.scratch;
        let start_frame = self.start;
        let sample_rate = self.rate;
        let end_frame = start_frame.saturating_add((self.primary.len() / CHANNELS) as u64);
        let gain = db_gain(
            track
                .gain_db
                .clamp(AUDIO_TRACK_GAIN_MIN_DB, AUDIO_TRACK_GAIN_MAX_DB),
        );
        for (item_index, item) in track.items.iter().enumerate() {
            if !item.enabled {
                continue;
            }
            let ClipTiming {
                start: effective_start,
                end: effective_end,
                incoming: incoming_tx,
                outgoing: outgoing_tx,
            } = clip_timing(&track.items, item_index);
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
            #[cfg(not(target_arch = "wasm32"))]
            let cached_item = super::modifier_cache::effective_item(render_item)?;
            #[cfg(not(target_arch = "wasm32"))]
            let render_item = cached_item.as_ref().unwrap_or(render_item);
            let nested = render_item.needs_project_mix();
            if !nested
                && !matches!(render_item.source, AudioSource::Generator(_))
                && render_item.file.as_os_str().is_empty()
            {
                continue;
            }
            let mut item_buf = std::mem::take(&mut scratch.item);
            let rendered = (|| -> Result<std::ops::Range<usize>, String> {
                if nested {
                    return mix_project_item(
                        project,
                        render_item,
                        sessions,
                        overlap_start,
                        overlap_end,
                        sample_rate,
                        scratch,
                        &mut item_buf,
                    );
                }
                sessions.render(
                    render_item,
                    overlap_start,
                    (overlap_end - overlap_start) as usize,
                    sample_rate,
                    &mut item_buf,
                )
            })();
            if let Ok(range) = &rendered {
                let slice = &mut item_buf[range.clone()];
                for transition in [incoming_tx, outgoing_tx].into_iter().flatten() {
                    apply_audio_clip_transition_gain(slice, transition, overlap_start, sample_rate);
                }
                let mixed = if item.role == AudioRole::Background && !self.background.is_empty() {
                    &mut *self.background
                } else {
                    &mut *self.primary
                };
                mix_samples_scaled(
                    mixed,
                    overlap_start.saturating_sub(start_frame) as usize,
                    slice,
                    gain,
                );
            }
            scratch.item = item_buf;
            rendered?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct ActiveAudioClipTransition {
    cut: Time,
    duration: Time,
    curve: AudioClipTransitionCurve,
    incoming: bool,
}

pub struct ClipTiming {
    pub start: Time,
    pub end: Time,
    incoming: Option<ActiveAudioClipTransition>,
    outgoing: Option<ActiveAudioClipTransition>,
}

pub fn clip_timing(items: &[AudioItem], item_index: usize) -> ClipTiming {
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
    let effective_start = incoming.map_or(item.start, |t| {
        item.start
            .saturating_sub(crate::math::clip_transition_half_duration(t.duration))
    });
    let effective_end = outgoing.map_or(item.end, |t| {
        item.end
            .saturating_add(crate::math::clip_transition_half_duration(t.duration))
    });
    ClipTiming {
        start: effective_start,
        end: effective_end,
        incoming,
        outgoing,
    }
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
fn mix_project_item(
    project: &Project,
    item: &AudioItem,
    sessions: &mut impl Sources,
    start_frame: u64,
    end_frame: u64,
    sample_rate: u32,
    scratch: &mut MixScratch,
    output: &mut Vec<f32>,
) -> Result<std::ops::Range<usize>, String> {
    let mut adjusted;
    let (mut processor, mut score) = match scratch.parents.remove(&item.id) {
        Some(state) if state.0.sample_rate == sample_rate => state,
        _ => (ItemProcessor::new(item, sample_rate)?, None),
    };
    let mut changed = false;
    let mut item = item;
    let sequence = if let AudioSource::FoldedSequence(reference) = &item.source {
        if scratch.sequence_stack.contains(&item.id) {
            return Err(format!(
                "cyclic folded sequence reference involving {}",
                reference.sequence_id
            ));
        }
        let sequence = project
            .folded_sequence(reference.sequence_id)
            .ok_or_else(|| format!("missing folded sequence {}", reference.sequence_id))?;
        Some(sequence)
    } else {
        if item.repeat_strategy == RepeatStrategy::Hold
            && playback_speed_is_default(&item.playback_speed)
        {
            let duration = item
                .end
                .saturating_sub(item.start)
                .saturating_add(item.time_offset);
            if duration != item.source_duration {
                adjusted = item.clone();
                adjusted.source_duration = duration;
                item = &adjusted;
            }
        }
        // A transition may temporarily expose a different source duration.
        if score
            .as_ref()
            .is_none_or(|s| s.duration != item.source_duration)
        {
            score = Some(super::score::Score::new(project, item)?);
            changed = true;
        }
        None
    };
    let frame_count = end_frame.saturating_sub(start_frame) as usize;
    if sequence.is_some() {
        scratch.sequence_stack.push(item.id);
    }
    let result = processor.render(
        item,
        start_frame,
        frame_count,
        output,
        changed,
        |first, count, output, _| {
            output.resize(count * CHANNELS, 0.);
            output.fill(0.);
            let mut mix = |start, samples: &mut [f32]| {
                let Some(sequence) = sequence else {
                    return score.as_mut().unwrap().read(start, samples, sample_rate);
                };
                mix_tracks_into(
                    project,
                    sequence.audio_tracks.iter(),
                    sessions,
                    samples,
                    start,
                    sample_rate,
                    scratch,
                )
            };
            let timeline_start = time_from_sample_frame(first, sample_rate);
            if timeline_start >= item.start
                && playback_speed_is_default(&item.playback_speed)
                && let Some((start, _)) = contiguous_source_range(
                    item,
                    timeline_start,
                    time_from_sample_frame(first.saturating_add(count as u64), sample_rate),
                )
            {
                return mix(start.as_sample_frame(sample_rate), output);
            }
            // At a loop boundary two adjacent output samples can be hours apart
            // in the source. Never allocate or decode the intervening silence.
            let source_frames: Vec<_> = if playback_speed_const(&item.playback_speed).is_some() {
                (0..count)
                    .map(|offset| {
                        audio_source_time_at(
                            item,
                            time_from_sample_frame(
                                first.saturating_add(offset as u64),
                                sample_rate,
                            ),
                        )
                        .map(|time| time.as_sample_frame(sample_rate))
                    })
                    .collect()
            } else {
                let curve = SpeedCurve::new(&item.playback_speed);
                let sr = f64::from(sample_rate);
                let start_secs = item.start.as_secs_f64();
                let offset_secs = item.time_offset.as_secs_f64();
                let dur_secs = item.source_duration.as_secs_f64();
                (0..count)
                    .map(|offset| {
                        let local = first.saturating_add(offset as u64) as f64 / sr - start_secs;
                        if curve.speed_at_secs(local).abs() <= 1e-4 {
                            return None;
                        }
                        let elapsed = offset_secs + curve.integrate_secs(0.0, local);
                        let src_secs = repeat_source_secs(dur_secs, elapsed, item.repeat_strategy)?;
                        Some((src_secs * sr).max(0.0) as u64)
                    })
                    .collect()
            };
            let mut window = Vec::new();
            let mut cursor = 0;
            while cursor < count {
                let Some(start) = source_frames[cursor] else {
                    cursor += 1;
                    continue;
                };
                let (mut low, mut high) = (start, start);
                let begin = cursor;
                while let Some(&Some(src)) = source_frames.get(cursor) {
                    let (a, b) = (low.min(src), high.max(src));
                    if b - a >= count as u64 {
                        break;
                    }
                    (low, high) = (a, b);
                    cursor += 1;
                }
                window.resize((1 + (high - low) as usize) * CHANNELS, 0.);
                window.fill(0.);
                mix(low, &mut window)?;
                for (dst, source) in output.as_chunks_mut::<CHANNELS>().0[begin..cursor]
                    .iter_mut()
                    .zip(source_frames[begin..cursor].iter().flatten())
                {
                    *dst = window.as_chunks::<CHANNELS>().0[(*source - low) as usize];
                }
            }
            Ok(())
        },
    );
    if sequence.is_some() {
        scratch.sequence_stack.pop();
    }
    if result.is_ok() {
        scratch.parents.insert(item.id, (processor, score));
    }
    result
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
    let mut applied = 0;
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
        let lo = applied.max((s - timeline_start_frame) as usize);
        let hi = lo.max((e - timeline_start_frame) as usize);
        applied = hi;
        for (i, ch) in chunks[lo..hi].iter_mut().enumerate() {
            let pos = time_from_sample_frame(timeline_start_frame + (lo + i) as u64, sample_rate);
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

pub(crate) fn contiguous_source_range(
    item: &AudioItem,
    timeline_start: Time,
    timeline_end: Time,
) -> Option<(Time, Time)> {
    let speed = playback_speed_const(&item.playback_speed)?;
    let map = |t: Time| {
        item.time_offset
            .saturating_add(scaled_time_delta(t.signed_sub(item.start), speed))
    };
    let (start, end) = (map(timeline_start), map(timeline_end));
    let ordered = if playback_speed_is_negative(speed) {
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

fn modifier_hash(item: &AudioItem) -> u64 {
    if item.modifiers.is_empty() {
        0
    } else {
        shrimply_project_document::settings_hasher(&item.modifiers).finish() | 1
    }
}

/// Carries effect history, latency and warmup across contiguous audio blocks.
pub struct ItemProcessor {
    sample_rate: u32,
    modifier_hash: u64,
    effects: super::effects::Processor,
    processed_until_frame: Option<u64>,
    effect_input_until_frame: Option<u64>,
}
impl ItemProcessor {
    pub fn new(item: &AudioItem, sample_rate: u32) -> Result<Self, String> {
        Ok(Self {
            sample_rate,
            modifier_hash: modifier_hash(item),
            effects: super::effects::Processor::new(item, sample_rate)?,
            processed_until_frame: None,
            effect_input_until_frame: None,
        })
    }
    pub fn render(
        &mut self,
        item: &AudioItem,
        timeline_start_frame: u64,
        frame_count: usize,
        samples: &mut Vec<f32>,
        source_changed: bool,
        read: impl FnOnce(u64, usize, &mut Vec<f32>, bool) -> Result<(), String>,
    ) -> Result<std::ops::Range<usize>, String> {
        let mod_hash = modifier_hash(item);
        let discontinuous = source_changed
            || self.modifier_hash != mod_hash
            || self.processed_until_frame != Some(timeline_start_frame);
        if discontinuous {
            shrimply_profiling::increment("Volume sampling / Discontinuity");
            if self.processed_until_frame.is_some() || self.modifier_hash != mod_hash {
                let _m = shrimply_profiling::measure("Volume sampling / Reinitialize effects");
                self.effects = super::effects::Processor::new(item, self.sample_rate)?;
            }
            self.modifier_hash = mod_hash;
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

        read(input_start, input_frames, samples, discontinuous)?;
        let local_start =
            time_from_sample_frame(input_start, self.sample_rate).saturating_sub(item.start);
        {
            let _m = shrimply_profiling::measure("Volume sampling / Apply effects");
            self.effects.process(samples, item, local_start)?;
        }

        let discard = warmup
            .saturating_add(extra_latency)
            .saturating_mul(CHANNELS);
        let end = discard.saturating_add(frame_count * CHANNELS);
        if samples.len() < end {
            samples.resize(end, 0.0);
        }
        apply_transition_gain(
            &mut samples[discard..end],
            item,
            timeline_start_frame,
            self.sample_rate,
        );
        self.processed_until_frame = Some(timeline_start_frame.saturating_add(frame_count as u64));
        self.effect_input_until_frame = Some(input_start.saturating_add(input_frames as u64));
        Ok(discard..end)
    }
}
