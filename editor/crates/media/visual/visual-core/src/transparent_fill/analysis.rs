use std::{
    sync::{LazyLock, Mutex, mpsc},
    thread,
};

use shrimply_project_document::project::{ItemAddress, Project, Time};
use shrimply_resource_pipeline::CancelToken;
use shrimply_resource_pipeline::analysis::AnalysisRegistry;
pub use shrimply_resource_pipeline::analysis::RunId;
use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};
use uuid::Uuid;

use super::{
    AnalysisFrame, TransparentFillMaskCache, analysis_cache_key, analysis_frames, encode_mask,
    render_input_project,
};

const MAXIMUM_MASK_WORKERS: usize = 6;
const MAX_RETAINED_TERMINAL_JOBS: usize = 256;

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
    frames: Vec<AnalysisFrame>,
    points: Vec<shrimply_visual_modifiers::transparent_fill::TransparentFillPoint>,
    tolerance: shrimply_property_model::timeline_value::TimelineValue<f32>,
    maximum_gap: u32,
}

struct MaskJob {
    frame_index: u64,
    rgba: Vec<u8>,
    seeds: Vec<(u32, u32)>,
    tolerance: f32,
}

struct MaskResult {
    frame_index: u64,
    mask: Result<(Vec<u8>, Vec<u8>), String>,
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
    let input = prepare(project, address, modifier_id)?;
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
        return Err("transparent fill analysis is already running".to_string());
    };
    let worker_identity = identity.clone();
    let spawn = thread::Builder::new()
        .name(format!("transparent-fill-analysis-{modifier_id}"))
        .spawn(move || {
            let result = crate::workers::begin_rendering()
                .and_then(|_rendering| analyze_inner(input, run_id, &cancelled, &mut source()?));
            JOBS.finish(&worker_identity, run_id, |job| {
                let status = match result {
                    Ok(()) if job.cancel.is_cancelled() => Status::Cancelled,
                    Ok(()) => Status::Complete,
                    Err(_) if job.cancel.is_cancelled() => Status::Cancelled,
                    Err(error) => Status::Failed(error),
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
    let Ok(prepared) = prepare_status(project, address, modifier_id) else {
        return Status::Missing;
    };
    status_prepared(&prepared)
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

fn prepare(project: Project, address: &ItemAddress, modifier_id: Uuid) -> Result<Input, String> {
    let item = project
        .video_item(address)
        .ok_or_else(|| "transparent fill item no longer exists".to_string())?;
    let modifier_index = item
        .modifiers
        .iter()
        .position(|modifier| modifier.id == modifier_id)
        .ok_or_else(|| "transparent fill modifier no longer exists".to_string())?;
    let ModifierEffect::Raster(effect) = &item.modifiers[modifier_index].effect else {
        return Err("selected modifier is not Transparent Fill".to_string());
    };
    let RasterModifierEffect::TransparentFill(fill) = &**effect else {
        return Err("selected modifier is not Transparent Fill".to_string());
    };
    if fill.points.is_empty() {
        return Err("add at least one transparent fill point before analyzing".to_string());
    }
    let frames = analysis_frames(&project, address)?;
    let signature = fill.prompt_signature();
    let points = fill.points.clone();
    let tolerance = fill.tolerance.clone();
    let maximum_gap = fill.maximum_gap;
    let project = render_input_project(&project, address, modifier_index)?;
    let cache_key = analysis_cache_key(&project, address, modifier_id, signature);
    Ok(Input {
        project,
        identity: AnalysisIdentity {
            address: address.clone(),
            modifier_id,
            prompt_signature: signature,
            cache_key,
        },
        address: address.clone(),
        frames,
        points,
        tolerance,
        maximum_gap,
    })
}

pub fn prepare_status(
    project: &Project,
    address: &ItemAddress,
    modifier_id: Uuid,
) -> Result<PreparedStatus, String> {
    let item = project
        .video_item(address)
        .ok_or_else(|| "transparent fill item no longer exists".to_string())?;
    let (index, modifier) = item
        .modifiers
        .iter()
        .enumerate()
        .find(|(_, modifier)| modifier.id == modifier_id)
        .ok_or_else(|| "transparent fill modifier no longer exists".to_string())?;
    let ModifierEffect::Raster(effect) = &modifier.effect else {
        return Err("selected modifier is not Transparent Fill".to_string());
    };
    let RasterModifierEffect::TransparentFill(fill) = &**effect else {
        return Err("selected modifier is not Transparent Fill".to_string());
    };
    let prompt_signature = fill.prompt_signature();
    let frames = u64::try_from(analysis_frames(project, address)?.len())
        .map_err(|_| "transparent fill frame count is too large")?;
    let render_project = render_input_project(project, address, index)?;
    Ok(PreparedStatus {
        identity: AnalysisIdentity {
            address: address.clone(),
            modifier_id,
            prompt_signature,
            cache_key: analysis_cache_key(&render_project, address, modifier_id, prompt_signature),
        },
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
    cache.begin_analysis(&staging_key)?;
    let result = (|| {
        let width = input.project.canvas_size.width.max(1);
        let height = input.project.canvas_size.height.max(1);
        let expected_rgba = usize::try_from(width)
            .ok()
            .and_then(|width| {
                usize::try_from(height)
                    .ok()
                    .and_then(|height| width.checked_mul(height))
            })
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or("transparent fill frame dimensions overflow")?;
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
        let (job_sender, job_receiver) = mpsc::sync_channel::<MaskJob>(worker_count);
        let job_receiver = Mutex::new(job_receiver);
        let (result_sender, result_receiver) = mpsc::channel::<MaskResult>();
        thread::scope(|scope| -> Result<(), String> {
            for _ in 0..worker_count {
                let result_sender = result_sender.clone();
                let job_receiver = &job_receiver;
                scope.spawn(move || {
                    loop {
                        let job = match job_receiver
                            .lock()
                            .expect("transparent fill worker queue lock is poisoned")
                            .recv()
                        {
                            Ok(job) => job,
                            Err(_) => break,
                        };
                        let mask = if cancelled.is_cancelled() {
                            Err("transparent fill analysis cancelled".to_string())
                        } else {
                            panko::transparent_fill_mask(
                                &job.rgba,
                                width,
                                height,
                                &job.seeds,
                                job.tolerance,
                                input.maximum_gap,
                            )
                            .and_then(|mask| {
                                let png = encode_mask(&mask, width, height)?;
                                Ok((mask, png))
                            })
                        };
                        if result_sender
                            .send(MaskResult {
                                frame_index: job.frame_index,
                                mask,
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                });
            }
            drop(result_sender);

            let mut submitted = 0_u64;
            let mut completed = 0_u64;
            let store_result = |result: MaskResult, completed: u64| -> Result<u64, String> {
                let (mask, png) = result.mask?;
                cache.insert_staged_encoded(
                    &staging_key,
                    i64::try_from(result.frame_index)
                        .map_err(|_| "transparent fill frame is too large")?,
                    &mask,
                    png,
                )?;
                let completed = completed + 1;
                update_progress(&input.identity, run_id, completed, total);
                Ok(completed)
            };

            for sample in &input.frames {
                if cancelled.is_cancelled() {
                    return Err("transparent fill analysis cancelled".to_string());
                }
                let rgba = loop {
                    match source.frame(
                        &input.project,
                        sample.timeline_position,
                        &input.address,
                        width,
                        height,
                    )? {
                        FrameStatus::Pending => {
                            if cancelled.is_cancelled() {
                                return Err("transparent fill analysis cancelled".to_string());
                            }
                            thread::yield_now();
                        }
                        FrameStatus::Ready(rgba) => break rgba,
                    }
                };
                if rgba.len() != expected_rgba {
                    return Err(format!(
                        "transparent fill frame has {} RGBA bytes; expected {expected_rgba}",
                        rgba.len()
                    ));
                }
                let local_time = shrimply_project_document::project::generated_item_time(
                    item,
                    sample.sequence_position,
                )
                .unwrap_or(Time::ZERO);
                let seeds = input
                    .points
                    .iter()
                    .map(|point| {
                        let point = point
                            .position
                            .value_at(local_time)
                            .clamp(panko::Vec2::ZERO, panko::Vec2::ONE);
                        (
                            (point.x * width.saturating_sub(1) as f32).round() as u32,
                            (point.y * height.saturating_sub(1) as f32).round() as u32,
                        )
                    })
                    .collect();
                job_sender
                    .send(MaskJob {
                        frame_index: sample.cache_index,
                        rgba,
                        seeds,
                        tolerance: input.tolerance.value_at(local_time),
                    })
                    .map_err(|_| "transparent fill mask workers stopped unexpectedly")?;
                submitted += 1;
                while let Ok(result) = result_receiver.try_recv() {
                    completed = store_result(result, completed)?;
                }
            }
            drop(job_sender);
            while completed < submitted {
                completed = store_result(
                    result_receiver
                        .recv()
                        .map_err(|_| "transparent fill mask workers stopped unexpectedly")?,
                    completed,
                )?;
            }
            Ok(())
        })?;
        JOBS.update_active(&input.identity, run_id, |job| {
            if job.cancel.is_cancelled() {
                return Err("transparent fill analysis cancelled".to_string());
            }
            cache.publish_analysis(
                &staging_key,
                &input.identity.cache_key,
                width,
                height,
                total,
            )?;
            job.status = Status::Complete;
            Ok(())
        })
        .unwrap_or_else(|| Err("transparent fill analysis cancelled".to_string()))?;
        Ok(())
    })();
    if result.is_err() {
        cache.abort_analysis(&staging_key);
    }
    result
}

fn update_progress(identity: &AnalysisIdentity, run_id: RunId, completed: u64, total: u64) {
    JOBS.update_active(identity, run_id, |job| {
        if !job.cancel.is_cancelled() {
            job.status = Status::Running { completed, total };
        }
    });
}
