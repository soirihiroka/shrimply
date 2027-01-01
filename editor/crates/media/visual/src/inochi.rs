//! Offline video capture. The model and source have separate cache identities so
//! reframing never re-runs inference and changing the rig reuses facial motion.
mod capture;
mod math;

use crate::generated::{self, GeneratedVisual, SourceWake, VectorOperation};
use ebi_runtime::ebi_render::inochi2d::{Pose, Puppet};
use panko::Vec2;
use panko_core::Time;
use shrimply_asset::AssetSnapshot;
use shrimply_project_document::project::{Project, VideoItem};
use shrimply_resource_pipeline::process::{self, ProcessTask};
use shrimply_visual_modifiers::inochi::Inochi2DModifier;
use std::sync::{Arc, Mutex, RwLock};

static SERVERS: RwLock<Vec<String>> = RwLock::new(Vec::new());
pub fn set_server_urls(urls: &[String]) {
    *SERVERS.write().expect("capture servers") = urls.to_vec();
}

#[derive(Default)]
struct Frames {
    model: Option<Arc<Puppet>>,
    poses: Vec<Arc<Pose>>,
}

struct Job {
    key: String,
    persistent: bool,
    task: ProcessTask<()>,
    frames: Arc<Mutex<Frames>>,
    observed: (usize, bool),
    finished: Option<Result<(), String>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.task.cancel();
    }
}

#[derive(Default)]
pub struct Source {
    job: Option<Job>,
    reported: Option<String>,
}

pub struct Frame {
    model: Arc<Puppet>,
    pose: Arc<Pose>,
    size: Vec2,
}

impl GeneratedVisual for Frame {
    fn draw_on(
        &self,
        canvas: &ika::gpu::canvas::Canvas,
        operations: &[VectorOperation],
    ) -> Result<(), String> {
        generated::draw_ika_operations(canvas, operations, &mut || {
            self.model
                .draw(canvas, &self.pose, Vec2::ZERO, self.size, 1.)
        })
    }
}

pub struct Request<'a> {
    pub item: &'a VideoItem,
    pub settings: &'a Inochi2DModifier,
    pub position: Time,
    pub project: &'a Project,
    pub wake: Option<&'a SourceWake>,
    pub strict: bool,
}

impl Source {
    /// Keep a failed source offline without repeating its error every preview frame.
    pub fn report_error(&mut self, error: &str) -> bool {
        if self.reported.as_deref() == Some(error) {
            return false;
        }
        self.reported = Some(error.to_owned());
        true
    }

    pub fn reusable_after_edit(&self) -> bool {
        self.reported.is_none() && self.job.as_ref().is_some_and(|job| job.persistent)
    }

    pub fn needs_update(&self) -> bool {
        self.job.as_ref().is_some_and(|job| {
            let frames = job.frames.lock().expect("capture frames");
            job.observed != (frames.poses.len(), frames.model.is_some()) || job.task.has_result()
        })
    }

    pub fn poll(&mut self, request: Request<'_>) -> Result<Option<Frame>, String> {
        let Request {
            item,
            settings,
            position,
            project,
            wake,
            strict,
        } = request;
        let fps = project.fps;
        let canvas = project.canvas_size;
        let video = item.file.snapshot()?;
        let model = settings
            .file
            .as_ref()
            .ok_or("Select an Inochi2D model")?
            .snapshot()?;
        let key = ebi_core::digest_json(&(
            model.cache_key(),
            video.cache_key(),
            item.track_id,
            item.start,
            item.end,
            item.time_offset,
            item.animation_time_offset,
            item.source_duration,
            &item.playback_speed,
            item.repeat_strategy,
            fps,
            canvas,
            &settings.server,
            &settings.physics,
            &settings.strength,
        ))?;
        if self.job.as_ref().is_none_or(|job| job.key != key) {
            self.reported = None;
            let frames = Arc::new(Mutex::new(Frames::default()));
            // Expressions can depend on other tracks. Only reuse a simulation
            // across project edits when its controls are self-contained.
            let persistent = settings.strength.active_expression().is_none()
                && settings.physics.active_expression().is_none();
            let capture = capture::Capture {
                cache_key: persistent.then(|| key.clone()),
                item: item.clone(),
                video,
                model,
                project: project.clone(),
                settings: settings.clone(),
                frames: frames.clone(),
                wake: wake.cloned(),
            };
            let task = process::spawn("Capture face and simulate Inochi2D", move |context| {
                capture.run(context)
            });
            self.job = Some(Job {
                key,
                persistent,
                task,
                frames,
                observed: (0, false),
                finished: None,
            });
        }
        let job = self.job.as_mut().unwrap();
        if job.finished.is_none()
            && let std::task::Poll::Ready(result) = job.task.poll_with_wake(wake)
        {
            job.finished = Some(result);
        }
        let frames = job.frames.lock().expect("capture frames");
        job.observed = (frames.poses.len(), frames.model.is_some());
        if let Some(Err(error)) = &job.finished {
            return Err(format!("Inochi2D: {error}"));
        }
        let Some(model) = frames.model.clone() else {
            return Ok(None);
        };
        let index = position.signed_sub(item.start).as_frame(fps) as usize;
        let pose = match frames.poses.get(index) {
            Some(pose) => pose.clone(),
            None if strict && job.finished.is_none() => return Ok(None),
            None if strict => return Err(format!("Missing Inochi2D pose for frame {index}")),
            None => frames
                .poses
                .last()
                .cloned()
                .unwrap_or_else(|| Arc::new(model.defaults())),
        };
        Ok(Some(Frame {
            model,
            pose,
            size: Vec2::new(canvas.width as f32, canvas.height as f32),
        }))
    }
}
