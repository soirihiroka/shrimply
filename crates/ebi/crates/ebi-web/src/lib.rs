#![cfg(target_arch = "wasm32")]

use ebi_core::code::{Document, Highlight, Language, normalize_highlights};
use ebi_core::{Animation, Fraction, Geometry, Viewport, math::to_f64};
use ebi_lang::editing::parse_source;
use ebi_render::{GpuRenderer, Options, Renderer, Scene, TextureBake, wgpu};
use ebi_runtime::SourceRuntime;
use shrimply_math_core::{Time, nonnegative_frame_index};
use std::time::Duration;
use wasm_bindgen::prelude::*;
mod editor;
mod fonts;
mod voxels;
use voxels::Voxels;

/// Highlight with the native expression editor or CodeView parser, returning UTF-8-safe runs.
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

enum SceneKind {
    Flat(Scene),
    Voxel(Animation),
}

impl SceneKind {
    fn animation(&self) -> &Animation {
        match self {
            Self::Flat(scene) => scene.animation(),
            Self::Voxel(animation) => animation,
        }
    }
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
    device: &wgpu::Device,
    configuration: &wgpu::SurfaceConfiguration,
) -> Result<Option<wgpu::SurfaceTexture>, JsError> {
    match surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(frame)
        | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => Ok(Some(frame)),
        wgpu::CurrentSurfaceTexture::Outdated => {
            surface.configure(device, configuration);
            Ok(None)
        }
        wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => Ok(None),
        other => Err(JsError::new(&format!(
            "Acquire Ebi WebGPU canvas: {other:?}"
        ))),
    }
}

#[wasm_bindgen]
pub struct Player {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    configuration: wgpu::SurfaceConfiguration,
    gpu: GpuRenderer,
    texture_gpu: Option<GpuRenderer>,
    sources: fonts::WebSources,
    engine: SourceRuntime,
    renderer: Renderer,
    scene: Option<SceneKind>,
    voxels: Option<Voxels>,
    _instance: wgpu::Instance,
}

#[wasm_bindgen]
impl Player {
    /// Pass false to skip default fonts, or supply a custom frame rate for the viewport.
    pub async fn create(
        canvas: web_sys::HtmlCanvasElement,
        load_default_fonts: Option<bool>,
        frame_rate: Option<u32>,
    ) -> Result<Player, JsError> {
        if load_default_fonts.unwrap_or(true) {
            fonts::load_defaults().await?;
        }
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::BROWSER_WEBGPU;
        let instance = wgpu::Instance::new(descriptor);
        let (width, height) = (canvas.width(), canvas.height());
        if width == 0 || height == 0 {
            return Err(JsError::new("Ebi canvas dimensions must be positive"));
        }
        let mut viewport = Viewport {
            width,
            height,
            ..Default::default()
        };
        if let Some(rate) = frame_rate {
            viewport.rate = Fraction::from(rate);
        }
        viewport.validate().map_err(|error| JsError::new(&error))?;
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|error| JsError::new(&format!("Create Ebi WebGPU canvas: {error}")))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|error| JsError::new(&format!("Request Ebi WebGPU adapter: {error}")))?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("Ebi web device"),
                ..Default::default()
            })
            .await
            .map_err(|error| JsError::new(&format!("Create Ebi WebGPU device: {error}")))?;
        validate_surface_size(&device, width, height)?;
        let mut configuration = surface
            .get_default_config(&adapter, width, height)
            .ok_or_else(|| JsError::new("WebGPU cannot present to this canvas"))?;
        configuration.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        surface.configure(&device, &configuration);
        let gpu = GpuRenderer::new(device.clone(), queue.clone(), configuration.format);
        if let Some(error) = validation.pop().await {
            return Err(JsError::new(&format!(
                "Configure Ebi WebGPU renderer: {error}"
            )));
        }
        ebi_render::install_texture_drawing();
        Ok(Self {
            surface,
            device,
            queue,
            configuration,
            gpu,
            texture_gpu: None,
            sources: fonts::WebSources::default(),
            engine: SourceRuntime::new(viewport),
            renderer: Renderer::default(),
            scene: None,
            voxels: None,
            _instance: instance,
        })
    }

    /// Resize the canvas backing buffer while keeping the animation's logical viewport.
    /// Returns false when a voxel frame is still in flight and the caller should retry.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<bool, JsError> {
        if (width, height) == (self.configuration.width, self.configuration.height) {
            return Ok(true);
        }
        if self.voxels.as_ref().is_some_and(Voxels::busy) {
            return Ok(false);
        }
        validate_surface_size(&self.device, width, height)?;
        self.configuration.width = width;
        self.configuration.height = height;
        self.surface.configure(&self.device, &self.configuration);
        if let Some(voxels) = &mut self.voxels {
            voxels.resize([width, height]);
        }
        Ok(true)
    }

    /// Supply files by the paths used within an Ebi project.
    pub fn set_source(&mut self, path: String, bytes: Vec<u8>) {
        self.sources.local.files.insert(path, bytes);
    }

    /// Prepare the main module and return its duration in seconds.
    pub fn load(&mut self, path: &str) -> Result<f64, JsValue> {
        self.sources.take_missing();
        let prepared = self
            .engine
            .prepare(path, &self.sources, &Default::default())
            .map_err(|diagnostic| {
                let error: JsValue = JsError::new(&diagnostic.to_string()).into();
                if diagnostic.source == path
                    && let Some(bytes) = self.sources.local.files.get(path)
                    && let Ok(source) = std::str::from_utf8(bytes)
                    && let (Some(start), Some(end)) = (
                        source.get(..diagnostic.span.start),
                        source.get(..diagnostic.span.end),
                    )
                {
                    let range = js_sys::Array::of2(
                        &JsValue::from_f64(start.encode_utf16().count() as f64),
                        &JsValue::from_f64(end.encode_utf16().count() as f64),
                    );
                    let _ = js_sys::Reflect::set(&error, &JsValue::from_str("range"), &range);
                }
                error
            })?;
        let duration = to_f64(prepared.animation.duration).map_err(|error| JsError::new(&error))?;
        let animation = prepared.animation;
        let voxel_layers = animation
            .layers
            .iter()
            .filter(|layer| matches!(layer.element.geometry.as_ref(), Geometry::Voxel(_)))
            .count();
        self.scene = Some(if voxel_layers == 0 {
            SceneKind::Flat(
                self.renderer
                    .prepare(animation)
                    .map_err(|error| JsError::new(&error))?,
            )
        } else {
            let id = &animation.layers[0].element.id;
            if voxel_layers != animation.layers.len()
                || animation.layers.iter().any(|layer| &layer.element.id != id)
            {
                return Err(
                    JsError::new("A voxel animation requires one independent VoxelScene").into(),
                );
            }
            if self.voxels.is_none() {
                self.voxels = Some(
                    Voxels::new(&self.device, &self.queue, &self.configuration)
                        .map_err(|error| JsError::new(&error))?,
                );
            }
            SceneKind::Voxel(animation)
        });
        Ok(duration)
    }

    /// Resolve remote assets, Google Fonts, and GPU texture bakes while preparing the module.
    pub async fn load_with_fonts(&mut self, path: &str) -> Result<f64, JsValue> {
        let mut requested = std::collections::BTreeSet::new();
        let mut budget = ebi_data::Limits::default().max_bytes;
        for _ in 0..128 {
            let (result, bake) = TextureBake::capture(|| self.load(path));
            let missing = self.sources.take_missing();
            if result.is_ok() || missing.is_empty() && bake.is_none() {
                return result;
            }
            if let Some(bake) = bake {
                bake.run(&self.device, &self.queue, &mut self.texture_gpu)
                    .await
                    .map_err(|error| JsError::new(&error))?;
            }
            for url in missing {
                if requested.len() >= fonts::RESOURCE_CACHE_ENTRIES
                    || !requested.insert(url.clone())
                {
                    return Err(
                        JsError::new("Ebi resources exceed the browser download budget").into(),
                    );
                }
                budget = budget.saturating_sub(self.sources.fetch(url, budget).await?);
            }
        }
        Err(JsError::new("Ebi preparation exceeded its asynchronous resource budget").into())
    }

    /// Draw a sample, waiting for any newly evaluated Texture.draw operations.
    pub async fn draw_async(&mut self, milliseconds: f64) -> Result<(), JsError> {
        for _ in 0..128 {
            let (result, bake) = TextureBake::capture(|| self.draw(milliseconds));
            let Some(bake) = bake.filter(|_| result.is_err()) else {
                return result;
            };
            bake.run(&self.device, &self.queue, &mut self.texture_gpu)
                .await
                .map_err(|error| JsError::new(&error))?;
        }
        Err(JsError::new("Ebi frame exceeded its texture bake budget"))
    }

    #[wasm_bindgen(getter)]
    pub fn indefinite(&self) -> bool {
        self.scene
            .as_ref()
            .is_some_and(|scene| scene.animation().indefinite)
    }

    /// Evaluate and present one sample at an elapsed browser-clock time.
    pub fn draw(&mut self, milliseconds: f64) -> Result<(), JsError> {
        if !milliseconds.is_finite() || milliseconds < 0. {
            return Err(JsError::new("Playback time must be nonnegative and finite"));
        }
        let scene = self
            .scene
            .as_ref()
            .ok_or_else(|| JsError::new("Load an Ebi module before drawing"))?;
        let animation = scene.animation();
        let elapsed = Duration::try_from_secs_f64(milliseconds / 1_000.)
            .map_err(|_| JsError::new("Playback time is out of range"))?;
        let elapsed = Time::from_duration(elapsed);
        let time = if !animation.indefinite && elapsed.seconds >= animation.duration {
            animation.duration
        } else {
            let frame = nonnegative_frame_index(elapsed, animation.rate)
                .ok_or_else(|| JsError::new("Playback frame index is out of range"))?;
            animation
                .frame_time(frame)
                .map_err(|error| JsError::new(&error))?
        };
        if matches!(scene, SceneKind::Voxel(_)) && self.voxels.as_ref().is_some_and(Voxels::busy) {
            return Ok(());
        }
        let recording = match scene {
            SceneKind::Flat(scene) => {
                let options = Options {
                    width: self.configuration.width,
                    height: self.configuration.height,
                    ..Options::for_animation(scene.animation())
                };
                Some(
                    self.renderer
                        .record(scene, time, &options)
                        .map_err(|error| JsError::new(&error))?,
                )
            }
            SceneKind::Voxel(_) => None,
        };
        let Some(texture) = acquire_frame(&self.surface, &self.device, &self.configuration)? else {
            return Ok(());
        };
        let view = texture.texture.create_view(&Default::default());
        if let Some(recording) = recording {
            self.gpu
                .render(&recording, &view)
                .map_err(|error| JsError::new(&error))?;
        } else if let SceneKind::Voxel(animation) = scene {
            self.voxels
                .as_mut()
                .expect("voxel renderer")
                .draw(animation, time, &view)
                .map_err(|error| JsError::new(&error))?;
        }
        self.queue.present(texture);
        Ok(())
    }
}
