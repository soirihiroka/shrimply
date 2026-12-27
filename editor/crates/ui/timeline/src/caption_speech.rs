use async_channel::{self as channel, TryRecvError};
use hashbrown::HashSet;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use shrimply_audio_engine::GeneratedAudio;
use shrimply_playback::{self as playback_state, ProjectChange};

use crate::{
    items::{ItemKey, TrackKind},
    project::{AudioItem, AudioSource, AudioTrack, Time},
    scene::Scene,
    selection_state,
};

const PREVIEW_LENGTH: usize = 80;
const ERROR_LENGTH: usize = 300;
const FAILURE_DETAILS: usize = 8;

#[cfg(not(target_arch = "wasm32"))]
fn speech_runtime() -> Result<&'static tokio::runtime::Runtime, String> {
    shrimply_rpc::client_runtime()
        .map_err(|e| format!("Could not start speech network runtime: {e}"))
}

#[derive(Clone)]
pub struct Handle {
    cancelled: Arc<AtomicBool>,
    active_request: Arc<Mutex<Option<shrimply_tts::CancellationToken>>>,
}

impl Handle {
    fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            active_request: Arc::new(Mutex::new(None)),
        }
    }

    pub fn cancel(&self) {
        if self.cancelled.swap(true, Ordering::Relaxed) {
            return;
        }
        if let Some(request) = self
            .active_request
            .lock()
            .expect("compute active request poisoned")
            .as_ref()
        {
            request.cancel();
        }
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    fn begin_request(&self, server_url: &str) -> Result<Option<RequestGuard>, String> {
        let token = shrimply_tts::CancellationToken::new(server_url)?;
        *self
            .active_request
            .lock()
            .expect("compute active request poisoned") = Some(token.clone());
        let guard = RequestGuard {
            token,
            active_request: Arc::clone(&self.active_request),
        };
        if self.is_cancelled() {
            guard.token.cancel();
            return Ok(None);
        }
        Ok(Some(guard))
    }
}

struct RequestGuard {
    token: shrimply_tts::CancellationToken,
    active_request: Arc<Mutex<Option<shrimply_tts::CancellationToken>>>,
}

impl Drop for RequestGuard {
    fn drop(&mut self) {
        self.active_request
            .lock()
            .expect("compute active request poisoned")
            .take();
    }
}

#[derive(Clone)]
struct CaptionSpeechJob {
    caption_id: uuid::Uuid,
    track_index: usize,
    item_index: usize,
    start: Time,
    end: Time,
    text: String,
}

#[derive(Clone)]
pub struct Plan {
    jobs: Vec<CaptionSpeechJob>,
    skipped: usize,
    revision: u64,
}

impl Plan {
    pub fn description(&self) -> String {
        let mut description = shrimply_i18n::text_args(
            if self.jobs.len() == 1 {
                "%{count} caption chunk will be generated with each caption's exact duration."
            } else {
                "%{count} caption chunks will be generated with each caption's exact duration."
            },
            &[("count", self.jobs.len().to_string())],
        );
        if self.skipped > 0 {
            description.push(' ');
            description.push_str(&shrimply_i18n::text_args(
                if self.skipped == 1 {
                    "%{count} empty or invalid chunk will be skipped."
                } else {
                    "%{count} empty or invalid chunks will be skipped."
                },
                &[("count", self.skipped.to_string())],
            ));
        }
        description
    }
}

#[derive(Clone)]
pub struct Options {
    pub server_url: String,
    pub model: shrimply_tts::TtsModel,
    pub settings: shrimply_tts::TtsSettings,
}

#[derive(Clone)]
pub struct Summary {
    pub generated: usize,
    pub failed: usize,
    pub skipped: usize,
    pub unattempted: usize,
    pub cancelled: bool,
    pub details: Vec<String>,
}

impl Summary {
    pub fn needs_summary(&self) -> bool {
        self.failed > 0 || self.skipped > 0 || self.unattempted > 0 || self.cancelled
    }
}

impl std::fmt::Display for Summary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Generated: {}\nFailed: {}\nSkipped: {}\nUnattempted: {}",
            self.generated, self.failed, self.skipped, self.unattempted
        )?;
        if self.cancelled {
            write!(f, "\nGeneration was cancelled.")?;
        }
        for detail in &self.details {
            write!(f, "\n\n{detail}")?;
        }
        Ok(())
    }
}

pub enum Update {
    Progress {
        current: usize,
        total: usize,
        message: String,
        preview: String,
    },
    Finished(Summary),
    Failed(String),
}

enum Message {
    Progress(usize, usize, String, String),
    Done(RunResult),
}

pub(crate) struct Job {
    receiver: channel::Receiver<Message>,
    handle: Handle,
    revision: u64,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.handle.cancel();
    }
}

struct GeneratedSpeech {
    start: Time,
    file: GeneratedAudio,
    settings: shrimply_tts::TtsSettings,
}

struct GenerationFailure {
    job: CaptionSpeechJob,
    error: String,
}

struct RunResult {
    generated: Vec<GeneratedSpeech>,
    failures: Vec<GenerationFailure>,
    skipped: usize,
    unattempted: usize,
    cancelled: bool,
}

impl Scene {
    pub fn caption_speech_plan(&self) -> Result<Plan, String> {
        let project = self.project.borrow();
        let selected_items = selection_state::selected_items(&self.selection);
        let mut seen = HashSet::new();
        let mut jobs: Vec<_> = selected_items
            .iter()
            .filter(|key| key.kind == TrackKind::Caption)
            .filter_map(|key| {
                let item = project
                    .caption_tracks
                    .get(key.track_index)?
                    .items
                    .get(key.item_index)?;
                seen.insert(item.id)
                    .then(|| job_from_item(key.track_index, key.item_index, item))
                    .flatten()
            })
            .collect();
        let mut candidate_count = selected_items
            .iter()
            .filter(|key| key.kind == TrackKind::Caption)
            .count();
        if candidate_count == 0 {
            for key in selection_state::selected_tracks(&self.selection)
                .into_iter()
                .filter(|key| key.kind == TrackKind::Caption)
            {
                if let Some(track) = project.caption_tracks.get(key.track_index) {
                    candidate_count += track.items.len();
                    jobs.extend(
                        track
                            .items
                            .iter()
                            .enumerate()
                            .filter_map(|(i, item)| job_from_item(key.track_index, i, item)),
                    );
                }
            }
        }
        jobs.sort_by_key(|job| (job.start, job.track_index, job.item_index));
        jobs.dedup_by_key(|job| job.caption_id);
        if jobs.is_empty() {
            return Err("The selected captions are empty or have invalid durations".into());
        }
        Ok(Plan {
            skipped: candidate_count.saturating_sub(jobs.len()),
            jobs,
            revision: playback_state::snapshot(&self.player).revision,
        })
    }

    pub fn start_caption_speech(&mut self, plan: Plan, options: Options) -> Result<Handle, String> {
        if self.active_caption_speech.is_some() {
            return Err("Speech generation is already running".into());
        }
        if playback_state::snapshot(&self.player).revision != plan.revision {
            return Err("The project changed while configuring speech generation".into());
        }
        if options.server_url.trim().is_empty() {
            return Err("Compute server is not configured".into());
        }
        if !shrimply_tts::is_caption_model(&options.model) {
            return Err("The selected model does not support caption timing".into());
        }
        if options.settings.model.as_deref() != Some(options.model.id.as_str()) {
            return Err("Text-to-speech settings do not match the selected model".into());
        }
        let (sender, receiver) = channel::unbounded();
        let handle = Handle::new();
        let worker = handle.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let directory = crate::project::project_directory();
        let generate = async move {
            let result = run_generation(
                plan.jobs,
                plan.skipped,
                options,
                worker,
                &sender,
                #[cfg(not(target_arch = "wasm32"))]
                &directory,
            )
            .await;
            let _ = sender.try_send(Message::Done(result));
        };
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(generate);
        #[cfg(not(target_arch = "wasm32"))]
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn(generate);
            }
            Err(_) => {
                speech_runtime()?.spawn(generate);
            }
        }
        self.active_caption_speech = Some(Job {
            receiver,
            handle: handle.clone(),
            revision: plan.revision,
        });
        Ok(handle)
    }

    pub fn take_caption_speech_update(&mut self) -> Option<Update> {
        self.caption_speech_update.take()
    }

    pub(crate) fn poll_caption_speech(&mut self) -> bool {
        let Some(job) = self.active_caption_speech.as_ref() else {
            return false;
        };
        let mut progress = None;
        let terminal = loop {
            match job.receiver.try_recv() {
                Ok(Message::Progress(current, total, message, preview)) => {
                    progress = Some(Update::Progress {
                        current,
                        total,
                        message,
                        preview,
                    });
                }
                Ok(Message::Done(value)) => break Some(Ok(value)),
                Err(TryRecvError::Empty) => break None,
                Err(TryRecvError::Closed) => break Some(Err(())),
            }
        };
        let update = match terminal {
            None => match progress {
                Some(update) => update,
                None => return false,
            },
            Some(Err(())) => {
                self.active_caption_speech = None;
                Update::Failed("Speech generation worker stopped unexpectedly".into())
            }
            Some(Ok(value)) => {
                let job = self
                    .active_caption_speech
                    .take()
                    .expect("active job exists");
                if playback_state::snapshot(&self.player).revision != job.revision {
                    Update::Failed("The project changed while speech was being generated".into())
                } else {
                    match self.apply_caption_speech(value) {
                        Ok(summary) => Update::Finished(summary),
                        Err(error) => Update::Failed(error),
                    }
                }
            }
        };
        self.caption_speech_update = Some(update);
        true
    }

    fn apply_caption_speech(&mut self, mut result: RunResult) -> Result<Summary, String> {
        let original_successes = result.generated.len();
        let frame_step = self.project.borrow().frame_step();
        let mut items: Vec<_> = result
            .generated
            .drain(..)
            .map(|speech| {
                let start = speech.start.snapped(frame_step);
                let item = AudioItem::builder(
                    start,
                    start
                        .saturating_add(speech.file.duration)
                        .snapped(frame_step),
                )
                .source_duration(speech.file.duration)
                .source(AudioSource::Tts(Box::new(speech.settings)))
                .file(speech.file.asset())
                .build();
                (item, speech.file)
            })
            .collect();
        resolve_overlaps(&mut items, frame_step);
        items.retain(|(item, _)| item.end > item.start && item.time_offset < item.source_duration);
        let mut summary = summary(&result, items.len(), original_successes - items.len());
        if items.is_empty() {
            return if summary.cancelled {
                Ok(summary)
            } else {
                Err(summary.to_string())
            };
        }

        let mut candidate = self.project.borrow().clone();
        let track_index = candidate
            .audio_tracks
            .iter()
            .position(|track| {
                items.iter().all(|(item, _)| {
                    !crate::timeline_search::collides(&track.items, item.start, item.end)
                })
            })
            .unwrap_or_else(|| {
                candidate.audio_tracks.push(AudioTrack::default());
                candidate.audio_tracks.len() - 1
            });
        let keys: Vec<_> = items
            .iter()
            .map(|(item, _)| ItemKey {
                kind: TrackKind::Audio,
                track_index,
                item_index: crate::items::insert_sorted(
                    &mut candidate.audio_tracks[track_index].items,
                    item.clone(),
                ),
            })
            .collect();
        #[cfg(target_arch = "wasm32")]
        candidate.index_assets()?;
        self.commit_project_edit(
            candidate,
            "generate-speech",
            ProjectChange {
                audio: true,
                audio_waveforms: true,
                inspector: true,
                ..Default::default()
            },
        )?;
        #[cfg(not(target_arch = "wasm32"))]
        for (_, file) in items {
            file.keep();
        }
        crate::scene::pointer::set_timeline_selection(
            &self.project.borrow(),
            &self.selection,
            keys.clone(),
            keys.first().copied(),
        );
        summary.generated = keys.len();
        Ok(summary)
    }
}

fn job_from_item(
    track_index: usize,
    item_index: usize,
    item: &crate::project::CaptionItem,
) -> Option<CaptionSpeechJob> {
    let text = crate::caption::clean_text_for_speech(&item.text);
    (item.end > item.start && !text.is_empty()).then_some(CaptionSpeechJob {
        caption_id: item.id,
        track_index,
        item_index,
        start: item.start,
        end: item.end,
        text,
    })
}

async fn run_generation(
    jobs: Vec<CaptionSpeechJob>,
    skipped: usize,
    options: Options,
    handle: Handle,
    sender: &channel::Sender<Message>,
    #[cfg(not(target_arch = "wasm32"))] directory: &std::path::Path,
) -> RunResult {
    let total = jobs.len();
    let (mut generated, mut failures) = (Vec::new(), Vec::new());
    for (index, job) in jobs.into_iter().enumerate() {
        if handle.is_cancelled() {
            break;
        }
        let mut settings = options.settings.clone();
        shrimply_tts::set_text(&mut settings, &options.model, job.text.clone());
        shrimply_tts::set_duration(
            &mut settings,
            &options.model,
            job.end.saturating_sub(job.start).seconds,
        );
        let guard = match handle.begin_request(&options.server_url) {
            Ok(Some(guard)) => guard,
            Ok(None) => break,
            Err(error) => {
                failures.push(GenerationFailure { job, error });
                continue;
            }
        };
        let job_preview = preview(&job.text, PREVIEW_LENGTH);
        let _ = sender.try_send(Message::Progress(
            index + 1,
            total,
            "Sending request…".into(),
            job_preview.clone(),
        ));
        let result = async {
            let request = shrimply_tts::speech_request(&options.model, &settings).await?;
            let speech =
                shrimply_tts::synthesize(&options.server_url, &guard.token, &request, |message| {
                    let _ = sender.try_send(Message::Progress(
                        index + 1,
                        total,
                        message.to_string(),
                        job_preview.clone(),
                    ));
                    !handle.is_cancelled()
                })
                .await?;
            #[cfg(target_arch = "wasm32")]
            let file = GeneratedAudio::from_wav(&request.filename, speech.wav)?;
            #[cfg(not(target_arch = "wasm32"))]
            let file = GeneratedAudio::save(directory, &request.filename, speech.wav).await?;
            Ok::<_, String>((file, speech.speed_factor))
        }
        .await;
        drop(guard);
        if handle.is_cancelled() {
            break;
        }
        match result {
            Ok((file, speed)) => {
                shrimply_tts::apply_speed_factor(&mut settings, &options.model, speed);
                generated.push(GeneratedSpeech {
                    start: job.start,
                    file,
                    settings,
                });
            }
            Err(error) => failures.push(GenerationFailure {
                job,
                error: if error.starts_with("Compute server connection failed") {
                    tracing::error!(%error, "Caption speech compute connection failed");
                    "Compute server connection failed".into()
                } else {
                    preview(&error, ERROR_LENGTH)
                },
            }),
        }
    }
    let unattempted = total - generated.len() - failures.len();
    RunResult {
        generated,
        failures,
        skipped,
        unattempted,
        cancelled: unattempted != 0,
    }
}

fn resolve_overlaps(items: &mut Vec<(AudioItem, GeneratedAudio)>, frame_step: Time) {
    loop {
        items.sort_by_key(|(item, _)| (item.start, item.end, item.id));
        let Some(index) = items
            .windows(2)
            .position(|pair| pair[0].0.end > pair[1].0.start)
        else {
            break;
        };
        let overlap_start = items[index].0.start.max(items[index + 1].0.start);
        let overlap_end = items[index].0.end.min(items[index + 1].0.end);
        let cut = Time {
            seconds: overlap_start.seconds + (overlap_end.seconds - overlap_start.seconds) / 2,
        }
        .snapped(frame_step);
        items[index].0.end = cut;
        let trim = cut.saturating_sub(items[index + 1].0.start);
        items[index + 1].0.start = cut;
        items[index + 1].0.time_offset = items[index + 1].0.time_offset.saturating_add(trim);
        items.retain(|(item, _)| item.end > item.start && item.time_offset < item.source_duration);
    }
}

fn summary(result: &RunResult, generated: usize, collision_failures: usize) -> Summary {
    let mut details = Vec::new();
    if collision_failures > 0 {
        details.push(format!(
            "{collision_failures} generated clip{} became invalid while resolving overlaps.",
            if collision_failures == 1 { "" } else { "s" }
        ));
    }
    details.extend(result.failures.iter().take(FAILURE_DETAILS).map(|failure| {
        format!(
            "Track {}, item {} ({}) — {}\n{}",
            failure.job.track_index + 1,
            failure.job.item_index + 1,
            failure.job.caption_id,
            preview(&failure.job.text, 50),
            failure.error
        )
    }));
    Summary {
        generated,
        failed: result.failures.len() + collision_failures,
        skipped: result.skipped,
        unattempted: result.unattempted,
        cancelled: result.cancelled,
        details,
    }
}

fn preview(text: &str, limit: usize) -> String {
    let mut out = String::new();
    for (i, word) in text.split_whitespace().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(word);
        if out.chars().count() > limit {
            return format!("{}…", out.chars().take(limit).collect::<String>());
        }
    }
    out
}
