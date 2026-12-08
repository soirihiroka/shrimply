use super::{Compositor, PreviewFrame};
use ika_video_render::Buffer;
#[cfg(target_os = "android")]
use ika_video_render::Texture;
use shrimply_preview_render_core::{CompositeAccuracy, FrameAudioAnalysis, Scene, worker::*};
use shrimply_project_document::project::{Project, Time};
use std::sync::{Arc, mpsc::Receiver};

#[derive(Clone)]
pub struct Frame {
    pub source_frame: Option<u64>,
    #[cfg(target_os = "android")]
    pub display: Texture,
    pub rendered: Buffer,
    pub width: u32,
    pub height: u32,
    pub serial: u64,
    pub ebi_sources: Arc<shrimply_visual_core::ebi::inspection::FrameSources>,
    contains_live_input: bool,
}

impl shrimply_preview_render_core::playback::PreviewFrameCapture for Frame {
    fn text_capture(&self) -> Option<shrimply_preview_render_core::playback::TextCapture> {
        if self.contains_live_input {
            return None;
        }
        let frame = self.clone();
        Some(Arc::new(move || frame.png()))
    }
}

impl Frame {
    pub fn rgba_bytes(&self) -> Result<Vec<u8>, String> {
        ika_video_render::Renderer::new()?.readback(&self.rendered)
    }

    /// Explicit capture reads the completed GPU composite; presentation stays on the GPU.
    pub fn png(&self) -> Result<Vec<u8>, String> {
        let pixels = self.rgba_bytes()?;
        let width = i32::try_from(self.width).map_err(|_| "Preview width is too large")?;
        let height = i32::try_from(self.height).map_err(|_| "Preview height is too large")?;
        shrimply_preview_render_core::capture::RgbaFrame {
            width,
            height,
            pixels,
        }
        .png()
    }
}

impl PendingGpuFrame for PreviewFrame {
    type Frame = Frame;

    fn completed(&self) -> Result<bool, String> {
        PreviewFrame::completed(self)
    }

    fn loading(&self) -> bool {
        self.rendered.loading
    }

    fn settled(&self) -> bool {
        self.rendered.accuracy.settled(self.rendered.loading)
    }

    fn into_frame(self, serial: u64) -> (Frame, FrameAudioAnalysis) {
        let width = self.rendered.width;
        let height = self.rendered.height;
        let audio_analysis = self.rendered.audio_analysis.clone();
        let ebi_sources = self.rendered.ebi_sources.clone();
        let source_frame = self.rendered.source_frame;
        assert!(
            self.completed().expect("Vulkan GPU submission failed"),
            "Frame emitted before GPU completion"
        );
        (
            Frame {
                source_frame,
                #[cfg(target_os = "android")]
                display: self.display,
                rendered: self.rendered.buffer,
                width,
                height,
                serial,
                ebi_sources,
                contains_live_input: self.rendered.contains_live_input,
            },
            audio_analysis,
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
            #[cfg(target_os = "android")]
            {
                self.display = None;
            }
            self.begin_frame();
            self.retain_used_sources();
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
) -> (VideoCommandSender, Receiver<VideoEvent<Frame>>) {
    spawn(project, config, observer, wake, true)
}

pub fn spawn_snapshot_worker(
    project: Project,
    config: RenderResourceConfig,
    observer: Option<PlaybackRenderObserver>,
) -> (VideoCommandSender, Receiver<VideoEvent<Frame>>) {
    spawn(project, config, observer, None, false)
}

fn spawn(
    project: Project,
    config: RenderResourceConfig,
    observer: Option<PlaybackRenderObserver>,
    wake: Option<Wake>,
    live_inputs: bool,
) -> (VideoCommandSender, Receiver<VideoEvent<Frame>>) {
    let (sender, events, mut channels) = channels(observer, wake);
    channels.live_inputs = live_inputs;
    std::thread::spawn(move || worker::<Frame>(project, config, channels));
    (sender, events)
}

pub fn worker<F: From<Frame> + Send + 'static>(
    project: Project,
    config: RenderResourceConfig,
    channels: VideoWorkerChannels<F>,
) {
    let compositor = match Compositor::new() {
        Ok(compositor) => compositor,
        Err(error) => {
            let _ = channels.event_tx.send(VideoEvent::Error(error));
            return;
        }
    };
    run_gpu_worker(compositor, project, config, channels);
}
