use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::thread;

use hashbrown::HashMap;
use panko_core::time_from_sample_frame;
use shrimply_lip_sync::{FrameAudioAnalysis, FrameMouthMixer, MouthCue, MouthShape, MouthValue};
use shrimply_project_document::project::{Project, Time};
use uuid::Uuid;

use super::{
    AudioRenderSession, AudioSourceKey, CHANNELS, OFFLINE_MIX_CHUNK_FRAMES,
    mix_project_selected_range,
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

enum CachedMouthAnalysis {
    Pending,
    Ready(Vec<MouthCue>),
    Failed(String),
}

#[derive(Default)]
struct MouthAnalysisCacheState {
    latest_audio_revisions: HashMap<Arc<[Uuid]>, u64>,
    latest_ranges: HashMap<(u128, Vec<usize>, bool), MouthAnalysisKey>,
    values: HashMap<MouthAnalysisKey, CachedMouthAnalysis>,
}

impl MouthAnalysisCacheState {
    fn is_pending(&self, key: &MouthAnalysisKey) -> bool {
        self.latest_audio_revisions.get(&key.track_ids) == Some(&key.audio_revision)
            && matches!(self.values.get(key), Some(CachedMouthAnalysis::Pending))
    }
}

struct MouthQuery<'a> {
    project: Arc<Project>,
    track_ids: &'a Arc<[Uuid]>,
    indices: &'a [usize],
    item_id: u128,
    audio_revision: u64,
    start: Time,
    end: Time,
    position: Time,
    blocking: bool,
}

struct MouthAnalysisService {
    cache: Arc<(Mutex<MouthAnalysisCacheState>, Condvar)>,
    commands: mpsc::Sender<(MouthAnalysisKey, Arc<Project>)>,
}

static MOUTH_ANALYSIS_SERVICE: OnceLock<MouthAnalysisService> = OnceLock::new();

pub struct FrameAudioSampler {
    sample_rate: u32,
    blocking_mouth: bool,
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
        Self::new(sample_rate, false)
    }

    pub fn export(sample_rate: u32) -> Self {
        Self::new(sample_rate, true)
    }

    fn new(sample_rate: u32, blocking_mouth: bool) -> Self {
        let sample_rate = sample_rate.max(1);
        Self {
            sample_rate,
            blocking_mouth,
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
        let revision_changed = self.revision != Some(revision);
        if revision_changed || tracks_changed {
            let shared_project = Arc::new(project.clone());
            self.revision = Some(revision);
            self.audio_revision = mouth_audio_revision(project);
            self.track_ids = project.audio_tracks.iter().map(|t| t.id).collect();
            self.volume_cache = None;
            self.volume
                .set_project(Arc::clone(&shared_project), revision);
            mouth_analysis_service().set_project(&self.track_ids, self.audio_revision);
            self.project = Some(shared_project);
        }

        let shared_project = Arc::clone(self.project.as_ref().expect("audio sampler initialized"));
        let volume = self.sample_volume(&shared_project, position, revision);
        let track_ids = Arc::clone(&self.track_ids);
        let (audio_revision, blocking) = (self.audio_revision, self.blocking_mouth);
        let mouth = FrameMouthMixer::resolving(
            shared_project.audio_tracks.len(),
            move |indices, item_id, start, end| {
                mouth_analysis_service().resolve(MouthQuery {
                    project: Arc::clone(&shared_project),
                    track_ids: &track_ids,
                    indices,
                    item_id,
                    audio_revision,
                    start,
                    end,
                    position,
                    blocking,
                })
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
            return mixer.clone();
        }
        let frame_index = panko_core::frame_index(position, project.fps)
            .and_then(|i| usize::try_from(i).ok())
            .unwrap_or(0);
        let frame_count = usize::try_from(end_frame.saturating_sub(start_frame))
            .expect("volume frame exceeds addressable memory");
        let volume = Arc::clone(&self.volume);
        let deferred_volume = Arc::clone(&volume);
        let sync_project = Arc::clone(project);
        let deferred_project = Arc::clone(project);
        let requests = Mutex::new(HashMap::<Vec<usize>, mpsc::Receiver<f32>>::new());
        let mixer =
            panko_media::FrameVolumeMixer::resolving(project.audio_tracks.len(), move |indices| {
                if let Some(value) = volume.get_or_request(revision, frame_index, indices) {
                    return value;
                }
                let _m = shrimply_profiling::measure("Volume sampling / Mix tracks");
                volume
                    .resolve(
                        Arc::clone(&sync_project),
                        revision,
                        frame_index,
                        indices,
                        start_frame,
                        frame_count,
                    )
                    .recv()
                    .expect("volume worker dropped a request")
            })
            .with_deferred_resolver(move |indices| {
                use panko_media::VolumeValue;
                if let Some(value) = deferred_volume.get_or_request(revision, frame_index, indices)
                {
                    return VolumeValue::Ready(value);
                }
                let mut requests = requests.lock().expect("deferred volume requests poisoned");
                let request = requests.entry(indices.to_vec()).or_insert_with(|| {
                    deferred_volume.resolve(
                        Arc::clone(&deferred_project),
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
                        VolumeValue::Ready(value)
                    }
                    Err(mpsc::TryRecvError::Empty) => VolumeValue::Pending,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        VolumeValue::Failed("Volume analysis worker dropped a request".into())
                    }
                }
            });
        self.volume_cache = Some((start_frame, mixer.clone()));
        mixer
    }
}

fn mouth_audio_revision(project: &Project) -> u64 {
    let mut hasher = DefaultHasher::new();
    crate::write_json_hash(
        &mut hasher,
        &(&project.audio_tracks, &project.folded_sequences),
    );
    for asset in crate::project_audio_items(project)
        .filter(|item| item.uses_file_asset())
        .filter_map(|item| item.file.snapshot().ok())
    {
        asset.hash(&mut hasher);
    }
    hasher.finish()
}

fn mouth_analysis_service() -> &'static MouthAnalysisService {
    MOUTH_ANALYSIS_SERVICE.get_or_init(|| {
        let cache = Arc::new((
            Mutex::new(MouthAnalysisCacheState::default()),
            Condvar::new(),
        ));
        let (commands, receiver) = mpsc::channel();
        let worker_cache = Arc::clone(&cache);
        thread::Builder::new()
            .name("mouth-analysis".into())
            .spawn(move || mouth_analysis_worker(receiver, worker_cache))
            .expect("could not start mouth analysis worker");
        MouthAnalysisService { cache, commands }
    })
}

impl MouthAnalysisService {
    fn set_project(&self, track_ids: &Arc<[Uuid]>, audio_revision: u64) {
        let (lock, changed) = &*self.cache;
        let mut state = lock.lock().expect("mouth analysis cache poisoned");
        state
            .latest_audio_revisions
            .insert(Arc::clone(track_ids), audio_revision);
        state
            .values
            .retain(|k, _| k.track_ids != *track_ids || k.audio_revision == audio_revision);
        state
            .latest_ranges
            .retain(|_, k| k.track_ids != *track_ids || k.audio_revision == audio_revision);
        changed.notify_all();
    }

    fn resolve(&self, query: MouthQuery<'_>) -> MouthValue {
        let start_frame = query.start.as_sample_frame(LIP_SYNC_SAMPLE_RATE);
        let end_frame = query.end.as_sample_frame(LIP_SYNC_SAMPLE_RATE);
        if query.indices.is_empty() || end_frame <= start_frame {
            return MouthValue::Ready(MouthShape::X);
        }
        let key = MouthAnalysisKey {
            audio_revision: query.audio_revision,
            track_ids: Arc::clone(query.track_ids),
            indices: query.indices.to_vec(),
            start_frame,
            end_frame,
        };
        let (lock, changed) = &*self.cache;
        let mut state = lock.lock().expect("mouth analysis cache poisoned");
        if state.latest_audio_revisions.get(query.track_ids) != Some(&query.audio_revision) {
            return MouthValue::Pending;
        }
        if let Some(prev) = state.latest_ranges.insert(
            (query.item_id, query.indices.to_vec(), query.blocking),
            key.clone(),
        ) && prev != key
            && !state.latest_ranges.values().any(|latest| latest == &prev)
            && matches!(state.values.get(&prev), Some(CachedMouthAnalysis::Pending))
        {
            state.values.remove(&prev);
            changed.notify_all();
        }
        if !state.values.contains_key(&key) {
            state
                .values
                .insert(key.clone(), CachedMouthAnalysis::Pending);
            self.commands
                .send((key.clone(), query.project))
                .expect("mouth analysis worker stopped unexpectedly");
        }
        loop {
            match state.values.get(&key) {
                Some(CachedMouthAnalysis::Ready(cues)) => {
                    let range_start = time_from_sample_frame(
                        start_frame.min(i64::MAX as u64),
                        LIP_SYNC_SAMPLE_RATE,
                    );
                    let pos = query.position.saturating_sub(range_start);
                    let idx = cues.partition_point(|cue| cue.start <= pos);
                    let shape = idx
                        .checked_sub(1)
                        .and_then(|i| cues.get(i))
                        .filter(|cue| pos < cue.end)
                        .map_or(MouthShape::X, |cue| cue.shape);
                    return MouthValue::Ready(shape);
                }
                Some(CachedMouthAnalysis::Failed(error)) => {
                    return MouthValue::Failed(error.clone());
                }
                Some(CachedMouthAnalysis::Pending) if query.blocking => {
                    state = changed.wait(state).expect("mouth analysis cache poisoned");
                }
                _ => return MouthValue::Pending,
            }
        }
    }
}

fn mouth_analysis_worker(
    commands: mpsc::Receiver<(MouthAnalysisKey, Arc<Project>)>,
    cache: Arc<(Mutex<MouthAnalysisCacheState>, Condvar)>,
) {
    let (lock, changed) = &*cache;
    while let Ok((key, project)) = commands.recv() {
        if !lock
            .lock()
            .expect("mouth analysis cache poisoned")
            .is_pending(&key)
        {
            continue;
        }
        let result = if key.indices.iter().all(|&i| i < project.audio_tracks.len()) {
            render_mouth_samples(&project, &key.indices, key.start_frame, key.end_frame)
                .and_then(|samples| shrimply_lip_sync::analyze(&samples))
        } else {
            Err("mouth analysis track selection is out of range".into())
        };
        let mut state = lock.lock().expect("mouth analysis cache poisoned");
        if state.is_pending(&key) {
            state.values.insert(
                key,
                match result {
                    Ok(cues) => CachedMouthAnalysis::Ready(cues),
                    Err(error) => CachedMouthAnalysis::Failed(error),
                },
            );
        } else {
            state.values.remove(&key);
        }
        changed.notify_all();
    }
}

fn render_mouth_samples(
    project: &Project,
    indices: &[usize],
    start_frame: u64,
    end_frame: u64,
) -> Result<Vec<i16>, String> {
    let frame_count = usize::try_from(end_frame.saturating_sub(start_frame))
        .map_err(|_| "project audio is too long for lip-sync analysis".to_string())?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(frame_count)
        .map_err(|e| format!("could not allocate lip-sync audio: {e}"))?;
    let mut sessions = HashMap::new();
    let mut timeline_frame = start_frame;
    while timeline_frame < end_frame {
        let frames = (end_frame - timeline_frame).min(OFFLINE_MIX_CHUNK_FRAMES) as usize;
        let samples = mix_project_selected_range(
            project,
            &mut sessions,
            indices,
            timeline_frame,
            frames,
            LIP_SYNC_SAMPLE_RATE,
        );
        output.extend(samples.as_chunks::<CHANNELS>().0.iter().map(|ch| {
            let mono = (ch[0] + ch[1]) * 0.5;
            (mono.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16
        }));
        timeline_frame += frames as u64;
    }
    Ok(output)
}

struct ResolveVolumeRequest {
    project: Arc<Project>,
    revision: u64,
    frame_index: usize,
    indices: Vec<usize>,
    start_frame: u64,
    frame_count: usize,
    response: mpsc::SyncSender<f32>,
}

enum VolumeCommand {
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
        thread::Builder::new()
            .name("volume-worker".into())
            .spawn(move || volume_worker_loop(receiver, worker_state, sample_rate))
            .expect("could not start volume worker");
        Arc::new(Self { state, commands })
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
    ) -> mpsc::Receiver<f32> {
        let (response, result) = mpsc::sync_channel(1);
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
) {
    let mut project: Option<Arc<Project>> = None;
    let mut revision: Option<u64> = None;
    let mut sessions = HashMap::new();
    let mut cache_jobs: VecDeque<CacheJob> = VecDeque::new();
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
                    cache_jobs.clear();
                    project = Some(next);
                    revision = Some(next_rev);
                }
                VolumeCommand::Resolve(req) => {
                    let cached = state.lock().expect("volume peak cache poisoned").get(
                        req.revision,
                        req.frame_index,
                        &req.indices,
                    );
                    let peak = if let Some(peak) = cached {
                        peak
                    } else {
                        assert!(
                            req.indices
                                .iter()
                                .all(|&i| i < req.project.audio_tracks.len()),
                            "volume selection exceeds project tracks"
                        );
                        let mut fallback_sessions = HashMap::new();
                        let active_sessions = if project
                            .as_ref()
                            .is_some_and(|prev| Arc::ptr_eq(prev, &req.project))
                        {
                            &mut sessions
                        } else {
                            &mut fallback_sessions
                        };
                        let mixed = mix_project_selected_range(
                            &req.project,
                            active_sessions,
                            &req.indices,
                            req.start_frame,
                            req.frame_count,
                            sample_rate,
                        );
                        let peak = panko_media::peak_amplitude(&mixed);
                        state.lock().expect("volume peak cache poisoned").store(
                            req.revision,
                            req.frame_index,
                            &req.indices,
                            peak,
                        );
                        peak
                    };
                    let _ = req.response.send(peak);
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
        while let Some(mut job) = cache_jobs.pop_front() {
            if revision != Some(job.revision) {
                continue;
            }
            let Some(first_frame) = job.chunks.next() else {
                continue;
            };
            if let Some(proj) = project.as_ref() {
                cache_volume_chunk(
                    proj,
                    &mut sessions,
                    &state,
                    &job.indices,
                    job.revision,
                    first_frame,
                    job.frame_count,
                    sample_rate,
                );
            }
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
    let mixed =
        mix_project_selected_range(project, sessions, indices, start_sample, count, sample_rate);
    let sample_offset = |frame: u64| {
        usize::try_from(frame.saturating_sub(start_sample))
            .expect("volume peak cache offset overflow")
            .checked_mul(CHANNELS)
            .expect("volume peak cache sample offset overflow")
    };
    let peaks: Vec<_> = spans
        .into_iter()
        .map(|(s, e)| panko_media::peak_amplitude(&mixed[sample_offset(s)..sample_offset(e)]))
        .collect();
    let mut state = state.lock().expect("volume peak cache poisoned");
    if state.revision == Some(revision)
        && let Some(values) = state.values.get_mut(indices)
    {
        values[first_frame..first_frame + peaks.len()].copy_from_slice(&peaks);
    }
}
