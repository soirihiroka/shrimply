#![recursion_limit = "256"]
#![cfg(any(target_os = "linux", windows, target_os = "android"))]

use ika_video_render as gpu;
#[path = "../../preview-render-core/src/gpu_alpha_mask.rs"]
mod alpha_mask;
pub mod analysis;
mod ebi;
#[path = "../../preview-render-core/src/gpu_effects.rs"]
mod effects;
#[path = "../../preview-render-core/src/gpu_layered_image.rs"]
mod layered_image;
#[cfg(any(target_os = "linux", windows))]
mod manim;
pub mod modifier_cache;
mod morph;
mod sam2;
#[path = "../../preview-render-core/src/gpu_sources.rs"]
mod sources;
pub mod worker;
pub use sam2::Sam2ProxyFrameSource;

use gpu::{Buffer, ImportedFrame, Renderer, Submission};
use panko_core::Time;
use shrimply_preview_render_core::{FramePlan, Layer, Scene, ScopeSource, Source};
use shrimply_project_document::project::Project;
use shrimply_render_core::Nv12LayerParams;
use shrimply_visual_core::generated::CanvasExtent;
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

type ExternalMasks = Vec<(
    shrimply_visual_core::raster_modifiers::ExternalDependency,
    Buffer,
)>;

pub struct Rendered {
    pub ebi_sources: Arc<shrimply_visual_core::ebi::inspection::FrameSources>,
    pub buffer: Buffer,
    scope: Option<worker::ScopeFrame>,
    pub width: u32,
    pub height: u32,
    pub scaled_preview: bool,
    pub audio_analysis: shrimply_preview_render_core::FrameAudioAnalysis,
    pub loading: bool,
    contains_live_input: bool,
    pub accuracy: shrimply_preview_render_core::CompositeAccuracy,
    _submissions: Vec<Submission>,
    video_producer: Option<Rc<ImportedFrame>>,
}

impl Rendered {
    pub fn wait(&self) -> Result<(), String> {
        self.end_submission().map_or(Ok(()), Submission::wait)
    }

    fn end_submission(&self) -> Option<&Submission> {
        self._submissions.last().or_else(|| {
            self.video_producer
                .as_ref()
                .map(|source| &source.submission)
        })
    }
}

pub struct PreviewFrame {
    pub rendered: Rendered,
}

impl PreviewFrame {
    pub fn completed(&self) -> Result<bool, String> {
        self.rendered
            .end_submission()
            .map_or(Ok(true), Submission::completed)
    }
}

pub struct Compositor {
    scene: Scene,
    morphs: HashMap<shrimply_preview_render_core::MorphCacheKey, morph::Cached>,
    used_morphs: HashSet<shrimply_preview_render_core::MorphCacheKey>,
    pub renderer: Renderer,
    sources: sources::Sources,
    #[cfg(target_os = "android")]
    live_native: Option<(u64, Buffer, bool)>,
    #[cfg(target_os = "android")]
    used_live_native: bool,
    layered_sources: layered_image::SourceCache,
    used_layered_sources: HashSet<String>,
    sam2_proxy: Option<Buffer>,
    sam2_target: Option<shrimply_visual_core::sam2::analysis::AnalysisTarget>,
    ebi_gpu: Option<ebi::Output>,
    #[cfg(any(target_os = "linux", windows))]
    manim: Option<shrimply_manim_wgpu::vulkan::Renderer>,
    #[cfg(any(target_os = "linux", windows))]
    manim_slots: HashMap<uuid::Uuid, manim::Slot>,
    #[cfg(any(target_os = "linux", windows))]
    used_manim: HashSet<uuid::Uuid>,
    #[cfg(any(target_os = "linux", windows))]
    next_manim_slot: usize,
    manim_updates: Vec<shrimply_manim_state::Update>,
}

impl Compositor {
    pub fn new() -> Result<Self, String> {
        let renderer = Renderer::new()?;
        Ok(Self {
            scene: ebi::scene(),
            morphs: HashMap::new(),
            used_morphs: HashSet::new(),
            renderer,
            sources: sources::Sources::default(),
            #[cfg(target_os = "android")]
            live_native: None,
            #[cfg(target_os = "android")]
            used_live_native: false,
            layered_sources: HashMap::new(),
            used_layered_sources: HashSet::new(),
            sam2_proxy: None,
            sam2_target: None,
            ebi_gpu: None,
            #[cfg(any(target_os = "linux", windows))]
            manim: None,
            #[cfg(any(target_os = "linux", windows))]
            manim_slots: HashMap::new(),
            #[cfg(any(target_os = "linux", windows))]
            used_manim: HashSet::new(),
            #[cfg(any(target_os = "linux", windows))]
            next_manim_slot: 0,
            manim_updates: Vec::new(),
        })
    }
    pub fn set_decoder_limit(&mut self, maximum: usize) {
        self.scene.set_decoder_limit(maximum);
        #[cfg(any(target_os = "linux", windows))]
        self.renderer.set_video_context_limit(
            maximum
                .checked_add(1)
                .expect("video context limit overflow"),
        );
    }
    pub fn set_capture_target(
        &mut self,
        target: Option<shrimply_preview_render_core::CaptureTarget>,
    ) {
        self.scene.set_capture_target(target);
    }
    pub fn request_project_frame(&mut self, audio_changed: bool) {
        self.scene.request_project_frame(audio_changed);
        self.morphs.clear();
    }
    pub fn invalidate(&mut self) {
        self.scene.invalidate();
        self.morphs.clear();
        self.renderer.clear_video_contexts();
        self.sources = sources::Sources::default();
        #[cfg(target_os = "android")]
        {
            self.live_native = None;
            self.used_live_native = false;
        }
        self.layered_sources.clear();
        #[cfg(any(target_os = "linux", windows))]
        {
            self.manim_slots.clear();
            if let Some(manim) = &mut self.manim {
                manim.release_render_surfaces();
                manim.release_gpu_animation_resources();
            }
        }
    }
    pub fn take_manim_updates(&mut self) -> Vec<shrimply_manim_state::Update> {
        let mut updates = self.scene.take_manim_updates();
        updates.append(&mut self.manim_updates);
        updates
    }
    pub fn prepare(
        &mut self,
        project: &Project,
        time: Time,
        accuracy: shrimply_preview_render_core::CompositeAccuracy,
    ) -> Result<Option<FramePlan>, String> {
        self.scene.prepare(project, time, accuracy)
    }
    pub fn render(&mut self, plan: FramePlan) -> Result<PreviewFrame, String> {
        let rendered = {
            let _measurement = shrimply_profiling::measure("Vulkan rendering / Compose layers");
            self.render_gpu(plan, 0)?
        };
        Ok(PreviewFrame { rendered })
    }

    pub fn render_rgba(
        &mut self,
        project: &Project,
        position: Time,
        target: Option<shrimply_preview_render_core::CaptureTarget>,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> Result<shrimply_preview_render_core::capture::RgbaFrame, String> {
        self.set_capture_target(target);
        let rendered = self.render_accurate(project, position, 0, cancelled)?;
        rendered.wait()?;
        shrimply_preview_render_core::capture::RgbaFrame::from_dimensions(
            rendered.width,
            rendered.height,
            self.renderer.readback(&rendered.buffer)?,
        )
    }

    pub fn capture_rgba(
        &mut self,
        project: &Project,
        position: Time,
        target: shrimply_preview_render_core::CaptureTarget,
    ) -> Result<Option<Vec<u8>>, String> {
        self.scene.set_strict_sources(true);
        let result = (|| {
            self.scene.set_capture_target(Some(target));
            self.scene.request_frame();
            let plan = self.prepare(
                project,
                position,
                shrimply_preview_render_core::CompositeAccuracy::FULLY_ACCURATE,
            )?;
            shrimply_manim_state::validate_render_updates(self.take_manim_updates())?;
            let Some(plan) = plan else {
                return Ok(None);
            };
            if plan.loading || !plan.accuracy.content_accurate() {
                return Ok(None);
            }
            let rendered = self.render_gpu(plan, 0)?;
            rendered.wait()?;
            self.renderer.readback(&rendered.buffer).map(Some)
        })();
        self.scene.set_strict_sources(false);
        result
    }

    pub fn render_accurate(
        &mut self,
        project: &Project,
        position: Time,
        background: u32,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> Result<Rendered, String> {
        let plan = self.prepare_accurate(project, position, cancelled)?;
        self.render_gpu(plan, background)
    }

    pub fn prepare_accurate(
        &mut self,
        project: &Project,
        position: Time,
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> Result<FramePlan, String> {
        self.scene.set_strict_sources(true);
        self.scene.request_frame();
        let result = (|| loop {
            if cancelled.load(std::sync::atomic::Ordering::Acquire) {
                return Err("Export cancelled".into());
            }
            let plan = self.prepare(
                project,
                position,
                shrimply_preview_render_core::CompositeAccuracy::FULLY_ACCURATE,
            )?;
            shrimply_manim_state::validate_render_updates(self.take_manim_updates())?;
            if let Some(plan) = plan
                && !plan.loading
                && plan.accuracy.content_accurate()
            {
                return Ok(plan);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        })();
        self.scene.set_strict_sources(false);
        result
    }

    pub fn render_gpu(&mut self, mut plan: FramePlan, background: u32) -> Result<Rendered, String> {
        let size = (plan.width, plan.height);
        let output =
            shrimply_preview_render_core::math::playback_extent(&plan, self.scene.preview_extent);
        let scaled_preview = output != size;
        let direct = !scaled_preview
            && shrimply_preview_render_core::math::can_use_layer_buffer(&plan, background);
        let mut submissions = Vec::new();
        self.begin_frame();
        let mut external_masks = Vec::new();
        for external in &plan.external_layers {
            let layers = self.layers(
                &external.layers,
                size,
                &external_masks,
                &mut submissions,
                None,
                None,
            )?;
            let (buffer, submission) = self
                .renderer
                .composite_buffers(&layers, size.0, size.1, 0)?
                .into_parts();
            submissions.push(submission);
            external_masks.push((external.dependency.clone(), buffer));
        }
        let viewport_canvases: Option<Vec<bool>> = scaled_preview.then(|| {
            plan.layers
                .iter_mut()
                .map(|layer| {
                    shrimply_preview_render_core::math::resize_playback_canvas(layer, size, output)
                })
                .collect()
        });
        let mut scope = None;
        let mut layers = self.layers(
            &plan.layers,
            size,
            &external_masks,
            &mut submissions,
            Some(&mut scope),
            viewport_canvases.as_deref(),
        )?;
        if let Some(viewport_canvases) = viewport_canvases {
            shrimply_profiling::increment("Vulkan rendering / Viewport-sized compositions");
            let scale = shrimply_render_core::math::Mat3::from_scale(
                shrimply_render_core::math::Vec2::new(
                    size.0 as f32 / output.0 as f32,
                    size.1 as f32 / output.1 as f32,
                ),
            );
            for ((parameters, _), viewport_canvas) in layers.iter_mut().zip(viewport_canvases) {
                if !viewport_canvas {
                    parameters.inverse *= scale;
                }
            }
        }
        let buffer = if direct {
            shrimply_profiling::increment("Vulkan rendering / Direct layer frames");
            layers[0].1.clone()
        } else {
            let _measurement = shrimply_profiling::measure("Vulkan rendering / Final composition");
            if plan.accuracy.continuous_playback() && !plan.accuracy.content_accurate() {
                self.sources.reuse_still_samples(
                    &mut self.renderer,
                    &plan.layers,
                    &mut layers,
                    [output.0, output.1],
                    &mut submissions,
                )?;
            }
            let (buffer, composite) = self
                .renderer
                .composite_buffers(&layers, output.0, output.1, background)?
                .into_parts();
            submissions.push(composite);
            buffer
        };
        let video_producer = match plan.layers.first().map(|layer| &layer.source) {
            Some(Source::Video(video)) if direct => Some(self.sources.video_import(video)),
            _ => None,
        };
        self.retain_used_sources();
        Ok(Rendered {
            ebi_sources: plan.ebi_sources,
            buffer,
            scope: scope.map(|(buffer, size)| worker::ScopeFrame {
                target: self
                    .scene
                    .scope_target
                    .clone()
                    .expect("scope raster has a selected clip"),
                buffer,
                size,
            }),
            width: output.0,
            height: output.1,
            scaled_preview,
            audio_analysis: plan.audio_analysis,
            loading: plan.loading,
            contains_live_input: plan.contains_live_input,
            accuracy: plan.accuracy,
            _submissions: submissions,
            video_producer,
        })
    }

    fn begin_frame(&mut self) {
        self.sources.begin_frame();
        #[cfg(target_os = "android")]
        {
            self.used_live_native = false;
        }
        self.used_morphs.clear();
        self.used_layered_sources.clear();
        #[cfg(any(target_os = "linux", windows))]
        self.used_manim.clear();
    }

    fn retain_used_sources(&mut self) {
        self.morphs.retain(|key, _| self.used_morphs.contains(key));
        self.sources.retain_used();
        #[cfg(target_os = "android")]
        if !self.used_live_native {
            self.live_native = None;
        }
        self.layered_sources
            .retain(|(source, _), _| self.used_layered_sources.contains(source));
        #[cfg(any(target_os = "linux", windows))]
        self.manim_slots.retain(|key, slot| {
            if self.used_manim.contains(key) {
                return true;
            }
            if let Some(manim) = &mut self.manim {
                manim.remove_target(slot.id);
            }
            false
        });
    }

    fn layers(
        &mut self,
        layers: &[Layer],
        size: (u32, u32),
        external_masks: &ExternalMasks,
        submissions: &mut Vec<Submission>,
        mut scope: Option<&mut Option<(Buffer, [u32; 2])>>,
        viewport_canvases: Option<&[bool]>,
    ) -> Result<Vec<(Nv12LayerParams, Buffer)>, String> {
        let _measurement = shrimply_profiling::measure("Vulkan rendering / Prepare layers");
        let mut result = Vec::with_capacity(layers.len());
        for (index, layer) in layers.iter().enumerate() {
            if let Source::RasterMorph(morph) = &layer.source {
                let layers = self.raster_morph(morph, size, external_masks, submissions)?;
                if let Some(scope) = scope.as_deref_mut()
                    && let Some(index) = morph.scope_endpoint_index()
                {
                    *scope = Some(scope_image(&layers[index]));
                }
                result.extend(layers);
                continue;
            }
            let mut generated_region = None;
            let mut generated_sampling = None;
            #[cfg(target_os = "android")]
            let mut opaque_live = false;
            let buffer = match &layer.source {
                Source::Image(image) => self.sources.image(&self.renderer, image)?,
                Source::LivePreview(frame) => match &frame.pixels {
                    shrimply_preview_render_core::LivePreviewPixels::Rgba(rgba) => {
                        self.sources.live_rgba(&self.renderer, frame.serial, rgba)?
                    }
                    #[cfg(target_os = "android")]
                    shrimply_preview_render_core::LivePreviewPixels::Native(native) => {
                        self.used_live_native = true;
                        if self
                            .live_native
                            .as_ref()
                            .is_none_or(|(serial, _, _)| *serial != frame.serial)
                        {
                            let image = native
                                .clone()
                                .downcast::<shrimply_visual_frame::android::AndroidImage>()
                                .map_err(
                                    |_| "Live preview frame is not an Android hardware image",
                                )?;
                            let (buffer, submission) = self
                                .renderer
                                .import_android_image(&image, (frame.width, frame.height))?;
                            submissions.push(submission);
                            self.live_native = Some((frame.serial, buffer, image.has_alpha()));
                        }
                        let (_, buffer, has_alpha) = self
                            .live_native
                            .as_ref()
                            .expect("imported live preview frame");
                        opaque_live = !has_alpha;
                        buffer.clone()
                    }
                    #[cfg(not(target_os = "android"))]
                    shrimply_preview_render_core::LivePreviewPixels::Native(_) => {
                        return Err("Unsupported native live preview frame on this platform".into());
                    }
                },
                Source::Video(video) => self.sources.video(&mut self.renderer, video)?,
                Source::Generated(frame) => {
                    // Viewport filtering can sample outside the recorded content region.
                    let extent = layer.canvas_extent(
                        viewport_canvases.is_none_or(|canvases| canvases[index])
                            && frame.canvas_bounds_supported(),
                    );
                    let (buffer, region, sampling) = ebi::render_generated(
                        &mut self.renderer,
                        &mut self.ebi_gpu,
                        frame,
                        extent,
                        submissions,
                    )?;
                    generated_region = (extent != CanvasExtent::Full).then_some(region);
                    generated_sampling = sampling;
                    buffer
                }
                Source::Background(uniforms) => {
                    let (buffer, submission) = self.renderer.background(uniforms)?;
                    submissions.push(submission);
                    buffer
                }
                Source::Group(children) => {
                    let children = self.layers(
                        children,
                        size,
                        external_masks,
                        submissions,
                        scope.as_deref_mut(),
                        None,
                    )?;
                    let (buffer, submission) = self
                        .renderer
                        .composite_buffers(&children, size.0, size.1, 0)?
                        .into_parts();
                    submissions.push(submission);
                    buffer
                }
                Source::LayeredImage(plan) => layered_image::composite(
                    &mut self.renderer,
                    plan,
                    &mut self.layered_sources,
                    &mut self.used_layered_sources,
                    submissions,
                    |renderer, frame, submissions| {
                        let (buffer, region, _) = ebi::render_generated(
                            renderer,
                            &mut self.ebi_gpu,
                            frame,
                            CanvasExtent::Full,
                            submissions,
                        )?;
                        Ok((buffer, region.size[0] as usize * size_of::<u32>()))
                    },
                )?,
                Source::Gaussian(plan) => self.renderer.gaussian(
                    &plan.session,
                    (plan.width, plan.height),
                    &plan.params,
                )?,
                Source::Obj(plan) => {
                    let background = if result.is_empty() {
                        None
                    } else {
                        let (buffer, submission) = self
                            .renderer
                            .composite_buffers(&result, size.0, size.1, 0)?
                            .into_parts();
                        submissions.push(submission);
                        Some(buffer)
                    };
                    self.renderer.object(
                        plan,
                        background.as_ref().map(|buffer| (buffer, size)),
                        submissions,
                    )?
                }
                #[cfg(any(target_os = "linux", windows))]
                Source::Manim(frame) => self.manim_frame(frame)?,
                #[cfg(target_os = "android")]
                Source::Manim(_) => {
                    return Err("Manim rendering is not available on Android".into());
                }
                Source::RasterMorph(_) => unreachable!("handled before source rendering"),
            };
            let rendered = if let Some(region) = generated_region {
                let mut parameters = layer.parameters;
                shrimply_render_core::place_canvas_region(&mut parameters, region);
                if let Some(inverse) = generated_sampling {
                    parameters.inverse *= inverse;
                    parameters.sample_method = shrimply_render_core::VideoSampleMethod::Bilinear;
                }
                parameters.rgba_pitch = parameters.source_width as usize * size_of::<u32>();
                (parameters, buffer)
            } else {
                let (mut parameters, buffer) = effects::apply_layer(
                    &mut self.renderer,
                    layer,
                    (layer.parameters, buffer),
                    effects::LayerResources {
                        sources: &mut self.sources,
                        external_masks,
                        canvas_size: size,
                        sam2_target: self.sam2_target.as_ref(),
                        sam2_proxy: &mut self.sam2_proxy,
                    },
                    submissions,
                )?;
                // Native YCbCr decoder and live-camera imports have no alpha channel.
                // Effects may introduce transparency, so only untouched sources retain this fact.
                let opaque_native = matches!(layer.source, Source::Video(_));
                #[cfg(target_os = "android")]
                let opaque_native = opaque_native || opaque_live;
                if opaque_native && !layer.has_effects() {
                    parameters.kind = shrimply_render_core::LayerKind::RgbaOpaque;
                }
                (parameters, buffer)
            };
            if let Some(scope) = scope.as_deref_mut() {
                match &layer.scope_source {
                    Some(ScopeSource::Current) => *scope = Some(scope_image(&rendered)),
                    Some(ScopeSource::VectorMorphEndpoint(endpoint)) => {
                        self.layers(
                            std::slice::from_ref(endpoint.as_ref()),
                            size,
                            external_masks,
                            submissions,
                            Some(scope),
                            None,
                        )?;
                    }
                    None => {}
                }
            }
            result.push(rendered);
        }
        Ok(result)
    }
}

fn scope_image((parameters, buffer): &(Nv12LayerParams, Buffer)) -> (Buffer, [u32; 2]) {
    (
        buffer.clone(),
        [parameters.source_width, parameters.source_height],
    )
}
