//! Shared native Ebi source for all preview/export backends.
pub use ebi_core::Viewport;
pub use ebi_runtime::ebi_render::{VideoBackend, VideoFrame, VideoMode};
use ebi_runtime::{
    Runtime,
    ebi_lang::Prepared,
    ebi_render::{Options, Recording, Renderer, Scene},
};
use shrimply_asset::Asset;
use shrimply_project_document::project::{
    CanvasSize, ProjectSources, Time, VideoItem, VideoItemContent,
    generated_source_time_with_extent, generated_time_viewport,
};
use std::{collections::BTreeMap, path::Path, sync::Arc};

pub fn managed_files<'a>(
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

pub enum Status {
    Empty,
    Loading(Arc<Recording>),
    Failed(Arc<Recording>),
    Ready(Arc<Recording>),
}

mod events;
mod feedback;
pub mod gpu;
pub mod inspection;
#[cfg(test)]
mod project_open_tests;
pub mod reflection;
#[cfg(test)]
mod tests;
pub struct Source {
    file: Asset,
    project_file: Option<String>,
    project_files: Option<ProjectSources>,
    parameters: BTreeMap<String, serde_json::Value>,
    runtime: Runtime,
    observation: Arc<ebi_runtime::Observation>,
    published: bool,
    event_publication: Arc<events::Publication>,
    viewport: ebi_core::Viewport,
    time_extent: ebi_core::Fraction,
    waker: Option<crate::generated::SourceWake>,
    renderer: Renderer,
    video_mode: VideoMode,
    video_backend: Option<VideoBackend>,
    scene: Option<(String, Scene)>,
    generation: u64,
    warned_revision: u64,
    error: Option<String>,
    export: Option<Arc<Prepared>>,
    feedback: Option<feedback::Feedback>,
    inspection: Option<Arc<inspection::FrameSource>>,
}
impl Source {
    pub fn new(item: &VideoItem) -> Result<Self, String> {
        Self::with_viewport(item, ebi_core::Viewport::default())
    }
    pub fn with_viewport(item: &VideoItem, viewport: ebi_core::Viewport) -> Result<Self, String> {
        Self::for_project(item, viewport, None)
    }

    pub fn for_project(
        item: &VideoItem,
        viewport: ebi_core::Viewport,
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
        let state = self.runtime.snapshot();
        state.generation != self.generation || self.renderer.video_changed()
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

    pub fn refresh_project(
        &mut self,
        item: &VideoItem,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        strict: bool,
        files: Option<&ProjectSources>,
    ) -> Result<Option<Arc<Prepared>>, String> {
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
            return Ok(Some(prepared));
        }
        if self.project_files.as_ref() != files {
            if let Some(files) = files {
                self.runtime.set_project_files(files.clone())?;
            }
            self.project_files = files.cloned();
            self.export = None;
        }
        let viewport = Viewport {
            width: canvas.width,
            height: canvas.height,
            rate,
            ..Viewport::default()
        };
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
            self.event_publication.update(&self.runtime.snapshot());
        }
        Ok(None)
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
        if let Some(prepared) = self.refresh_project(item, canvas, rate, strict, files)? {
            return self
                .record_frame(&prepared, position.seconds, canvas, VideoMode::Export)
                .map(Status::Ready);
        }
        let pinned = self.export.as_ref().filter(|_| strict).cloned();
        let prepared = if let Some(prepared) = pinned {
            prepared
        } else {
            let mut state = self.runtime.snapshot();
            // Exports wait for preparation; interactive preview never blocks on compilation.
            if strict && state.preparing {
                const PREPARATION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
                let deadline = std::time::Instant::now() + PREPARATION_TIMEOUT;
                while state.preparing && std::time::Instant::now() < deadline {
                    state = self.runtime.wait_for_change(
                        state.generation,
                        deadline.saturating_duration_since(std::time::Instant::now()),
                    );
                }
                if state.preparing {
                    return Err("Ebi preparation did not finish within 30 seconds".into());
                }
            }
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
                let recording = self.feedback(canvas, &state, None)?;
                return if !state.preparing && state.diagnostic.is_some() {
                    Ok(Status::Failed(recording))
                } else {
                    Ok(Status::Loading(recording))
                };
            };
            if strict {
                self.export = Some(prepared.clone());
            }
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
        let frame = self.record_frame(&prepared, time, canvas, mode)?;
        if !strict {
            let state = self.runtime.snapshot();
            if !state.preparing && state.diagnostic.is_some() {
                return Ok(Status::Ready(self.feedback(canvas, &state, Some(frame))?));
            }
        }
        self.inspection = Some(inspection::FrameSource::new(
            item,
            prepared.clone(),
            time,
            self.viewport.clone(),
            &self.observation,
            frame.clone(),
        ));
        Ok(Status::Ready(frame))
    }
    fn record_frame(
        &mut self,
        prepared: &Prepared,
        time: ebi_core::Fraction,
        canvas: CanvasSize,
        mode: VideoMode,
    ) -> Result<Arc<Recording>, String> {
        let key = format!(
            "{}:{}:{}",
            prepared.fingerprint, canvas.width, canvas.height
        );
        if self
            .scene
            .as_ref()
            .is_none_or(|(previous, _)| previous != &key)
        {
            self.scene = Some((
                key,
                self.renderer.prepare(
                    prepared
                        .animation_for_viewport(canvas.width, canvas.height)
                        .map_err(|e| e.to_string())?,
                )?,
            ));
        }
        let scene = &self.scene.as_ref().expect("prepared Ebi scene").1;
        let mut options = Options::for_animation(scene.animation());
        options.encode_png = false;
        self.renderer.record_gpu_video(scene, time, &options, mode)
    }
    pub fn inspection(&self) -> Option<Arc<inspection::FrameSource>> {
        self.inspection.clone()
    }
    fn feedback(
        &mut self,
        canvas: CanvasSize,
        state: &ebi_runtime::Snapshot,
        base: Option<Arc<Recording>>,
    ) -> Result<Arc<Recording>, String> {
        if let Some(previous) = &self.feedback
            && previous.generation == state.generation
            && previous.canvas == canvas
            && match (&previous.base, &base) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        {
            return Ok(previous.recording.clone());
        }
        let error = state
            .diagnostic
            .as_ref()
            .filter(|_| !state.preparing)
            .map(ToString::to_string);
        let recording = feedback::record(canvas, &state.progress, error.as_deref(), base.clone())?;
        self.feedback = Some(feedback::Feedback {
            generation: state.generation,
            canvas,
            base,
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
/// Preview and inspection must use exactly the same source clock.
fn sample_time(
    item: &VideoItem,
    position: Time,
    prepared: &ebi_runtime::ebi_lang::Prepared,
) -> Option<ebi_core::Fraction> {
    let extent = prepared.source_extent().map(|seconds| Time { seconds });
    generated_source_time_with_extent(item, position, extent).map(|time| time.seconds)
}
