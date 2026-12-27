//! Shared native Ebi source for all preview/export backends.
pub use ebi_core::{Animation, Viewport};
pub use ebi_runtime::ebi_lang::Prepared;
pub use ebi_runtime::ebi_render::{VideoBackend, VideoFrame, VideoMode};
use ebi_runtime::{
    Runtime, Snapshot,
    ebi_render::{Options, Recording, Renderer, Scene},
};
use shrimply_asset::Asset;
use shrimply_project_document::project::{
    CanvasSize, ProjectSources, Time, VideoItem, VideoItemContent, generated_time_viewport,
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

#[derive(PartialEq, Eq)]
pub enum PrewarmState {
    Waiting,
    Recordable,
    Ready,
    Failed,
}

impl PrewarmState {
    pub fn finished(self) -> bool {
        matches!(self, Self::Ready | Self::Failed)
    }
}

pub enum Status {
    Empty,
    Loading,
    Failed(Arc<Recording>),
    Ready(Arc<Recording>),
}

mod events;
mod feedback;
mod frame;
use shrimply_project_evaluation::signals::SceneSample;
pub mod gpu;
pub mod inspection;
#[cfg(test)]
mod project_open_tests;
pub mod reflection;
#[cfg(test)]
mod tests;

use frame::sample_time;

#[derive(Clone, Copy, PartialEq, Eq)]
enum WarmOutcome {
    Empty,
    Recorded,
    Failed,
}

struct Prewarmed {
    fingerprint: String,
    canvas: CanvasSize,
    position: Time,
    outcome: WarmOutcome,
}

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
    scene: Option<(String, CanvasSize, Scene)>,
    scene_prep: Option<frame::ScenePrep>,
    scene_error: Option<(String, CanvasSize, String)>,
    prewarmed: Option<Prewarmed>,
    generation: u64,
    warned_revision: u64,
    error: Option<String>,
    error_changed: bool,
    export: Option<Arc<Prepared>>,
    feedback: Option<feedback::Feedback>,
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
            scene_prep: None,
            scene_error: None,
            prewarmed: None,
            generation,
            warned_revision: 0,
            error: None,
            error_changed: false,
            export: None,
            feedback: None,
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
        if self.renderer.video_changed()
            || self
                .scene_prep
                .as_ref()
                .is_some_and(|prep| prep.task.has_result())
        {
            return true;
        }
        self.revision_changed()
    }

    pub fn revision_changed(&self) -> bool {
        self.runtime.generation() != self.generation
    }

    pub fn exchange_export(&mut self, revision: Option<Arc<Prepared>>) -> Option<Arc<Prepared>> {
        std::mem::replace(&mut self.export, revision)
    }

    pub fn take_error(&mut self) -> Option<String> {
        if std::mem::take(&mut self.error_changed) {
            self.error.clone()
        } else {
            None
        }
    }

    pub fn poll(
        &mut self,
        item: &VideoItem,
        position: Time,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        strict: bool,
    ) -> Result<Status, String> {
        self.poll_in_project(
            item,
            SceneSample {
                position,
                inputs: Default::default(),
            },
            canvas,
            rate,
            strict,
            None,
        )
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
            self.prewarmed = None;
        }
        let viewport = reflection::viewport(canvas.width, canvas.height, rate);
        if self.viewport != viewport {
            self.export = None;
            self.prewarmed = None;
            self.runtime.set_viewport(viewport.clone())?;
            self.viewport = viewport;
        }
        let time_extent = generated_time_viewport(item).seconds;
        if self.time_extent != time_extent {
            self.export = None;
            self.prewarmed = None;
            self.runtime.set_time_extent(Some(time_extent))?;
            self.time_extent = time_extent;
        }
        if self.parameters != settings.parameters {
            self.export = None;
            self.prewarmed = None;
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

    pub fn prepared_animation(&self) -> Option<(&str, &Animation)> {
        self.scene
            .as_ref()
            .map(|(fp, _, scene)| (fp.as_str(), scene.animation()))
    }

    pub fn prewarm_state(&self, canvas: CanvasSize) -> PrewarmState {
        use PrewarmState::*;
        let state = self.runtime.snapshot();
        if state.preparing {
            return Waiting;
        }
        let Some(prepared) = state.prepared.as_deref() else {
            return if state.diagnostic.is_some() {
                Failed
            } else {
                Waiting
            };
        };
        let fingerprint = &prepared.fingerprint;
        if self
            .scene_error
            .as_ref()
            .is_some_and(|(fp, size, _)| *size == canvas && fp == fingerprint)
        {
            return Failed;
        }
        let built = self.scene_matches(fingerprint, canvas);
        if let Some(warm) = &self.prewarmed
            && warm.canvas == canvas
            && &warm.fingerprint == fingerprint
            && (warm.outcome == WarmOutcome::Empty || built)
        {
            return if warm.outcome == WarmOutcome::Failed {
                Failed
            } else {
                Ready
            };
        }
        let prepared_scene = built
            || self.scene_prep.as_ref().is_some_and(|prep| {
                &prep.fingerprint == fingerprint && prep.canvas == canvas && prep.task.has_result()
            });
        // Wait for the video waker instead of spinning on missing frames.
        if !prepared_scene
            || (self.renderer.video_missing_frame()
                && self.renderer.video_pending()
                && !self.renderer.video_changed())
        {
            Waiting
        } else {
            Recordable
        }
    }

    fn poll_prewarm_scene(
        &mut self,
        item: &VideoItem,
        position: Time,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        files: Option<&ProjectSources>,
    ) -> Result<Option<(Arc<Prepared>, ebi_core::Fraction)>, String> {
        let (prepared_export, refreshed_state) =
            self.refresh_project_inner(item, canvas, rate, false, files)?;
        let prepared = match prepared_export {
            Some(prepared) => prepared,
            None => {
                let state = refreshed_state.unwrap_or_else(|| self.runtime.snapshot());
                if state.preparing {
                    return Ok(None);
                }
                let Some(prepared) = state.prepared else {
                    return Ok(None);
                };
                prepared
            }
        };
        let Some(time) = sample_time(item, position, &prepared) else {
            self.prewarmed = Some(Prewarmed {
                fingerprint: prepared.fingerprint.clone(),
                canvas,
                position,
                outcome: WarmOutcome::Empty,
            });
            return Ok(None);
        };
        if !self.poll_scene(&prepared, canvas, Some((position, time)))? {
            return Ok(None);
        }
        Ok(Some((prepared, time)))
    }

    /// Strictly non-blocking background preparation launch/poll for upcoming Ebi clips.
    /// Never runs synchronous frame recording on the foreground prepare path.
    pub fn start_prewarm_in_project(
        &mut self,
        item: &VideoItem,
        position: Time,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        files: Option<&ProjectSources>,
    ) -> Result<(), String> {
        let _ = self.poll_prewarm_scene(item, position, canvas, rate, files)?;
        Ok(())
    }

    /// Finish prewarming scenes that need a live decoder or were built on demand.
    pub fn finish_prewarm_in_project(
        &mut self,
        item: &VideoItem,
        position: Time,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        files: Option<&ProjectSources>,
    ) -> Result<bool, String> {
        let Some((prepared, time)) =
            self.poll_prewarm_scene(item, position, canvas, rate, files)?
        else {
            return Ok(false);
        };
        if self.prewarmed.as_ref().is_some_and(|warm| {
            warm.canvas == canvas
                && warm.position == position
                && warm.fingerprint == prepared.fingerprint
                && warm.outcome != WarmOutcome::Empty
        }) {
            return Ok(false);
        }
        let result = self.record_frame(&prepared, time, VideoMode::Playback, &Default::default());
        // If embedded video is still decoding asynchronously, leave prewarmed unset
        // (prewarm_state stays Waiting until the video waker triggers video_changed),
        // but return Ok(true) since record_frame ran so the worker yields to playback frames.
        if result.is_ok() && self.renderer.video_missing_frame() && self.renderer.video_pending() {
            return Ok(true);
        }
        self.prewarmed = Some(Prewarmed {
            fingerprint: prepared.fingerprint.clone(),
            canvas,
            position,
            outcome: if result.is_ok() {
                WarmOutcome::Recorded
            } else {
                WarmOutcome::Failed
            },
        });
        result.map(|_| true)
    }

    /// Select the revision once for both linked outputs and rendering. Export
    /// keeps its first complete revision until the source configuration changes.
    fn poll_revision(
        &mut self,
        item: &VideoItem,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        strict: bool,
        files: Option<&ProjectSources>,
    ) -> Result<Option<Arc<Prepared>>, String> {
        if !strict {
            self.export = None;
        }
        let (prepared_export, refreshed_state) =
            self.refresh_project_inner(item, canvas, rate, strict, files)?;
        if let Some(prepared) = prepared_export.or_else(|| self.export.clone()) {
            return Ok(Some(prepared));
        }
        let state = refreshed_state.unwrap_or_else(|| self.runtime.snapshot());
        if strict && state.preparing {
            self.error = None;
            return Ok(None);
        }
        if state.revision != self.warned_revision
            && let Some(prepared) = &state.prepared
        {
            for warning in &prepared.performance {
                tracing::warn!(code=%warning.code,source=%warning.source,line=warning.span.line,message=%warning.message,"Ebi preparation performance");
            }
            self.warned_revision = state.revision;
        }
        if state.generation != self.generation || state.preparing && self.error.is_some() {
            self.generation = state.generation;
            self.error_changed = true;
            self.error = state
                .diagnostic
                .as_ref()
                .filter(|_| !state.preparing)
                .map(ToString::to_string);
        }
        if strict && let Some(error) = &self.error {
            return Err(error.clone());
        }
        if strict {
            self.export = state.prepared.clone();
        }
        Ok(state.prepared)
    }

    pub fn signal_revision(
        &mut self,
        item: &VideoItem,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        strict: bool,
        files: &ProjectSources,
    ) -> Result<(Option<Arc<Prepared>>, bool), String> {
        let generation = self.generation;
        let prepared = self.poll_revision(item, canvas, rate, strict, Some(files))?;
        if prepared.is_none()
            && let Some(error) = &self.error
        {
            return Err(error.clone());
        }
        Ok((prepared, generation != self.generation))
    }

    pub fn poll_in_project(
        &mut self,
        item: &VideoItem,
        sample: SceneSample,
        canvas: CanvasSize,
        rate: ebi_core::Fraction,
        strict: bool,
        files: Option<&ProjectSources>,
    ) -> Result<Status, String> {
        if let Some(prepared) = self.poll_revision(item, canvas, rate, strict, files)? {
            self.record_revision(item, sample, canvas, strict, prepared)
        } else if !strict && let Some(error) = self.error.clone() {
            Ok(Status::Failed(self.feedback(canvas, error, None)?))
        } else {
            Ok(Status::Loading)
        }
    }

    pub fn record_revision(
        &mut self,
        item: &VideoItem,
        SceneSample { position, inputs }: SceneSample,
        canvas: CanvasSize,
        strict: bool,
        prepared: Arc<Prepared>,
    ) -> Result<Status, String> {
        if let VideoItemContent::Ebi(settings) = &item.content
            && settings.prepared_export::<Prepared>()?.is_some()
        {
            if !self.poll_scene(&prepared, canvas, None)? {
                return Ok(Status::Loading);
            }
            return self
                .record_frame(&prepared, position.seconds, VideoMode::Export, &inputs)
                .map(Status::Ready);
        }
        let Some(time) = sample_time(item, position, &prepared) else {
            if !strict {
                self.prewarmed = Some(Prewarmed {
                    fingerprint: prepared.fingerprint.clone(),
                    canvas,
                    position,
                    outcome: WarmOutcome::Empty,
                });
            }
            return Ok(Status::Empty);
        };
        let mode = if strict {
            VideoMode::Export
        } else {
            self.video_mode
        };
        if !self.poll_scene(&prepared, canvas, None)? {
            return Ok(Status::Loading);
        }
        let frame = self.record_frame(&prepared, time, mode, &inputs)?;
        if !strict && self.renderer.video_missing_frame() {
            return Ok(Status::Loading);
        }
        if !strict
            && !self.prewarmed.as_ref().is_some_and(|warm| {
                warm.canvas == canvas
                    && warm.fingerprint == prepared.fingerprint
                    && warm.outcome == WarmOutcome::Recorded
            })
        {
            self.prewarmed = Some(Prewarmed {
                fingerprint: prepared.fingerprint.clone(),
                canvas,
                position,
                outcome: WarmOutcome::Recorded,
            });
        }
        if !strict && let Some(error) = self.error.clone() {
            return Ok(Status::Ready(self.feedback(canvas, error, Some(frame))?));
        }
        Ok(Status::Ready(frame))
    }

    /// Only the inspector needs a token. Never attach a newer revision to a
    /// recording if the source advanced between presentation and inspection.
    pub fn inspection(
        &self,
        item: &VideoItem,
        position: Time,
    ) -> Option<Arc<inspection::FrameSource>> {
        let state = self.runtime.snapshot();
        if state.generation != self.generation || state.diagnostic.is_some() {
            return None;
        }
        let prepared = state.prepared?;
        let time = sample_time(item, position, &prepared)?;
        Some(inspection::FrameSource::new(
            item,
            prepared,
            time,
            self.viewport.clone(),
            &self.observation,
            state.revision,
        ))
    }

    fn feedback(
        &mut self,
        canvas: CanvasSize,
        error: String,
        base: Option<Arc<Recording>>,
    ) -> Result<Arc<Recording>, String> {
        if let Some(previous) = &self.feedback
            && previous.canvas == canvas
            && previous.error == error
            && match (&previous.base, &base) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
        {
            return Ok(previous.recording.clone());
        }
        let recording = feedback::record(canvas, &error, base.clone())?;
        self.feedback = Some(feedback::Feedback {
            canvas,
            base,
            error,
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
