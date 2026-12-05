#![recursion_limit = "256"]
#![cfg(any(target_os = "linux", target_os = "android"))]

use shrimply_render_vulkan as gpu;
#[path = "../../preview-render-core/src/gpu_alpha_mask.rs"]
mod alpha_mask;
pub mod analysis;
#[path = "../../preview-render-core/src/gpu_effects.rs"]
mod effects;
#[path = "../../preview-render-core/src/gpu_layered_image.rs"]
mod layered_image;
#[cfg(target_os = "linux")]
mod manim;
pub mod modifier_cache;
mod morph;
mod sam2;
#[path = "../../preview-render-core/src/gpu_sources.rs"]
mod sources;
pub mod worker;
pub use sam2::Sam2ProxyFrameSource;

use gpu::{Buffer, Renderer, Submission};
use panko_core::Time;
use shrimply_preview_render_core::{FramePlan, Layer, Scene, Source};
use shrimply_project_document::project::Project;
use shrimply_render_core::Nv12LayerParams;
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
    pub source_frame: Option<u64>,
    pub ebi_sources: Arc<shrimply_visual_core::ebi::inspection::FrameSources>,
    pub buffer: Buffer,
    pub width: u32,
    pub height: u32,
    pub audio_analysis: shrimply_preview_render_core::FrameAudioAnalysis,
    pub loading: bool,
    pub accuracy: shrimply_preview_render_core::CompositeAccuracy,
    _submissions: Vec<Submission>,
}

impl Rendered {
    pub fn wait(&self) -> Result<(), String> {
        if let Some(last) = self._submissions.last() {
            last.wait()?;
        }
        Ok(())
    }
}

pub struct Presented {
    pub display: gpu::Texture,
    pub rendered: Rendered,
    presentation: Rc<Submission>,
}

impl Presented {
    pub fn into_buffers(self) -> (gpu::Texture, Buffer) {
        assert!(
            self.completed().expect("Vulkan GPU submission failed"),
            "Vulkan frame published before GPU completion"
        );
        (self.display, self.rendered.buffer)
    }
    pub fn completed(&self) -> Result<bool, String> {
        self.presentation.completed()
    }
}

pub struct Compositor {
    presentation: Option<(u64, gpu::Texture, Rc<Submission>)>,
    scene: Scene,
    morphs: HashMap<shrimply_preview_render_core::MorphCacheKey, morph::Cached>,
    used_morphs: HashSet<shrimply_preview_render_core::MorphCacheKey>,
    pub renderer: Renderer,
    sources: sources::Sources,
    #[cfg(target_os = "android")]
    live_native: Option<(u64, Buffer)>,
    #[cfg(target_os = "android")]
    used_live_native: bool,
    layered_sources: HashMap<(String, usize), Buffer>,
    used_layered_sources: HashSet<(String, usize)>,
    sam2_proxy: Option<Buffer>,
    sam2_target: Option<shrimply_visual_core::sam2::analysis::AnalysisTarget>,
    #[cfg(target_os = "linux")]
    ebi_gpu: Option<(
        shrimply_visual_core::ebi::gpu::VulkanOutput<gpu::ExternalImage>,
        Option<gpu::ExternalImage>,
    )>,
    #[cfg(target_os = "android")]
    ebi_gpu: Option<shrimply_visual_core::ebi::gpu::AndroidOutput>,
    #[cfg(target_os = "linux")]
    manim: Option<shrimply_manim_wgpu::vulkan::Renderer>,
    #[cfg(target_os = "linux")]
    manim_slots: HashMap<uuid::Uuid, manim::Slot>,
    #[cfg(target_os = "linux")]
    used_manim: HashSet<uuid::Uuid>,
    #[cfg(target_os = "linux")]
    next_manim_slot: usize,
    manim_updates: Vec<shrimply_manim_state::Update>,
}

impl Compositor {
    #[cfg(target_os = "android")]
    fn render_ebi(
        &mut self,
        frame: &shrimply_visual_core::generated::GeneratedFrame,
        _: &shrimply_visual_core::ebi::RecordedVisual,
    ) -> Result<Buffer, String> {
        if self.ebi_gpu.is_none() {
            self.ebi_gpu = Some(shrimply_visual_core::ebi::gpu::AndroidOutput::new(
                self.renderer.device_uuid(),
            )?);
        }
        let output = self
            .ebi_gpu
            .as_mut()
            .expect("Android Ebi GPU output")
            .render(frame)?;
        self.renderer.import_rgba_hardware(&output.buffer)
    }

    #[cfg(target_os = "linux")]
    fn render_ebi(
        &mut self,
        frame: &shrimply_visual_core::generated::GeneratedFrame,
        visual: &shrimply_visual_core::ebi::RecordedVisual,
    ) -> Result<Buffer, String> {
        if self.ebi_gpu.is_none() {
            self.ebi_gpu = Some((
                shrimply_visual_core::ebi::gpu::VulkanOutput::new(self.renderer.device_uuid())?,
                None,
            ));
        }
        let (gpu, image) = self.ebi_gpu.as_mut().expect("initialized Ebi GPU output");
        let result = (|| {
            use shrimply_visual_frame::GpuFrame;

            let mut video = Vec::new();
            for input in visual.video_frames() {
                video.push(gpu.import_video(
                    input,
                    gpu::ExternalImage::new,
                    |target, semaphore| {
                        let input =
                            gpu::ImportedFrame::import(&mut self.renderer, input.frame.clone())?;
                        self.renderer
                            .copy_to_external(target, &input.output, semaphore)
                    },
                )?);
            }
            let (semaphore, exported) = gpu.render(
                visual,
                frame.render_size,
                frame.canvas_size,
                &frame.operations,
                video,
            )?;
            if let Some(exported) = exported {
                *image = Some(gpu::ExternalImage::new(exported)?);
            }
            self.renderer
                .copy_external(image.as_ref().ok_or("missing Ebi Vulkan image")?, semaphore)
        })();
        if result.is_err() {
            self.ebi_gpu = None;
        }
        result
    }

    pub fn new() -> Result<Self, String> {
        let renderer = Renderer::new()?;
        #[cfg(target_os = "linux")]
        let scene = {
            let mut scene = Scene::default();
            if let Ok(backend) = gpu::decoder_backend() {
                scene.set_ebi_video_backend(backend);
            }
            scene
        };
        #[cfg(target_os = "android")]
        let scene = Scene::default();
        Ok(Self {
            presentation: None,
            scene,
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
            #[cfg(target_os = "linux")]
            manim: None,
            #[cfg(target_os = "linux")]
            manim_slots: HashMap::new(),
            #[cfg(target_os = "linux")]
            used_manim: HashSet::new(),
            #[cfg(target_os = "linux")]
            next_manim_slot: 0,
            manim_updates: Vec::new(),
        })
    }
    pub fn set_decoder_limit(&mut self, maximum: usize) {
        self.scene.set_decoder_limit(maximum);
        #[cfg(target_os = "linux")]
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
        self.presentation = None;
        self.scene.request_project_frame(audio_changed);
        self.morphs.clear();
    }
    pub fn invalidate(&mut self) {
        self.presentation = None;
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
        #[cfg(target_os = "linux")]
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
    pub fn render(&mut self, plan: FramePlan) -> Result<Presented, String> {
        let continuous = plan.accuracy.continuous_playback();
        let rendered = {
            let _measurement = shrimply_profiling::measure("Vulkan rendering / Compose layers");
            self.render_gpu(plan, 0)?
        };
        let _measurement = shrimply_profiling::measure("Vulkan rendering / Prepare presentation");
        let (display, presentation) = if let Some((source, display, submitted)) = &self.presentation
            && continuous
            && rendered.source_frame == Some(*source)
        {
            shrimply_profiling::increment(
                "Vulkan rendering / Unchanged video presentations reused",
            );
            (display.clone(), submitted.clone())
        } else {
            let (display, submitted) = self.renderer.presentation_texture(
                &rendered.buffer,
                rendered.width,
                rendered.height,
            )?;
            let submitted = Rc::new(submitted);
            self.presentation = rendered
                .source_frame
                .map(|source| (source, display.clone(), submitted.clone()));
            (display, submitted)
        };
        Ok(Presented {
            display,
            rendered,
            presentation,
        })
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
        Ok(shrimply_preview_render_core::capture::RgbaFrame {
            width: i32::try_from(rendered.width).map_err(|_| "Frame width is too large")?,
            height: i32::try_from(rendered.height).map_err(|_| "Frame height is too large")?,
            pixels: self.renderer.readback(&rendered.buffer)?,
        })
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

    pub fn render_gpu(&mut self, plan: FramePlan, background: u32) -> Result<Rendered, String> {
        let source_frame =
            shrimply_preview_render_core::math::unmodified_video(&plan).map(|video| video.id());
        if self
            .presentation
            .as_ref()
            .is_some_and(|(source, ..)| Some(*source) != source_frame)
        {
            self.presentation = None;
        }
        let direct_video = source_frame.is_some();
        let mut submissions = Vec::new();
        self.sources.begin_frame();
        #[cfg(target_os = "android")]
        {
            self.used_live_native = false;
        }
        self.used_morphs.clear();
        self.used_layered_sources.clear();
        #[cfg(target_os = "linux")]
        self.used_manim.clear();
        let mut external_masks = Vec::new();
        let size = (plan.width, plan.height);
        for external in &plan.external_layers {
            let layers = self.layers(&external.layers, size, &external_masks, &mut submissions)?;
            let (buffer, submission) = self
                .renderer
                .composite_buffers(&layers, size.0, size.1, 0)?
                .into_parts();
            submissions.push(submission);
            external_masks.push((external.dependency.clone(), buffer));
        }
        let layers = self.layers(&plan.layers, size, &external_masks, &mut submissions)?;
        let buffer = if direct_video {
            shrimply_profiling::increment("Vulkan rendering / Video composition bypasses");
            layers[0].1.clone()
        } else {
            let _measurement = shrimply_profiling::measure("Vulkan rendering / Final composition");
            let (buffer, composite) = self
                .renderer
                .composite_buffers(&layers, size.0, size.1, background)?
                .into_parts();
            submissions.push(composite);
            buffer
        };
        self.morphs.retain(|key, _| self.used_morphs.contains(key));
        self.sources.retain_used();
        #[cfg(target_os = "android")]
        if !self.used_live_native {
            self.live_native = None;
        }
        self.layered_sources
            .retain(|key, _| self.used_layered_sources.contains(key));
        #[cfg(target_os = "linux")]
        self.manim_slots.retain(|key, slot| {
            if self.used_manim.contains(key) {
                return true;
            }
            if let Some(manim) = &mut self.manim {
                manim.remove_target(slot.id);
            }
            false
        });
        Ok(Rendered {
            source_frame,
            ebi_sources: plan.ebi_sources,
            buffer,
            width: size.0,
            height: size.1,
            audio_analysis: plan.audio_analysis,
            loading: plan.loading,
            accuracy: plan.accuracy,
            _submissions: submissions,
        })
    }

    fn layers(
        &mut self,
        layers: &[Layer],
        size: (u32, u32),
        external_masks: &ExternalMasks,
        submissions: &mut Vec<Submission>,
    ) -> Result<Vec<(Nv12LayerParams, Buffer)>, String> {
        let _measurement = shrimply_profiling::measure("Vulkan rendering / Prepare layers");
        let mut result = Vec::with_capacity(layers.len());
        for layer in layers {
            if let Source::RasterMorph(morph) = &layer.source {
                result.extend(self.raster_morph(morph, size, external_masks, submissions)?);
                continue;
            }
            let buffer = match &layer.source {
                Source::Image(image) => self.sources.image(&self.renderer, image)?,
                Source::LivePreview(frame) => match &frame.pixels {
                    shrimply_preview_render_core::LivePreviewPixels::Rgba(rgba) => {
                        self.sources.live_rgba(&self.renderer, frame.serial, rgba)?
                    }
                    #[cfg(target_os = "android")]
                    shrimply_preview_render_core::LivePreviewPixels::Native(native) => {
                        self.used_live_native = true;
                        if let Some((serial, buffer)) = &self.live_native
                            && *serial == frame.serial
                        {
                            buffer.clone()
                        } else {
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
                            self.live_native = Some((frame.serial, buffer.clone()));
                            buffer
                        }
                    }
                    #[cfg(not(target_os = "android"))]
                    shrimply_preview_render_core::LivePreviewPixels::Native(_) => {
                        return Err("Unsupported native live preview frame on this platform".into());
                    }
                },
                Source::Video(video) => self.sources.video(&mut self.renderer, video)?,
                Source::Generated(frame) => {
                    if let Some(visual) = frame.visual.ebi() {
                        self.render_ebi(frame, visual)?
                    } else {
                        self.renderer.upload(&frame.rasterize()?)?
                    }
                }
                Source::Background(uniforms) => {
                    let (buffer, submission) = self.renderer.background(uniforms)?;
                    submissions.push(submission);
                    buffer
                }
                Source::Group(children) => {
                    let children = self.layers(children, size, external_masks, submissions)?;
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
                #[cfg(target_os = "linux")]
                Source::Manim(frame) => self.manim_frame(frame)?,
                #[cfg(target_os = "android")]
                Source::Manim(_) => {
                    return Err("Manim rendering is not available on Android".into());
                }
                Source::RasterMorph(_) => unreachable!("handled before source rendering"),
            };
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
            let opaque_native = matches!(layer.source, Source::Video(_))
                || matches!(
                    &layer.source,
                    Source::LivePreview(frame)
                        if matches!(
                            frame.pixels,
                            shrimply_preview_render_core::LivePreviewPixels::Native(_)
                        )
                );
            if opaque_native && !layer.has_effects() {
                parameters.kind = shrimply_render_core::LayerKind::RgbaOpaque;
            }
            result.push((parameters, buffer));
        }
        Ok(result)
    }
}
