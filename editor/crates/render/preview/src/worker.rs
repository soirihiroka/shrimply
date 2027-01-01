//! Shared preview request ordering, cancellation, publication and worker ownership.
mod events;
use crate::CompositeAccuracy;
pub use events::{EventReceiver, EventSender, Wake};
use panko_core::{Fraction, Time};
use shrimply_preview_provider::accuracy::LOCAL_SCRUB_WINDOW_SECONDS;
pub use shrimply_preview_provider::performance::{
    RenderEvent as PlaybackRenderEvent, RenderObserver as PlaybackRenderObserver,
};
use shrimply_project_document::project::{CanvasSize, ItemAddress, Project};
use shrimply_project_evaluation::FrameAudioAnalysis;
use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

const PREVIEW_DISPLAY_SURFACES: usize = shrimply_render::PREVIEW_FRAMES_IN_FLIGHT;
const GPU_POLL_INTERVAL: Duration = Duration::from_millis(1);
const SOURCE_POLL_INTERVAL: Duration = Duration::from_millis(32);

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum ProjectInvalidation {
    #[default]
    Visual,
    Audio,
    Assets,
}

impl ProjectInvalidation {
    pub const fn from_change(
        change: &shrimply_editor_state::playback_state::ProjectChange,
    ) -> Self {
        if change.asset_contents || change.remote_media_reconnected {
            Self::Assets
        } else if change.audio || change.frame_rate.is_some() {
            Self::Audio
        } else {
            Self::Visual
        }
    }
    pub(crate) const fn cancels_render(self, live_preview: bool) -> bool {
        !live_preview || self.invalidates_audio()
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
    SetScopeTarget(Option<Arc<ItemAddress>>, bool),
    SetPreviewExtent(Option<[u32; 2]>),
    ConfigureResources(RenderResourceConfig),
    Render {
        position: Time,
        accuracy: CompositeAccuracy,
    },
    Stop,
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
            gpu_host_memory_gib: Fraction::from(0_u8),
        }
    }
}

struct PendingProjectUpdate {
    project: Arc<Project>,
    revision: u64,
    invalidation: ProjectInvalidation,
}

#[derive(Clone, Default)]
struct PendingProjectSlot(Arc<Mutex<Option<PendingProjectUpdate>>>);

impl PendingProjectSlot {
    fn queue(
        &self,
        mut update: PendingProjectUpdate,
        sender: &Sender<WorkerCommand>,
    ) -> Result<(), &'static str> {
        let mut pending = self.0.lock().expect("pending project mutex");
        // An occupied slot already has a wakeup, even if the worker is waiting for this lock.
        if let Some(previous) = pending.as_ref() {
            update.invalidation = update.invalidation.max(previous.invalidation);
        } else {
            sender
                .send(WorkerCommand::SetProject)
                .map_err(|_| "video worker channel disconnected")?;
        }
        let previous = pending.replace(update);
        drop((pending, previous));
        Ok(())
    }

    fn take(&self) -> Option<PendingProjectUpdate> {
        self.0.lock().expect("pending project mutex").take()
    }
}

struct PendingProjectReset(PendingProjectSlot);
impl Drop for PendingProjectReset {
    fn drop(&mut self) {
        self.0.take();
    }
}

enum WorkerCommand {
    SourcesChanged,
    SetProject,
    ScheduleSam2Analysis,
    Video(VideoCommand),
    Render(GpuRequest),
}

#[derive(Clone)]
pub struct VideoCommandSender {
    sender: Sender<WorkerCommand>,
    next_request_id: Arc<AtomicU64>,
    cancel_generation: Arc<AtomicU64>,
    last_render: Arc<Mutex<Option<(Time, CompositeAccuracy)>>>,
    pending_project: PendingProjectSlot,
    pub(crate) playback_observer: Option<PlaybackRenderObserver>,
}

impl VideoCommandSender {
    pub fn render_generation_is_current(&self, generation: u64) -> bool {
        self.cancel_generation.load(Ordering::Acquire) == generation
    }

    pub fn send(&self, command: VideoCommand) -> Result<(), &'static str> {
        let worker_command = match command {
            VideoCommand::SetProject {
                project,
                revision,
                invalidation,
                live_preview,
            } => {
                if invalidation.cancels_render(live_preview) {
                    self.cancel_generation.fetch_add(1, Ordering::AcqRel);
                    self.last_render.lock().expect("last render mutex").take();
                }
                return self.pending_project.queue(
                    PendingProjectUpdate {
                        project,
                        revision,
                        invalidation,
                    },
                    &self.sender,
                );
            }
            VideoCommand::Render { position, accuracy } => {
                if accuracy.continuous_playback() {
                    shrimply_profiling::increment(
                        "Preview requests / Continuous renders requested",
                    );
                }
                let request_id = self.next_request_id.fetch_add(1, Ordering::AcqRel) + 1;
                let mut previous = self.last_render.lock().expect("last render mutex");
                let coalesces = previous.is_some_and(|(prev_pos, prev_acc)| {
                    (prev_acc == accuracy
                        && ((accuracy.continuous_playback()
                            && (position >= prev_pos
                                || prev_pos.saturating_sub(position)
                                    <= Time::from_seconds(LOCAL_SCRUB_WINDOW_SECONDS)))
                            || (prev_pos == position
                                && accuracy == CompositeAccuracy::TIME_ACCURATE)))
                        || (crate::is_interactive_scrub(prev_acc)
                            && crate::is_interactive_scrub(accuracy))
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
                WorkerCommand::Render(GpuRequest {
                    position,
                    accuracy,
                    id: request_id,
                    generation: cancel_generation,
                    started: Instant::now(),
                })
            }
            cmd @ (VideoCommand::SetPreviewExclusion(_) | VideoCommand::Stop) => {
                self.cancel_generation.fetch_add(1, Ordering::AcqRel);
                WorkerCommand::Video(cmd)
            }
            cmd => WorkerCommand::Video(cmd),
        };
        self.sender
            .send(worker_command)
            .map_err(|_| "video worker channel disconnected")
    }
}

#[derive(Clone, Copy)]
pub struct PlaybackTiming {
    pub request_id: u64,
    pub requested: Instant,
    pub ready: Instant,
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
        playback: Option<PlaybackTiming>,
        render_generation: u64,
    },
    Clear {
        size: CanvasSize,
        audio_analysis: FrameAudioAnalysis,
        position: Time,
        revision: u64,
        excluded_item_id: Option<Uuid>,
        render_elapsed: Duration,
        playback: Option<PlaybackTiming>,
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
    let cancel_generation = Arc::new(AtomicU64::new(0));
    let pending_project = PendingProjectSlot::default();
    let sam2_scheduler = shrimply_visual::sam2::analysis::Scheduler::new({
        let tx = command_tx.clone();
        move || {
            let _ = tx.send(WorkerCommand::ScheduleSam2Analysis);
        }
    });
    let source_waker: shrimply_visual::generated::SourceWake = Arc::new({
        let tx = command_tx.clone();
        move || {
            let _ = tx.send(WorkerCommand::SourcesChanged);
        }
    });
    let sender = VideoCommandSender {
        sender: command_tx,
        next_request_id: Arc::new(AtomicU64::new(0)),
        cancel_generation: cancel_generation.clone(),
        last_render: Arc::new(Mutex::new(None)),
        pending_project: pending_project.clone(),
        playback_observer: playback_observer.clone(),
    };
    let channels = VideoWorkerChannels {
        source_waker,
        command_rx,
        sam2_scheduler,
        event_tx: Arc::new(event_tx),
        cancel_generation,
        pending_project,
        playback_observer,
        editable: true,
    };
    (sender, event_rx, channels)
}

pub struct VideoWorkerChannels<F> {
    source_waker: shrimply_visual::generated::SourceWake,
    command_rx: Receiver<WorkerCommand>,
    sam2_scheduler: shrimply_visual::sam2::analysis::Scheduler,
    pub event_tx: Arc<EventSender<VideoEvent<F>>>,
    cancel_generation: Arc<AtomicU64>,
    pending_project: PendingProjectSlot,
    playback_observer: Option<PlaybackRenderObserver>,
    pub editable: bool,
}

pub trait PendingGpuFrame {
    type Frame: Send + 'static;
    fn completed(&self) -> Result<bool, String>;
    fn wait_timeout(&self, timeout: Duration) -> Result<bool, String> {
        let done = self.completed()?;
        if !done {
            std::thread::sleep(timeout);
        }
        Ok(done)
    }
    fn loading(&self) -> bool;
    fn settled(&self) -> bool;
    fn into_frame(self) -> (Self::Frame, FrameAudioAnalysis);
}

pub enum PreviewSubmission<P> {
    Frame(P),
    Clear(FrameAudioAnalysis),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WarmProgress {
    Idle,
    /// Completed a bounded background step; re-poll commands before continuing.
    Stepped,
    Prepared(u128),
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
    fn warm_next(&mut self, project: &Project) -> Result<WarmProgress, String>;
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
    S: shrimply_visual::sam2::analysis::ProxyFrameSource + 'static,
    Build: FnOnce() -> Result<S, String> + Send + 'static,
{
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
    current_samples: bool,
    revision: u64,
    size: CanvasSize,
    exclusion: Option<Uuid>,
    render_started: Instant,
    submitted: Instant,
}

// When playback is late, let new ticks replace the waiting request instead
// of queuing another frame or background work behind an overdue submission.
// Always allow the last request through once the GPU drains.
fn has_capacity<P>(
    pending: &VecDeque<PendingSubmission<P>>,
    request: Option<GpuRequest>,
    frame_budget: Duration,
) -> bool {
    pending.len() < PREVIEW_DISPLAY_SURFACES
        && !pending.iter().any(|submission| {
            let active = submission.request;
            request.is_some_and(|next| next.id == active.id)
                || (active.accuracy.realtime_playback()
                    && request.is_none_or(|next| next.accuracy.realtime_playback())
                    && active.started.elapsed() >= frame_budget)
        })
}

pub fn run_gpu_worker<C, F>(
    mut compositor: C,
    project: Project,
    config: RenderResourceConfig,
    mut channels: VideoWorkerChannels<F>,
) where
    C: GpuCompositor,
    F: From<<C::Pending as PendingGpuFrame>::Frame> + Send + 'static,
{
    let _reset = PendingProjectReset(channels.pending_project.clone());
    if channels.editable {
        compositor.scene().enable_live_recording();
    }
    compositor.scene().media.reduced_raw = true;
    compositor
        .scene()
        .media
        .set_playback_observer(channels.playback_observer.clone());
    compositor
        .scene()
        .set_source_waker(Some(channels.source_waker.clone()));
    apply_gpu_memory_budget(config.gpu_host_memory_gib);
    compositor.set_decoder_limit(config.maximum_temporal_decoders);
    let frame_interval = |fps| {
        panko_core::time_from_frame(1, fps)
            .expect("validated project frame rate")
            .as_nonnegative_duration_ceil()
    };
    let mut frame_budget = frame_interval(project.fps);
    let mut project = Arc::new(project);
    let (mut revision, mut exclusion) = (0u64, None);
    let mut rgb_scope = false;
    let (mut request, mut last_request): (Option<GpuRequest>, Option<GpuRequest>) = (None, None);
    let mut pending: VecDeque<PendingSubmission<C::Pending>> = VecDeque::new();
    if channels.editable {
        compositor.schedule_analysis(&project, &mut channels);
    }
    let mut retry_wait = false;
    let mut continue_warming = false;
    'worker: loop {
        let can_submit =
            !retry_wait && request.is_some() && has_capacity(&pending, request, frame_budget);
        let next = if pending
            .front()
            .is_some_and(|s| matches!(s.output, PreviewSubmission::Clear(_)))
            || can_submit
            || continue_warming
        {
            match channels.command_rx.try_recv() {
                Ok(cmd) => Some(cmd),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        } else if let Some(front) = pending.front() {
            match channels.command_rx.try_recv() {
                Ok(cmd) => Some(cmd),
                Err(mpsc::TryRecvError::Disconnected) => break,
                Err(mpsc::TryRecvError::Empty) => {
                    if let PreviewSubmission::Frame(frame) = &front.output {
                        let _ = frame.wait_timeout(GPU_POLL_INTERVAL);
                    }
                    None
                }
            }
        } else if request.is_some() {
            match channels.command_rx.recv_timeout(SOURCE_POLL_INTERVAL) {
                Ok(cmd) => Some(cmd),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    retry_wait = false;
                    None
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break 'worker,
            }
        } else {
            match channels.command_rx.recv() {
                Ok(cmd) => Some(cmd),
                Err(_) => break 'worker,
            }
        };
        let mut needs_analysis = false;
        for command in next.into_iter().chain(channels.command_rx.try_iter()) {
            retry_wait = false;
            match command {
                WorkerCommand::Video(VideoCommand::Stop) => break 'worker,
                WorkerCommand::SourcesChanged => {
                    if request.is_none() && compositor.needs_update() {
                        request = last_request;
                    }
                }
                WorkerCommand::SetProject => {
                    let update = channels
                        .pending_project
                        .take()
                        .expect("project wakeup without pending update");
                    project = update.project;
                    frame_budget = frame_interval(project.fps);
                    revision = update.revision;
                    if update.invalidation.invalidates_assets() {
                        compositor.invalidate();
                    } else {
                        compositor.request_project_frame(update.invalidation.invalidates_audio());
                    }
                    compositor.scene().refresh_ebi_sources(&project);
                    request = None;
                    last_request = None;
                    needs_analysis = true;
                }
                WorkerCommand::Video(VideoCommand::SetPreviewExclusion(item)) => {
                    exclusion = item;
                    compositor.scene().set_exclusion(item);
                }
                WorkerCommand::Video(VideoCommand::SetScopeTarget(target, rgb)) => {
                    rgb_scope = rgb;
                    compositor.scene().scope_target = target;
                }
                WorkerCommand::Video(VideoCommand::SetPreviewExtent(extent)) => {
                    compositor.scene().preview_extent = extent;
                }
                WorkerCommand::Video(VideoCommand::ConfigureResources(cfg)) => {
                    apply_gpu_memory_budget(cfg.gpu_host_memory_gib);
                    compositor.set_decoder_limit(cfg.maximum_temporal_decoders);
                }
                WorkerCommand::ScheduleSam2Analysis => {
                    channels.sam2_scheduler.consume_notification();
                    needs_analysis = true;
                }
                WorkerCommand::Render(render) => {
                    compositor.scene().request_frame();
                    request = Some(render);
                    last_request = request;
                }
                WorkerCommand::Video(
                    VideoCommand::SetProject { .. } | VideoCommand::Render { .. },
                ) => {
                    unreachable!("routed via dedicated worker commands")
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
            let sub = pending.pop_front().expect("polled submission");
            let current = sub.request;
            if channels.cancel_generation.load(Ordering::Acquire) != current.generation
                || sub.exclusion != exclusion
            {
                continue;
            }
            let render_elapsed = sub.render_started.elapsed();
            let playback = sub.current_samples.then(|| {
                shrimply_profiling::record(
                    "Preview / Wait for worker and sources",
                    sub.render_started
                        .saturating_duration_since(current.started),
                );
                PlaybackTiming {
                    request_id: current.id,
                    requested: current.started,
                    ready: Instant::now(),
                }
            });
            let (event, loading) = match sub.output {
                PreviewSubmission::Frame(frame) => {
                    shrimply_profiling::increment("GPU compositor / GPU frames completed");
                    shrimply_profiling::record(
                        shrimply_profiling::PREVIEW_FRAME_RENDER,
                        render_elapsed,
                    );
                    let (loading, settled) = (frame.loading(), frame.settled());
                    let (frame, audio_analysis) = frame.into_frame();
                    (
                        VideoEvent::Frame {
                            frame: F::from(frame),
                            audio_analysis,
                            position: current.position,
                            revision: sub.revision,
                            excluded_item_id: exclusion,
                            accuracy: current.accuracy,
                            settled,
                            loading,
                            render_elapsed,
                            playback: playback.filter(|_| settled),
                            render_generation: current.generation,
                        },
                        loading,
                    )
                }
                PreviewSubmission::Clear(audio_analysis) => (
                    VideoEvent::Clear {
                        size: sub.size,
                        audio_analysis,
                        position: current.position,
                        revision: sub.revision,
                        excluded_item_id: exclusion,
                        render_elapsed,
                        playback,
                        render_generation: current.generation,
                    },
                    false,
                ),
            };
            if current.accuracy.realtime_playback() {
                if channels.event_tx.replace_preview(event) {
                    shrimply_profiling::increment("Preview / Superseded playback frames");
                }
            } else {
                let _ = channels.event_tx.send(event);
            }
            if request.is_some_and(|r| r.id == current.id) {
                if loading {
                    retry_wait = true;
                } else if !compositor.needs_update() {
                    request = None;
                }
            }
        }
        continue_warming = false;
        if !has_capacity(&pending, request, frame_budget) {
            continue;
        }
        let Some(current) = request else {
            match compositor.warm_next(&project) {
                Ok(WarmProgress::Prepared(item_id)) => {
                    continue_warming = true;
                    if let Some(observer) = &channels.playback_observer {
                        observer(PlaybackRenderEvent::MediaPrepared { item_id });
                    }
                }
                Ok(WarmProgress::Stepped) => {
                    continue_warming = true;
                }
                Ok(WarmProgress::Idle) => {}
                Err(error) => tracing::debug!(%error, "Could not pre-upload preview image"),
            }
            continue;
        };

        if retry_wait {
            continue;
        }
        if channels.cancel_generation.load(Ordering::Acquire) != current.generation {
            request = None;
            continue_warming = true;
            continue;
        }
        let render_started = Instant::now();
        // Keep real-time scheduling, but measure RGB on the same grid as a paused frame.
        let accuracy = if rgb_scope && current.accuracy.continuous_playback() {
            CompositeAccuracy::CONTINUOUS_FULLY_ACCURATE
        } else {
            current.accuracy
        };
        let rendered = compositor.render(&project, current.position, accuracy);
        for error in compositor.scene().take_source_errors() {
            let _ = channels.event_tx.try_send(VideoEvent::RenderError {
                error,
                render_generation: current.generation,
            });
        }
        for update in compositor.take_manim_updates() {
            if channels.editable && !channels.event_tx.send(VideoEvent::Manim(update)) {
                break 'worker;
            }
        }
        match rendered {
            Ok(Some(output)) => {
                let loading = matches!(&output, PreviewSubmission::Frame(f) if f.loading());
                let current_samples = current.accuracy.continuous_playback()
                    && !loading
                    && compositor.scene().media.samples_current();
                if current.accuracy.realtime_playback() {
                    // After showing an older batch, keep polling for this tick's
                    // picture. Otherwise every later tick can stay one behind.
                    if current_samples {
                        request = None;
                        last_request = None;
                    }
                } else if current.accuracy.continuous_playback()
                    && !loading
                    && let Some(observer) = &channels.playback_observer
                {
                    // Only the throughput benchmark pipelines requests on submission.
                    observer(PlaybackRenderEvent::Submitted {
                        request_id: current.id,
                        position: current.position,
                    });
                }
                pending.push_back(PendingSubmission {
                    output,
                    request: current,
                    current_samples,
                    revision,
                    size: project.canvas_size,
                    exclusion,
                    render_started,
                    submitted: Instant::now(),
                });
            }
            Ok(None) => {
                if compositor.needs_update() {
                    retry_wait = true;
                } else {
                    request = None;
                    continue_warming = true;
                }
            }
            Err(error) => {
                let _ = channels.event_tx.try_send(VideoEvent::RenderError {
                    error,
                    render_generation: current.generation,
                });
                request = None;
                continue_warming = true;
            }
        }
    }
    // Release GPU submissions and pipelines before disconnecting `event_tx` so
    // callers waiting on worker shutdown never exit while GPU drop is running.
    drop(pending);
    drop(compositor);
    drop(channels);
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
        fn warm_next(&mut self, _: &Project) -> Result<WarmProgress, String> {
            Ok(WarmProgress::Idle)
        }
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
    fn playback_wakes_once_per_pending_project_and_preserves_asset_changes() {
        let (commands, _events, worker) = channels::<()>(None, None);
        let send = |revision, invalidation| {
            let project = Arc::new(Project::default());
            commands
                .send(VideoCommand::SetProject {
                    project: project.clone(),
                    revision,
                    invalidation,
                    live_preview: true,
                })
                .unwrap();
            project
        };
        let wake = || {
            assert!(matches!(
                worker.command_rx.try_recv(),
                Ok(WorkerCommand::SetProject)
            ))
        };
        let take = || {
            assert!(matches!(
                worker.command_rx.try_recv(),
                Err(mpsc::TryRecvError::Empty)
            ));
            worker.pending_project.take().unwrap()
        };

        send(1, ProjectInvalidation::Assets);
        wake();
        // An edit can arrive after the worker receives the wakeup but before it takes the slot.
        let generation = worker.cancel_generation.load(Ordering::Acquire);
        let latest = send(2, ProjectInvalidation::Visual);
        assert!(commands.render_generation_is_current(generation));
        let merged = take();
        assert!(Arc::ptr_eq(&merged.project, &latest));
        assert_eq!(merged.revision, 2);
        assert_eq!(merged.invalidation, ProjectInvalidation::Assets);

        send(3, ProjectInvalidation::Audio);
        assert!(!commands.render_generation_is_current(generation));
        wake();
        let next = take();
        assert_eq!(next.revision, 3);
        assert_eq!(next.invalidation, ProjectInvalidation::Audio);
    }

    #[test]
    fn continuous_playback_coalesces_until_an_explicit_discontinuity() {
        let (commands, _events, worker) = channels::<()>(None, None);
        let receiver = worker.command_rx;
        let cancel_generation = worker.cancel_generation;
        let recv_render = || match receiver.recv().expect("render cmd") {
            WorkerCommand::Render(render) => (render.id, render.generation),
            _ => panic!("expected render command"),
        };

        commands
            .send(VideoCommand::Render {
                position: Time::ZERO,
                accuracy: CompositeAccuracy::CONTINUOUS_TIME_ACCURATE,
            })
            .unwrap();
        let (id, first_gen) = recv_render();
        assert_eq!(id, 1);
        let active = DecodeControl::new(first_gen, cancel_generation.clone());

        commands
            .send(VideoCommand::Render {
                position: Time::from_fraction(1, 30),
                accuracy: CompositeAccuracy::CONTINUOUS_TIME_ACCURATE,
            })
            .unwrap();
        assert_eq!(recv_render(), (2, first_gen));
        assert!(!active.superseded());

        commands
            .send(VideoCommand::Render {
                position: Time::from_seconds(5),
                accuracy: CompositeAccuracy::CONTINUOUS_TIME_ACCURATE,
            })
            .unwrap();
        assert_eq!(recv_render(), (3, first_gen));
        assert!(!active.superseded());

        commands
            .send(VideoCommand::Render {
                position: Time::ZERO,
                accuracy: CompositeAccuracy::CONTINUOUS_TIME_ACCURATE,
            })
            .unwrap();
        let (id, rewind_gen) = recv_render();
        assert_eq!(id, 4);
        assert!(rewind_gen > first_gen);
        assert!(active.superseded());

        commands
            .send(VideoCommand::Render {
                position: Time::from_seconds(2),
                accuracy: CompositeAccuracy::TIME_ACCURATE,
            })
            .unwrap();
        let (id, disc_gen) = recv_render();
        assert_eq!(id, 5);
        assert!(disc_gen > rewind_gen);
        assert!(!commands.render_generation_is_current(first_gen));
        assert!(commands.render_generation_is_current(cancel_generation.load(Ordering::Acquire)));
    }
}

fn apply_gpu_memory_budget(gib: Fraction) {
    let bytes = gib
        .numer()
        .zip(gib.denom())
        .filter(|&(n, d)| *n > 0 && *d > 0)
        .map(|(n, d)| {
            (u128::from(*n).saturating_mul(1024 * 1024 * 1024) / u128::from(*d))
                .min(u128::from(u64::MAX)) as u64
        });
    ika_video_render::device::set_user_gpu_memory_budget_bytes(bytes);
}
