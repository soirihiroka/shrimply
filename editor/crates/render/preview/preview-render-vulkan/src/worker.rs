use super::{Compositor, PreviewFrame};
use ika_video_render::Buffer;
use shrimply_preview_render_core::{
    CaptureTarget, CompositeAccuracy, FrameAudioAnalysis, Scene, capture::RgbaFrame, worker::*,
};
use shrimply_project_document::project::{ItemAddress, Project, Time};
use std::sync::Arc;

#[derive(Clone)]
pub struct Frame {
    pub rendered: Buffer,
    pub screens: shrimply_preview_render_core::MediaScreens,
    pub scope: Option<ScopeFrame>,
    pub width: u32,
    pub height: u32,
    pub scaled_preview: bool,
    pub ebi_sources: Arc<shrimply_visual_core::ebi::inspection::FrameSources>,
    pub content: shrimply_preview_render_core::FrameContent,
}

#[derive(Clone)]
pub struct ScopeFrame {
    pub target: Arc<ItemAddress>,
    pub buffer: Buffer,
    pub size: [u32; 2],
}

impl shrimply_preview_render_core::playback::PreviewFrameCapture for Frame {
    fn media_screens(&self) -> &shrimply_preview_render_core::MediaScreens {
        &self.screens
    }

    fn contains_live_input(&self) -> bool {
        self.content == shrimply_preview_render_core::FrameContent::Live
    }

    fn png_capture(&self) -> shrimply_preview_render_core::playback::PngCapture {
        let frame = self.clone();
        Arc::new(move || frame.png())
    }
}

impl Frame {
    pub fn scope_source(&self, target: Option<&ItemAddress>) -> Option<(&Buffer, [u32; 2])> {
        match target {
            Some(target) => self
                .scope
                .as_ref()
                .filter(|frame| frame.target.as_ref() == target)
                .map(|frame| (&frame.buffer, frame.size)),
            None => Some((&self.rendered, [self.width, self.height])),
        }
    }

    pub fn capture_rgba(&self) -> Result<RgbaFrame, String> {
        RgbaFrame::from_dimensions(self.width, self.height, self.rendered.readback()?)
    }

    /// Explicit capture reads the completed GPU composite; presentation stays on the GPU.
    pub fn png(&self) -> Result<Vec<u8>, String> {
        self.capture_rgba()?.png()
    }
}

impl PendingGpuFrame for PreviewFrame {
    type Frame = Frame;

    fn completed(&self) -> Result<bool, String> {
        PreviewFrame::completed(self)
    }
    fn wait_timeout(&self, timeout: std::time::Duration) -> Result<bool, String> {
        PreviewFrame::wait_timeout(self, timeout)
    }
    fn loading(&self) -> bool {
        shrimply_preview_render_core::MediaScreen::loading(&self.rendered.screens)
    }
    fn settled(&self) -> bool {
        self.rendered
            .accuracy
            .settled(!self.rendered.screens.is_empty())
    }
    fn into_frame(self) -> (Frame, FrameAudioAnalysis) {
        let r = self.rendered;
        (
            Frame {
                rendered: r.buffer,
                screens: r.screens,
                scope: r.scope,
                width: r.width,
                height: r.height,
                scaled_preview: r.scaled_preview,
                ebi_sources: r.ebi_sources,
                content: r.content,
            },
            r.audio_analysis,
        )
    }
}

impl GpuCompositor for Compositor {
    type Pending = PreviewFrame;

    fn scene(&mut self) -> &mut Scene {
        &mut self.scene
    }
    fn set_decoder_limit(&mut self, maximum: usize) {
        Compositor::set_decoder_limit(self, maximum);
    }
    fn invalidate(&mut self) {
        Compositor::invalidate(self);
    }
    fn request_project_frame(&mut self, audio_changed: bool) {
        Compositor::request_project_frame(self, audio_changed);
    }
    fn take_manim_updates(&mut self) -> Vec<shrimply_manim_state::Update> {
        Compositor::take_manim_updates(self)
    }
    fn warm_next(
        &mut self,
        project: &Project,
    ) -> Result<shrimply_preview_render_core::worker::WarmProgress, String> {
        let _ = crate::ebi::poll_compiled_pipelines(&mut self.ebi_gpu);
        let wake = self.scene.source_waker().cloned();
        for (fingerprint, animation) in self.scene.ready_ebi_animations() {
            let _ = crate::ebi::enqueue_animation_pipelines(
                &self.renderer,
                &mut self.ebi_gpu,
                fingerprint,
                animation,
                wake.clone(),
            );
        }
        if self.scene.prewarm_next_ebi(project) {
            return Ok(shrimply_preview_render_core::worker::WarmProgress::Stepped);
        }
        crate::layered_image::warm_next(self, project)
    }
    fn poll_deferred(&mut self) -> Result<(), String> {
        self.renderer.retire_native_transfers()
    }
    fn schedule_analysis<F: Send + 'static>(
        &self,
        project: &Project,
        channels: &mut VideoWorkerChannels<F>,
    ) {
        schedule_sam2_analysis(project, channels, crate::Sam2ProxyFrameSource::new);
    }
    fn render(
        &mut self,
        project: &Project,
        position: Time,
        accuracy: CompositeAccuracy,
    ) -> Result<Option<PreviewSubmission<PreviewFrame>>, String> {
        let plan = {
            let _measurement = shrimply_profiling::measure("Vulkan compositor / Prepare scene");
            self.prepare(project, position, accuracy)?
        };
        let Some(plan) = plan else {
            return Ok(None);
        };
        if plan.can_clear_preview() {
            self.begin_frame(plan.time, plan.accuracy.continuous_playback());
            self.retain_used_sources();
            self.sync_gpu_cache_states();
            return Ok(Some(PreviewSubmission::Clear(plan.audio_analysis)));
        }
        let _measurement = shrimply_profiling::measure("Vulkan compositor / Submit frame");
        Compositor::render(self, plan)
            .map(PreviewSubmission::Frame)
            .map(Some)
    }
}

pub fn spawn_worker(
    project: Project,
    config: RenderResourceConfig,
    observer: Option<PlaybackRenderObserver>,
    wake: Option<Wake>,
) -> (VideoCommandSender, EventReceiver<VideoEvent<Frame>>) {
    spawn(project, config, observer, wake, true, None)
}

pub fn spawn_snapshot_worker(
    project: Project,
    config: RenderResourceConfig,
    observer: Option<PlaybackRenderObserver>,
) -> (VideoCommandSender, EventReceiver<VideoEvent<Frame>>) {
    spawn(project, config, observer, None, false, None)
}

pub fn spawn_inspection_worker(
    project: Project,
    config: RenderResourceConfig,
    target: CaptureTarget,
) -> (VideoCommandSender, EventReceiver<VideoEvent<Frame>>) {
    spawn(project, config, None, None, false, Some(target))
}

fn spawn(
    project: Project,
    config: RenderResourceConfig,
    observer: Option<PlaybackRenderObserver>,
    wake: Option<Wake>,
    editable: bool,
    target: Option<CaptureTarget>,
) -> (VideoCommandSender, EventReceiver<VideoEvent<Frame>>) {
    let (sender, events, mut channels) = channels(observer, wake);
    channels.editable = editable;
    std::thread::spawn(move || {
        let mut compositor = match Compositor::new() {
            Ok(compositor) => compositor,
            Err(error) => {
                let _ = channels.event_tx.send(VideoEvent::Error(error));
                return;
            }
        };
        compositor.set_capture_target(target);
        if editable {
            compositor.warmup_ebi();
        }
        let _ = compositor.renderer.warmup();
        run_gpu_worker(compositor, project, config, channels);
    });
    (sender, events)
}
