#![cfg(target_os = "macos")]

use shrimply_render_metal as gpu;
#[path = "../../preview-render-core/src/gpu_alpha_mask.rs"]
mod alpha_mask;
pub mod camera_reconstruction;
mod capture;
mod compositor;
#[path = "../../preview-render-core/src/gpu_effects.rs"]
mod effects;
#[path = "../../preview-render-core/src/gpu_layered_image.rs"]
mod layered_image;
pub mod modifier_cache;
#[path = "../../preview-render-core/src/gpu_sources.rs"]
mod sources;
pub mod transparent_fill_analysis;
pub use compositor::render_png_cancelable;

use objc2::{rc::Retained, runtime::ProtocolObject};
use objc2_metal::MTLTexture;
use shrimply_math_core::Time;
use shrimply_preview_render_core::{CompositeAccuracy, FrameAudioAnalysis, Scene, worker::*};
use shrimply_project_document::project::Project;
use skia_safe::{Canvas, Image};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
    },
    thread,
    time::Duration,
};

const FRAME_POLL_INTERVAL: Duration = Duration::from_millis(1);

pub struct ExportRenderer {
    compositor: compositor::Compositor,
}

impl ExportRenderer {
    pub fn new(background_alpha: u8, maximum_decoders: usize) -> Self {
        let mut compositor = compositor::Compositor::default();
        compositor.set_background_alpha(background_alpha);
        compositor.set_decoder_limit(maximum_decoders);
        Self { compositor }
    }

    pub fn render_rgba(
        &mut self,
        project: &Project,
        time: Time,
        cancelled: &AtomicBool,
    ) -> Result<Vec<u8>, String> {
        objc2::rc::autoreleasepool(|_| {
            loop {
                if cancelled.load(Ordering::Relaxed) {
                    return Err("Export cancelled".to_string());
                }
                if let Some(image) = self.compositor.poll_accurate_image(project, time)? {
                    return capture::rgba(&image, project.canvas_size);
                }
                thread::sleep(FRAME_POLL_INTERVAL);
            }
        })
    }
}

pub struct Frame {
    pub(crate) buffer: shrimply_render_metal::Buffer,
    pub(crate) texture: Retained<ProtocolObject<dyn MTLTexture>>,
    pub size: (u32, u32),
}

// SAFETY: Constructed only after the composite, effects, and presentation blit
// (including mipmap generation) have completed. Resources are immutable from
// publication on; no command encoder or Skia context crosses threads.
unsafe impl Send for Frame {}

impl Frame {
    /// Read CPU pixels only when the user explicitly captures the displayed frame.
    pub fn capture_image(&self) -> Result<Image, String> {
        capture::image(&self.buffer, self.size)
    }
}

/// UI-thread presentation cache for the latest completed Metal preview frame.
#[derive(Default)]
pub struct Presenter {
    frame: Option<Frame>,
    texture: Option<Image>,
}

impl Presenter {
    pub fn set_frame(&mut self, frame: Frame) {
        self.frame = Some(frame);
        self.texture = None;
    }

    pub fn clear(&mut self) {
        self.frame = None;
        self.texture = None;
    }

    pub fn has_frame(&self) -> bool {
        self.frame.is_some()
    }

    pub fn capture_image(&self) -> Result<Option<Image>, String> {
        self.frame.as_ref().map(Frame::capture_image).transpose()
    }

    /// Paint the latest completed frame without polling or requesting worker work.
    pub fn draw(
        &mut self,
        canvas: &Canvas,
        sampling: skia_safe::SamplingOptions,
    ) -> Result<(), String> {
        if let Some(frame) = &self.frame {
            use skia_safe::gpu::{Mipmapped, SurfaceOrigin, backend_textures, images, mtl};
            let mut context = canvas
                .direct_context()
                .ok_or("Metal preview requires a GPU canvas")?;
            if self.texture.is_none() {
                // The worker publishes only after compute, the texture copy and
                // mipmap generation complete. Skia retains the native texture, so
                // queued draws remain valid after the next frame replaces it.
                let info = unsafe {
                    mtl::TextureInfo::new(Retained::as_ptr(&frame.texture) as mtl::Handle)
                };
                let backend = unsafe {
                    backend_textures::make_mtl(
                        (frame.size.0 as i32, frame.size.1 as i32),
                        if frame.texture.mipmapLevelCount() > 1 {
                            Mipmapped::Yes
                        } else {
                            Mipmapped::No
                        },
                        &info,
                        "preview composite",
                    )
                };
                let texture = images::borrow_texture_from(
                    &mut context,
                    &backend,
                    SurfaceOrigin::TopLeft,
                    skia_safe::ColorType::RGBA8888,
                    skia_safe::AlphaType::Unpremul,
                    None,
                )
                .ok_or("Could not wrap the Metal preview texture")?;
                self.texture = Some(texture);
            }
            let texture = self.texture.as_ref().expect("preview texture wrapped");
            canvas.draw_image_with_sampling_options(texture, (0.0, 0.0), sampling, None);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StartupStatus {
    CompilingShaders,
    PreparingPreview,
    Ready,
}

#[derive(Clone, Default)]
pub struct Startup {
    warmup: Arc<Mutex<Option<Result<(), String>>>>,
}

impl Startup {
    pub fn shaders_ready(&self) -> Result<bool, String> {
        match self
            .warmup
            .lock()
            .expect("Metal preview warmup state poisoned")
            .as_ref()
        {
            None => Ok(false),
            Some(Ok(())) => Ok(true),
            Some(Err(error)) => Err(error.clone()),
        }
    }
}

impl PendingGpuFrame for compositor::Pending {
    type Frame = Frame;

    fn completed(&self) -> Result<bool, String> {
        compositor::Pending::completed(self)
    }

    fn loading(&self) -> bool {
        compositor::Pending::loading(self)
    }

    fn settled(&self) -> bool {
        compositor::Pending::settled(self)
    }

    fn into_frame(self, _serial: u64) -> (Frame, FrameAudioAnalysis) {
        compositor::Pending::into_frame(self)
    }
}

impl GpuCompositor for compositor::Compositor {
    type Pending = compositor::Pending;

    fn scene(&mut self) -> &mut Scene {
        &mut self.scene
    }

    fn set_decoder_limit(&mut self, maximum: usize) {
        compositor::Compositor::set_decoder_limit(self, maximum);
    }

    fn invalidate(&mut self) {
        compositor::Compositor::invalidate(self);
    }

    fn request_project_frame(&mut self, audio_changed: bool) {
        compositor::Compositor::request_project_frame(self, audio_changed);
    }

    fn needs_update(&mut self) -> bool {
        compositor::Compositor::needs_update(self)
    }

    fn take_manim_updates(&mut self) -> Vec<shrimply_manim_state::Update> {
        compositor::Compositor::take_manim_updates(self)
    }

    fn poll_deferred(&mut self) -> Result<(), String> {
        compositor::Compositor::poll_deferred(self)
    }

    fn schedule_analysis<F: Send + 'static>(
        &self,
        project: &Project,
        channels: &mut VideoWorkerChannels<F>,
    ) {
        schedule_sam2_analysis(project, channels, compositor::Sam2ProxyFrameSource::new);
    }

    fn render(
        &mut self,
        project: &Project,
        position: Time,
        accuracy: CompositeAccuracy,
    ) -> Result<Option<compositor::Pending>, String> {
        compositor::Compositor::render_preview(self, project, position, accuracy)
    }
}

pub fn spawn_worker(
    project: Project,
    config: RenderResourceConfig,
    observer: Option<PlaybackRenderObserver>,
    wake: Option<Wake>,
) -> (VideoCommandSender, Receiver<VideoEvent<Frame>>, Startup) {
    let (sender, events, channels) = channels(observer, wake);
    let startup = Startup::default();
    let warmup = startup.warmup.clone();
    thread::Builder::new()
        .name("preview-metal".into())
        .spawn(move || {
            let mut compositor = compositor::Compositor::default();
            let result = objc2::rc::autoreleasepool(|_| compositor.warmup());
            *warmup.lock().expect("Metal preview warmup state poisoned") = Some(result.clone());
            if let Err(error) = result {
                let _ = channels.event_tx.send(VideoEvent::Error(error));
                return;
            }
            run_gpu_worker(compositor, project, config, channels);
        })
        .expect("start Metal preview worker");
    (sender, events, startup)
}
