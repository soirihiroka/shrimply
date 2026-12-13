#![recursion_limit = "256"]
#![cfg(any(target_os = "linux", windows, target_os = "android"))]

use ika_video_render as gpu;
#[path = "../../preview-render-core/src/gpu_alpha_mask.rs"]
mod alpha_mask;
pub mod analysis;
mod ebi;
#[path = "../../preview-render-core/src/gpu_effects.rs"]
mod effects;
#[path = "../../preview-render-core/src/gpu_compositor.rs"]
mod gpu_compositor;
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
use gpu_compositor::{
    Backend, ExternalMasks, GeneratedOutput, RasterLayer, Shared, render_external_masks,
    render_layers,
};
use panko_core::Time;
use shrimply_preview_render_core::{
    CaptureTarget, CompositeAccuracy, FrameAudioAnalysis, FrameContent, FramePlan, ManimFrame,
    MorphCacheKey, RasterMorph, Scene, Source, capture::RgbaFrame,
};
use shrimply_project_document::project::Project;
use shrimply_visual_core::{
    gaussian::Prepared as GaussianPlan,
    generated::{CanvasExtent, GeneratedFrame},
    layered_image::Prepared as LayeredImagePlan,
    obj::Prepared as ObjPlan,
    sam2::analysis::AnalysisTarget,
};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub struct Rendered {
    pub ebi_sources: Arc<shrimply_visual_core::ebi::inspection::FrameSources>,
    pub buffer: Buffer,
    scope: Option<worker::ScopeFrame>,
    pub width: u32,
    pub height: u32,
    pub scaled_preview: bool,
    pub audio_analysis: FrameAudioAnalysis,
    pub loading: bool,
    content: FrameContent,
    pub accuracy: CompositeAccuracy,
    _submissions: Vec<Submission>,
    video_producer: Option<Rc<ImportedFrame>>,
}

impl Rendered {
    pub fn wait(&self) -> Result<(), String> {
        self.end_submission().map_or(Ok(()), Submission::wait)
    }

    fn end_submission(&self) -> Option<&Submission> {
        self._submissions
            .last()
            .or_else(|| self.video_producer.as_ref().map(|s| &s.submission))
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
    morphs: HashMap<MorphCacheKey, morph::Cached>,
    used_morphs: HashSet<MorphCacheKey>,
    pub renderer: Renderer,
    sources: sources::Sources,
    #[cfg(target_os = "android")]
    live_native: Option<(u64, Buffer, bool)>,
    #[cfg(target_os = "android")]
    used_live_native: bool,
    layered_sources: layered_image::SourceCache,
    used_layered_sources: HashSet<String>,
    sam2_proxy: Option<Buffer>,
    sam2_target: Option<AnalysisTarget>,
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

impl Backend for Compositor {
    fn shared(&mut self) -> Shared<'_> {
        Shared {
            renderer: &mut self.renderer,
            sources: &mut self.sources,
            sam2_target: self.sam2_target.as_ref(),
            sam2_proxy: &mut self.sam2_proxy,
        }
    }

    fn mark_opaque_native(&self) -> bool {
        true
    }

    fn render_generated(
        &mut self,
        frame: &GeneratedFrame,
        extent: CanvasExtent,
        submissions: &mut Vec<Submission>,
    ) -> Result<GeneratedOutput, String> {
        let (buffer, region, sampling) = ebi::render_generated(
            &mut self.renderer,
            &mut self.ebi_gpu,
            frame,
            extent,
            submissions,
        )?;
        Ok(GeneratedOutput {
            buffer,
            pitch: None,
            region,
            sampling,
        })
    }

    fn render_layered_image(
        &mut self,
        plan: &LayeredImagePlan,
        submissions: &mut Vec<Submission>,
    ) -> Result<Buffer, String> {
        layered_image::composite(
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
        )
    }

    #[cfg(target_os = "android")]
    fn render_live_native(
        &mut self,
        frame: &shrimply_preview_render_core::LivePreviewFrame,
        submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, bool), String> {
        let shrimply_preview_render_core::LivePreviewPixels::Native(native) = &frame.pixels else {
            unreachable!("render_live_native called for non-native frame");
        };
        self.used_live_native = true;
        if self
            .live_native
            .as_ref()
            .is_none_or(|(serial, _, _)| *serial != frame.serial)
        {
            let image = native
                .clone()
                .downcast::<shrimply_visual_frame::android::AndroidImage>()
                .map_err(|_| "Live preview frame is not an Android hardware image")?;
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
        Ok((buffer.clone(), !has_alpha))
    }

    fn render_gaussian(
        &mut self,
        plan: &GaussianPlan,
        _submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, Option<usize>), String> {
        Ok((
            self.renderer
                .gaussian(&plan.session, (plan.width, plan.height), &plan.params)?,
            None,
        ))
    }

    fn render_obj(
        &mut self,
        plan: &ObjPlan,
        background: Option<&Buffer>,
        size: (u32, u32),
        submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, Option<usize>), String> {
        Ok((
            self.renderer
                .object(plan, background.map(|b| (b, size)), submissions)?,
            None,
        ))
    }

    fn render_manim(&mut self, frame: &ManimFrame) -> Result<(Buffer, Option<usize>), String> {
        #[cfg(any(target_os = "linux", windows))]
        {
            Ok((self.manim_frame(frame)?, None))
        }
        #[cfg(target_os = "android")]
        {
            let _ = frame;
            Err("Manim rendering is not available on Android".into())
        }
    }

    fn render_raster_morph(
        &mut self,
        morph: &RasterMorph,
        size: (u32, u32),
        external_masks: &ExternalMasks,
        submissions: &mut Vec<Submission>,
    ) -> Result<Option<Vec<RasterLayer>>, String> {
        self.raster_morph(morph, size, external_masks, submissions)
            .map(Some)
    }
}

impl Compositor {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            scene: ebi::scene(),
            morphs: HashMap::new(),
            used_morphs: HashSet::new(),
            renderer: Renderer::new()?,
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

    pub fn set_capture_target(&mut self, target: Option<CaptureTarget>) {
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
        accuracy: CompositeAccuracy,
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
        target: Option<CaptureTarget>,
        cancelled: &AtomicBool,
    ) -> Result<RgbaFrame, String> {
        self.set_capture_target(target);
        let rendered = self.render_accurate(project, position, 0, cancelled)?;
        rendered.wait()?;
        RgbaFrame::from_dimensions(
            rendered.width,
            rendered.height,
            self.renderer.readback(&rendered.buffer)?,
        )
    }

    pub fn capture_rgba(
        &mut self,
        project: &Project,
        position: Time,
        target: CaptureTarget,
    ) -> Result<Option<Vec<u8>>, String> {
        self.scene.set_strict_sources(true);
        let result = (|| {
            self.scene.set_capture_target(Some(target));
            self.scene.request_frame();
            let plan = self.prepare(project, position, CompositeAccuracy::FULLY_ACCURATE)?;
            shrimply_manim_state::validate_render_updates(self.take_manim_updates())?;
            let Some(plan) = plan.filter(|p| !p.loading && p.accuracy.content_accurate()) else {
                return Ok(None);
            };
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
        cancelled: &AtomicBool,
    ) -> Result<Rendered, String> {
        let plan = self.prepare_accurate(project, position, cancelled)?;
        self.render_gpu(plan, background)
    }

    pub fn prepare_accurate(
        &mut self,
        project: &Project,
        position: Time,
        cancelled: &AtomicBool,
    ) -> Result<FramePlan, String> {
        self.scene.set_strict_sources(true);
        self.scene.request_frame();
        let result = (|| loop {
            if cancelled.load(Ordering::Acquire) {
                return Err("Export cancelled".into());
            }
            let plan = self.prepare(project, position, CompositeAccuracy::FULLY_ACCURATE)?;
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
        let external_masks =
            render_external_masks(self, &plan.external_layers, size, &mut submissions)?
                .expect("Vulkan external masks always complete");
        let viewport_canvases: Option<Vec<bool>> = scaled_preview.then(|| {
            plan.layers
                .iter_mut()
                .map(|layer| {
                    shrimply_preview_render_core::math::resize_playback_canvas(layer, size, output)
                })
                .collect()
        });
        let mut scope = None;
        let mut layers = render_layers(
            self,
            &plan.layers,
            size,
            &external_masks,
            &mut submissions,
            Some(&mut scope),
            viewport_canvases.as_deref(),
        )?
        .expect("Vulkan layers always complete");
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
            layers.swap_remove(0).1
        } else {
            let _measurement = shrimply_profiling::measure("Vulkan rendering / Final composition");
            if plan.accuracy.realtime_playback() {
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
            scope: scope.map(|(parameters, buffer)| worker::ScopeFrame {
                target: self
                    .scene
                    .scope_target
                    .clone()
                    .expect("scope raster has a selected clip"),
                buffer,
                size: [parameters.source_width, parameters.source_height],
            }),
            width: output.0,
            height: output.1,
            scaled_preview,
            audio_analysis: plan.audio_analysis,
            loading: plan.loading,
            content: plan.content,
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
            .retain(|source, _| self.used_layered_sources.contains(source));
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
}
