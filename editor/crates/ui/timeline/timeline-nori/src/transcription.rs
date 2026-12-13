use std::sync::mpsc;

use shrimply_player_core::{self as player_state, ProjectChange};
use shrimply_transcription::{
    SAMPLE_RATE, TranscribedSegment, prepare_transcription_chunks, sanitize_transcribed_segments,
};

use crate::{
    audio_selection::SelectedAudioProject,
    compute_job::{
        ActiveJob, CancelHandle, JobMessage, PollOutcome, parse_duration_field,
        validate_duration_range,
    },
    project::{CaptionItem, CaptionTrack, Project, Time},
    scene::Scene,
    selection_state,
};

#[derive(Clone, Copy)]
pub enum SnapSource {
    Audio,
    Video,
    AudioAndVideo,
}

pub const SNAP_SOURCES: [(&str, &str, SnapSource); 3] = [
    ("audio", "Audio cuts", SnapSource::Audio),
    ("video", "Video cuts", SnapSource::Video),
    ("both", "Audio and video cuts", SnapSource::AudioAndVideo),
];

pub const FOLLOW_CUTS_LABEL: &str = "Follow cuts";
pub const SNAP_SOURCE_LABEL: &str = "Snap source";
pub const NUMBER_FIELDS: [shrimply_components_core::presentation::NumberField; 2] = [
    shrimply_components_core::presentation::NumberField {
        key: "snap_tolerance",
        label: "Snap tolerance",
        minimum: "0",
        maximum: "2",
        step: "0.01",
        digits: 2,
    },
    shrimply_components_core::presentation::NumberField {
        key: "continue_threshold",
        label: "Continue cut threshold",
        minimum: "0",
        maximum: "10",
        step: "0.1",
        digits: 1,
    },
];

#[derive(Clone, Copy)]
pub struct Options {
    pub chunked: bool,
    pub snap_source: SnapSource,
    pub snap_tolerance: Time,
    pub continue_threshold: Time,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            chunked: true,
            snap_source: SnapSource::Audio,
            snap_tolerance: Time::from_seconds(1),
            continue_threshold: Time::from_seconds(2),
        }
    }
}

impl Options {
    pub fn field_value(self, key: &str) -> panko_core::Fraction {
        match key {
            "snap_tolerance" => self.snap_tolerance.seconds,
            "continue_threshold" => self.continue_threshold.seconds,
            _ => unreachable!("transcription numeric field"),
        }
    }

    pub fn set_field(&mut self, key: &str, value: &str) -> Result<(), String> {
        let mut next = *self;
        match key {
            "chunked" => {
                next.chunked = value
                    .parse()
                    .map_err(|_| "Follow cuts requires a boolean")?
            }
            "snap_source" => {
                next.snap_source = SNAP_SOURCES
                    .iter()
                    .find(|(id, _, _)| *id == value)
                    .map(|(_, _, source)| *source)
                    .ok_or("Unknown transcription snap source")?
            }
            "snap_tolerance" => next.snap_tolerance = parse_duration_field(value, "transcription")?,
            "continue_threshold" => {
                next.continue_threshold = parse_duration_field(value, "transcription")?
            }
            _ => return Err("Unknown transcription field".into()),
        }
        *self = next.validate()?;
        Ok(())
    }

    fn validate(self) -> Result<Self, String> {
        validate_duration_range(self.snap_tolerance, 2, "Snap tolerance")?;
        validate_duration_range(self.continue_threshold, 10, "Continue cut threshold")?;
        Ok(self)
    }
}

pub enum Update {
    Progress(String),
    Finished { captions: usize },
    Cancelled,
    Failed(String),
}

pub type Handle = CancelHandle;

pub(crate) struct JobMeta {
    cut_points: Vec<Time>,
    snap_tolerance: Time,
}

pub(crate) type Job = ActiveJob<String, Option<Result<Vec<TranscribedSegment>, String>>, JobMeta>;

pub fn models(server_url: &str) -> Result<Vec<String>, String> {
    let models = shrimply_compute_client::server_status(server_url)?
        .capabilities
        .into_iter()
        .filter_map(|capability| capability.strip_prefix("stt:").map(str::to_owned))
        .filter(|model| !model.is_empty())
        .collect::<Vec<_>>();
    if models.is_empty() {
        Err("The server does not advertise any speech-to-text models".into())
    } else {
        Ok(models)
    }
}

impl Scene {
    fn selected_transcription_audio(&self) -> Result<SelectedAudioProject, String> {
        crate::audio_selection::selected_audio_project(
            &self.project.borrow(),
            &selection_state::selected_items(&self.selection),
            &selection_state::selected_tracks(&self.selection),
        )
        .ok_or_else(|| "No audio item is selected".into())
    }

    pub fn transcription_chunk_count(&self, options: Options) -> Result<usize, String> {
        Ok(plan(self.selected_transcription_audio()?, options.validate()?).1.len())
    }

    pub fn start_transcription(
        &mut self,
        options: Options,
        server_url: String,
        model: String,
    ) -> Result<Handle, String> {
        let options = options.validate()?;
        if self.active_transcription.is_some() {
            return Err("A transcription is already running".into());
        }
        if server_url.trim().is_empty() {
            return Err("Compute server is not configured".into());
        }
        if model.trim().is_empty() {
            return Err("No speech-to-text model is selected".into());
        }
        let (project, ranges, cut_points) = plan(self.selected_transcription_audio()?, options);
        let (sender, receiver) = mpsc::channel();
        let handle = CancelHandle::new();
        let worker = handle.clone();
        std::thread::Builder::new()
            .name("timeline-transcription".into())
            .spawn(move || run(project, ranges, server_url, model, worker, sender))
            .map_err(|error| format!("Could not start transcription: {error}"))?;
        self.active_transcription = Some(ActiveJob::new(
            receiver,
            handle.clone(),
            player_state::snapshot(&self.player).revision,
            JobMeta {
                cut_points,
                snap_tolerance: options.snap_tolerance,
            },
        ));
        Ok(handle)
    }

    pub fn take_transcription_update(&mut self) -> Option<Update> {
        self.transcription_updates.pop_front()
    }

    pub(crate) fn poll_transcription(&mut self) -> bool {
        let update = match ActiveJob::poll(&mut self.active_transcription) {
            PollOutcome::Idle | PollOutcome::Running(None) => return false,
            PollOutcome::Running(Some(progress)) => Update::Progress(progress),
            PollOutcome::Disconnected => {
                Update::Failed("Transcription worker stopped unexpectedly".into())
            }
            PollOutcome::Finished { value: None, .. } => Update::Cancelled,
            PollOutcome::Finished {
                value: Some(result),
                revision,
                meta,
            } => {
                let applied = result.and_then(|segments| {
                    if player_state::snapshot(&self.player).revision != revision {
                        return Err("The project changed while audio was being transcribed".into());
                    }
                    self.apply_transcription(segments, &meta.cut_points, meta.snap_tolerance)
                });
                match applied {
                    Ok(captions) => Update::Finished { captions },
                    Err(error) => Update::Failed(error),
                }
            }
        };
        self.transcription_updates.clear();
        self.transcription_updates.push_back(update);
        true
    }

    fn apply_transcription(
        &mut self,
        mut segments: Vec<TranscribedSegment>,
        cut_points: &[Time],
        snap_tolerance: Time,
    ) -> Result<usize, String> {
        if segments.is_empty() {
            return Err("The selected audio produced no transcript".into());
        }
        snap_segments_to_cuts(&mut segments, cut_points, snap_tolerance);
        let mut candidate = self.project.borrow().clone();
        let overlap_count = sanitize_transcribed_segments(&mut segments, candidate.frame_step());
        if overlap_count > 0 {
            tracing::warn!(
                overlap_count,
                segment_count = segments.len(),
                "resolved overlapping transcription segments"
            );
        }
        let items: Vec<_> = segments
            .into_iter()
            .map(|segment| CaptionItem::new(segment.start, segment.end, segment.text))
            .collect();
        if items.is_empty() {
            return Err("The selected audio produced no transcript".into());
        }
        let captions = items.len();
        candidate.caption_tracks.push(CaptionTrack {
            id: uuid::Uuid::new_v4(),
            enabled: true,
            language: None,
            items,
        });
        self.commit_project_edit(
            candidate,
            "transcribe-audio",
            ProjectChange {
                captions: true,
                inspector: true,
                ..Default::default()
            },
        )?;
        Ok(captions)
    }
}

fn plan(
    selection: SelectedAudioProject,
    options: Options,
) -> (Project, Vec<(Time, Time)>, Vec<Time>) {
    let SelectedAudioProject {
        project,
        start,
        end,
        chunks,
        audio_cut_points,
        video_cut_points,
    } = selection;
    let cut_points = match options.snap_source {
        SnapSource::Audio => audio_cut_points,
        SnapSource::Video => video_cut_points,
        SnapSource::AudioAndVideo => {
            let mut cuts = audio_cut_points;
            cuts.extend(video_cut_points);
            cuts.sort();
            cuts.dedup();
            cuts
        }
    };
    let chunks = absorb_short_chunks(chunks, options.continue_threshold);
    let continuous = crate::math::merge_intervals(chunks.clone(), Time::ZERO, true);
    let ranges = if options.chunked {
        chunks
    } else if continuous.len() > 1 {
        continuous
    } else {
        vec![(start, end)]
    };
    (project, ranges, cut_points)
}

fn run(
    project: Project,
    ranges: Vec<(Time, Time)>,
    server_url: String,
    model: String,
    handle: Handle,
    sender: mpsc::Sender<JobMessage<String, Option<Result<Vec<TranscribedSegment>, String>>>>,
) {
    let result = (|| {
        if handle.is_cancelled() {
            return None;
        }
        let chunks = match prepare_transcription_chunks(&project, &ranges) {
            Ok(chunks) => chunks,
            Err(error) => return Some(Err(error)),
        };
        let total = chunks.len();
        let mut output = Vec::new();
        for (index, chunk) in chunks.into_iter().enumerate() {
            if handle.is_cancelled() {
                return None;
            }
            let guard = match handle.begin_request(&server_url) {
                Ok(Some(guard)) => guard,
                Ok(None) => return None,
                Err(error) => return Some(Err(error)),
            };
            let _ = sender.send(JobMessage::Progress("Sending request…".into()));
            let progress = sender.clone();
            let transcription = shrimply_compute_client::transcribe(
                &server_url,
                &guard,
                &model,
                &shrimply_compute_client::AudioUpload::Pcm {
                    data: chunk
                        .samples
                        .iter()
                        .flat_map(|sample| sample.to_le_bytes())
                        .collect(),
                    sample_rate: SAMPLE_RATE,
                    channels: 1,
                },
                |message| {
                    let _ = progress.send(JobMessage::Progress(format!(
                        "{}/{} · {message}",
                        index + 1,
                        total
                    )));
                },
            );
            let cancelled = guard.is_cancelled();
            drop(guard);
            let transcription = match transcription {
                Ok(transcription) => transcription,
                Err(_) if cancelled => return None,
                Err(error) => return Some(Err(error)),
            };
            if handle.is_cancelled() {
                return None;
            }
            let duration = chunk.end.saturating_sub(chunk.start);
            let mut segments: Vec<_> = transcription
                .segments
                .into_iter()
                .filter_map(|segment| {
                    let text = segment.text.trim();
                    if text.is_empty() {
                        return None;
                    }
                    let frame_time = |frame| {
                        Time::from_fraction(
                            i64::try_from(frame).unwrap_or(i64::MAX),
                            i64::from(SAMPLE_RATE),
                        )
                        .min(duration)
                    };
                    let start = frame_time(segment.start_frame);
                    let end = frame_time(segment.end_frame)
                        .max(start.saturating_add(Time::from_fraction(1, i64::from(SAMPLE_RATE))));
                    Some(TranscribedSegment {
                        start: chunk.start.saturating_add(start),
                        end: chunk.start.saturating_add(end).min(chunk.end),
                        text: text.to_owned(),
                    })
                })
                .collect();
            if let Some(first) = segments.first_mut() {
                first.start = chunk.start;
            }
            if let Some(last) = segments.last_mut() {
                last.end = chunk.end;
            }
            output.extend(segments);
            let _ = sender.send(JobMessage::Progress(format!(
                "{}/{} · Complete",
                index + 1,
                total
            )));
        }
        Some(Ok(output))
    })();
    let _ = sender.send(JobMessage::Done(result));
}

pub fn absorb_short_chunks(mut chunks: Vec<(Time, Time)>, threshold: Time) -> Vec<(Time, Time)> {
    if threshold <= Time::ZERO {
        return chunks;
    }
    let mut index = 0;
    while chunks.len() > 1 && index < chunks.len() {
        if chunks[index].1.saturating_sub(chunks[index].0) > threshold {
            index += 1;
            continue;
        }
        let prev_dur = (index > 0 && chunks[index - 1].1 == chunks[index].0)
            .then(|| chunks[index].1.saturating_sub(chunks[index - 1].0))
            .filter(|&dur| dur <= threshold);
        let next_dur = (index + 1 < chunks.len() && chunks[index].1 == chunks[index + 1].0)
            .then(|| chunks[index + 1].1.saturating_sub(chunks[index].0))
            .filter(|&dur| dur <= threshold);
        match (prev_dur, next_dur) {
            (Some(prev), next) if next.is_none_or(|n| prev <= n) => {
                chunks[index - 1].1 = chunks[index].1;
                chunks.remove(index);
                index = index.saturating_sub(1);
            }
            (_, Some(_)) => {
                chunks[index + 1].0 = chunks[index].0;
                chunks.remove(index);
            }
            (None, None) => index += 1,
        }
    }
    chunks
}

fn snap_segments_to_cuts(
    segments: &mut [TranscribedSegment],
    cut_points: &[Time],
    tolerance: Time,
) {
    if cut_points.is_empty() || tolerance <= Time::ZERO {
        return;
    }
    let snap = |time: Time| {
        cut_points
            .iter()
            .copied()
            .filter_map(|cut| {
                let distance = cut.abs_diff(time);
                (distance <= tolerance).then_some((cut, distance))
            })
            .min_by_key(|(_, distance)| *distance)
            .map_or(time, |(cut, _)| cut)
    };
    for segment in segments {
        segment.start = snap(segment.start);
        segment.end = snap(segment.end);
    }
}
