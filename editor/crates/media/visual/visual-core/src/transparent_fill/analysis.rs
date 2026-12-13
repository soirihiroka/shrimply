use std::{
    sync::{LazyLock, Mutex, mpsc},
    thread,
};

use shrimply_project_document::project::{ItemAddress, Project, Time};
use shrimply_resource_pipeline::CancelToken;
use shrimply_resource_pipeline::analysis::AnalysisRegistry;
pub use shrimply_resource_pipeline::analysis::RunId;
use shrimply_visual_modifiers::transparent_fill::TransparentFillModifier;
use uuid::Uuid;

use super::{
    TransparentFillMaskCache, analysis_cache_key, analysis_frames, encode_mask, fill_effect,
};
use crate::modifier_input::{
    find_raster_modifier, poll_frame, render_input_project, rgba_byte_len,
};

const MAXIMUM_MASK_WORKERS: usize = 6;
const MAX_RETAINED_TERMINAL_JOBS: usize = 256;
const MASK_FLUSH_BATCH: usize = 32;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Status {
    Missing,
    Running { completed: u64, total: u64 },
    Complete,
    Cancelled,
    Failed(String),
}

pub enum FrameStatus {
    Pending,
    Ready(Vec<u8>),
}

pub trait FrameSource {
    fn frame(
        &mut self,
        project: &Project,
        position: Time,
        address: &ItemAddress,
        width: u32,
        height: u32,
    ) -> Result<FrameStatus, String>;
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct AnalysisIdentity {
    address: ItemAddress,
    modifier_id: Uuid,
    prompt_signature: u64,
    cache_key: String,
}

#[derive(Clone)]
pub struct PreparedStatus {
    identity: AnalysisIdentity,
    width: u32,
    height: u32,
    frames: u64,
}

struct Input {
    project: Project,
    address: ItemAddress,
    identity: AnalysisIdentity,
    frames: Vec<(Time, Time, u64)>,
    modifier: TransparentFillModifier,
}

struct MaskJob {
    frame_index: u64,
    rgba: Vec<u8>,
    seeds: Vec<(u32, u32)>,
    tolerance: f32,
}

struct MaskResult {
    frame_index: u64,
    png: Result<Vec<u8>, String>,
}

static JOBS: LazyLock<AnalysisRegistry<AnalysisIdentity, Status>> =
    LazyLock::new(|| AnalysisRegistry::with_max_terminal(MAX_RETAINED_TERMINAL_JOBS));

pub fn analyze_with<F, S>(
    project: Project,
    address: &ItemAddress,
    modifier_id: Uuid,
    source: F,
) -> Result<RunId, String>
where
    F: FnOnce() -> Result<S, String> + Send + 'static,
    S: FrameSource + 'static,
{
    let input = prepare_base(&project, address, modifier_id, true)?;
    let total = u64::try_from(input.frames.len())
        .map_err(|_| "transparent fill frame count is too large")?;
    let identity = input.identity.clone();
    let Some((run_id, cancelled)) = JOBS.try_start_without_conflict(
        identity.clone(),
        Status::Running {
            completed: 0,
            total,
        },
        (),
        |running, _| running.cache_key == identity.cache_key,
    ) else {
        return Err("transparent fill analysis is already running".into());
    };
    let worker_identity = identity.clone();
    let spawn = thread::Builder::new()
        .name(format!("transparent-fill-analysis-{modifier_id}"))
        .spawn(move || {
            let result = crate::workers::begin_rendering()
                .and_then(|_r| analyze_inner(input, run_id, &cancelled, &mut source()?));
            JOBS.finish(&worker_identity, run_id, |job| {
                let status = if job.cancel.is_cancelled() {
                    Status::Cancelled
                } else {
                    match result {
                        Ok(()) => Status::Complete,
                        Err(error) => Status::Failed(error),
                    }
                };
                Some((status, ()))
            });
        });
    if let Err(error) = spawn {
        JOBS.finish(&identity, run_id, |_| None);
        return Err(format!("spawn transparent fill analysis: {error}"));
    }
    Ok(run_id)
}

pub fn active_run_prepared(prepared: &PreparedStatus) -> Option<RunId> {
    JOBS.active_run(&prepared.identity, |job| {
        matches!(job.status, Status::Running { .. }).then_some(job.run_id)
    })
}

pub(crate) fn cancel_all() {
    JOBS.cancel_where(|_, _| Some(()));
}

pub fn cancel(run_id: RunId) -> bool {
    JOBS.cancel_run(
        run_id,
        |job| matches!(job.status, Status::Running { .. }),
        |_| Some((Status::Cancelled, ())),
    )
}

pub fn status(project: &Project, address: &ItemAddress, modifier_id: Uuid) -> Status {
    prepare_status(project, address, modifier_id)
        .map(|prepared| status_prepared(&prepared))
        .unwrap_or(Status::Missing)
}

pub fn status_prepared(prepared: &PreparedStatus) -> Status {
    if let Some(status) = JOBS.status(&prepared.identity) {
        return status;
    }
    if TransparentFillMaskCache::shared().analysis_complete(
        &prepared.identity.cache_key,
        prepared.width,
        prepared.height,
        prepared.frames,
    ) {
        Status::Complete
    } else {
        Status::Missing
    }
}

pub fn status_for_run(run_id: RunId) -> Status {
    JOBS.status_for_run(run_id).unwrap_or(Status::Missing)
}

fn prepare_base(
    project: &Project,
    address: &ItemAddress,
    modifier_id: Uuid,
    require_points: bool,
) -> Result<Input, String> {
    let item = project
        .video_item(address)
        .ok_or("transparent fill item no longer exists")?;
    let (index, fill) = find_raster_modifier(item, modifier_id, fill_effect)
        .ok_or("selected modifier is not Transparent Fill")?;
    if require_points && fill.points.is_empty() {
        return Err("add at least one transparent fill point before analyzing".into());
    }
    let frames = analysis_frames(project, address)?;
    let prompt_signature = fill.prompt_signature();
    let modifier = fill.clone();
    let render_project = render_input_project(project, address, index)?;
    let cache_key = analysis_cache_key(&render_project, address, modifier_id, prompt_signature);
    Ok(Input {
        project: render_project,
        identity: AnalysisIdentity {
            address: address.clone(),
            modifier_id,
            prompt_signature,
            cache_key,
        },
        address: address.clone(),
        frames,
        modifier,
    })
}

pub fn prepare_status(
    project: &Project,
    address: &ItemAddress,
    modifier_id: Uuid,
) -> Result<PreparedStatus, String> {
    let input = prepare_base(project, address, modifier_id, false)?;
    let frames = u64::try_from(input.frames.len())
        .map_err(|_| "transparent fill frame count is too large")?;
    Ok(PreparedStatus {
        identity: input.identity,
        width: project.canvas_size.width,
        height: project.canvas_size.height,
        frames,
    })
}

fn analyze_inner(
    input: Input,
    run_id: RunId,
    cancelled: &CancelToken,
    source: &mut impl FrameSource,
) -> Result<(), String> {
    let cache = TransparentFillMaskCache::shared();
    let staging_key = format!("{}:run:{}", input.identity.cache_key, Uuid::new_v4());
    cache.clear_key(&staging_key)?;
    let result = analyze_frames(&cache, &staging_key, &input, run_id, cancelled, source);
    if result.is_err() {
        let _ = cache.clear_key(&staging_key);
    }
    result
}

fn analyze_frames(
    cache: &TransparentFillMaskCache,
    staging_key: &str,
    input: &Input,
    run_id: RunId,
    cancelled: &CancelToken,
    source: &mut impl FrameSource,
) -> Result<(), String> {
    let width = input.project.canvas_size.width.max(1);
    let height = input.project.canvas_size.height.max(1);
    let expected_rgba = rgba_byte_len(width, height)?;
    let total = u64::try_from(input.frames.len())
        .map_err(|_| "transparent fill frame count is too large")?;
    let item = input
        .project
        .video_item(&input.address)
        .ok_or("transparent fill source item disappeared")?;
    let worker_count = thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        .saturating_sub(1)
        .clamp(1, MAXIMUM_MASK_WORKERS)
        .min(usize::try_from(total).unwrap_or(usize::MAX).max(1));
    let (job_tx, job_rx) = mpsc::sync_channel::<MaskJob>(worker_count);
    let job_rx = Mutex::new(job_rx);
    let (res_tx, res_rx) = mpsc::channel::<MaskResult>();
    thread::scope(|scope| -> Result<(), String> {
        for _ in 0..worker_count {
            let res_tx = res_tx.clone();
            let job_rx = &job_rx;
            let maximum_gap = input.modifier.maximum_gap;
            scope.spawn(move || {
                while let Ok(job) = job_rx.lock().expect("mask worker queue poisoned").recv() {
                    let png = if cancelled.is_cancelled() {
                        Err("transparent fill analysis cancelled".into())
                    } else {
                        panko::transparent_fill_mask(
                            &job.rgba,
                            width,
                            height,
                            &job.seeds,
                            job.tolerance,
                            maximum_gap,
                        )
                        .and_then(|mask| encode_mask(&mask, width, height))
                    };
                    if res_tx
                        .send(MaskResult {
                            frame_index: job.frame_index,
                            png,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        drop(res_tx);

        let mut submitted = 0_u64;
        let mut completed = 0_u64;
        let mut pending = Vec::with_capacity(MASK_FLUSH_BATCH);
        let mut store = |result: MaskResult, completed: &mut u64| -> Result<(), String> {
            let frame = i64::try_from(result.frame_index)
                .map_err(|_| "transparent fill frame is too large")?;
            pending.push((frame, result.png?));
            if pending.len() >= MASK_FLUSH_BATCH {
                cache.insert_batch(staging_key, &pending)?;
                pending.clear();
            }
            *completed += 1;
            let done = *completed;
            JOBS.update_active(&input.identity, run_id, |job| {
                if !job.cancel.is_cancelled() {
                    job.status = Status::Running {
                        completed: done,
                        total,
                    };
                }
            });
            Ok(())
        };

        for &(timeline_position, sequence_position, cache_index) in &input.frames {
            let Some(rgba) = poll_frame(
                || cancelled.is_cancelled(),
                || match source.frame(
                    &input.project,
                    timeline_position,
                    &input.address,
                    width,
                    height,
                )? {
                    FrameStatus::Pending => Ok(None),
                    FrameStatus::Ready(rgba) => Ok(Some(rgba)),
                },
            )?
            else {
                return Err("transparent fill analysis cancelled".into());
            };
            if rgba.len() != expected_rgba {
                return Err(format!(
                    "transparent fill frame has {} RGBA bytes; expected {expected_rgba}",
                    rgba.len()
                ));
            }
            let local_time =
                shrimply_project_document::project::generated_item_time(item, sequence_position)
                    .unwrap_or(Time::ZERO);
            let seeds = input
                .modifier
                .points
                .iter()
                .map(|point| {
                    let p = point
                        .position
                        .value_at(local_time)
                        .clamp(panko::Vec2::ZERO, panko::Vec2::ONE);
                    (
                        (p.x * width.saturating_sub(1) as f32).round() as u32,
                        (p.y * height.saturating_sub(1) as f32).round() as u32,
                    )
                })
                .collect();
            job_tx
                .send(MaskJob {
                    frame_index: cache_index,
                    rgba,
                    seeds,
                    tolerance: input.modifier.tolerance.value_at(local_time),
                })
                .map_err(|_| "transparent fill mask workers stopped unexpectedly")?;
            submitted += 1;
            while let Ok(result) = res_rx.try_recv() {
                store(result, &mut completed)?;
            }
        }
        drop(job_tx);
        while completed < submitted {
            let result = res_rx
                .recv()
                .map_err(|_| "transparent fill mask workers stopped unexpectedly")?;
            store(result, &mut completed)?;
        }
        cache.insert_batch(staging_key, &pending)
    })?;
    JOBS.update_active(&input.identity, run_id, |job| {
        if job.cancel.is_cancelled() {
            return Err("transparent fill analysis cancelled".into());
        }
        cache.publish_analysis(staging_key, &input.identity.cache_key, width, height, total)?;
        job.status = Status::Complete;
        Ok(())
    })
    .unwrap_or_else(|| Err("transparent fill analysis cancelled".into()))
}
