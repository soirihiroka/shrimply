//! Shared native Ebi source for all preview/export backends.
pub use ebi_core::Viewport;
pub use ebi_runtime::ebi_render::{VideoBackend, VideoFrame, VideoMode};
use ebi_runtime::{
    Runtime, Snapshot,
    ebi_lang::Prepared,
    ebi_render::{Options, Recording, Renderer, Scene},
};
use shrimply_asset::Asset;
use shrimply_project_document::project::{
    CanvasSize, ProjectSources, Time, VideoItem, VideoItemContent,
    generated_source_time_with_extent, generated_time_viewport,
};
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const PREPARATION_TIMEOUT: Duration = Duration::from_secs(30);

fn managed_files<'a>(
    item: &VideoItem,
    files: Option<&'a ProjectSources>,
) -> Result<Option<&'a ProjectSources>, String> {
    if item.project_text_path().is_some() {
        return files
            .map(Some)
            .ok_or_else(|| "Project Ebi source needs its project document".into());
    }
    Ok(None)
}

fn open_runtime(
    path: &Path,
    files: Option<&ProjectSources>,
    viewport: Viewport,
) -> Result<Runtime, String> {
    if let Some(files) = files {
        let entry = path.to_str().ok_or("Ebi project paths must be UTF-8")?;
        return Runtime::with_project_files(
            entry.into(),
            files.clone(),
            viewport,
            Default::default(),
        );
    }
    Runtime::with_viewport(path, viewport, Default::default())
}

fn wait_for_preparation(
    runtime: &Runtime,
    canceled: Option<&AtomicBool>,
    deadline: Instant,
    label: &str,
) -> Result<Snapshot, String> {
    let mut state = runtime.snapshot();
    while state.preparing {
        if canceled.is_some_and(|c| c.load(Ordering::Acquire)) {
            return Err("Ebi inspection canceled".into());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(format!("{label} did not finish within 30 seconds"));
        }
        let wait = if canceled.is_some() {
            remaining.min(Duration::from_secs(1))
        } else {
            remaining
        };
        state = runtime.wait_for_change(state.generation, wait);
    }
    Ok(state)
}

pub enum Status {
    Empty,
    Loading(Arc<Recording>),
    Failed(Arc<Recording>),
    Ready(Arc<Recording>),
}

mod events;
mod feedback;
mod frame;
pub mod gpu;
pub mod inspection;
#[cfg(test)]
mod project_open_tests;
pub mod reflection;
#[cfg(test)]
mod tests;

use frame::sample_time;

pub struct Source {
    file: Asset,
    project_file: Option<String>,
    project_files: Option<ProjectSources>,
    parameters: BTreeMap<String, serde_json::Value>,
    runtime: Runtime,
    observation: Arc<ebi_runtime::Observation>,
    published: bool,
    event_publication: Arc<events::Publication>,
    viewport: Viewport,
    time_extent: ebi_core::Fraction,
    waker: Option<crate::generated::SourceWake>,
    renderer: Renderer,
    video_mode: VideoMode,
    video_backend: Option<VideoBackend>,
    scene: Option<(String, CanvasSize, Arc<Scene>, bool)>,
    initial_frame: Option<(ebi_core::Fraction, Arc<Recording>)>,
    scene_prep: Option<frame::ScenePrep>,
    scene_error: Option<(String, CanvasSize, String)>,
    generation: u64,
    warned_revision: u64,
    error: Option<String>,
    export: Option<Arc<Prepared>>,
    feedback: Option<feedback::Feedback>,
    inspection: Option<Arc<inspection::FrameSource>>,
}

impl Source {
    pub fn new(item: &VideoItem) -> Result<Self, String> {
        Self::with_viewport(item, Viewport::default())
    }

    pub fn with_viewport(item: &VideoItem, viewport: Viewport) -> Result<Self, String> {
        Self::for_project(item, viewport, None)
    }

    pub fn for_project(
        item: &VideoItem,
        viewport: Viewport,
        files: Option<&ProjectSources>,
    ) -> Result<Self, String> {
        let VideoItemContent::Ebi(settings) = &item.content else {
            return Err("Ebi source received another clip type".into());
        };
        let files = managed_files(item, files)?;
        let time_extent = generated_time_viewport(item).seconds;
        let prepared = settings.prepared_export::<Prepared>()?;
        let generation = u64::from(prepared.is_some());
        let runtime = if let Some(prepared) = prepared {
            Runtime::from_prepared(prepared)
        } else {
            let runtime = open_runtime(item.source_path(), files, viewport.clone())?;
            runtime.set_time_extent(Some(time_extent))?;
            if !settings.parameters.is_empty() {
                runtime.set_inputs(settings.parameters.clone())?;
            }
            runtime
        };
        let mut source = Self {
            file: item.file.clone(),
            project_file: settings.project_file.clone(),
            project_files: files.cloned(),
            parameters: settings.parameters.clone(),
            observation: Arc::new(runtime.observe()),
            runtime,
            published: false,
            event_publication: Arc::default(),
            viewport,
            time_extent,
            waker: None,
            renderer: Renderer::default(),
            video_mode: VideoMode::Scrub,
            video_backend: None,
            scene: None,
            initial_frame: None,
            scene_prep: None,
            scene_error: None,
            generation,
            warned_revision: 0,
            error: None,
            export: None,
            feedback: None,
            inspection: None,
        };
        source.set_waker(None);
        Ok(source)
    }

    pub fn set_waker(&mut self, wake: Option<crate::generated::SourceWake>) {
        let observation = self.observation.clone();
        let publication = self.event_publication.clone();
        let host = wake.clone();
        self.runtime.set_waker(Some(Arc::new(move || {
            publication.update(&observation.snapshot());
            if let Some(wake) = &host {
                wake();
            }
        })));
        if let Some(prep) = &self.scene_prep {
            prep.set_waker(wake.clone());
        }
        self.waker = wake;
        self.renderer.set_video_waker(self.waker.clone());
    }

    pub fn set_video_mode(&mut self, mode: VideoMode) {
        self.video_mode = mode;
    }

    pub fn set_video_backend(&mut self, backend: VideoBackend) {
        self.renderer.set_video_backend(backend.clone());
        self.video_backend = Some(backend);
    }

    pub fn needs_update(&self) -> bool {
        if self.renderer.video_changed()
            || self
                .scene_prep
                .as_ref()
                .is_some_and(frame::ScenePrep::has_result)
        {
            return true;
        }
        let state = self.runtime.snapshot();
        if state.generation == self.generation {
            return false;
        }
        if state.preparing
            && state.prepared.is_none()
            && self.feedback.as_ref().is_some_and(|fb| {
                fb.base.is_none()
                    && !fb.failed
                    && !fb.preparing_scene
                    && fb.recorded_at.elapsed() < feedback::REFRESH_INTERVAL
            })
        {
            return false;
        }
        true
    }

    pub fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }

    pub fn poll(
        &mut self,
        item: &VideoItem,
        position: Time,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        strict: bool,
    ) -> Result<Status, String> {
        self.poll_in_project(item, position, canvas, rate, strict, None)
    }

    fn refresh_project_inner(
        &mut self,
        item: &VideoItem,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        strict: bool,
        files: Option<&ProjectSources>,
    ) -> Result<(Option<Arc<Prepared>>, Option<Snapshot>), String> {
        let VideoItemContent::Ebi(settings) = &item.content else {
            return Err("Ebi source received another clip type".into());
        };
        let files = managed_files(item, files)?;
        if self.file != item.file || self.project_file != settings.project_file {
            let wake = self.waker.clone();
            let video_backend = self.video_backend.clone();
            *self = Self::for_project(item, self.viewport.clone(), files)?;
            if let Some(backend) = video_backend {
                self.set_video_backend(backend);
            }
            self.set_waker(wake);
        }
        if let Some(prepared) = settings.prepared_export::<Prepared>()? {
            return Ok((Some(prepared), None));
        }
        if self.project_files.as_ref() != files {
            if let Some(files) = files {
                self.runtime.set_project_files(files.clone())?;
            }
            self.project_files = files.cloned();
            self.export = None;
        }
        let viewport = reflection::viewport(canvas.width, canvas.height, rate);
        if self.viewport != viewport {
            self.export = None;
            self.runtime.set_viewport(viewport.clone())?;
            self.viewport = viewport;
        }
        let time_extent = generated_time_viewport(item).seconds;
        if self.time_extent != time_extent {
            self.export = None;
            self.runtime.set_time_extent(Some(time_extent))?;
            self.time_extent = time_extent;
        }
        if self.parameters != settings.parameters {
            self.export = None;
            self.runtime.set_inputs(settings.parameters.clone())?;
            self.parameters = settings.parameters.clone();
        }
        if !strict {
            if !self.published {
                reflection::publish(item, &self.observation);
                self.published = true;
            }
            let state = self.runtime.snapshot();
            self.event_publication
                .configure(item, canvas, state.requested_inputs);
            self.event_publication.update(&state);
            return Ok((None, Some(state)));
        }
        Ok((None, None))
    }

    pub fn refresh_project(
        &mut self,
        item: &VideoItem,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        strict: bool,
        files: Option<&ProjectSources>,
    ) -> Result<Option<Arc<Prepared>>, String> {
        self.refresh_project_inner(item, canvas, rate, strict, files)
            .map(|(prepared, _)| prepared)
    }

    pub fn poll_in_project(
        &mut self,
        item: &VideoItem,
        position: Time,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        strict: bool,
        files: Option<&ProjectSources>,
    ) -> Result<Status, String> {
        self.inspection = None;
        if !strict {
            self.export = None;
        }
        let (prepared_export, refreshed_state) =
            self.refresh_project_inner(item, canvas, rate, strict, files)?;
        if let Some(prepared) = prepared_export {
            return self
                .record_frame(&prepared, position.seconds, None, canvas, VideoMode::Export)
                .map(Status::Ready);
        }
        let mut latest_state = None;
        let prepared = if let Some(prepared) = self.export.as_ref().filter(|_| strict).cloned() {
            prepared
        } else {
            // Exports wait for preparation; interactive preview never blocks on compilation.
            let state = if strict {
                wait_for_preparation(
                    &self.runtime,
                    None,
                    Instant::now() + PREPARATION_TIMEOUT,
                    "Ebi preparation",
                )?
            } else {
                refreshed_state.unwrap_or_else(|| self.runtime.snapshot())
            };
            if state.revision != self.warned_revision
                && let Some(prepared) = &state.prepared
            {
                for warning in &prepared.performance {
                    tracing::warn!(code=%warning.code,source=%warning.source,line=warning.span.line,message=%warning.message,"Ebi preparation performance");
                }
                self.warned_revision = state.revision;
            }
            if state.generation != self.generation {
                self.generation = state.generation;
                self.error = state
                    .diagnostic
                    .as_ref()
                    .filter(|_| !state.preparing)
                    .map(ToString::to_string);
            }
            if strict && let Some(error) = &state.diagnostic {
                return Err(error.to_string());
            }
            let Some(prepared) = state.prepared.clone() else {
                let recording = self.feedback(canvas, &state, None, false)?;
                return if !state.preparing && state.diagnostic.is_some() {
                    Ok(Status::Failed(recording))
                } else {
                    Ok(Status::Loading(recording))
                };
            };
            if strict {
                self.export = Some(prepared.clone());
            }
            latest_state = Some(state);
            prepared
        };
        let Some(time) = sample_time(item, position, &prepared) else {
            return Ok(Status::Empty);
        };
        let mode = if strict {
            VideoMode::Export
        } else {
            self.video_mode
        };
        let next_time = (mode == VideoMode::Playback && !strict && rate > ebi_core::Fraction::from(0))
            .then(|| {
                let next_pos = Time {
                    seconds: position.seconds + (ebi_core::Fraction::from(1) / rate),
                };
                sample_time(item, next_pos, &prepared).filter(|&next| next != time)
            })
            .flatten();
        let frame = if !strict && self.waker.is_some() {
            match self.record_frame_async(&prepared, time, next_time, canvas, mode)? {
                Some(frame) => frame,
                None => {
                    let state = latest_state.as_ref().expect("interactive snapshot");
                    return Ok(Status::Loading(self.feedback(canvas, state, None, true)?));
                }
            }
        } else {
            self.record_frame(&prepared, time, next_time, canvas, mode)?
        };
        if !strict
            && let Some(state) = latest_state.as_ref()
            && !state.preparing
            && state.diagnostic.is_some()
        {
            return Ok(Status::Ready(
                self.feedback(canvas, state, Some(frame), false)?,
            ));
        }
        self.inspection = Some(inspection::FrameSource::new(
            item,
            prepared.clone(),
            time,
            self.viewport.clone(),
            &self.observation,
        ));
        Ok(Status::Ready(frame))
    }

    pub fn inspection(&self) -> Option<Arc<inspection::FrameSource>> {
        self.inspection.clone()
    }

    fn feedback(
        &mut self,
        canvas: CanvasSize,
        state: &Snapshot,
        base: Option<Arc<Recording>>,
        preparing_scene: bool,
    ) -> Result<Arc<Recording>, String> {
        let error = state
            .diagnostic
            .as_ref()
            .filter(|_| !preparing_scene && !state.preparing)
            .map(ToString::to_string);
        let failed = error.is_some()
            || (!preparing_scene && state.progress.state == ebi_runtime::State::Failed);
        let elapsed_tenths = state.progress.elapsed_micros / 100_000;
        if let Some(previous) = &self.feedback
            && previous.canvas == canvas
            && previous.failed == failed
            && previous.preparing_scene == preparing_scene
            && previous.error == error
            && match (&previous.base, &base) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
            && (previous.generation == state.generation
                || preparing_scene
                || (!failed && previous.recorded_at.elapsed() < feedback::REFRESH_INTERVAL)
                || (previous.phase == state.progress.phase
                    && previous.completed == state.progress.completed
                    && previous.total == state.progress.total
                    && previous.resource == state.progress.resource
                    && previous.elapsed_tenths == elapsed_tenths))
        {
            return Ok(previous.recording.clone());
        }
        let recording = feedback::record(
            canvas,
            &state.progress,
            error.as_deref(),
            failed,
            preparing_scene,
            base.clone(),
        )?;
        self.feedback = Some(feedback::Feedback {
            generation: state.generation,
            canvas,
            base,
            error,
            failed,
            preparing_scene,
            phase: state.progress.phase,
            completed: state.progress.completed,
            total: state.progress.total,
            resource: state.progress.resource.clone(),
            elapsed_tenths,
            recorded_at: Instant::now(),
            recording: recording.clone(),
        });
        Ok(recording)
    }
}

pub struct RecordedVisual {
    recording: Arc<Recording>,
}

impl RecordedVisual {
    pub fn new(recording: Arc<Recording>) -> Self {
        Self { recording }
    }

    pub fn video_frames(&self) -> Vec<&VideoFrame> {
        self.recording.video_frames()
    }
}
