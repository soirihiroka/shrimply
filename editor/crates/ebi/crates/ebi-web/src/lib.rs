#![cfg(target_arch = "wasm32")]

use ebi_core::code::{Document, Highlight, Language, normalize_highlights};
use ebi_core::{Animation, Fraction, math::to_f64};
use ebi_lang::editing::parse_source;
use ebi_render::{GpuRenderer, Options, Recording, Renderer, Scene, TextureBake, VideoMode, wgpu};
use panko_core::{Time, frame_count, nonnegative_frame_index};
use std::{sync::Arc, time::Duration};
use wasm_bindgen::prelude::*;
mod editor;
mod editor_gpu;
mod evaluation;
mod fonts;
mod playback;

use evaluation::{Evaluation, Evaluator};

#[wasm_bindgen]
pub fn configure_video_worker(url: String) -> Result<(), JsError> {
    ika::video::configure_worker(url).map_err(|error| JsError::new(&error))
}

#[wasm_bindgen]
pub fn format_source(source: &str) -> Result<String, JsError> {
    ebi_lang::formatter::format_source(
        "example.ebi",
        source,
        Default::default(),
        ebi_lang::Limits::default().max_parse_steps,
    )
    .map_err(|error| JsError::new(&error.to_string()))
}

/// Highlight with the native expression editor or Code parser, returning UTF-8-safe runs.
#[wasm_bindgen]
pub fn highlight_source(source: &str, language: Option<String>) -> Result<js_sys::Array, JsError> {
    let language = language
        .as_deref()
        .map(Language::parse)
        .transpose()
        .map_err(|error| JsError::new(&error))?
        .unwrap_or(Language::Ebi);
    let highlights = if language == Language::Ebi {
        parse_source(source).1
    } else {
        let document = Document::source_shared("example", source.into(), language)
            .and_then(ebi_data::code::parse)
            .map_err(|error| JsError::new(&error))?;
        normalize_highlights(&document.highlights, source)
    };
    Ok(highlight_runs(source, &highlights))
}

fn highlight_runs(source: &str, highlights: &[Highlight]) -> js_sys::Array {
    let tokens = js_sys::Array::new();
    let push = |kind: &str, text: &str| {
        if !text.is_empty() {
            tokens.push(&js_sys::Array::of2(
                &JsValue::from_str(kind),
                &JsValue::from_str(text),
            ));
        }
    };
    let mut offset = 0;
    for span in highlights {
        push("", &source[offset..span.start]);
        let kind = span.kind.split('.').next().unwrap_or_default();
        push(kind, &source[span.start..span.end]);
        offset = span.end;
    }
    push("", &source[offset..]);
    tokens
}

fn validate_surface_size(device: &wgpu::Device, width: u32, height: u32) -> Result<(), JsError> {
    let maximum = device.limits().max_texture_dimension_2d;
    if width == 0 || height == 0 || width.max(height) > maximum {
        return Err(JsError::new(&format!(
            "Ebi canvas dimensions must be between 1 and {maximum} pixels"
        )));
    }
    Ok(())
}

fn acquire_frame(
    surface: &wgpu::Surface<'_>,
    graphics: &Graphics,
    configuration: &wgpu::SurfaceConfiguration,
) -> Result<Option<wgpu::SurfaceTexture>, JsError> {
    graphics.playback.ready()?;
    match surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(frame)
        | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => Ok(Some(frame)),
        wgpu::CurrentSurfaceTexture::Outdated => {
            surface.configure(&graphics.device, configuration);
            Ok(None)
        }
        wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => Ok(None),
        wgpu::CurrentSurfaceTexture::Lost => {
            let message = "Ebi WebGPU canvas was lost";
            graphics.playback.fail(message.into(), true);
            Err(JsError::new(message))
        }
        other => Err(JsError::new(&format!(
            "Acquire Ebi WebGPU canvas: {other:?}"
        ))),
    }
}

fn browser_surface(
    instance: &wgpu::Instance,
    adapter: &wgpu::Adapter,
    canvas: web_sys::HtmlCanvasElement,
) -> Result<(wgpu::Surface<'static>, wgpu::SurfaceConfiguration), JsError> {
    let (width, height) = (canvas.width().max(1), canvas.height().max(1));
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
        .map_err(|error| JsError::new(&format!("Create Ebi WebGPU canvas: {error}")))?;
    let mut configuration = surface
        .get_default_config(adapter, width, height)
        .ok_or_else(|| JsError::new("WebGPU cannot present to this canvas"))?;
    configuration.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
    Ok((surface, configuration))
}

#[wasm_bindgen]
pub struct Player {
    surface: wgpu::Surface<'static>,
    graphics: Graphics,
    configuration: wgpu::SurfaceConfiguration,
    evaluator: Evaluator,
    renderer: Renderer,
    scene: Option<Scene>,
    presented: Option<Arc<Recording>>,
}

#[wasm_bindgen]
impl Player {
    /// Pass false to skip default fonts, or supply a custom frame rate for the viewport.
    pub async fn create(
        canvas: web_sys::HtmlCanvasElement,
        load_default_fonts: Option<bool>,
        frame_rate: Option<u32>,
    ) -> Result<Player, JsError> {
        let instance = browser_instance();
        let adapter = request_adapter(&instance).await?;
        if load_default_fonts.unwrap_or(true) {
            fonts::load_defaults().await?;
        }
        let (width, height) = (canvas.width(), canvas.height());
        let (surface, configuration) = browser_surface(&instance, &adapter, canvas)?;
        let (device, queue) = request_device(&adapter).await?;
        let evaluator = Evaluator::for_viewport(width, height, frame_rate, false)?;
        validate_surface_size(&device, width, height)?;
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        surface.configure(&device, &configuration);
        let mut renderer = Renderer::default();
        let enable_prores = adapter.get_info().device_type != wgpu::DeviceType::Cpu;
        renderer.set_video_webgpu(device.clone(), queue.clone(), enable_prores);
        let graphics = Graphics::new(instance, device.clone(), queue, configuration.format);
        if let Some(error) = validation.pop().await {
            return Err(JsError::new(&format!(
                "Configure Ebi WebGPU renderer: {error}"
            )));
        }
        Ok(Self {
            surface,
            graphics,
            configuration,
            evaluator,
            renderer,
            scene: None,
            presented: None,
        })
    }

    /// Resize the canvas backing buffer while keeping the animation's logical viewport.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), JsError> {
        self.graphics.playback.ready()?;
        if (width, height) == (self.configuration.width, self.configuration.height) {
            return Ok(());
        }
        validate_surface_size(&self.graphics.device, width, height)?;
        self.configuration.width = width;
        self.configuration.height = height;
        self.presented = None;
        self.surface
            .configure(&self.graphics.device, &self.configuration);
        Ok(())
    }

    /// Supply files by the paths used within an Ebi project.
    pub fn set_source(&mut self, path: String, bytes: Vec<u8>) {
        self.evaluator.set_source(path, bytes);
    }

    pub fn set_video_source(&mut self, path: String, source: web_sys::Blob) {
        self.evaluator.set_video_source(path, source);
    }

    /// Prepare the main module and return its duration in seconds.
    pub fn load(&mut self, path: &str) -> Result<f64, JsValue> {
        let prepared = self
            .evaluator
            .prepare(path, &Default::default())
            .map_err(|diagnostic| self.evaluator.diagnostic(path, diagnostic))?;
        self.show_animation(prepared.animation).map_err(Into::into)
    }

    /// Resolve remote assets, Google Fonts, and GPU texture bakes while preparing the module.
    pub async fn load_with_fonts(&mut self, path: &str) -> Result<f64, JsValue> {
        let prepared = self
            .evaluator
            .prepare_async(path, &Default::default(), Some(&mut self.graphics))
            .await?;
        self.show_animation(prepared.animation).map_err(Into::into)
    }

    /// Preview an already evaluated scene on this player's canvas.
    pub fn show(&mut self, evaluation: &Evaluation) -> Result<f64, JsError> {
        self.show_animation(evaluation.animation.clone())
    }

    /// Prepare first-use material pipelines and initial video samples.
    pub async fn prepare_playback(&mut self, milliseconds: Option<f64>) -> Result<(), JsError> {
        let scene = self
            .scene
            .as_ref()
            .ok_or_else(|| JsError::new("Load an Ebi module before preparing playback"))?;
        if self
            .graphics
            .gpu
            .prepare_material_pipelines(scene.animation())
            .map_err(|error| JsError::new(&error))?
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
        for _ in 0..1800 {
            self.graphics.playback.ready()?;
            if self.renderer.prepare_video_start(scene, time) {
                return Ok(());
            }
            wait_for_video_progress().await?;
        }
        Err(JsError::new("timed out preparing Ebi video"))
    }

    /// Paint the visible text runs of a read-only inspector onto this canvas.
    pub fn draw_inspector(&mut self, json: &str) -> Result<Vec<u32>, JsError> {
        use ebi_render::inspector::TextRun;

        let runs: Vec<(String, [f32; 2], f32, [u8; 4])> =
            serde_json::from_str(json).map_err(|error| JsError::new(&error.to_string()))?;
        let runs: Vec<_> = runs
            .into_iter()
            .map(|(text, position, size, color)| TextRun {
                text,
                position,
                size,
                color,
            })
            .collect();
        self.presented = None;
        let Some(texture) = acquire_frame(&self.surface, &self.graphics, &self.configuration)?
        else {
            return Ok(Vec::new());
        };
        let view = texture.texture.create_view(&Default::default());
        let size = [self.configuration.width, self.configuration.height];
        let painted = self
            .graphics
            .gpu
            .render_inspector(size, &runs, &view)
            .map_err(|error| JsError::new(&error))?;
        self.graphics.queue.present(texture);
        Ok(painted)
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
        let time = if let Some(frame) = frame_index {
            animation
                .frame_time(frame)
                .map_err(|error| JsError::new(&error))?
        } else {
            playback_time(animation, milliseconds)?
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
        if wait_for_frame {
            self.draw_until_presented(time, mode).await?;
            self.graphics.playback.wait_for_pending(0).await?;
            Ok(true)
        } else {
            self.draw_with_bakes(time, mode).await
        }
    }

    pub async fn draw_exact_async(&mut self, milliseconds: f64) -> Result<(), JsError> {
        let time = playback_time(self.animation()?, milliseconds)?;
        self.draw_until_presented(time, VideoMode::Export).await
    }

    async fn draw_until_presented(
        &mut self,
        time: Fraction,
        mode: VideoMode,
    ) -> Result<(), JsError> {
        for _ in 0..1800 {
            if self.draw_with_bakes(time, mode).await? {
                return Ok(());
            }
            wait_for_video_progress().await?;
        }
        Err(JsError::new("timed out presenting an Ebi frame"))
    }

    async fn draw_with_bakes(&mut self, time: Fraction, mode: VideoMode) -> Result<bool, JsError> {
        for _ in 0..128 {
            let (result, bake) = TextureBake::capture(|| self.record_frame(time, mode));
            if let Some(bake) = bake.filter(|_| result.is_err()) {
                self.graphics.bake(bake).await?;
                continue;
            }
            let Some(recording) = result? else {
                return Ok(false);
            };
            if self.already_presented(&recording) {
                return Ok(true);
            }
            self.graphics
                .playback
                .wait_for_slot(mode == VideoMode::Playback)
                .await?;
            return self.present_frame(recording);
        }
        Err(JsError::new("Ebi frame exceeded its texture bake budget"))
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

    /// Preview a sample, reusing decoded frames while new video content arrives.
    pub fn draw(&mut self, milliseconds: f64) -> Result<(), JsError> {
        let time = playback_time(self.animation()?, milliseconds)?;
        if let Some(recording) = self.record_frame(time, VideoMode::Scrub)?
            && !self.already_presented(&recording)
        {
            self.present_frame(recording)?;
        }
        Ok(())
    }
}

async fn wait_for_video_progress() -> Result<(), JsError> {
    let wait = js_sys::Promise::new(&mut |accept, _| {
        if let Some(window) = web_sys::window()
            && window
                .set_timeout_with_callback_and_timeout_and_arguments_0(&accept, 16)
                .is_ok()
        {
            return;
        }
        let _ = accept.call0(&JsValue::UNDEFINED);
    });
    wasm_bindgen_futures::JsFuture::from(wait)
        .await
        .map_err(|_| JsError::new("video frame wait failed"))?;
    Ok(())
}

impl Player {
    fn animation(&self) -> Result<&Animation, JsError> {
        self.scene
            .as_ref()
            .map(Scene::animation)
            .ok_or_else(|| JsError::new("Load an Ebi module before drawing"))
    }

    fn record_frame(
        &mut self,
        time: Fraction,
        mode: VideoMode,
    ) -> Result<Option<Arc<Recording>>, JsError> {
        self.graphics.playback.ready()?;
        let scene = self
            .scene
            .as_ref()
            .ok_or_else(|| JsError::new("Load an Ebi module before drawing"))?;
        let animation = scene.animation();
        let options = Options {
            width: self.configuration.width,
            height: self.configuration.height,
            ..Options::for_animation(animation)
        };
        let recording = self
            .renderer
            .record_gpu_video(scene, time, &options, mode)
            .map_err(|error| JsError::new(&error))?;
        // Keep the last complete composition while a visible video is starting.
        let waiting_for_video = if mode == VideoMode::Export {
            self.renderer.video_pending()
        } else {
            self.renderer.video_missing_frame()
        };
        Ok((!waiting_for_video).then_some(recording))
    }

    fn already_presented(&self, recording: &Arc<Recording>) -> bool {
        self.presented
            .as_ref()
            .is_some_and(|previous| Arc::ptr_eq(previous, recording))
    }

    fn present_frame(&mut self, recording: Arc<Recording>) -> Result<bool, JsError> {
        self.presented = None;
        let Some(texture) = acquire_frame(&self.surface, &self.graphics, &self.configuration)?
        else {
            return Ok(false);
        };
        let view = texture.texture.create_view(&Default::default());
        self.graphics
            .gpu
            .render(&recording, &view)
            .map_err(|error| JsError::new(&error))?;
        self.graphics.queue.present(texture);
        self.graphics.playback.presented(&self.graphics.queue);
        self.presented = Some(recording);
        Ok(true)
    }

    fn show_animation(&mut self, animation: Animation) -> Result<f64, JsError> {
        let duration = to_f64(animation.duration).map_err(|error| JsError::new(&error))?;
        self.scene = Some(
            self.renderer
                .prepare(animation)
                .map_err(|error| JsError::new(&error))?,
        );
        Ok(duration)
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
        .map_err(|error| JsError::new(&error))
}

fn browser_instance() -> wgpu::Instance {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::BROWSER_WEBGPU;
    wgpu::Instance::new(descriptor)
}

async fn request_adapter(instance: &wgpu::Instance) -> Result<wgpu::Adapter, JsError> {
    instance
        .request_adapter(&Default::default())
        .await
        .map_err(|_| {
            JsError::new(
                "This browser could not access a WebGPU adapter. Check hardware acceleration or use a browser with working WebGPU support.",
            )
        })
}

async fn request_device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue), JsError> {
    adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("Ebi web device"),
            ..Default::default()
        })
        .await
        .map_err(|error| JsError::new(&format!("Create Ebi WebGPU device: {error}")))
}

struct Graphics {
    device: wgpu::Device,
    queue: wgpu::Queue,
    gpu: GpuRenderer,
    texture_gpu: Option<GpuRenderer>,
    playback: playback::Playback,
    _instance: wgpu::Instance,
}

impl Drop for Graphics {
    fn drop(&mut self) {
        self.device.destroy();
    }
}

impl Graphics {
    fn new(
        instance: wgpu::Instance,
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Self {
        Self {
            playback: playback::Playback::new(&device),
            gpu: GpuRenderer::new(device.clone(), queue.clone(), format),
            device,
            queue,
            texture_gpu: None,
            _instance: instance,
        }
    }

    async fn headless() -> Result<Self, JsError> {
        let instance = browser_instance();
        let adapter = request_adapter(&instance).await?;
        let (device, queue) = request_device(&adapter).await?;
        Ok(Self::new(
            instance,
            device,
            queue,
            wgpu::TextureFormat::Rgba8Unorm,
        ))
    }

    async fn bake(&mut self, bake: TextureBake) -> Result<(), JsError> {
        bake.run(
            &self.device,
            &self.queue,
            &mut self.gpu,
            &mut self.texture_gpu,
        )
        .await
        .map_err(|error| JsError::new(&error))
    }
}
