#![cfg(target_arch = "wasm32")]

use ebi_core::code::{Document, Highlight, Language, normalize_highlights};
use ebi_core::{Animation, Fraction, math::to_f64};
use ebi_lang::editing::parse_source;
use ebi_render::{GpuRenderer, Options, Recording, Renderer, Scene, TextureBake, VideoMode, wgpu};
use panko_core::{Time, frame_count, nonnegative_frame_index};
use std::{
    fmt::Display,
    future::poll_fn,
    sync::{Arc, Mutex},
    task::{Poll, Waker},
    time::Duration,
};
use wasm_bindgen::prelude::*;

mod editor;
mod editor_gpu;
mod evaluation;
mod fonts;
mod playback;

use evaluation::Evaluation;

const VIDEO_WAIT_TIMEOUT_MS: f64 = 30_000.0;
const TEXTURE_BAKE_BUDGET: usize = 128;

pub(crate) fn js_err(error: impl Display) -> JsError {
    JsError::new(&error.to_string())
}

pub(crate) fn js_pair(a: &str, b: &str) -> js_sys::Array {
    js_sys::Array::of2(&JsValue::from_str(a), &JsValue::from_str(b))
}

#[wasm_bindgen]
pub fn configure_video_worker(url: String) -> Result<(), JsError> {
    ika::video::configure_worker(url).map_err(js_err)
}

#[wasm_bindgen]
pub fn format_source(source: &str) -> Result<String, JsError> {
    ebi_lang::formatter::format_source(
        "example.ebi",
        source,
        Default::default(),
        ebi_lang::Limits::default().max_parse_steps,
    )
    .map_err(js_err)
}

/// Highlight with the native expression editor or Code parser, returning UTF-8-safe runs.
#[wasm_bindgen]
pub fn highlight_source(source: &str, language: Option<String>) -> Result<js_sys::Array, JsError> {
    let language = language
        .as_deref()
        .map(Language::parse)
        .transpose()
        .map_err(js_err)?
        .unwrap_or(Language::Ebi);
    let highlights = if language == Language::Ebi {
        parse_source(source).1
    } else {
        let document = Document::source_shared("example", source.into(), language)
            .and_then(ebi_data::code::parse)
            .map_err(js_err)?;
        normalize_highlights(&document.highlights, source)
    };
    Ok(highlight_runs(source, &highlights))
}

fn highlight_runs(source: &str, highlights: &[Highlight]) -> js_sys::Array {
    let tokens = js_sys::Array::new();
    let push = |kind: &str, text: &str| {
        if !text.is_empty() {
            tokens.push(&js_pair(kind, text));
        }
    };
    let mut offset = 0;
    for span in highlights {
        push("", &source[offset..span.start]);
        push(
            span.kind.split('.').next().unwrap_or_default(),
            &source[span.start..span.end],
        );
        offset = span.end;
    }
    push("", &source[offset..]);
    tokens
}

pub(crate) struct WebGpuSurface {
    surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
}

impl WebGpuSurface {
    pub(crate) fn create(
        instance: &wgpu::Instance,
        adapter: &wgpu::Adapter,
        canvas: web_sys::HtmlCanvasElement,
    ) -> Result<Self, JsError> {
        let (w, h) = (canvas.width().max(1), canvas.height().max(1));
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| js_err(format_args!("Create Ebi WebGPU canvas: {e}")))?;
        let mut config = surface
            .get_default_config(adapter, w, h)
            .ok_or_else(|| JsError::new("WebGPU cannot present to this canvas"))?;
        config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        Ok(Self { surface, config })
    }

    pub(crate) fn validate(device: &wgpu::Device, width: u32, height: u32) -> Result<(), JsError> {
        let max = device.limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width.max(height) > max {
            return Err(js_err(format_args!(
                "Ebi canvas dimensions must be between 1 and {max} pixels"
            )));
        }
        Ok(())
    }

    pub(crate) fn configure(&self, device: &wgpu::Device) -> Result<(), JsError> {
        Self::validate(device, self.config.width, self.config.height)?;
        self.surface.configure(device, &self.config);
        Ok(())
    }

    pub(crate) fn resize(
        &mut self,
        graphics: &Graphics,
        width: u32,
        height: u32,
    ) -> Result<bool, JsError> {
        graphics.playback.ready()?;
        if (width, height) == (self.config.width, self.config.height) {
            return Ok(false);
        }
        Self::validate(&graphics.device, width, height)?;
        (self.config.width, self.config.height) = (width, height);
        self.surface.configure(&graphics.device, &self.config);
        Ok(true)
    }

    pub(crate) fn present<T>(
        &self,
        graphics: &mut Graphics,
        render: impl FnOnce(&mut GpuRenderer, &wgpu::TextureView) -> Result<T, String>,
    ) -> Result<Option<T>, JsError> {
        graphics.playback.ready()?;
        use wgpu::CurrentSurfaceTexture as SurfaceTex;
        let texture = match self.surface.get_current_texture() {
            SurfaceTex::Success(frame) | SurfaceTex::Suboptimal(frame) => frame,
            SurfaceTex::Outdated => {
                self.surface.configure(&graphics.device, &self.config);
                return Ok(None);
            }
            SurfaceTex::Timeout | SurfaceTex::Occluded => return Ok(None),
            SurfaceTex::Lost => {
                let message = "Ebi WebGPU canvas was lost";
                graphics.playback.fail(message.into(), true);
                return Err(JsError::new(message));
            }
            other => return Err(js_err(format_args!("Acquire Ebi WebGPU canvas: {other:?}"))),
        };
        let view = texture.texture.create_view(&Default::default());
        let output = render(&mut graphics.gpu, &view).map_err(js_err)?;
        graphics.queue.present(texture);
        Ok(Some(output))
    }
}

#[derive(Default)]
struct VideoWake {
    ready: bool,
    waker: Option<Waker>,
}

impl VideoWake {
    fn notify(wake: &Arc<Mutex<Self>>) {
        let waker = {
            let mut state = wake.lock().expect("video wake");
            state.ready = true;
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

#[wasm_bindgen]
pub struct Player {
    surface: WebGpuSurface,
    graphics: Graphics,
    renderer: Renderer,
    video_wake: Arc<Mutex<VideoWake>>,
    scene: Option<Scene>,
    presented: Option<Arc<Recording>>,
}

fn loaded_scene<'a>(scene: &'a Option<Scene>, message: &str) -> Result<&'a Scene, JsError> {
    scene.as_ref().ok_or_else(|| JsError::new(message))
}

#[wasm_bindgen]
impl Player {
    /// Pass false to skip default fonts.
    pub async fn create(
        canvas: web_sys::HtmlCanvasElement,
        load_default_fonts: Option<bool>,
    ) -> Result<Player, JsError> {
        let (adapter, surface, graphics) = Graphics::connect(Some((canvas, true))).await?;
        if load_default_fonts.unwrap_or(true) {
            fonts::load_defaults().await?;
        }
        let mut renderer = Renderer::default();
        *renderer.video_decoder_mut() = ika::video::BrowserDecoder::for_scene();
        let video_wake = Arc::new(Mutex::new(VideoWake::default()));
        let wake_state = video_wake.clone();
        renderer.set_video_waker(Some(Arc::new(move || VideoWake::notify(&wake_state))));
        renderer.set_video_webgpu(
            graphics.device.clone(),
            graphics.queue.clone(),
            adapter.get_info().device_type != wgpu::DeviceType::Cpu,
        );
        Ok(Self {
            surface: surface.expect("player surface"),
            graphics,
            renderer,
            video_wake,
            scene: None,
            presented: None,
        })
    }

    /// Resize the canvas backing buffer while keeping the animation's logical viewport.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), JsError> {
        if self.surface.resize(&self.graphics, width, height)? {
            self.presented = None;
        }
        Ok(())
    }

    /// Preview an already evaluated scene on this player's canvas.
    pub fn show(&mut self, evaluation: &Evaluation) -> Result<f64, JsError> {
        let duration = to_f64(evaluation.animation.duration).map_err(js_err)?;
        self.scene = Some(
            self.renderer
                .prepare(evaluation.animation.clone())
                .map_err(js_err)?,
        );
        Ok(duration)
    }

    /// Prepare first-use material pipelines and initial video samples.
    pub async fn prepare_playback(&mut self, milliseconds: Option<f64>) -> Result<(), JsError> {
        let scene = loaded_scene(&self.scene, "Load an Ebi module before preparing playback")?;
        if self
            .graphics
            .gpu
            .prepare_material_pipelines(scene.animation())
            .map_err(js_err)?
        {
            let queue = self
                .graphics
                .queue
                .as_webgpu()
                .expect("browser WebGPU queue");
            wasm_bindgen_futures::JsFuture::from(queue.on_submitted_work_done())
                .await
                .map_err(|_| JsError::new("Prepare Ebi WebGPU materials"))?;
        }
        let Some(milliseconds) = milliseconds else {
            return self.graphics.playback.ready();
        };
        let time = playback_time(scene.animation(), milliseconds)?;
        let deadline = js_sys::Date::now() + VIDEO_WAIT_TIMEOUT_MS;
        while js_sys::Date::now() < deadline {
            self.graphics.playback.ready()?;
            self.video_wake.lock().expect("video wake").ready = false;
            if self.renderer.prepare_video_start(scene, time) {
                return Ok(());
            }
            wait_for_video_progress(&self.video_wake).await?;
        }
        Err(JsError::new("timed out preparing Ebi video"))
    }

    /// Paint the visible text runs of a read-only inspector onto this canvas.
    pub fn draw_inspector(&mut self, json: &str) -> Result<Vec<u32>, JsError> {
        use ebi_render::inspector::TextRun;

        let runs: Vec<_> = serde_json::from_str::<Vec<(String, [f32; 2], f32, [u8; 4])>>(json)
            .map_err(js_err)?
            .into_iter()
            .map(|(text, position, size, color)| TextRun {
                text,
                position,
                size,
                color,
            })
            .collect();
        self.presented = None;
        let size = [self.surface.config.width, self.surface.config.height];
        Ok(self
            .surface
            .present(&mut self.graphics, |gpu, view| {
                gpu.render_inspector(size, &runs, view)
            })?
            .unwrap_or_default())
    }

    /// Draw a sample, waiting for newly evaluated Texture.draw operations.
    /// Playback can also wait for its first frame before starting the clock.
    pub async fn draw_async(
        &mut self,
        milliseconds: f64,
        playing: Option<bool>,
        wait_for_frame: Option<bool>,
        frame_index: Option<u64>,
    ) -> Result<bool, JsError> {
        let animation = self.animation()?;
        let time = match frame_index {
            Some(frame) => animation.frame_time(frame).map_err(js_err)?,
            None => playback_time(animation, milliseconds)?,
        };
        let playing = playing.unwrap_or(false);
        let wait_for_frame = wait_for_frame.unwrap_or(!playing);
        let mode = if playing {
            VideoMode::Playback
        } else if wait_for_frame {
            VideoMode::Export
        } else {
            VideoMode::Scrub
        };
        if !wait_for_frame {
            return self.draw_with_bakes(time, mode).await;
        }
        let deadline = js_sys::Date::now() + VIDEO_WAIT_TIMEOUT_MS;
        while js_sys::Date::now() < deadline {
            self.video_wake.lock().expect("video wake").ready = false;
            if self.draw_with_bakes(time, mode).await? {
                self.graphics.playback.wait_for_pending(0).await?;
                return Ok(true);
            }
            wait_for_video_progress(&self.video_wake).await?;
        }
        Err(JsError::new("timed out presenting an Ebi frame"))
    }

    #[wasm_bindgen(getter)]
    pub fn indefinite(&self) -> bool {
        self.scene
            .as_ref()
            .is_some_and(|scene| scene.animation().indefinite)
    }

    #[wasm_bindgen(getter)]
    pub fn frame_count(&self) -> Result<u64, JsError> {
        let animation = self.animation()?;
        frame_count(
            Time {
                seconds: animation.duration,
            },
            animation.rate,
        )
        .ok_or_else(|| JsError::new("Playback frame count is out of range"))
    }

    pub fn frame_index(&self, milliseconds: f64) -> Result<u64, JsError> {
        playback_frame_index(self.animation()?, playback_elapsed(milliseconds)?)
    }

    #[wasm_bindgen(getter)]
    pub fn needs_recovery(&self) -> bool {
        self.graphics.playback.needs_recovery()
    }

    #[wasm_bindgen(getter)]
    pub fn video_pending(&self) -> bool {
        self.renderer.video_pending()
    }
}

struct TimeoutGuard {
    window: web_sys::Window,
    id: i32,
    _cb: wasm_bindgen::closure::Closure<dyn FnMut()>,
}

impl Drop for TimeoutGuard {
    fn drop(&mut self) {
        self.window.clear_timeout_with_handle(self.id);
    }
}

async fn wait_for_video_progress(wake: &Arc<Mutex<VideoWake>>) -> Result<(), JsError> {
    let wake_timeout = wake.clone();
    let Some(_timer) = web_sys::window().and_then(|window| {
        let cb = wasm_bindgen::closure::Closure::once(move || VideoWake::notify(&wake_timeout));
        window
            .set_timeout_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), 16)
            .ok()
            .map(|id| TimeoutGuard {
                window,
                id,
                _cb: cb,
            })
    }) else {
        return Ok(());
    };
    poll_fn(|cx| {
        let mut state = wake.lock().expect("video wake");
        if state.ready {
            state.ready = false;
            Poll::Ready(())
        } else {
            state.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    })
    .await;
    Ok(())
}

impl Player {
    fn animation(&self) -> Result<&Animation, JsError> {
        Ok(loaded_scene(&self.scene, "Load an Ebi module before drawing")?.animation())
    }

    async fn draw_with_bakes(&mut self, time: Fraction, mode: VideoMode) -> Result<bool, JsError> {
        for _ in 0..TEXTURE_BAKE_BUDGET {
            let (result, bake) = TextureBake::capture(|| self.record_frame(time, mode));
            if let Some(bake) = bake.filter(|_| result.is_err()) {
                self.graphics.bake(bake).await?;
                continue;
            }
            let Some(recording) = result? else {
                return Ok(false);
            };
            if self
                .presented
                .as_ref()
                .is_some_and(|p| Arc::ptr_eq(p, &recording))
            {
                return Ok(true);
            }
            self.graphics
                .playback
                .wait_for_slot(mode == VideoMode::Playback)
                .await?;
            self.presented = None;
            if self
                .surface
                .present(&mut self.graphics, |gpu, view| gpu.render(&recording, view))?
                .is_none()
            {
                return Ok(false);
            }
            self.graphics.playback.presented(&self.graphics.queue);
            self.presented = Some(recording);
            return Ok(true);
        }
        Err(JsError::new("Ebi frame exceeded its texture bake budget"))
    }

    fn record_frame(
        &mut self,
        time: Fraction,
        mode: VideoMode,
    ) -> Result<Option<Arc<Recording>>, JsError> {
        self.graphics.playback.ready()?;
        let scene = loaded_scene(&self.scene, "Load an Ebi module before drawing")?;
        let options = Options {
            width: self.surface.config.width,
            height: self.surface.config.height,
            ..Options::for_animation(scene.animation())
        };
        let recording = self
            .renderer
            .record_gpu_video(scene, time, &options, mode)
            .map_err(js_err)?;
        // Keep the last complete composition while a visible video is starting.
        let waiting = if mode == VideoMode::Export {
            self.renderer.video_pending()
        } else {
            self.renderer.video_missing_frame()
        };
        Ok((!waiting).then_some(recording))
    }
}

fn playback_elapsed(milliseconds: f64) -> Result<Time, JsError> {
    if !milliseconds.is_finite() || milliseconds < 0. {
        return Err(JsError::new("Playback time must be nonnegative and finite"));
    }
    Duration::try_from_secs_f64(milliseconds / 1_000.)
        .map(Time::from_duration)
        .map_err(|_| JsError::new("Playback time is out of range"))
}

fn playback_frame_index(animation: &Animation, elapsed: Time) -> Result<u64, JsError> {
    nonnegative_frame_index(elapsed, animation.rate)
        .ok_or_else(|| JsError::new("Playback frame index is out of range"))
}

fn playback_time(animation: &Animation, milliseconds: f64) -> Result<Fraction, JsError> {
    let elapsed = playback_elapsed(milliseconds)?;
    if !animation.indefinite && elapsed.seconds >= animation.duration {
        return Ok(animation.duration);
    }
    animation
        .frame_time(playback_frame_index(animation, elapsed)?)
        .map_err(js_err)
}

pub(crate) struct Graphics {
    device: wgpu::Device,
    queue: wgpu::Queue,
    gpu: GpuRenderer,
    texture_gpu: Option<GpuRenderer>,
    playback: playback::Playback,
    instance: wgpu::Instance,
}

impl Drop for Graphics {
    fn drop(&mut self) {
        self.device.destroy();
    }
}

impl Graphics {
    pub(crate) async fn connect(
        canvas: Option<(web_sys::HtmlCanvasElement, bool)>,
    ) -> Result<(wgpu::Adapter, Option<WebGpuSurface>, Self), JsError> {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::BROWSER_WEBGPU;
        let instance = wgpu::Instance::new(descriptor);
        let adapter = instance
            .request_adapter(&Default::default())
            .await
            .map_err(|_| {
                JsError::new(
                    "This browser could not access a WebGPU adapter. Check hardware acceleration or use a browser with working WebGPU support.",
                )
            })?;
        let (surface, raw_size) = match canvas {
            Some((canvas, configure)) => {
                let size = configure.then(|| (canvas.width(), canvas.height()));
                (
                    Some(WebGpuSurface::create(&instance, &adapter, canvas)?),
                    size,
                )
            }
            None => (None, None),
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("Ebi web device"),
                ..Default::default()
            })
            .await
            .map_err(|e| js_err(format_args!("Create Ebi WebGPU device: {e}")))?;
        if let Some((w, h)) = raw_size {
            WebGpuSurface::validate(&device, w, h)?;
        }
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        if let (Some(surface), Some(_)) = (&surface, raw_size) {
            surface.configure(&device)?;
        }
        let format = surface
            .as_ref()
            .map_or(wgpu::TextureFormat::Rgba8Unorm, |s| s.config.format);
        let graphics = Self {
            playback: playback::Playback::new(&device),
            gpu: GpuRenderer::new(device.clone(), queue.clone(), format),
            device,
            queue,
            texture_gpu: None,
            instance,
        };
        if let Some(error) = validation.pop().await {
            return Err(js_err(format_args!(
                "Configure Ebi WebGPU renderer: {error}"
            )));
        }
        Ok((adapter, surface, graphics))
    }

    async fn headless() -> Result<Self, JsError> {
        Ok(Self::connect(None).await?.2)
    }

    async fn bake(&mut self, bake: TextureBake) -> Result<(), JsError> {
        bake.run(
            &self.device,
            &self.queue,
            &mut self.gpu,
            &mut self.texture_gpu,
        )
        .await
        .map_err(js_err)
    }
}
