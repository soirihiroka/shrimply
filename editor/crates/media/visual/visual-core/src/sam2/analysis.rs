use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};

use hashbrown::HashMap;
use shrimply_project_document::project::{ItemAddress, Project, Time};
pub use shrimply_resource_pipeline::analysis::RunId;
use shrimply_resource_pipeline::analysis::{AnalysisRegistry, Transition};
use shrimply_visual_modifiers::sam2::{Sam2Model, Sam2Modifier, Sam2PointLabel};
use uuid::Uuid;

use super::{Sam2MaskCache, cache_key, sam2_effect};
use crate::modifier_input::{
    collect_analysis_frames, display_compute_error, for_each_raster_modifier, poll_frame,
};

const PROXY_JPEG_QUALITY: u8 = 95;
const MASK_FLUSH_BATCH: usize = 32;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct AnalysisTarget {
    pub address: ItemAddress,
    pub modifier_id: Uuid,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Status {
    Running {
        message: String,
        completed_frames: u64,
        total_frames: u64,
        prompt_signature: u64,
        server_url: String,
    },
    Complete {
        prompt_signature: u64,
    },
    Cancelling,
    Cancelled,
    Failed(String),
}

struct JobMeta {
    generation: u64,
    prompt_signature: u64,
    cancellation: Option<shrimply_compute_client::CancellationToken>,
}

static JOBS: LazyLock<AnalysisRegistry<AnalysisTarget, Status, JobMeta>> =
    LazyLock::new(|| AnalysisRegistry::with_max_terminal(256));

struct ClaimWake {
    pending: AtomicBool,
    notify: Box<dyn Fn() + Send + Sync>,
}

#[derive(Default)]
struct Claims {
    owners: HashMap<AnalysisTarget, RunId>,
    waiters: HashMap<AnalysisTarget, Vec<Weak<ClaimWake>>>,
}

static CLAIMS: LazyLock<Mutex<Claims>> = LazyLock::new(|| Mutex::new(Claims::default()));

struct Claim {
    target: AnalysisTarget,
    run_id: RunId,
}

impl Drop for Claim {
    fn drop(&mut self) {
        let waiters: Vec<_> = {
            let mut claims = CLAIMS.lock().expect("SAM2 claim lock poisoned");
            if claims.owners.get(&self.target) != Some(&self.run_id) {
                return;
            }
            claims.owners.remove(&self.target);
            claims
                .waiters
                .remove(&self.target)
                .into_iter()
                .flatten()
                .filter_map(|w| w.upgrade())
                .collect()
        };
        for waiter in waiters {
            if waiter
                .pending
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                (waiter.notify)();
            }
        }
    }
}

fn try_claim(target: &AnalysisTarget, run_id: RunId, wake: &Arc<ClaimWake>) -> Option<Claim> {
    if !is_current(target, run_id) {
        return None;
    }
    let mut claims = CLAIMS.lock().expect("SAM2 claim lock poisoned");
    let weak = Arc::downgrade(wake);
    let waiters = claims.waiters.entry(target.clone()).or_default();
    waiters.retain(|w| w.strong_count() > 0);
    if !waiters.iter().any(|w| w.ptr_eq(&weak)) {
        waiters.push(weak);
    }
    if claims.owners.contains_key(target) {
        return None;
    }
    claims.owners.insert(target.clone(), run_id);
    Some(Claim {
        target: target.clone(),
        run_id,
    })
}

pub fn start(target: AnalysisTarget, generation: u64, status: Status) {
    let prompt_signature = match &status {
        Status::Running {
            prompt_signature, ..
        }
        | Status::Complete { prompt_signature } => *prompt_signature,
        _ => panic!("a SAM2 analysis must start with its prompt signature"),
    };
    let meta = JobMeta {
        generation,
        prompt_signature,
        cancellation: None,
    };
    let replaced = if matches!(&status, Status::Running { .. }) {
        JOBS.start(target, status, meta).2
    } else {
        JOBS.insert_terminal(target, status, meta)
    };
    if let Some(c) = replaced.and_then(|job| job.meta.cancellation) {
        c.cancel();
    }
}

fn update(target: &AnalysisTarget, run_id: RunId, status: Status) -> bool {
    JOBS.transition_active(target, |job| {
        if job.run_id != run_id || matches!(&job.status, Status::Cancelling | Status::Cancelled) {
            return None;
        }
        if let Status::Running {
            prompt_signature, ..
        }
        | Status::Complete { prompt_signature } = &status
            && *prompt_signature != job.meta.prompt_signature
        {
            return None;
        }
        let transition = if matches!(&status, Status::Running { .. }) {
            Transition::Keep(status)
        } else {
            job.meta.cancellation = None;
            Transition::Finish(status)
        };
        Some((transition, ()))
    })
    .is_some()
}

fn is_current(target: &AnalysisTarget, run_id: RunId) -> bool {
    JOBS.active_run(target, |job| {
        (job.run_id == run_id && matches!(&job.status, Status::Running { .. })).then_some(())
    })
    .is_some()
}

pub fn cancel(target: &AnalysisTarget, run_id: RunId) -> bool {
    let Some(cancellation) = JOBS.transition_active(target, |job| {
        if job.run_id != run_id || !matches!(&job.status, Status::Running { .. }) {
            return None;
        }
        job.cancel.cancel();
        let cancellation = job.meta.cancellation.take();
        let transition = if cancellation.is_some() {
            Transition::Keep(Status::Cancelling)
        } else {
            Transition::Finish(Status::Cancelled)
        };
        Some((transition, cancellation))
    }) else {
        return false;
    };
    if let Some(c) = cancellation {
        c.cancel();
    }
    true
}

pub fn clear() {
    for cancellation in JOBS.clear(|meta| meta.cancellation) {
        cancellation.cancel();
    }
}

pub fn get_for_prompt(
    target: &AnalysisTarget,
    generation: u64,
    prompt_signature: u64,
) -> Option<Status> {
    JOBS.status_where(target, |meta| {
        meta.generation == generation && meta.prompt_signature == prompt_signature
    })
}

pub fn invalidate_if_stale(
    target: &AnalysisTarget,
    generation: u64,
    prompt_signature: u64,
) -> bool {
    let Some(cancellation) = JOBS.remove_if(
        target,
        |meta| meta.generation != generation || meta.prompt_signature != prompt_signature,
        |meta| meta.cancellation,
    ) else {
        return false;
    };
    if let Some(c) = cancellation {
        c.cancel();
    }
    true
}

pub fn active_run(
    target: &AnalysisTarget,
    generation: u64,
    prompt_signature: u64,
) -> Option<(RunId, String)> {
    JOBS.active_run(target, |job| {
        if job.meta.generation != generation || job.meta.prompt_signature != prompt_signature {
            return None;
        }
        match &job.status {
            Status::Running { server_url, .. } => Some((job.run_id, server_url.clone())),
            _ => None,
        }
    })
}

pub enum ProxyFrameStatus {
    Pending,
    Ready(Vec<u8>),
}

pub struct ProxyFrameRequest<'a> {
    pub project: &'a Project,
    pub target: &'a AnalysisTarget,
    pub timeline_position: Time,
    pub sequence_position: Time,
}

pub trait ProxyFrameSource {
    fn frame(&mut self, request: ProxyFrameRequest<'_>) -> Result<ProxyFrameStatus, String>;
}

pub struct Scheduler {
    wake: Arc<ClaimWake>,
    scheduled: HashMap<AnalysisTarget, RunId>,
}

impl Scheduler {
    pub fn new(notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            wake: Arc::new(ClaimWake {
                pending: AtomicBool::new(false),
                notify: Box::new(notify),
            }),
            scheduled: HashMap::new(),
        }
    }

    pub fn consume_notification(&self) {
        self.wake.pending.store(false, Ordering::Release);
    }

    pub fn schedule_next_with<F, S, E>(
        &mut self,
        project: &Project,
        source: F,
        on_error: E,
    ) -> Result<bool, String>
    where
        F: FnOnce() -> Result<S, String> + Send + 'static,
        S: ProxyFrameSource + 'static,
        E: FnOnce(String) + Send + 'static,
    {
        self.scheduled
            .retain(|target, _| project.video_item(&target.address).is_some());
        let Some(job) = pending_analysis(project, &self.scheduled)? else {
            return Ok(false);
        };
        let (target, run_id) = (job.target.clone(), job.run_id);
        let Some(claim) = try_claim(&target, run_id, &self.wake) else {
            return Ok(false);
        };
        spawn_analysis(project.clone(), job, claim, source, on_error);
        self.scheduled.insert(target, run_id);
        Ok(true)
    }
}

struct AnalysisJob {
    target: AnalysisTarget,
    run_id: RunId,
    prompt_signature: u64,
    cache_key: String,
    server_url: String,
    modifier: Sam2Modifier,
    frames: Vec<(Time, Time, i64)>,
    seed_frame: u64,
}

fn pending_analysis(
    project: &Project,
    scheduled: &HashMap<AnalysisTarget, RunId>,
) -> Result<Option<AnalysisJob>, String> {
    let mut found = None;
    for_each_raster_modifier(
        project,
        sam2_effect,
        |address, _, idx, modifier_id, sam2| {
            if sam2.analysis_generation == 0
                || (sam2.points.is_empty() && sam2.box_prompt.is_none())
            {
                return Ok(true);
            }
            let target = AnalysisTarget {
                address: address.clone(),
                modifier_id,
            };
            let prompt_signature = sam2.prompt_signature();
            let Some((run_id, server_url)) =
                active_run(&target, sam2.analysis_generation, prompt_signature)
            else {
                return Ok(true);
            };
            if scheduled.get(&target).copied() == Some(run_id) {
                return Ok(true);
            }
            let frames = analysis_frames(project, address)?;
            let seed_pos = sam2.seed_position.unwrap_or(frames[0].0);
            let seed_seq = project
                .timeline_time_to_sequence(&address.track(), seed_pos)
                .unwrap_or(frames[0].1);
            let seed_frame = frames
                .iter()
                .enumerate()
                .min_by_key(|(_, frame)| frame.1.abs_diff(seed_seq))
                .and_then(|(i, _)| u64::try_from(i).ok())
                .ok_or("SAM2 analysis has too many frames")?;
            found = Some(AnalysisJob {
                target,
                run_id,
                prompt_signature,
                cache_key: cache_key(project, address, modifier_id, idx, sam2)?,
                server_url,
                modifier: sam2.clone(),
                frames,
                seed_frame,
            });
            Ok(false)
        },
    )?;
    Ok(found)
}

pub(super) fn analysis_frame_count(
    project: &Project,
    address: &ItemAddress,
) -> Result<usize, String> {
    analysis_frames(project, address).map(|f| f.len())
}

fn analysis_frames(
    project: &Project,
    address: &ItemAddress,
) -> Result<Vec<(Time, Time, i64)>, String> {
    let item = project
        .video_item(address)
        .ok_or_else(|| "SAM2 source item no longer exists".to_string())?;
    let (start, end) = project
        .projected_item_times(address)
        .ok_or("SAM2 source item is not visible on the timeline")?;
    let mut frames = collect_analysis_frames(project.fps, start, end, false, |timeline_pos| {
        let Some(seq_pos) = project.timeline_time_to_sequence(&address.track(), timeline_pos)
        else {
            return Ok(None);
        };
        if seq_pos < item.start || seq_pos >= item.end {
            return Ok(None);
        }
        let cache_frame = panko_core::frame_index(seq_pos, project.fps)
            .ok_or("project frame rate must be positive for SAM2 analysis")?;
        Ok(Some((seq_pos, cache_frame)))
    })?;
    frames.sort_unstable_by_key(|f| f.2);
    Ok(frames)
}

fn update_progress(job: &AnalysisJob, message: &str, completed: u64, total: u64) -> bool {
    update(
        &job.target,
        job.run_id,
        Status::Running {
            message: message.to_string(),
            completed_frames: completed,
            total_frames: total,
            prompt_signature: job.prompt_signature,
            server_url: job.server_url.clone(),
        },
    )
}

fn analyze_clip<S: ProxyFrameSource>(
    project: &Project,
    job: &AnalysisJob,
    source: impl FnOnce() -> Result<S, String>,
    mask_cache: &Sam2MaskCache,
) -> Result<bool, String> {
    use shrimply_compute_client::{
        CancellationToken, Sam2AnalysisRequest, Sam2Box, Sam2Event, Sam2Model as ComputeModel,
        Sam2Point,
    };
    let total_frames = u64::try_from(job.frames.len()).map_err(|_| "too many SAM2 frames")?;
    let item = project
        .video_item(&job.target.address)
        .ok_or("SAM2 source item no longer exists")?;
    let seed =
        job.frames[usize::try_from(job.seed_frame).map_err(|_| "SAM2 seed frame overflow")?];
    let prompt_time =
        shrimply_project_document::project::generated_item_time(item, seed.1).unwrap_or(Time::ZERO);
    let model = match job.modifier.model {
        Sam2Model::Tiny => ComputeModel::Tiny,
        Sam2Model::Small => ComputeModel::Small,
        Sam2Model::BasePlus => ComputeModel::BasePlus,
        Sam2Model::Large => ComputeModel::Large,
    };
    let points = job
        .modifier
        .points
        .iter()
        .map(|p| Sam2Point {
            position: p
                .position
                .value_at(prompt_time)
                .clamp(panko::Vec2::ZERO, panko::Vec2::ONE),
            label: u8::from(matches!(p.label, Sam2PointLabel::Foreground)),
        })
        .collect();
    let box_prompt = job.modifier.box_prompt.map(|b| Sam2Box {
        minimum: b.min,
        maximum: b.max,
    });
    let request = Sam2AnalysisRequest::new(model, total_frames, job.seed_frame, points, box_prompt);
    let mut archive =
        tempfile::NamedTempFile::new().map_err(|e| format!("create SAM2 proxy archive: {e}"))?;
    shrimply_compute_client::write_sam2_archive_header(archive.as_file_mut(), &request)?;
    let progress_total = total_frames.saturating_mul(2);
    if !update_progress(job, "Preparing frames…", 0, progress_total) {
        return Ok(false);
    }
    let rendering = crate::workers::begin_rendering()?;
    let mut source = source()?;
    for (completed, &(timeline_position, sequence_position, _)) in job.frames.iter().enumerate() {
        let Some(rgba) = poll_frame(
            || !is_current(&job.target, job.run_id),
            || match source.frame(ProxyFrameRequest {
                project,
                target: &job.target,
                timeline_position,
                sequence_position,
            })? {
                ProxyFrameStatus::Pending => Ok(None),
                ProxyFrameStatus::Ready(rgba) => Ok(Some(rgba)),
            },
        )?
        else {
            return Ok(false);
        };
        let jpeg = ika::image::codecs::encode_opaque_jpeg(
            [super::MODEL_SIZE; 2],
            &rgba,
            PROXY_JPEG_QUALITY,
        )
        .map_err(|e| format!("Encode SAM2 proxy: {e}"))?;
        shrimply_compute_client::write_sam2_archive_frame(archive.as_file_mut(), &jpeg)?;
        if !update_progress(
            job,
            "Preparing frames…",
            completed as u64 + 1,
            progress_total,
        ) {
            return Ok(false);
        }
    }
    drop((source, rendering));
    archive
        .as_file_mut()
        .flush()
        .map_err(|e| format!("flush SAM2 proxy archive: {e}"))?;
    mask_cache.clear_key(&job.cache_key);
    let cancellation = CancellationToken::new(&job.server_url)?;
    let stored = JOBS
        .update_active(&job.target, job.run_id, |active| {
            let running = matches!(&active.status, Status::Running { .. });
            if running {
                active.meta.cancellation = Some(cancellation.clone());
            }
            running
        })
        .unwrap_or(false);
    if !stored || !update_progress(job, "Sending request…", total_frames, progress_total) {
        cancellation.cancel();
        return Ok(false);
    }
    let mut server_error = None;
    let mut result_frames = None;
    let mut received = vec![false; job.frames.len()];
    let mut received_count = 0_u64;
    let mut pending_masks = Vec::with_capacity(MASK_FLUSH_BATCH);
    let (batch_tx, batch_rx) = std::sync::mpsc::sync_channel::<Vec<(i64, Vec<u8>)>>(2);
    let write_result = std::thread::scope(|scope| -> Result<(), String> {
        let writer = scope.spawn(|| -> Result<(), String> {
            for batch in batch_rx {
                mask_cache.insert_batch(&job.cache_key, &batch)?;
            }
            Ok(())
        });
        let stream_result = shrimply_rpc::block_on(shrimply_compute_client::analyze_sam2(
            &job.server_url,
            &cancellation,
            archive.path(),
            |event| {
                if !is_current(&job.target, job.run_id) {
                    return false;
                }
                match event {
                    Sam2Event::Queued { position } => update_progress(
                        job,
                        &shrimply_compute_client::queued_status(position),
                        total_frames,
                        progress_total,
                    ),
                    Sam2Event::Progress {
                        message,
                        completed_frames,
                        ..
                    } => update_progress(
                        job,
                        &message,
                        total_frames.saturating_add(completed_frames.min(total_frames)),
                        progress_total,
                    ),
                    Sam2Event::Mask { frame_index, mask } => {
                        let Some(idx) = usize::try_from(frame_index)
                            .ok()
                            .filter(|&i| i < job.frames.len())
                        else {
                            server_error = Some(format!(
                                "SAM2 server returned out-of-range frame {frame_index}"
                            ));
                            return false;
                        };
                        if std::mem::replace(&mut received[idx], true) {
                            server_error = Some(format!(
                                "SAM2 server returned duplicate frame {frame_index}"
                            ));
                            return false;
                        }
                        received_count += 1;
                        pending_masks.push((job.frames[idx].2, mask));
                        if pending_masks.len() >= MASK_FLUSH_BATCH {
                            let batch = std::mem::replace(
                                &mut pending_masks,
                                Vec::with_capacity(MASK_FLUSH_BATCH),
                            );
                            if batch_tx.send(batch).is_err() {
                                return false;
                            }
                        }
                        true
                    }
                    Sam2Event::Result { completed_frames } => {
                        result_frames = Some(completed_frames);
                        true
                    }
                    Sam2Event::Error { code, message } => {
                        server_error = Some(format!("SAM2 server error {code}: {message}"));
                        false
                    }
                }
            },
        ))
        .map_err(|e| e.to_string())?;
        drop(batch_tx);
        let written = writer
            .join()
            .map_err(|_| "SAM2 mask cache writer panicked".to_string())?;
        written?;
        stream_result
    });
    write_result?;
    if let Some(error) = server_error {
        return Err(error);
    }
    if !is_current(&job.target, job.run_id) {
        return Ok(false);
    }
    mask_cache.insert_batch(&job.cache_key, &pending_masks)?;
    if result_frames != Some(total_frames) || received_count != total_frames {
        return Err(format!(
            "SAM2 server returned {received_count} unique masks and declared {}; expected {total_frames}",
            result_frames.unwrap_or(0)
        ));
    }
    Ok(true)
}

fn spawn_analysis<F, S, E>(project: Project, job: AnalysisJob, claim: Claim, source: F, on_error: E)
where
    F: FnOnce() -> Result<S, String> + Send + 'static,
    S: ProxyFrameSource + 'static,
    E: FnOnce(String) + Send + 'static,
{
    shrimply_resource_pipeline::process::spawn_background(move || {
        let _claim = claim;
        if !is_current(&job.target, job.run_id) {
            return;
        }
        let mask_cache = Sam2MaskCache::shared();
        let complete = Status::Complete {
            prompt_signature: job.prompt_signature,
        };
        if mask_cache.analysis_complete(&job.cache_key, job.frames.len()) {
            update(&job.target, job.run_id, complete);
            return;
        }
        match analyze_clip(&project, &job, source, &mask_cache) {
            Ok(true) => {
                mask_cache.complete_analysis(&job.cache_key);
                if !update(&job.target, job.run_id, complete) {
                    mask_cache.clear_key(&job.cache_key);
                }
            }
            Ok(false) => mask_cache.clear_key(&job.cache_key),
            Err(error) => {
                mask_cache.clear_key(&job.cache_key);
                if error.starts_with("Compute server connection failed") {
                    tracing::error!(%error, "SAM2 compute connection failed");
                }
                let display = display_compute_error(error.clone());
                if update(&job.target, job.run_id, Status::Failed(display)) {
                    on_error(error);
                }
            }
        }
        JOBS.transition_active(&job.target, |active| {
            if active.run_id != job.run_id {
                return None;
            }
            active.meta.cancellation = None;
            let transition = if matches!(&active.status, Status::Cancelling) {
                Transition::Finish(Status::Cancelled)
            } else {
                Transition::Unchanged
            };
            Some((transition, ()))
        });
    });
}
