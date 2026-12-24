#![recursion_limit = "256"]

use ika_video_render as gpu;
pub mod analysis;
mod compositor;
mod ebi;
mod effects;
mod layered_image;
#[cfg(not(target_os = "android"))]
mod manim;
pub mod modifier_cache;
mod morph;
mod sam2;
mod sources;
pub mod worker;
pub use sam2::Sam2ProxyFrameSource;

use gpu::{Buffer, ImportedFrame, Renderer, Submission};
use panko_core::Time;
use shrimply_preview_render_core::{
    CaptureTarget, CompositeAccuracy, FrameAudioAnalysis, FrameContent, FramePlan, Layer,
    MorphCacheKey, Scene, Source, capture::RgbaFrame,
};
use shrimply_project_document::project::Project;
use shrimply_visual_core::sam2::analysis::AnalysisTarget;
use sources::FrameCache;
use std::{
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
    pub screens: shrimply_preview_render_core::MediaScreens,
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

    pub fn wait_timeout(&self, timeout: std::time::Duration) -> Result<bool, String> {
        self.rendered
            .end_submission()
            .map_or(Ok(true), |sub| sub.wait_timeout(timeout))
    }
}

pub struct Compositor {
    scene: Scene,
    morphs: FrameCache<MorphCacheKey, morph::Cached>,
    pub renderer: Renderer,
    sources: sources::Sources,
    layered_sources: layered_image::SourceCache,
    sam2_proxy: Option<Buffer>,
    sam2_target: Option<AnalysisTarget>,
    ebi_gpu: Option<ebi::Output>,
    #[cfg(not(target_os = "android"))]
    manim: manim::Cache,
    manim_updates: Vec<shrimply_manim_state::Update>,
    gpu_cache_versions: (u64, u64, u64),
    gpu_cache_scratch: Vec<u128>,
    vram_budget_gen: u64,
    prune_gpu_items: bool,
}

impl Compositor {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            scene: ebi::scene(),
            morphs: FrameCache::default(),
            renderer: Renderer::new()?,
            sources: sources::Sources::default(),
            layered_sources: layered_image::SourceCache::default(),
            sam2_proxy: None,
            sam2_target: None,
            ebi_gpu: None,
            #[cfg(not(target_os = "android"))]
            manim: manim::Cache::default(),
            manim_updates: Vec::new(),
            gpu_cache_versions: (0, 0, 0),
            gpu_cache_scratch: Vec::new(),
            vram_budget_gen: ika_video_render::device::gpu_cache_budget_generation(),
            prune_gpu_items: false,
        })
    }

    #[cfg(not(target_os = "android"))]
    fn manim_frame(
        &mut self,
        frame: &shrimply_preview_render_core::ManimFrame,
    ) -> Result<Buffer, String> {
        let result = self.manim.render(&mut self.renderer, frame);
        self.manim_updates
            .push(frame.source.error(result.as_ref().err().cloned()));
        result
    }

    pub fn set_decoder_limit(&mut self, maximum: usize) {
        self.scene.set_decoder_limit(maximum);
        self.renderer.set_video_context_limit(
            maximum
                .checked_add(1)
                .expect("video context limit overflow"),
        );
    }

    pub fn set_capture_target(&mut self, target: Option<CaptureTarget>) {
        self.scene.set_capture_target(target);
    }

    pub(crate) fn warmup_ebi(&mut self) {
        ebi::warmup(&self.renderer, &mut self.ebi_gpu);
    }

    pub fn request_project_frame(&mut self, audio_changed: bool) {
        self.scene.request_project_frame(audio_changed);
        self.morphs.clear();
        self.prune_gpu_items = true;
    }

    pub fn invalidate(&mut self) {
        self.scene.invalidate();
        self.morphs.clear();
        self.renderer.clear_video_contexts();
        self.sources = sources::Sources::default();
        self.layered_sources.clear();
        self.gpu_cache_versions = (0, 0, 0);
        self.prune_gpu_items = false;
        ebi::invalidate(&mut self.ebi_gpu);
        #[cfg(not(target_os = "android"))]
        self.manim.invalidate();
    }

    pub fn take_manim_updates(&mut self) -> Vec<shrimply_manim_state::Update> {
        let mut updates = self.scene.take_manim_updates();
        updates.append(&mut self.manim_updates);
        updates
    }

    pub(crate) fn sync_memory_pressure(
        &mut self,
    ) -> (
        ika_video_render::device::MemoryPressure,
        ika_video_render::device::MemoryPressure,
    ) {
        let vram = ika_video_render::device::poll_vram_pressure();
        let ram = ika_video_render::device::poll_host_ram_pressure();
        self.sources.sync_budget();
        self.layered_sources.sync_budget();
        let vram_gen = ika_video_render::device::gpu_cache_budget_generation();
        if self.vram_budget_gen != vram_gen {
            self.vram_budget_gen = vram_gen;
            self.renderer.trim_buffer_pool();
            ebi::trim_if_critical(&mut self.ebi_gpu);
            self.sync_gpu_cache_states();
        }
        (vram, ram)
    }

    pub fn prepare(
        &mut self,
        project: &Project,
        time: Time,
        accuracy: CompositeAccuracy,
    ) -> Result<Option<FramePlan>, String> {
        let forward = accuracy.continuous_playback();
        self.sources.set_playhead(time, forward);
        self.layered_sources.set_playhead(time, forward);
        let _ = self.sync_memory_pressure();
        if self.prune_gpu_items {
            self.prune_gpu_items = false;
            let mut keep = |id: u128, existing: (Time, Time)| {
                let uuid = uuid::Uuid::from_u128(id);
                if let Some(item) = project
                    .video_tracks
                    .iter()
                    .flat_map(|track| &track.items)
                    .find(|item| item.id == uuid)
                {
                    return Some((item.start, item.end));
                }
                project.video_item_by_id(uuid).map(|_| existing)
            };
            self.sources.prune_items(&mut keep);
            self.layered_sources.prune_items(&mut keep);
            self.sync_gpu_cache_states();
        }
        self.scene.prepare(project, time, accuracy)
    }

    fn prepare_strict(
        &mut self,
        project: &Project,
        position: Time,
    ) -> Result<Option<FramePlan>, String> {
        self.scene.set_strict_sources(true);
        self.scene.request_frame();
        let plan = self.prepare(project, position, CompositeAccuracy::FULLY_ACCURATE);
        self.scene.set_strict_sources(false);
        let plan = plan?;
        shrimply_manim_state::validate_render_updates(self.take_manim_updates())?;
        Ok(plan)
    }

    pub fn render(&mut self, plan: FramePlan) -> Result<PreviewFrame, String> {
        let _measurement = shrimply_profiling::measure("Vulkan rendering / Compose layers");
        Ok(PreviewFrame {
            rendered: self.render_gpu(plan, 0)?,
        })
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
        self.scene.set_capture_target(Some(target));
        let Some(plan) = self.prepare_strict(project, position)? else {
            return Ok(None);
        };
        let rendered = self.render_gpu(plan, 0)?;
        rendered.wait()?;
        self.renderer.readback(&rendered.buffer).map(Some)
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
        loop {
            if cancelled.load(Ordering::Acquire) {
                return Err("Export cancelled".into());
            }
            if let Some(plan) = self.prepare_strict(project, position)? {
                return Ok(plan);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    pub fn render_gpu(&mut self, plan: FramePlan, background: u32) -> Result<Rendered, String> {
        self.renderer.begin_frame_encoder();
        match self.render_gpu_inner(plan, background) {
            Ok(rendered) => Ok(rendered),
            Err(error) => {
                // Submit any already-encoded producer passes so source/layer caches stay valid.
                let _ = self.renderer.finish_frame_encoder();
                Err(error)
            }
        }
    }

    fn render_gpu_inner(
        &mut self,
        mut plan: FramePlan,
        background: u32,
    ) -> Result<Rendered, String> {
        let size = (plan.width, plan.height);
        let output =
            shrimply_preview_render_core::math::playback_extent(&plan, self.scene.preview_extent);
        let scaled_preview = output != size;
        let direct = !scaled_preview
            && shrimply_preview_render_core::math::can_use_layer_buffer(&plan, background);
        let mut submissions = Vec::new();
        self.begin_frame(plan.time, plan.accuracy.continuous_playback());
        for external in &mut plan.external_layers {
            Layer::share_canvases(&mut external.layers, size, false);
        }
        Layer::share_canvases(&mut plan.layers, size, scaled_preview);
        let (buffer, scope) =
            self.compose_layers(&mut plan, output, background, direct, &mut submissions)?;
        if let Some(batch_sub) = self.renderer.finish_frame_encoder() {
            submissions.push(batch_sub);
        }
        let video_producer = match plan.layers.first().map(|layer| &layer.source) {
            Some(Source::Video(video)) if direct => Some(self.sources.video_import(video)),
            _ => None,
        };
        self.retain_used_sources();
        self.sync_gpu_cache_states();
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
            screens: plan.screens,
            content: plan.content,
            accuracy: plan.accuracy,
            _submissions: submissions,
            video_producer,
        })
    }

    fn compose_layers(
        &mut self,
        plan: &mut FramePlan,
        output: (u32, u32),
        background: u32,
        direct: bool,
        submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, Option<compositor::RasterLayer>), String> {
        // A single source-over stack already draws the entire transparent scene.
        // Render at the output extent and skip the final GPU blend or copy.
        if background == 0
            && plan.external_layers.is_empty()
            && let [
                Layer {
                    source: Source::CanvasStack(children),
                    ..
                },
            ] = plan.layers.as_slice()
        {
            let (buffer, _, _) = ebi::render_generated(
                &mut self.renderer,
                &mut self.ebi_gpu,
                ebi::Drawing::Stack {
                    children,
                    size: output,
                    sources: &mut self.sources,
                },
                shrimply_visual_core::generated::CanvasExtent::Full,
                submissions,
            )?;
            return Ok((buffer, None));
        }
        let size = (plan.width, plan.height);
        let scaled_preview = output != size;
        let viewport_canvases: Option<Vec<bool>> = scaled_preview.then(|| {
            plan.layers
                .iter_mut()
                .map(|layer| {
                    shrimply_preview_render_core::math::resize_playback_canvas(layer, size, output)
                })
                .collect()
        });
        let (mut layers, scope) = compositor::render_plan_dag(
            self,
            &plan.external_layers,
            &plan.layers,
            size,
            submissions,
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
            layers.swap_remove(0).1
        } else {
            let _measurement = shrimply_profiling::measure("Vulkan rendering / Final composition");
            let target = [output.0, output.1];
            let still = self.sources.still_frame(plan, &layers, target, background);
            if let Some((key, buffer, ready)) = &self.sources.last_still
                && still.as_ref() == Some(key)
            {
                shrimply_profiling::increment("Vulkan rendering / Reused still frames");
                submissions.push(ready.clone());
                return Ok((buffer.clone(), scope));
            }
            let still = self.sources.held_frame(still);
            if still.is_none() && plan.accuracy.realtime_playback() {
                self.sources.reuse_still_samples(
                    &mut self.renderer,
                    &plan.layers,
                    &mut layers,
                    target,
                    submissions,
                )?;
            }
            let layer0_exclusive = !layers.is_empty()
                && plan.layers.first().is_some_and(|layer| {
                    matches!(
                        &layer.source,
                        Source::Generated(frame)
                            if !frame.canvas_bounds_supported()
                                && frame
                                    .canvas_key(shrimply_visual_core::generated::CanvasExtent::Full)
                                    .is_none()
                    )
                })
                && scope
                    .as_ref()
                    .is_none_or(|(_, b)| b.raw_id() != layers[0].1.raw_id());
            let (buffer, ready) = self
                .renderer
                .composite_buffers_in_place(
                    &layers,
                    output.0,
                    output.1,
                    background,
                    layer0_exclusive,
                )?
                .into_parts();
            if let Some(key) = still {
                self.sources.last_still = Some((key, buffer.clone(), ready.clone()));
                shrimply_profiling::increment("Vulkan rendering / Still frames cached");
            }
            submissions.push(ready);
            buffer
        };
        Ok((buffer, scope))
    }

    pub(crate) fn sync_gpu_cache_states(&mut self) {
        let (img_v, bg_v) = self.sources.cache_versions();
        let flat_v = self.layered_sources.flattened_version();
        let versions = (img_v, bg_v, flat_v);
        if self.gpu_cache_versions == versions {
            return;
        }
        self.gpu_cache_versions = versions;
        self.gpu_cache_scratch.clear();
        self.sources
            .collect_cached_items(&mut self.gpu_cache_scratch);
        self.layered_sources
            .collect_cached_items(&mut self.gpu_cache_scratch);
        self.gpu_cache_scratch.sort_unstable();
        self.gpu_cache_scratch.dedup();
        self.scene.update_gpu_cache_states(&self.gpu_cache_scratch);
    }

    fn begin_frame(&mut self, time: Time, forward: bool) {
        self.sources.begin_frame(time, forward);
        self.layered_sources.set_playhead(time, forward);
        self.morphs.begin_frame();
        #[cfg(not(target_os = "android"))]
        self.manim.begin_frame();
    }

    fn retain_used_sources(&mut self) {
        self.morphs.retain_used();
        self.sources.retain_used();
        #[cfg(not(target_os = "android"))]
        self.manim.retain_used();
    }
}
