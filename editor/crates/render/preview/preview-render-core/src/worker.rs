//! Shared preview request ordering, cancellation, publication and worker ownership.
mod events;
use crate::CompositeAccuracy;
pub use events::{EventReceiver, EventSender, Wake};
use panko_core::{Fraction, Time};
use shrimply_preview_provider_nori::accuracy::LOCAL_SCRUB_WINDOW_SECONDS;
use shrimply_project_document::project::{CanvasSize, ItemAddress, Project};
use shrimply_project_evaluation::FrameAudioAnalysis;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

const PREVIEW_DISPLAY_SURFACES: usize = shrimply_render_core::PREVIEW_FRAMES_IN_FLIGHT;

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum ProjectInvalidation {
    #[default]
    Visual,
    Audio,
    Assets,
}

impl ProjectInvalidation {
    pub const fn from_change(change: &shrimply_editor_state::player_state::ProjectChange) -> Self {
        if change.asset_contents || change.remote_media_reconnected {
            Self::Assets
        } else if change.audio || change.frame_rate.is_some() {
            Self::Audio
        } else {
            Self::Visual
        }
    }

    pub const fn invalidates_audio(self) -> bool {
        !matches!(self, Self::Visual)
    }

    pub const fn invalidates_assets(self) -> bool {
        matches!(self, Self::Assets)
    }
}

pub enum VideoCommand {
    SetProject {
        project: Arc<Project>,
        revision: u64,
        invalidation: ProjectInvalidation,
        live_preview: bool,
    },
    SetPreviewExclusion(Option<Uuid>),
    SetScopeTarget(Option<Arc<ItemAddress>>),
    SetPreviewExtent(Option<[u32; 2]>),
    ConfigureResources(RenderResourceConfig),
    Render {
        position: Time,
        accuracy: CompositeAccuracy,
    },
    Stop,
}

impl VideoCommand {
    pub fn set_project(
        project: Arc<Project>,
        revision: u64,
        invalidation: ProjectInvalidation,
        live_preview: bool,
    ) -> Self {
        Self::SetProject {
            project,
            revision,
            invalidation,
            live_preview,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RenderResourceConfig {
    pub maximum_temporal_decoders: usize,
    pub gpu_host_memory_gib: Fraction,
}

impl Default for RenderResourceConfig {
    fn default() -> Self {
        Self {
            maximum_temporal_decoders: shrimply_video_decoder::DEFAULT_VIDEO_DECODER_POOL_SIZE,
            gpu_host_memory_gib: shrimply_preferences_core::physical_system_memory_gib()
                / Fraction::from(2_u8),
        }
    }
}

pub struct PendingProjectUpdate {
    pub project: Arc<Project>,
    pub revision: u64,
    pub invalidation: ProjectInvalidation,
}

pub type PendingProject = Arc<Mutex<Option<PendingProjectUpdate>>>;

#[derive(Clone)]
pub struct VideoCommandSender {
    sender: Sender<WorkerCommand>,
    next_request_id: Arc<AtomicU64>,
    cancel_generation: Arc<AtomicU64>,
    last_render: Arc<Mutex<Option<(Time, CompositeAccuracy)>>>,
    pending_project: PendingProject,
    project_notification_pending: Arc<AtomicBool>,
    playback_observer: Option<PlaybackRenderObserver>,
}

pub use shrimply_preview_provider_nori::performance::{
    RenderEvent as PlaybackRenderEvent, RenderObserver as PlaybackRenderObserver,
};

impl VideoCommandSender {
    pub fn render_generation_is_current(&self, generation: u64) -> bool {
        self.cancel_generation.load(Ordering::Acquire) == generation
    }

    pub fn send(&self, command: VideoCommand) -> Result<(), mpsc::SendError<Box<VideoCommand>>> {
        let worker_command = match command {
            VideoCommand::SetProject {
                project,
                revision,
                invalidation,
                live_preview,
            } => {
                // Live visual edits let an in-flight GPU composite finish and
                // display while replacing the next queued frame with the latest
                // project state. Non-live or audio/asset edits fence old frames.
                if !live_preview || invalidation.invalidates_audio() {
                    self.cancel_generation.fetch_add(1, Ordering::AcqRel);
                    self.last_render
                        .lock()
                        .expect("last video render mutex poisoned")
                        .take();
                }
                let mut pending = self
                    .pending_project
                    .lock()
                    .expect("pending video project mutex poisoned");
                let previous = pending.take();
                let merged_invalidation = previous
                    .as_ref()
                    .map_or(invalidation, |prev| prev.invalidation.max(invalidation));
                *pending = Some(PendingProjectUpdate {
                    project,
                    revision,
                    invalidation: merged_invalidation,
                });
                if self
                    .project_notification_pending
                    .swap(true, Ordering::AcqRel)
                {
                    drop(pending);
                    drop(previous);
                    return Ok(());
                }
                if self.sender.send(WorkerCommand::SetProject).is_err() {
                    self.project_notification_pending
                        .store(false, Ordering::Release);
                    let update = pending
                        .take()
                        .expect("pending video project disappeared while sending notification");
                    *pending = previous;
                    return Err(mpsc::SendError(Box::new(VideoCommand::SetProject {
                        project: update.project,
                        revision: update.revision,
                        invalidation,
                        live_preview,
                    })));
                }
                drop(pending);
                drop(previous);
                return Ok(());
            }
            VideoCommand::SetPreviewExclusion(item_id) => {
                self.cancel_generation.fetch_add(1, Ordering::AcqRel);
                WorkerCommand::SetPreviewExclusion(item_id)
            }
            VideoCommand::SetScopeTarget(target) => WorkerCommand::SetScopeTarget(target),
            VideoCommand::SetPreviewExtent(extent) => WorkerCommand::SetPreviewExtent(extent),
            VideoCommand::Render { position, accuracy } => {
                if accuracy.continuous_playback() {
                    shrimply_profiling::increment(
                        "Preview requests / Continuous renders requested",
                    );
                }
                let request_id = self.next_request_id.fetch_add(1, Ordering::AcqRel) + 1;
                let mut previous = self
                    .last_render
                    .lock()
                    .expect("last video render mutex poisoned");
                let coalesces = previous.is_some_and(|(prev_pos, prev_acc)| {
                    prev_acc == accuracy
                        && ((accuracy.continuous_playback() && position >= prev_pos)
                            || (prev_pos == position
                                && accuracy == CompositeAccuracy::TIME_ACCURATE)
                            || (accuracy == CompositeAccuracy::LOCAL_TIME_ACCURATE
                                && position.abs_diff(prev_pos)
                                    <= Time::from_seconds(LOCAL_SCRUB_WINDOW_SECONDS)))
                });
                if !coalesces {
                    self.cancel_generation.fetch_add(1, Ordering::AcqRel);
                }
                *previous = Some((position, accuracy));
                let cancel_generation = self.cancel_generation.load(Ordering::Acquire);
                if accuracy.continuous_playback()
                    && let Some(observer) = &self.playback_observer
                {
                    observer(PlaybackRenderEvent::Requested {
                        request_id,
                        position,
                    });
                }
                WorkerCommand::Render {
                    position,
                    accuracy,
                    request_id,
                    cancel_generation,
                }
            }
            VideoCommand::ConfigureResources(config) => WorkerCommand::ConfigureResources(config),
            VideoCommand::Stop => {
                self.cancel_generation.fetch_add(1, Ordering::AcqRel);
                WorkerCommand::Stop
            }
        };
        self.sender.send(worker_command).map_err(|error| {
            mpsc::SendError(Box::new(match error.0 {
                WorkerCommand::SourcesChanged => unreachable!("source notifications are internal"),
                WorkerCommand::SetProject => {
                    unreachable!("project notifications return before common send handling")
                }
                WorkerCommand::SetPreviewExclusion(item_id) => {
                    VideoCommand::SetPreviewExclusion(item_id)
                }
                WorkerCommand::SetScopeTarget(target) => VideoCommand::SetScopeTarget(target),
                WorkerCommand::SetPreviewExtent(extent) => VideoCommand::SetPreviewExtent(extent),
                WorkerCommand::Render {
                    position, accuracy, ..
                } => VideoCommand::Render { position, accuracy },
                WorkerCommand::ConfigureResources(config) => {
                    VideoCommand::ConfigureResources(config)
                }
                WorkerCommand::ScheduleSam2Analysis => {
                    unreachable!("SAM2 scheduling is an internal compositor command")
                }
                WorkerCommand::Stop => VideoCommand::Stop,
            }))
        })
    }
}

pub enum WorkerCommand {
    SourcesChanged,
    SetProject,
    SetPreviewExclusion(Option<Uuid>),
    SetScopeTarget(Option<Arc<ItemAddress>>),
    SetPreviewExtent(Option<[u32; 2]>),
    ConfigureResources(RenderResourceConfig),
    ScheduleSam2Analysis,
    Render {
        position: Time,
        accuracy: CompositeAccuracy,
        request_id: u64,
        cancel_generation: u64,
    },
    Stop,
}

pub enum VideoEvent<F> {
    Frame {
        frame: F,
        audio_analysis: FrameAudioAnalysis,
        position: Time,
        revision: u64,
        excluded_item_id: Option<Uuid>,
        accuracy: CompositeAccuracy,
        settled: bool,
        loading: bool,
        render_elapsed: Duration,
        render_generation: u64,
    },
    Clear {
        size: CanvasSize,
        audio_analysis: FrameAudioAnalysis,
        position: Time,
        revision: u64,
        excluded_item_id: Option<Uuid>,
        render_elapsed: Duration,
        render_generation: u64,
    },
    Manim(shrimply_manim_state::Update),
    RenderError {
        error: String,
        render_generation: u64,
    },
    Error(String),
}

pub fn channels<F>(
    playback_observer: Option<PlaybackRenderObserver>,
    wake: Option<Wake>,
) -> (
    VideoCommandSender,
    EventReceiver<VideoEvent<F>>,
    VideoWorkerChannels<F>,
) {
    let (command_tx, command_rx) = mpsc::channel();
    let (event_tx, event_rx) = EventSender::channel(PREVIEW_DISPLAY_SURFACES, wake);
    let next_request_id = Arc::new(AtomicU64::new(0));
    let cancel_generation = Arc::new(AtomicU64::new(0));
    let last_render = Arc::new(Mutex::new(None));
    let pending_project = Arc::new(Mutex::new(None));
    let project_notification_pending = Arc::new(AtomicBool::new(false));
    let sam2_scheduler = shrimply_visual_core::sam2::analysis::Scheduler::new({
        let command_tx = command_tx.clone();
        move || {
            let _ = command_tx.send(WorkerCommand::ScheduleSam2Analysis);
        }
    });
    let source_waker: shrimply_visual_core::generated::SourceWake = Arc::new({
        let command_tx = command_tx.clone();
        move || {
            let _ = command_tx.send(WorkerCommand::SourcesChanged);
        }
    });
    let sender = VideoCommandSender {
        sender: command_tx,
        next_request_id,
        cancel_generation: cancel_generation.clone(),
        last_render,
        pending_project: pending_project.clone(),
        project_notification_pending: project_notification_pending.clone(),
        playback_observer: playback_observer.clone(),
    };
    let channels = VideoWorkerChannels {
        source_waker,
        command_rx,
        sam2_scheduler,
        event_tx: Arc::new(event_tx),
        cancel_generation,
        pending_project,
        project_notification_pending,
        playback_observer,
        editable: true,
    };
    (sender, event_rx, channels)
}

pub struct VideoWorkerChannels<F> {
    pub source_waker: shrimply_visual_core::generated::SourceWake,
    pub command_rx: Receiver<WorkerCommand>,
    pub sam2_scheduler: shrimply_visual_core::sam2::analysis::Scheduler,
    pub event_tx: Arc<EventSender<VideoEvent<F>>>,
    pub cancel_generation: Arc<AtomicU64>,
    pub pending_project: PendingProject,
    pub project_notification_pending: Arc<AtomicBool>,
    pub playback_observer: Option<PlaybackRenderObserver>,
    /// Only the editable project may start live sources or publish edits
    /// from analysis and generated content. Inspection and history are readers.
    pub editable: bool,
}

pub fn take_pending_project(
    pending: &PendingProject,
    notification_pending: &AtomicBool,
) -> Option<PendingProjectUpdate> {
    let mut pending = pending
        .lock()
        .expect("pending video project mutex poisoned");
    let project = pending.take();
    notification_pending.store(false, Ordering::Release);
    project
}

pub struct PendingProjectReset {
    pub project: PendingProject,
    pub notification: Arc<AtomicBool>,
}

impl Drop for PendingProjectReset {
    fn drop(&mut self) {
        self.project
            .lock()
            .expect("pending video project mutex poisoned")
            .take();
        self.notification.store(false, Ordering::Release);
    }
}

const GPU_POLL_INTERVAL: Duration = Duration::from_millis(1);

pub trait PendingGpuFrame {
    type Frame: Send + 'static;

    fn completed(&self) -> Result<bool, String>;
    fn loading(&self) -> bool;
    fn settled(&self) -> bool;
    fn into_frame(self) -> (Self::Frame, FrameAudioAnalysis);
}

pub enum PreviewSubmission<P> {
    Frame(P),
    Clear(FrameAudioAnalysis),
}

pub trait GpuCompositor {
    type Pending: PendingGpuFrame;

    fn scene(&mut self) -> &mut crate::Scene;
    fn set_decoder_limit(&mut self, maximum: usize);
    fn invalidate(&mut self);
    fn request_project_frame(&mut self, audio_changed: bool);
    fn needs_update(&mut self) -> bool {
        self.scene().needs_update()
    }
    fn take_manim_updates(&mut self) -> Vec<shrimply_manim_state::Update>;
    fn poll_deferred(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn schedule_analysis<F: Send + 'static>(
        &self,
        project: &Project,
        channels: &mut VideoWorkerChannels<F>,
    );
    fn render(
        &mut self,
        project: &Project,
        position: Time,
        accuracy: CompositeAccuracy,
    ) -> Result<Option<PreviewSubmission<Self::Pending>>, String>;
}

pub fn schedule_sam2_analysis<F, S, Build>(
    project: &Project,
    channels: &mut VideoWorkerChannels<F>,
    build: Build,
) where
    F: Send + 'static,
    S: shrimply_visual_core::sam2::analysis::ProxyFrameSource + 'static,
    Build: FnOnce() -> Result<S, String> + Send + 'static,
{
    // Analysis can outlive its preview. Only the compositor owns the
    // channel that signals completion of graphics teardown.
    let event_tx = Arc::downgrade(&channels.event_tx);
    if let Err(error) = channels
        .sam2_scheduler
        .schedule_next_with(project, build, move |error| {
            if let Some(events) = event_tx.upgrade() {
                let _ = events.try_send(VideoEvent::Error(error));
            }
        })
    {
        let _ = channels.event_tx.try_send(VideoEvent::Error(error));
    }
}

#[derive(Clone, Copy)]
struct GpuRequest {
    position: Time,
    accuracy: CompositeAccuracy,
    id: u64,
    generation: u64,
    started: Instant,
}

struct PendingSubmission<P> {
    output: PreviewSubmission<P>,
    request: GpuRequest,
    revision: u64,
    size: CanvasSize,
    exclusion: Option<Uuid>,
    render_started: Instant,
    submitted: Instant,
}

/// Shared non-blocking GPU preview worker loop used by Vulkan and Metal backends.
pub fn run_gpu_worker<C, F>(
    backend: C,
    project: Project,
    config: RenderResourceConfig,
    mut channels: VideoWorkerChannels<F>,
) where
    C: GpuCompositor,
    F: From<<C::Pending as PendingGpuFrame>::Frame> + Send + 'static,
{
    // Event channel closure acknowledges shutdown after the GPU resources are released.
    let mut compositor = backend;
    let _reset = PendingProjectReset {
        project: channels.pending_project.clone(),
        notification: channels.project_notification_pending.clone(),
    };
    if channels.editable {
        compositor.scene().enable_live_recording();
    }
    compositor.scene().media.reduced_raw = true;
    compositor
        .scene()
        .set_source_waker(Some(channels.source_waker.clone()));
    compositor.set_decoder_limit(config.maximum_temporal_decoders);
    let mut project = Arc::new(project);
    let mut revision = 0;
    let mut exclusion = None;
    let mut request: Option<GpuRequest> = None;
    let mut last_request: Option<GpuRequest> = None;
    let mut pending: VecDeque<PendingSubmission<C::Pending>> = VecDeque::new();
    if channels.editable {
        compositor.schedule_analysis(&project, &mut channels);
    }
    loop {
        let next = if pending
            .front()
            .is_some_and(|submission| matches!(submission.output, PreviewSubmission::Clear(_)))
        {
            None
        } else if request.is_some() || !pending.is_empty() {
            match channels.command_rx.recv_timeout(GPU_POLL_INTERVAL) {
                Ok(command) => Some(command),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match channels.command_rx.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            }
        };
        let mut needs_analysis = false;
        for command in next.into_iter().chain(channels.command_rx.try_iter()) {
            match command {
                WorkerCommand::Stop => return,
                WorkerCommand::SourcesChanged => {
                    if request.is_none() && compositor.needs_update() {
                        request = last_request;
                    }
                }
                WorkerCommand::SetProject => {
                    if let Some(update) = take_pending_project(
                        &channels.pending_project,
                        &channels.project_notification_pending,
                    ) {
                        project = update.project;
                        revision = update.revision;
                        if update.invalidation.invalidates_assets() {
                            compositor.invalidate();
                        } else {
                            compositor
                                .request_project_frame(update.invalidation.invalidates_audio());
                        }
                        compositor.scene().refresh_ebi_sources(&project);
                        request = None;
                        needs_analysis = true;
                    }
                }
                WorkerCommand::SetPreviewExclusion(item) => {
                    exclusion = item;
                    compositor.scene().set_exclusion(item);
                }
                WorkerCommand::SetScopeTarget(target) => compositor.scene().scope_target = target,
                WorkerCommand::SetPreviewExtent(extent) => {
                    compositor.scene().preview_extent = extent
                }
                WorkerCommand::ConfigureResources(config) => {
                    compositor.set_decoder_limit(config.maximum_temporal_decoders);
                }
                WorkerCommand::ScheduleSam2Analysis => {
                    channels.sam2_scheduler.consume_notification();
                    needs_analysis = true;
                }
                WorkerCommand::Render {
                    position,
                    accuracy,
                    request_id,
                    cancel_generation,
                } => {
                    // A prior submission at this position may be cancelled
                    // before publication. An explicit request must render again.
                    compositor.scene().request_frame();
                    request = Some(GpuRequest {
                        position,
                        accuracy,
                        id: request_id,
                        generation: cancel_generation,
                        started: Instant::now(),
                    });
                    last_request = request;
                }
            }
        }
        if channels.editable && needs_analysis {
            compositor.schedule_analysis(&project, &mut channels);
        }
        if let Err(error) = compositor.poll_deferred() {
            let _ = channels.event_tx.try_send(VideoEvent::Error(error));
        }
        while let Some(submission) = pending.front() {
            if let PreviewSubmission::Frame(frame) = &submission.output {
                match frame.completed() {
                    Ok(false) => break,
                    Err(error) => {
                        let _ = channels.event_tx.try_send(VideoEvent::RenderError {
                            error,
                            render_generation: submission.request.generation,
                        });
                        pending.pop_front();
                        continue;
                    }
                    Ok(true) => {}
                }
                shrimply_profiling::record(
                    "GPU compositor / GPU completion and polling",
                    submission.submitted.elapsed(),
                );
            }
            let submission = pending
                .pop_front()
                .expect("polled preview submission disappeared");
            let current = submission.request;
            if channels.cancel_generation.load(Ordering::Acquire) == current.generation
                && submission.exclusion == exclusion
            {
                let completed = Instant::now();
                let render_elapsed = completed.duration_since(submission.render_started);
                let (event, loading) = match submission.output {
                    PreviewSubmission::Frame(frame) => {
                        shrimply_profiling::increment("GPU compositor / GPU frames completed");
                        shrimply_profiling::record(
                            shrimply_profiling::PREVIEW_FRAME_RENDER,
                            render_elapsed,
                        );
                        let loading = frame.loading();
                        let settled = frame.settled();
                        let (frame, audio_analysis) = frame.into_frame();
                        (
                            VideoEvent::Frame {
                                frame: F::from(frame),
                                audio_analysis,
                                position: current.position,
                                revision: submission.revision,
                                excluded_item_id: exclusion,
                                accuracy: current.accuracy,
                                settled,
                                loading,
                                render_elapsed,
                                render_generation: current.generation,
                            },
                            loading,
                        )
                    }
                    PreviewSubmission::Clear(audio_analysis) => (
                        VideoEvent::Clear {
                            size: submission.size,
                            audio_analysis,
                            position: current.position,
                            revision: submission.revision,
                            excluded_item_id: exclusion,
                            render_elapsed,
                            render_generation: current.generation,
                        },
                        false,
                    ),
                };
                if current.accuracy.continuous_playback()
                    && let Some(observer) = &channels.playback_observer
                {
                    observer(PlaybackRenderEvent::Completed {
                        request_id: current.id,
                        position: current.position,
                        elapsed: completed.duration_since(current.started),
                        project_fps: project.fps,
                    });
                }
                if current.accuracy.realtime_playback() {
                    if channels.event_tx.replace_preview(event) {
                        shrimply_profiling::increment("Preview / Superseded playback frames");
                    }
                } else {
                    let _ = channels.event_tx.send(event);
                }
                if !loading
                    && request.is_some_and(|request| request.id == current.id)
                    && !compositor.needs_update()
                {
                    request = None;
                }
            }
        }
        let Some(current) = request else {
            continue;
        };
        // Realtime frames use a single GPU slot. When the GPU falls behind,
        // the next slot goes to the newest clock position, skipping the backlog.
        if (current.accuracy.realtime_playback() && !pending.is_empty())
            || pending.len() >= PREVIEW_DISPLAY_SURFACES
            || pending
                .iter()
                .any(|pending| pending.request.id == current.id)
        {
            continue;
        }
        if channels.cancel_generation.load(Ordering::Acquire) != current.generation {
            request = None;
            continue;
        }
        let render_started = Instant::now();
        let position = compositor
            .scene()
            .inspection_position(&project, current.position);
        let rendered = compositor.render(&project, position, current.accuracy);
        for error in compositor.scene().take_ebi_errors() {
            let _ = channels.event_tx.try_send(VideoEvent::RenderError {
                error,
                render_generation: current.generation,
            });
        }
        for update in compositor.take_manim_updates() {
            if channels.editable && !channels.event_tx.send(VideoEvent::Manim(update)) {
                return;
            }
        }
        match rendered {
            Ok(Some(output)) => {
                if current.accuracy.continuous_playback()
                    && !matches!(&output, PreviewSubmission::Frame(frame) if frame.loading())
                {
                    if let Some(observer) = &channels.playback_observer {
                        observer(PlaybackRenderEvent::Submitted {
                            request_id: current.id,
                            position: current.position,
                        });
                    }
                    if current.accuracy.realtime_playback() {
                        // The next clock step will sample the newest decoded sources.
                        // A source wake after this submission must not spend another
                        // display interval compositing the same playback position.
                        request = None;
                        last_request = None;
                    }
                }
                pending.push_back(PendingSubmission {
                    output,
                    request: current,
                    revision,
                    size: project.canvas_size,
                    exclusion,
                    render_started,
                    submitted: Instant::now(),
                });
            }
            Ok(None) => {
                if !compositor.needs_update() {
                    request = None;
                }
            }
            Err(error) => {
                let _ = channels.event_tx.try_send(VideoEvent::RenderError {
                    error,
                    render_generation: current.generation,
                });
                request = None;
            }
        }
    }
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;
    use shrimply_video_decoder::DecodeControl;
    use std::sync::atomic::AtomicUsize;

    struct TestFrame(Time, usize);

    impl PendingGpuFrame for TestFrame {
        type Frame = (Time, usize);

        fn completed(&self) -> Result<bool, String> {
            Ok(true)
        }

        fn loading(&self) -> bool {
            self.1 == 0
        }

        fn settled(&self) -> bool {
            !self.loading()
        }

        fn into_frame(self) -> (Self::Frame, FrameAudioAnalysis) {
            ((self.0, self.1), FrameAudioAnalysis::silent(0))
        }
    }

    struct TestCompositor {
        scene: crate::Scene,
        source: Arc<AtomicUsize>,
        last_attempt: Option<(Time, usize)>,
        configured: Sender<usize>,
    }

    impl GpuCompositor for TestCompositor {
        type Pending = TestFrame;

        fn scene(&mut self) -> &mut crate::Scene {
            &mut self.scene
        }

        fn set_decoder_limit(&mut self, maximum: usize) {
            self.configured.send(maximum).expect("test receiver");
        }

        fn invalidate(&mut self) {}

        fn request_project_frame(&mut self, _: bool) {}

        fn needs_update(&mut self) -> bool {
            true
        }

        fn take_manim_updates(&mut self) -> Vec<shrimply_manim_state::Update> {
            Vec::new()
        }

        fn schedule_analysis<F: Send + 'static>(
            &self,
            _: &Project,
            _: &mut VideoWorkerChannels<F>,
        ) {
            panic!("Read-only playback must not start analysis");
        }

        fn render(
            &mut self,
            _: &Project,
            position: Time,
            _: CompositeAccuracy,
        ) -> Result<Option<PreviewSubmission<Self::Pending>>, String> {
            let source = self.source.load(Ordering::Acquire);
            if source == usize::MAX {
                return Err("fixture source failed".into());
            }
            let key = (position, source);
            Ok((self.last_attempt.replace(key) != Some(key))
                .then_some(PreviewSubmission::Frame(TestFrame(position, source))))
        }
    }

    #[test]
    fn playback_moves_between_sources_and_retries_loading_frames() {
        let (commands, events, mut channels) = channels::<(Time, usize)>(None, None);
        channels.editable = false;
        let source_wake = channels.source_waker.clone();
        let source = Arc::new(AtomicUsize::new(1));
        let (configured, acknowledged) = mpsc::channel();
        let config = RenderResourceConfig::default();
        let worker = std::thread::spawn({
            let source = source.clone();
            move || {
                run_gpu_worker(
                    TestCompositor {
                        scene: crate::Scene::default(),
                        source,
                        last_attempt: None,
                        configured,
                    },
                    Project::default(),
                    config,
                    channels,
                )
            }
        });
        let timeout = Duration::from_secs(5);
        acknowledged.recv_timeout(timeout).expect("worker startup");
        let render = |position, accuracy| {
            commands
                .send(VideoCommand::Render { position, accuracy })
                .expect("render request");
        };
        let next_frame = || match events.recv_timeout(timeout).expect("preview event") {
            VideoEvent::Frame { frame, .. } => frame,
            _ => panic!("unexpected preview event"),
        };

        let previous = Time::from_fraction(59, 60);
        let cut = Time::from_seconds(1);
        let playback = CompositeAccuracy::CONTINUOUS_TIME_ACCURATE;
        render(previous, playback);
        assert_eq!(next_frame(), (previous, 1));

        source.store(2, Ordering::Release);
        source_wake();
        // Confirm the worker processed the source wake before sending the cut.
        commands
            .send(VideoCommand::ConfigureResources(config))
            .expect("worker barrier");
        acknowledged
            .recv_timeout(timeout)
            .expect("source wake processed");

        source.store(0, Ordering::Release);
        render(cut, playback);
        assert_eq!(next_frame(), (cut, 0));
        source.store(3, Ordering::Release);
        source_wake();
        assert_eq!(next_frame(), (cut, 3));

        source.store(1, Ordering::Release);
        render(previous, CompositeAccuracy::TIME_ACCURATE);
        assert_eq!(next_frame(), (previous, 1));
        source.store(3, Ordering::Release);
        render(cut, playback);
        assert_eq!(next_frame(), (cut, 3));

        source.store(usize::MAX, Ordering::Release);
        render(Time::from_seconds(2), playback);
        let VideoEvent::RenderError {
            render_generation, ..
        } = events.recv_timeout(timeout).expect("failed render event")
        else {
            panic!("expected render failure from the missing source");
        };
        assert!(commands.render_generation_is_current(render_generation));

        source.store(0, Ordering::Release);
        render(previous, CompositeAccuracy::TIME_ACCURATE);
        assert!(!commands.render_generation_is_current(render_generation));
        assert_eq!(next_frame(), (previous, 0));
        source.store(1, Ordering::Release);
        source_wake();
        assert_eq!(next_frame(), (previous, 1));

        commands.send(VideoCommand::Stop).expect("worker stop");
        worker.join().expect("worker shutdown");
    }

    #[test]
    fn continuous_playback_coalesces_until_an_explicit_discontinuity() {
        let (sender, receiver) = mpsc::channel();
        let cancel_generation = Arc::new(AtomicU64::new(0));
        let commands = VideoCommandSender {
            sender,
            next_request_id: Arc::new(AtomicU64::new(0)),
            cancel_generation: cancel_generation.clone(),
            last_render: Arc::new(Mutex::new(None)),
            pending_project: Arc::new(Mutex::new(None)),
            project_notification_pending: Arc::new(AtomicBool::new(false)),
            playback_observer: None,
        };

        commands
            .send(VideoCommand::Render {
                position: Time::ZERO,
                accuracy: CompositeAccuracy::CONTINUOUS_TIME_ACCURATE,
            })
            .expect("send first playback render");
        let first_generation = match receiver.recv().expect("receive first playback render") {
            WorkerCommand::Render {
                request_id,
                cancel_generation,
                ..
            } => {
                assert_eq!(request_id, 1);
                cancel_generation
            }
            _ => panic!("first playback command was not a render"),
        };
        let active = DecodeControl::new(first_generation, cancel_generation.clone());

        commands
            .send(VideoCommand::Render {
                position: Time::from_fraction(1, 30),
                accuracy: CompositeAccuracy::CONTINUOUS_TIME_ACCURATE,
            })
            .expect("send adjacent playback render");
        match receiver.recv().expect("receive adjacent playback render") {
            WorkerCommand::Render {
                request_id,
                cancel_generation,
                ..
            } => {
                assert_eq!(request_id, 2);
                assert_eq!(cancel_generation, first_generation);
            }
            _ => panic!("adjacent playback command was not a render"),
        }
        assert!(
            !active.superseded(),
            "adjacent playback canceled active work"
        );

        commands
            .send(VideoCommand::Render {
                position: Time::from_seconds(1),
                accuracy: CompositeAccuracy::CONTINUOUS_TIME_ACCURATE,
            })
            .expect("send accelerated playback render");
        match receiver
            .recv()
            .expect("receive accelerated playback render")
        {
            WorkerCommand::Render {
                request_id,
                cancel_generation,
                ..
            } => {
                assert_eq!(request_id, 3);
                assert_eq!(cancel_generation, first_generation);
            }
            _ => panic!("accelerated playback command was not a render"),
        }
        assert!(
            !active.superseded(),
            "accelerated playback canceled active work"
        );

        commands
            .send(VideoCommand::Render {
                position: Time::ZERO,
                accuracy: CompositeAccuracy::CONTINUOUS_TIME_ACCURATE,
            })
            .expect("send playback rewind");
        let WorkerCommand::Render {
            request_id,
            cancel_generation: rewind_generation,
            ..
        } = receiver.recv().expect("receive playback rewind")
        else {
            panic!("playback rewind command was not a render");
        };
        assert_eq!(request_id, 4);
        assert!(rewind_generation > first_generation);
        assert!(active.superseded(), "rewind left an old frame active");

        commands
            .send(VideoCommand::Render {
                position: Time::from_seconds(2),
                accuracy: CompositeAccuracy::TIME_ACCURATE,
            })
            .expect("send discontinuous render");
        match receiver.recv().expect("receive discontinuous render") {
            WorkerCommand::Render {
                request_id,
                cancel_generation,
                ..
            } => {
                assert_eq!(request_id, 5);
                assert!(cancel_generation > rewind_generation);
            }
            _ => panic!("discontinuous command was not a render"),
        }
        assert!(
            active.superseded(),
            "discontinuity did not cancel active work"
        );
        assert!(
            !commands.render_generation_is_current(first_generation),
            "queued output from the old playback generation remained current"
        );
        assert!(commands.render_generation_is_current(cancel_generation.load(Ordering::Acquire)));
    }
}
