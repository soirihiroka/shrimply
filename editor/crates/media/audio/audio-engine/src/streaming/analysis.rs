use std::collections::VecDeque;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock, Mutex, mpsc};
use std::thread;

use hashbrown::HashMap;
use panko_core::time_from_sample_frame;
use shrimply_dependency_queue as queue;
use shrimply_lip_sync::{FrameAudioAnalysis, FrameMouthMixer, MouthCue, MouthShape, MouthValue};
use shrimply_project_document::project::{Project, Time};
use shrimply_resource_pipeline::process;
use tokio::sync::oneshot;
use uuid::Uuid;

use super::{
    AudioRenderSession, AudioSourceKey, CHANNELS, MixScratch, OFFLINE_MIX_CHUNK_FRAMES,
    mix_project_selected_into,
};

const VOLUME_PEAK_CACHE_CHUNK_FRAMES: usize = 120;
const LIP_SYNC_SAMPLE_RATE: u32 = shrimply_lip_sync::SAMPLE_RATE;
pub const EXPRESSION_SAMPLE_RATE_HZ: u32 = 48_000;

#[derive(Clone, Eq, Hash, PartialEq)]
struct MouthAnalysisKey {
    audio_revision: u64,
    track_ids: Arc<[Uuid]>,
    indices: Vec<usize>,
    start_frame: u64,
    end_frame: u64,
}

#[derive(Default)]
struct MouthAnalysisCacheState {
    latest_audio_revisions: HashMap<Arc<[Uuid]>, u64>,
    latest_ranges: HashMap<(u128, Vec<usize>), MouthAnalysisKey>,
    values: HashMap<MouthAnalysisKey, process::ProcessTask<Arc<[MouthCue]>>>,
}

#[derive(Default)]
struct MouthAnalysisService {
    cache: Mutex<MouthAnalysisCacheState>,
}

static MOUTH_ANALYSIS_SERVICE: LazyLock<MouthAnalysisService> = LazyLock::new(Default::default);

pub struct FrameAudioSampler {
    sample_rate: u32,
    revision: Option<u64>,
    audio_revision: u64,
    track_ids: Arc<[Uuid]>,
    project: Option<Arc<Project>>,
    volume_cache: Option<(u64, panko_media::FrameVolumeMixer)>,
    volume: Arc<VolumeWorker>,
}

impl Default for FrameAudioSampler {
    fn default() -> Self {
        Self::preview(EXPRESSION_SAMPLE_RATE_HZ)
    }
}

impl FrameAudioSampler {
    pub fn preview(sample_rate: u32) -> Self {
        let sample_rate = sample_rate.max(1);
        Self {
            sample_rate,
            revision: None,
            audio_revision: 0,
            track_ids: Arc::from([]),
            project: None,
            volume_cache: None,
            volume: VolumeWorker::new(sample_rate),
        }
    }

    pub fn sample(
        &mut self,
        project: &Project,
        position: Time,
        revision: u64,
    ) -> FrameAudioAnalysis {
        let _m = shrimply_profiling::measure("Volume sampling / Total");
        let tracks_changed = self.track_ids.len() != project.audio_tracks.len()
            || self
                .track_ids
                .iter()
                .zip(&project.audio_tracks)
                .any(|(&id, track)| id != track.id);
        if self.revision != Some(revision) || tracks_changed {
            let shared_project = Arc::new(project.clone());
            self.revision = Some(revision);
            self.audio_revision = mouth_audio_revision(project);
            self.track_ids = project.audio_tracks.iter().map(|t| t.id).collect();
            self.volume_cache = None;
            self.volume
                .set_project(Arc::clone(&shared_project), revision);
            MOUTH_ANALYSIS_SERVICE.set_project(&self.track_ids, self.audio_revision);
            self.project = Some(shared_project);
        }

        let shared_project = Arc::clone(self.project.as_ref().expect("audio sampler initialized"));
        let volume = self.sample_volume(&shared_project, position, revision);
        let track_ids = Arc::clone(&self.track_ids);
        let audio_revision = self.audio_revision;
        let mouth = FrameMouthMixer::resolving(
            shared_project.audio_tracks.len(),
            move |indices, item_id, start, end| {
                MOUTH_ANALYSIS_SERVICE.resolve(
                    &shared_project,
                    &track_ids,
                    indices,
                    item_id,
                    audio_revision,
                    start,
                    end,
                    position,
                )
            },
        );
        FrameAudioAnalysis { volume, mouth }
    }

    fn sample_volume(
        &mut self,
        project: &Arc<Project>,
        position: Time,
        revision: u64,
    ) -> panko_media::FrameVolumeMixer {
        let Some(spans) =
            panko_media::timeline_sample_frame_spans(position, project.fps, self.sample_rate, 1)
        else {
            return panko_media::FrameVolumeMixer::silent(project.audio_tracks.len());
        };
        let (start_frame, end_frame) = spans[0];
        if let Some((_, mixer)) = self
            .volume_cache
            .as_ref()
            .filter(|(s, _)| *s == start_frame)
        {
            return mixer.for_preparation();
        }
        let frame_index = panko_core::frame_index(position, project.fps)
            .and_then(|i| usize::try_from(i).ok())
            .unwrap_or(0);
        let frame_count = usize::try_from(end_frame.saturating_sub(start_frame))
            .expect("volume frame exceeds addressable memory");
        let volume = Arc::clone(&self.volume);
        let project = Arc::clone(project);
        let requests =
            Mutex::new(HashMap::<Vec<usize>, oneshot::Receiver<Result<f32, String>>>::new());
        let mixer = panko_media::FrameVolumeMixer::resolving_values(
            project.audio_tracks.len(),
            move |indices| {
                use panko_media::VolumeValue;
                if let Some(value) = volume.get_or_request(revision, frame_index, indices) {
                    return VolumeValue::Ready(value);
                }
                let mut requests = requests.lock().expect("deferred volume requests poisoned");
                let request = requests.entry(indices.to_vec()).or_insert_with(|| {
                    volume.resolve(
                        Arc::clone(&project),
                        revision,
                        frame_index,
                        indices,
                        start_frame,
                        frame_count,
                    )
                });
                match request.try_recv() {
                    Ok(value) => {
                        requests.remove(indices);
                        match value {
                            Ok(peak) => VolumeValue::Ready(peak),
                            Err(error) => VolumeValue::Failed(error),
                        }
                    }
                    Err(oneshot::error::TryRecvError::Empty) => VolumeValue::Pending,
                    Err(oneshot::error::TryRecvError::Closed) => {
                        VolumeValue::Failed("Volume analysis worker dropped a request".into())
                    }
                }
            },
        );
        self.volume_cache = Some((start_frame, mixer.clone()));
        mixer
    }
}

fn mouth_audio_revision(project: &Project) -> u64 {
    let mut hasher = shrimply_project_document::settings_hasher(&(
        &project.audio_tracks,
        &project.folded_sequences,
    ));
    for asset in project
        .audio_items()
        .filter(|item| item.uses_file_asset())
        .filter_map(|item| item.file.snapshot().ok())
    {
        asset.hash(&mut hasher);
    }
    hasher.finish()
}

impl MouthAnalysisService {
    fn set_project(&self, track_ids: &Arc<[Uuid]>, audio_revision: u64) {
        let mut state = self.cache.lock().expect("mouth analysis cache poisoned");
        if state.latest_audio_revisions.len() >= 4
            && !state.latest_audio_revisions.contains_key(track_ids)
        {
            state.latest_audio_revisions.clear();
        }
        state
            .latest_audio_revisions
            .insert(Arc::clone(track_ids), audio_revision);
        let MouthAnalysisCacheState {
            latest_audio_revisions,
            latest_ranges,
            values,
        } = &mut *state;
        values.retain(|k, _| latest_audio_revisions.get(&k.track_ids) == Some(&k.audio_revision));
        latest_ranges
            .retain(|_, k| latest_audio_revisions.get(&k.track_ids) == Some(&k.audio_revision));
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve(
        &self,
        project: &Arc<Project>,
        track_ids: &Arc<[Uuid]>,
        indices: &[usize],
        item_id: u128,
        audio_revision: u64,
        start: Time,
        end: Time,
        position: Time,
    ) -> MouthValue {
        let start_frame = start.as_sample_frame(LIP_SYNC_SAMPLE_RATE);
        let end_frame = end.as_sample_frame(LIP_SYNC_SAMPLE_RATE);
        if indices.is_empty() || end_frame <= start_frame {
            return MouthValue::Ready(MouthShape::X);
        }
        let key = MouthAnalysisKey {
            audio_revision,
            track_ids: Arc::clone(track_ids),
            indices: indices.to_vec(),
            start_frame,
            end_frame,
        };
        let mut state = self.cache.lock().expect("mouth analysis cache poisoned");
        if state.latest_audio_revisions.get(track_ids) != Some(&audio_revision) {
            return MouthValue::Pending;
        }
        if let Some(prev) = state
            .latest_ranges
            .insert((item_id, indices.to_vec()), key.clone())
            && prev != key
            && !state.latest_ranges.values().any(|latest| latest == &prev)
        {
            state.values.remove(&prev);
        }

        let task = state.values.entry(key.clone()).or_insert_with(|| {
            let project = Arc::clone(project);
            let mut samples = Vec::new();
            queue::enqueue_setup("Analyze mouth motion", move |ctx| {
                render_mouth_samples(&project, &key, &mut samples, ctx)?;
                shrimply_lip_sync::analyze(&samples).map(Arc::from)
            })
        });
        let result = task.result();
        drop(state);
        match result {
            Some(Ok(cues)) => {
                let range_start =
                    time_from_sample_frame(start_frame.min(i64::MAX as u64), LIP_SYNC_SAMPLE_RATE);
                let pos = position.saturating_sub(range_start);
                let idx = cues.partition_point(|cue| cue.start <= pos);
                let shape = idx
                    .checked_sub(1)
                    .and_then(|i| cues.get(i))
                    .filter(|cue| pos < cue.end)
                    .map_or(MouthShape::X, |cue| cue.shape);
                MouthValue::Ready(shape)
            }
            Some(Err(error)) => MouthValue::Failed(error),
            None => MouthValue::Pending,
        }
    }
}

fn render_mouth_samples(
    project: &Project,
    key: &MouthAnalysisKey,
    output: &mut Vec<i16>,
    ctx: &process::ProcessContext,
) -> Result<(), String> {
    if key.indices.iter().any(|&i| i >= project.audio_tracks.len()) {
        return Err("mouth analysis track selection is out of range".into());
    }
    let frame_count = usize::try_from(key.end_frame - key.start_frame)
        .map_err(|_| "project audio is too long for lip-sync analysis".to_string())?;
    output
        .try_reserve_exact(frame_count - output.len())
        .map_err(|e| format!("could not allocate lip-sync audio: {e}"))?;
    let mut sessions = HashMap::new();
    let mut mix_buf = Vec::new();
    let mut scratch = MixScratch::default();
    // Resume after the last complete chunk when a remote read interrupted decoding.
    while output.len() < frame_count {
        if ctx.is_cancelled() {
            return Err("Mouth analysis cancelled".into());
        }
        let frames = (frame_count - output.len()).min(OFFLINE_MIX_CHUNK_FRAMES as usize);
        mix_project_selected_into(
            project,
            &mut sessions,
            &key.indices,
            (key.start_frame + output.len() as u64, frames),
            LIP_SYNC_SAMPLE_RATE,
            &mut mix_buf,
            &mut scratch,
        )?;
        output.extend(mix_buf.as_chunks::<CHANNELS>().0.iter().map(|ch| {
            let mono = (ch[0] + ch[1]) * 0.5;
            (mono.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16
        }));
    }
    Ok(())
}

struct ResolveVolumeRequest {
    project: Arc<Project>,
    revision: u64,
    frame_index: usize,
    indices: Vec<usize>,
    start_frame: u64,
    frame_count: usize,
    response: oneshot::Sender<Result<f32, String>>,
}

enum VolumeCommand {
    SourcesReady,
    SetProject {
        project: Arc<Project>,
        revision: u64,
    },
    Resolve(ResolveVolumeRequest),
    Cache {
        indices: Vec<usize>,
        revision: u64,
        first_frame: usize,
    },
}

#[derive(Default)]
struct VolumePeakCacheState {
    revision: Option<u64>,
    frame_count: usize,
    values: HashMap<Vec<usize>, Vec<f32>>,
}

impl VolumePeakCacheState {
    fn get(&self, revision: u64, frame_index: usize, indices: &[usize]) -> Option<f32> {
        (self.revision == Some(revision))
            .then(|| {
                self.values
                    .get(indices)
                    .and_then(|values| values.get(frame_index))
                    .copied()
                    .filter(|v| v.is_finite())
            })
            .flatten()
    }

    fn store(&mut self, revision: u64, frame_index: usize, indices: &[usize], value: f32) {
        if self.revision == Some(revision)
            && let Some(slot) = self
                .values
                .get_mut(indices)
                .and_then(|v| v.get_mut(frame_index))
        {
            *slot = value;
        }
    }
}

struct VolumeWorker {
    state: Arc<Mutex<VolumePeakCacheState>>,
    commands: mpsc::Sender<VolumeCommand>,
}

impl VolumeWorker {
    fn new(sample_rate: u32) -> Arc<Self> {
        let (commands, receiver) = mpsc::channel();
        let state = Arc::new(Mutex::new(VolumePeakCacheState::default()));
        let worker_state = Arc::clone(&state);
        let worker = Arc::new(Self { state, commands });
        let weak = Arc::downgrade(&worker);
        let wake = Arc::new(move || {
            if let Some(worker) = weak.upgrade() {
                let _ = worker.commands.send(VolumeCommand::SourcesReady);
            }
        });
        thread::Builder::new()
            .name("volume-worker".into())
            .spawn(move || volume_worker_loop(receiver, worker_state, sample_rate, wake))
            .expect("could not start volume worker");
        worker
    }

    fn set_project(&self, project: Arc<Project>, revision: u64) {
        let frame_count = panko_core::frame_count(project.duration(), project.fps)
            .and_then(|c| usize::try_from(c).ok())
            .unwrap_or(0);
        *self.state.lock().expect("volume peak cache poisoned") = VolumePeakCacheState {
            revision: Some(revision),
            frame_count,
            values: HashMap::new(),
        };
        self.commands
            .send(VolumeCommand::SetProject { project, revision })
            .expect("volume worker stopped unexpectedly");
    }

    fn get_or_request(&self, revision: u64, frame_index: usize, indices: &[usize]) -> Option<f32> {
        let mut state = self.state.lock().expect("volume peak cache poisoned");
        if state.revision != Some(revision) {
            return None;
        }
        if let Some(value) = state.get(revision, frame_index, indices) {
            shrimply_profiling::increment("Volume peak cache / Hit");
            return Some(value);
        }
        shrimply_profiling::increment("Volume peak cache / Miss");
        if !state.values.contains_key(indices) {
            let frame_count = state.frame_count;
            state
                .values
                .insert(indices.to_vec(), vec![f32::NAN; frame_count]);
            drop(state);
            self.commands
                .send(VolumeCommand::Cache {
                    indices: indices.to_vec(),
                    revision,
                    first_frame: frame_index,
                })
                .expect("volume worker stopped unexpectedly");
        }
        None
    }

    fn resolve(
        &self,
        project: Arc<Project>,
        revision: u64,
        frame_index: usize,
        indices: &[usize],
        start_frame: u64,
        frame_count: usize,
    ) -> oneshot::Receiver<Result<f32, String>> {
        let (response, result) = oneshot::channel();
        self.commands
            .send(VolumeCommand::Resolve(ResolveVolumeRequest {
                project,
                revision,
                frame_index,
                indices: indices.to_vec(),
                start_frame,
                frame_count,
                response,
            }))
            .expect("volume worker stopped unexpectedly");
        result
    }
}

struct CacheJob {
    indices: Vec<usize>,
    revision: u64,
    frame_count: usize,
    chunks: std::vec::IntoIter<usize>,
}

fn volume_worker_loop(
    commands: mpsc::Receiver<VolumeCommand>,
    state: Arc<Mutex<VolumePeakCacheState>>,
    sample_rate: u32,
    wake: Arc<dyn Fn() + Send + Sync>,
) {
    let mut inputs = queue::Inputs::default();
    let mut requests = Vec::new();
    let mut waiting = Vec::new();
    let mut waiting_cache = VecDeque::new();
    let mut project: Option<Arc<Project>> = None;
    let mut revision: Option<u64> = None;
    let mut sessions = HashMap::new();
    let mut cache_jobs: VecDeque<CacheJob> = VecDeque::new();
    let mut mix_buf = Vec::new();
    let mut scratch = MixScratch::default();
    let mut peaks = Vec::with_capacity(VOLUME_PEAK_CACHE_CHUNK_FRAMES);
    loop {
        let first = if cache_jobs.is_empty() {
            match commands.recv() {
                Ok(cmd) => Some(cmd),
                Err(_) => return,
            }
        } else {
            match commands.try_recv() {
                Ok(cmd) => Some(cmd),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        };
        for cmd in first.into_iter().chain(commands.try_iter()) {
            match cmd {
                VolumeCommand::SetProject {
                    project: next,
                    revision: next_rev,
                } => {
                    sessions.clear();
                    scratch = MixScratch::default();
                    inputs = queue::Inputs::default();
                    cache_jobs.clear();
                    waiting_cache.clear();
                    waiting.clear();
                    project = Some(next);
                    revision = Some(next_rev);
                }
                VolumeCommand::Resolve(req) => requests.push(req),
                VolumeCommand::SourcesReady => {
                    requests.append(&mut waiting);
                    cache_jobs.append(&mut waiting_cache);
                }
                VolumeCommand::Cache {
                    indices,
                    revision: req_rev,
                    first_frame,
                } => {
                    if let Some(proj) = project.as_ref()
                        && revision == Some(req_rev)
                        && indices.iter().all(|&i| i < proj.audio_tracks.len())
                        && let Some(frame_count) =
                            panko_core::frame_count(proj.duration(), proj.fps)
                                .and_then(|c| usize::try_from(c).ok())
                        && frame_count > 0
                    {
                        let first_chunk = first_frame.min(frame_count - 1)
                            / VOLUME_PEAK_CACHE_CHUNK_FRAMES
                            * VOLUME_PEAK_CACHE_CHUNK_FRAMES;
                        let chunks: Vec<usize> = (first_chunk..frame_count)
                            .step_by(VOLUME_PEAK_CACHE_CHUNK_FRAMES)
                            .chain((0..first_chunk).step_by(VOLUME_PEAK_CACHE_CHUNK_FRAMES))
                            .collect();
                        cache_jobs.push_back(CacheJob {
                            indices,
                            revision: req_rev,
                            frame_count,
                            chunks: chunks.into_iter(),
                        });
                    }
                }
            }
        }
        for req in requests.drain(..) {
            if req.response.is_closed() {
                continue;
            }
            let cached = state.lock().expect("volume peak cache poisoned").get(
                req.revision,
                req.frame_index,
                &req.indices,
            );
            let result = if let Some(peak) = cached {
                Ok(peak)
            } else {
                assert!(
                    req.indices
                        .iter()
                        .all(|&i| i < req.project.audio_tracks.len()),
                    "volume selection exceeds project tracks"
                );
                let mut fallback_sessions = HashMap::new();
                let mut fallback_scratch = MixScratch::default();
                let (active_sessions, active_scratch) = if project
                    .as_ref()
                    .is_some_and(|prev| Arc::ptr_eq(prev, &req.project))
                {
                    (&mut sessions, &mut scratch)
                } else {
                    (&mut fallback_sessions, &mut fallback_scratch)
                };
                let (result, pending) = inputs.with_wake(wake.clone(), || {
                    mix_project_selected_into(
                        &req.project,
                        active_sessions,
                        &req.indices,
                        (req.start_frame, req.frame_count),
                        sample_rate,
                        &mut mix_buf,
                        active_scratch,
                    )
                });
                if pending {
                    waiting.push(req);
                    continue;
                }
                result.map(|()| {
                    let peak = panko_media::peak_amplitude(&mix_buf);
                    state.lock().expect("volume peak cache poisoned").store(
                        req.revision,
                        req.frame_index,
                        &req.indices,
                        peak,
                    );
                    peak
                })
            };
            if req.response.send(result).is_ok() {
                process::notify_change();
            }
        }
        while let Some(mut job) = cache_jobs.pop_front() {
            if revision != Some(job.revision) {
                continue;
            }
            let Some(&first_frame) = job.chunks.as_slice().first() else {
                continue;
            };
            if let Some(proj) = project.as_ref() {
                let (_, pending) = inputs.with_wake(wake.clone(), || {
                    cache_volume_chunk(
                        proj,
                        &mut sessions,
                        &state,
                        &job.indices,
                        job.revision,
                        first_frame,
                        job.frame_count,
                        sample_rate,
                        &mut mix_buf,
                        &mut scratch,
                        &mut peaks,
                    )
                });
                if pending {
                    waiting_cache.push_back(job);
                    break;
                }
            }
            job.chunks.next();
            cache_jobs.push_back(job);
            break;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn cache_volume_chunk(
    project: &Project,
    sessions: &mut HashMap<AudioSourceKey, AudioRenderSession>,
    state: &Mutex<VolumePeakCacheState>,
    indices: &[usize],
    revision: u64,
    first_frame: usize,
    frame_count: usize,
    sample_rate: u32,
    mix_buf: &mut Vec<f32>,
    scratch: &mut MixScratch,
    peaks: &mut Vec<f32>,
) {
    let _m = shrimply_profiling::measure("Volume peak cache / Build timeline");
    let chunk_frames = (frame_count - first_frame).min(VOLUME_PEAK_CACHE_CHUNK_FRAMES);
    let Some(pos) = panko_core::time_from_frame(first_frame as u64, project.fps) else {
        return;
    };
    let Some(spans) =
        panko_media::timeline_sample_frame_spans(pos, project.fps, sample_rate, chunk_frames)
    else {
        return;
    };
    let start_sample = spans[0].0;
    let end_sample = spans.last().expect("chunk spans non-empty").1;
    let count = usize::try_from(end_sample.saturating_sub(start_sample))
        .expect("volume peak cache chunk exceeds addressable memory");
    if mix_project_selected_into(
        project,
        sessions,
        indices,
        (start_sample, count),
        sample_rate,
        mix_buf,
        scratch,
    )
    .is_err()
    {
        return;
    }
    let sample_offset = |frame: u64| {
        usize::try_from(frame.saturating_sub(start_sample))
            .expect("volume peak cache offset overflow")
            .checked_mul(CHANNELS)
            .expect("volume peak cache sample offset overflow")
    };
    peaks.clear();
    peaks.extend(
        spans.into_iter().map(|(s, e)| {
            panko_media::peak_amplitude(&mix_buf[sample_offset(s)..sample_offset(e)])
        }),
    );
    let mut state = state.lock().expect("volume peak cache poisoned");
    if state.revision == Some(revision)
        && let Some(values) = state.values.get_mut(indices)
    {
        values[first_frame..first_frame + peaks.len()].copy_from_slice(peaks);
    }
}
