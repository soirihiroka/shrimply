use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::thread;

use hashbrown::HashMap;
use shrimply_lip_sync::{FrameAudioAnalysis, FrameMouthMixer, MouthCue, MouthShape, MouthValue};
use shrimply_project_document::project::{Project, Time};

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
    track_ids: Vec<uuid::Uuid>,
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
    latest_audio_revisions: HashMap<Vec<uuid::Uuid>, u64>,
    latest_ranges: HashMap<(u128, Vec<usize>, bool), MouthAnalysisKey>,
    values: HashMap<MouthAnalysisKey, CachedMouthAnalysis>,
}

impl MouthAnalysisCacheState {
    fn is_pending(&self, key: &MouthAnalysisKey) -> bool {
        self.latest_audio_revisions.get(&key.track_ids) == Some(&key.audio_revision)
            && matches!(self.values.get(key), Some(CachedMouthAnalysis::Pending))
    }
}

struct MouthAnalysisService {
    cache: Arc<(Mutex<MouthAnalysisCacheState>, Condvar)>,
    commands: mpsc::Sender<(MouthAnalysisKey, Arc<Project>)>,
}

static MOUTH_ANALYSIS_SERVICE: OnceLock<MouthAnalysisService> = OnceLock::new();

pub struct FrameAudioSampler {
    volume: FrameVolumeSampler,
    mouth: FrameMouthSampler,
}

impl Default for FrameAudioSampler {
    fn default() -> Self {
        Self::preview(EXPRESSION_SAMPLE_RATE_HZ)
    }
}

impl FrameAudioSampler {
    pub fn preview(sample_rate: u32) -> Self {
        Self {
            volume: FrameVolumeSampler::new(sample_rate),
            mouth: FrameMouthSampler::preview(),
        }
    }

    pub fn export(sample_rate: u32) -> Self {
        Self {
            volume: FrameVolumeSampler::new(sample_rate),
            mouth: FrameMouthSampler::export(),
        }
    }

    pub fn sample(
        &mut self,
        project: &Project,
        position: Time,
        revision: u64,
    ) -> FrameAudioAnalysis {
        FrameAudioAnalysis {
            volume: self.volume.sample(project, position, revision),
            mouth: self.mouth.sample(project, position, revision),
        }
    }
}

pub struct FrameMouthSampler {
    revision: Option<u64>,
    audio_revision: u64,
    track_ids: Vec<uuid::Uuid>,
    project: Option<Arc<Project>>,
    blocking: bool,
}

impl FrameMouthSampler {
    pub fn preview() -> Self {
        Self::new(false)
    }

    pub fn export() -> Self {
        Self::new(true)
    }

    fn new(blocking: bool) -> Self {
        Self {
            revision: None,
            audio_revision: 0,
            track_ids: Vec::new(),
            project: None,
            blocking,
        }
    }

    pub fn sample(&mut self, project: &Project, position: Time, revision: u64) -> FrameMouthMixer {
        let track_ids: Vec<_> = project.audio_tracks.iter().map(|t| t.id).collect();
        if self.revision != Some(revision) || self.track_ids != track_ids {
            self.revision = Some(revision);
            self.audio_revision = mouth_audio_revision(project);
            self.track_ids = track_ids;
            self.project = Some(Arc::new(project.clone()));
            mouth_analysis_service().set_project(&self.track_ids, self.audio_revision);
        }
        let project = Arc::clone(self.project.as_ref().expect("mouth sampler initialized"));
        let track_ids = self.track_ids.clone();
        let (audio_revision, blocking) = (self.audio_revision, self.blocking);
        FrameMouthMixer::resolving(
            project.audio_tracks.len(),
            move |indices, item_id, start, end| {
                mouth_analysis_service().resolve(
                    Arc::clone(&project),
                    &track_ids,
                    indices,
                    item_id,
                    audio_revision,
                    start,
                    end,
                    position,
                    blocking,
                )
            },
        )
    }
}

fn mouth_audio_revision(project: &Project) -> u64 {
    let mut hasher = DefaultHasher::new();
    serde_json::to_vec(&(&project.audio_tracks, &project.folded_sequences))
        .expect("project audio must serialize for lip-sync caching")
        .hash(&mut hasher);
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
    fn set_project(&self, track_ids: &[uuid::Uuid], audio_revision: u64) {
        let (lock, changed) = &*self.cache;
        let mut state = lock.lock().expect("mouth analysis cache poisoned");
        state
            .latest_audio_revisions
            .insert(track_ids.to_vec(), audio_revision);
        state
            .values
            .retain(|k, _| k.track_ids != track_ids || k.audio_revision == audio_revision);
        state
            .latest_ranges
            .retain(|_, k| k.track_ids != track_ids || k.audio_revision == audio_revision);
        changed.notify_all();
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve(
        &self,
        project: Arc<Project>,
        track_ids: &[uuid::Uuid],
        indices: &[usize],
        item_id: u128,
        audio_revision: u64,
        start: Time,
        end: Time,
        position: Time,
        blocking: bool,
    ) -> MouthValue {
        let start_frame = start.as_sample_frame(LIP_SYNC_SAMPLE_RATE);
        let end_frame = end.as_sample_frame(LIP_SYNC_SAMPLE_RATE);
        if indices.is_empty() || end_frame <= start_frame {
            return MouthValue::Ready(MouthShape::X);
        }
        let key = MouthAnalysisKey {
            audio_revision,
            track_ids: track_ids.to_vec(),
            indices: indices.to_vec(),
            start_frame,
            end_frame,
        };
        let (lock, changed) = &*self.cache;
        let mut state = lock.lock().expect("mouth analysis cache poisoned");
        if state.latest_audio_revisions.get(track_ids) != Some(&audio_revision) {
            return MouthValue::Pending;
        }
        if let Some(prev) = state
            .latest_ranges
            .insert((item_id, indices.to_vec(), blocking), key.clone())
            && prev != key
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
                .send((key.clone(), project))
                .expect("mouth analysis worker stopped unexpectedly");
        }
        loop {
            match state.values.get(&key) {
                Some(CachedMouthAnalysis::Ready(cues)) => {
                    let range_start = Time::from_fraction(
                        i64::try_from(start_frame).unwrap_or(i64::MAX),
                        i64::from(LIP_SYNC_SAMPLE_RATE),
                    );
                    let pos = position.saturating_sub(range_start);
                    let shape = cues
                        .iter()
                        .find(|cue| pos >= cue.start && pos < cue.end)
                        .map_or(MouthShape::X, |cue| cue.shape);
                    return MouthValue::Ready(shape);
                }
                Some(CachedMouthAnalysis::Failed(error)) => {
                    return MouthValue::Failed(error.clone());
                }
                Some(CachedMouthAnalysis::Pending) if blocking => {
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

enum VolumePeakCacheCommand {
    SetProject {
        project: Arc<Project>,
        revision: u64,
    },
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

struct VolumePeakCache {
    state: Arc<Mutex<VolumePeakCacheState>>,
    commands: mpsc::Sender<VolumePeakCacheCommand>,
}

struct ResolveVolumeRequest {
    project: Arc<Project>,
    indices: Vec<usize>,
    start_frame: u64,
    frame_count: usize,
    response: mpsc::SyncSender<f32>,
}

struct VolumeFrameResolver {
    commands: mpsc::Sender<ResolveVolumeRequest>,
}

impl VolumeFrameResolver {
    fn new(sample_rate: u32) -> Arc<Self> {
        let (commands, receiver) = mpsc::channel();
        thread::Builder::new()
            .name("volume-frame-resolver".into())
            .spawn(move || volume_frame_resolver_worker(receiver, sample_rate))
            .expect("could not start volume frame resolver worker");
        Arc::new(Self { commands })
    }

    fn request(
        &self,
        project: Arc<Project>,
        indices: &[usize],
        start_frame: u64,
        frame_count: usize,
    ) -> mpsc::Receiver<f32> {
        let (response, result) = mpsc::sync_channel(1);
        self.commands
            .send(ResolveVolumeRequest {
                project,
                indices: indices.to_vec(),
                start_frame,
                frame_count,
                response,
            })
            .expect("volume frame resolver worker stopped unexpectedly");
        result
    }
}

impl VolumePeakCache {
    fn new(sample_rate: u32) -> Arc<Self> {
        let (commands, receiver) = mpsc::channel();
        let state = Arc::new(Mutex::new(VolumePeakCacheState::default()));
        let worker_state = Arc::clone(&state);
        thread::Builder::new()
            .name("volume-peak-cache".into())
            .spawn(move || volume_peak_cache_worker(receiver, worker_state, sample_rate))
            .expect("could not start volume peak cache worker");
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
            .send(VolumePeakCacheCommand::SetProject { project, revision })
            .expect("volume peak cache worker stopped unexpectedly");
    }

    fn get_or_request(&self, revision: u64, frame_index: usize, indices: &[usize]) -> Option<f32> {
        let mut state = self.state.lock().expect("volume peak cache poisoned");
        if state.revision != Some(revision) {
            return None;
        }
        if let Some(value) = state
            .values
            .get(indices)
            .and_then(|values| values.get(frame_index))
            .copied()
            .filter(|v| v.is_finite())
        {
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
                .send(VolumePeakCacheCommand::Cache {
                    indices: indices.to_vec(),
                    revision,
                    first_frame: frame_index,
                })
                .expect("volume peak cache worker stopped unexpectedly");
        }
        None
    }

    fn store(&self, revision: u64, frame_index: usize, indices: &[usize], value: f32) {
        let mut state = self.state.lock().expect("volume peak cache poisoned");
        if state.revision == Some(revision)
            && let Some(slot) = state
                .values
                .get_mut(indices)
                .and_then(|v| v.get_mut(frame_index))
        {
            *slot = value;
        }
    }
}

pub struct FrameVolumeSampler {
    sample_rate: u32,
    project: Option<Arc<Project>>,
    cache_revision: Option<u64>,
    cache: Option<(u64, panko_media::FrameVolumeMixer)>,
    peaks: Arc<VolumePeakCache>,
    resolver: Arc<VolumeFrameResolver>,
}

impl FrameVolumeSampler {
    pub fn new(sample_rate: u32) -> Self {
        let sample_rate = sample_rate.max(1);
        Self {
            sample_rate,
            project: None,
            cache_revision: None,
            cache: None,
            peaks: VolumePeakCache::new(sample_rate),
            resolver: VolumeFrameResolver::new(sample_rate),
        }
    }

    pub fn sample(
        &mut self,
        project: &Project,
        position: Time,
        revision: u64,
    ) -> panko_media::FrameVolumeMixer {
        let _m = shrimply_profiling::measure("Volume sampling / Total");
        if self.cache_revision != Some(revision) {
            self.cache_revision = Some(revision);
            self.cache = None;
            let project = Arc::new(project.clone());
            self.peaks.set_project(Arc::clone(&project), revision);
            self.project = Some(project);
        }
        let Some(spans) =
            panko_media::timeline_sample_frame_spans(position, project.fps, self.sample_rate, 1)
        else {
            return panko_media::FrameVolumeMixer::silent(project.audio_tracks.len());
        };
        let (start_frame, end_frame) = spans[0];
        if let Some((_, mixer)) = self.cache.as_ref().filter(|(s, _)| *s == start_frame) {
            return mixer.clone();
        }
        let frame_index = panko_core::frame_index(position, project.fps)
            .and_then(|i| usize::try_from(i).ok())
            .unwrap_or(0);
        let frame_count = usize::try_from(end_frame.saturating_sub(start_frame))
            .expect("volume frame exceeds addressable memory");
        let peaks = Arc::clone(&self.peaks);
        let resolver = Arc::clone(&self.resolver);
        let deferred = Arc::clone(&resolver);
        let project = Arc::clone(self.project.as_ref().expect("volume project snapshot"));
        let deferred_project = Arc::clone(&project);
        let requests = Mutex::new(HashMap::<Vec<usize>, mpsc::Receiver<f32>>::new());
        let mixer =
            panko_media::FrameVolumeMixer::resolving(project.audio_tracks.len(), move |indices| {
                if let Some(value) = peaks.get_or_request(revision, frame_index, indices) {
                    return value;
                }
                let _m = shrimply_profiling::measure("Volume sampling / Mix tracks");
                let value = resolver
                    .request(Arc::clone(&project), indices, start_frame, frame_count)
                    .recv()
                    .expect("volume frame resolver worker dropped a request");
                peaks.store(revision, frame_index, indices, value);
                value
            })
            .with_deferred_resolver(move |indices| {
                use panko_media::VolumeValue;
                let mut requests = requests.lock().expect("deferred volume requests poisoned");
                let request = requests.entry(indices.to_vec()).or_insert_with(|| {
                    deferred.request(
                        Arc::clone(&deferred_project),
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
        self.cache = Some((start_frame, mixer.clone()));
        mixer
    }
}

fn volume_frame_resolver_worker(commands: mpsc::Receiver<ResolveVolumeRequest>, sample_rate: u32) {
    let mut project = None;
    let mut sessions = HashMap::new();
    while let Ok(req) = commands.recv() {
        if project
            .as_ref()
            .is_none_or(|prev| !Arc::ptr_eq(prev, &req.project))
        {
            sessions.clear();
            project = Some(Arc::clone(&req.project));
        }
        assert!(
            req.indices
                .iter()
                .all(|&i| i < req.project.audio_tracks.len()),
            "volume selection exceeds project tracks"
        );
        let mixed = mix_project_selected_range(
            &req.project,
            &mut sessions,
            &req.indices,
            req.start_frame,
            req.frame_count,
            sample_rate,
        );
        let _ = req.response.send(panko_media::peak_amplitude(&mixed));
    }
}

fn volume_peak_cache_worker(
    commands: mpsc::Receiver<VolumePeakCacheCommand>,
    state: Arc<Mutex<VolumePeakCacheState>>,
    sample_rate: u32,
) {
    let mut project = None;
    let mut revision = None;
    let mut sessions = HashMap::new();
    while let Ok(command) = commands.recv() {
        match command {
            VolumePeakCacheCommand::SetProject {
                project: next,
                revision: next_rev,
            } => {
                sessions.clear();
                project = Some(next);
                revision = Some(next_rev);
            }
            VolumePeakCacheCommand::Cache {
                indices,
                revision: req_rev,
                first_frame,
            } => {
                if let Some(project) = project.as_ref()
                    && revision == Some(req_rev)
                    && indices.iter().all(|&i| i < project.audio_tracks.len())
                {
                    cache_project_volume_peaks(
                        project,
                        &mut sessions,
                        &state,
                        &indices,
                        req_rev,
                        first_frame,
                        sample_rate,
                    );
                }
            }
        }
    }
}

fn cache_project_volume_peaks(
    project: &Project,
    sessions: &mut HashMap<AudioSourceKey, AudioRenderSession>,
    state: &Mutex<VolumePeakCacheState>,
    indices: &[usize],
    revision: u64,
    requested_frame: usize,
    sample_rate: u32,
) {
    let Some(frame_count) = panko_core::frame_count(project.duration(), project.fps)
        .and_then(|c| usize::try_from(c).ok())
    else {
        return;
    };
    let _m = shrimply_profiling::measure("Volume peak cache / Build timeline");
    let first_chunk = requested_frame.min(frame_count.saturating_sub(1))
        / VOLUME_PEAK_CACHE_CHUNK_FRAMES
        * VOLUME_PEAK_CACHE_CHUNK_FRAMES;
    let chunks = (first_chunk..frame_count)
        .step_by(VOLUME_PEAK_CACHE_CHUNK_FRAMES)
        .chain((0..first_chunk).step_by(VOLUME_PEAK_CACHE_CHUNK_FRAMES));
    for first_frame in chunks {
        if state.lock().expect("volume peak cache poisoned").revision != Some(revision) {
            return;
        }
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
        let mixed = mix_project_selected_range(
            project,
            sessions,
            indices,
            start_sample,
            count,
            sample_rate,
        );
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
        if state.revision != Some(revision) {
            return;
        }
        let values = state
            .values
            .get_mut(indices)
            .expect("requested volume peak cache entry disappeared");
        values[first_frame..first_frame + peaks.len()].copy_from_slice(&peaks);
    }
}
