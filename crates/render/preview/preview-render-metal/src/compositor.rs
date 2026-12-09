use super::PreviewTexture;
use panko_core::Time;
use shrimply_preview_render_core::{
    CompositeAccuracy, FramePlan, Scene, ScopeSource, Source, capture::RgbaFrame,
    worker::PreviewSubmission,
};
use shrimply_project_document::project::{CanvasSize, ItemAddress, Project};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

const FRAME_POLL_INTERVAL: Duration = Duration::from_millis(1);

type ExternalMaskBuffers = Vec<(
    shrimply_visual_core::raster_modifiers::ExternalDependency,
    shrimply_render_metal::Buffer,
)>;
type RasterLayer = (
    shrimply_render_core::Nv12LayerParams,
    shrimply_render_metal::Buffer,
);
type ScopeTexture = (Arc<ItemAddress>, PreviewTexture);

/// Accurate frame capture with cooperative cancellation between GPU polls.
pub fn render_png_cancelable(
    project: &Project,
    time: Time,
    maximum_decoders: usize,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, String> {
    let mut renderer = Compositor::default();
    renderer.set_decoder_limit(maximum_decoders);
    renderer
        .render_accurate_rgba(project, time, cancelled, "Frame capture cancelled")?
        .png()
}

pub(super) struct Pending {
    request_id: u64,
    time: Time,
    accuracy: shrimply_preview_render_core::CompositeAccuracy,
    loading: bool,
    contains_live_input: bool,
    audio_analysis: shrimply_preview_render_core::FrameAudioAnalysis,
    buffer: shrimply_render_metal::Buffer,
    texture: Option<PreviewTexture>,
    scope: Option<ScopeTexture>,
    width: u32,
    height: u32,
    revision: u64,
    effect_submissions: Vec<shrimply_render_metal::Submission>,
}

impl Pending {
    pub(super) fn completed(&self) -> Result<bool, String> {
        objc2::rc::autoreleasepool(|_| {
            self.effect_submissions
                .iter()
                .try_fold(true, |ready, submission| {
                    submission.completed().map(|complete| ready && complete)
                })
        })
    }

    pub(super) fn loading(&self) -> bool {
        self.loading
    }

    pub(super) fn settled(&self) -> bool {
        self.accuracy.settled(self.loading)
    }

    pub(super) fn into_frame(
        self,
    ) -> (
        super::Frame,
        shrimply_preview_render_core::FrameAudioAnalysis,
    ) {
        (
            super::Frame {
                buffer: self.buffer,
                texture: self.texture.expect("Metal preview frame texture"),
                scope: self.scope,
                size: (self.width, self.height),
                contains_live_input: self.contains_live_input,
            },
            self.audio_analysis,
        )
    }
}

struct MaterializedMorphEndpoint {
    buffer: shrimply_render_metal::Buffer,
    parameters: shrimply_render_core::Nv12LayerParams,
}

enum RasterMorphState {
    Materializing {
        source: MaterializedMorphEndpoint,
        target: MaterializedMorphEndpoint,
        submissions: Vec<shrimply_render_metal::Submission>,
    },
    Estimating {
        source: MaterializedMorphEndpoint,
        target: MaterializedMorphEndpoint,
        receiver:
            mpsc::Receiver<Result<shrimply_visual_core::raster_morph::OpticalFlowField, String>>,
    },
    Ready {
        source: MaterializedMorphEndpoint,
        target: MaterializedMorphEndpoint,
        flow: shrimply_visual_core::raster_morph::OpticalFlowField,
    },
}

pub(super) struct Presented {
    pub request_id: u64,
    pub buffer: shrimply_render_metal::Buffer,
    pub size: (u32, u32),
    pub time: Time,
    pub accuracy: shrimply_preview_render_core::CompositeAccuracy,
    pub loading: bool,
}

#[derive(Default)]
pub(super) struct Compositor {
    pub(super) scene: Scene,
    manim_updates: Vec<shrimply_manim_state::Update>,
    compute: Option<shrimply_render_metal::Renderer>,
    ebi_gpu: Option<shrimply_visual_core::ebi::gpu::MetalOutput>,
    pending: Option<Pending>,
    queued: Option<(u64, FramePlan)>,
    presented: Option<Presented>,
    revision: u64,
    sources: super::sources::Sources,
    layered_sources: HashMap<(String, usize), shrimply_render_metal::Buffer>,
    used_layered_sources: HashSet<(String, usize)>,
    manim: Option<shrimply_manim_metal::Renderer>,
    gaussian: Option<shrimply_3dgs_metal::Renderer>,
    obj: Option<shrimply_render_3d_metal::Renderer>,
    manim_slots: HashMap<uuid::Uuid, usize>,
    next_manim_slot: usize,
    raster_morphs: HashMap<shrimply_preview_render_core::MorphCacheKey, RasterMorphState>,
    deferred_submissions: Vec<shrimply_render_metal::Submission>,
    sam2_analysis_target: Option<shrimply_visual_core::sam2::analysis::AnalysisTarget>,
    sam2_proxy_buffer: Option<shrimply_render_metal::Buffer>,
    sam2_proxy_ready: Option<Vec<u8>>,
    background_alpha: u8,
}

impl Compositor {
    pub fn set_decoder_limit(&mut self, maximum: usize) {
        self.scene.set_decoder_limit(maximum);
    }

    pub fn warmup(&mut self) -> Result<(), String> {
        let mut compute = shrimply_render_metal::Renderer::new()?;
        compute.warmup()?;
        self.compute = Some(compute);
        Ok(())
    }

    pub fn set_capture_target(&mut self, target: shrimply_preview_render_core::CaptureTarget) {
        if self.scene.set_capture_target(Some(target)) {
            self.invalidate();
        }
    }

    /// Polls a completed, accurate RGBA frame without blocking media or GPU work.
    pub(super) fn poll_accurate_rgba(
        &mut self,
        project: &Project,
        time: Time,
        expected_size: CanvasSize,
    ) -> Result<Option<RgbaFrame>, String> {
        self.poll_accurate_frame(project, time, expected_size)?
            .map(|frame| super::capture::rgba(&frame.buffer, frame.size))
            .transpose()
    }

    fn poll_accurate_frame(
        &mut self,
        project: &Project,
        time: Time,
        expected_size: CanvasSize,
    ) -> Result<Option<Presented>, String> {
        self.scene.set_strict_sources(true);
        self.update(project, time, 0)?;
        shrimply_manim_state::validate_render_updates(self.take_manim_updates())?;
        self.take_presented()
            .filter(|frame| {
                frame.time == time && !frame.loading && frame.accuracy.content_accurate()
            })
            .map(|frame| {
                if frame.size != (expected_size.width, expected_size.height) {
                    return Err("Captured image does not match the requested canvas size".into());
                }
                Ok(frame)
            })
            .transpose()
    }

    pub(super) fn render_accurate_rgba(
        &mut self,
        project: &Project,
        time: Time,
        cancelled: &AtomicBool,
        cancellation_message: &str,
    ) -> Result<RgbaFrame, String> {
        let frame = self.render_accurate_frame(project, time, cancelled, cancellation_message)?;
        super::capture::rgba(&frame.buffer, frame.size)
    }

    pub(super) fn render_to_video_frame(
        &mut self,
        project: &Project,
        time: Time,
        cancelled: &AtomicBool,
        output: &ffmpeg_next::frame::Video,
    ) -> Result<(), String> {
        let frame = self.render_accurate_frame(project, time, cancelled, "Export cancelled")?;
        self.compute
            .as_mut()
            .ok_or("Metal export renderer is unavailable")?
            .write_video(&frame.buffer, output)
    }

    fn render_accurate_frame(
        &mut self,
        project: &Project,
        time: Time,
        cancelled: &AtomicBool,
        cancellation_message: &str,
    ) -> Result<Presented, String> {
        loop {
            if cancelled.load(Ordering::Acquire) {
                return Err(cancellation_message.into());
            }
            if let Some(frame) = objc2::rc::autoreleasepool(|_| {
                self.poll_accurate_frame(project, time, project.canvas_size)
            })? {
                return Ok(frame);
            }
            std::thread::sleep(FRAME_POLL_INTERVAL);
        }
    }

    pub fn set_background_alpha(&mut self, background_alpha: u8) {
        if self.background_alpha != background_alpha {
            self.background_alpha = background_alpha;
            self.invalidate();
        }
    }

    pub fn set_sam2_analysis_target(
        &mut self,
        target: shrimply_visual_core::sam2::analysis::AnalysisTarget,
    ) {
        if self.sam2_analysis_target.as_ref() == Some(&target) {
            return;
        }
        self.invalidate();
        self.scene
            .set_capture_target(Some(shrimply_preview_render_core::CaptureTarget::Item(
                target.address.clone(),
            )));
        self.sam2_analysis_target = Some(target);
    }

    pub fn take_sam2_proxy(&mut self) -> Option<Vec<u8>> {
        self.sam2_proxy_ready.take()
    }

    pub fn request_project_frame(&mut self, audio_changed: bool) {
        self.scene.request_project_frame(audio_changed);
        self.raster_morphs.clear();
        self.queued = None;
    }

    pub fn invalidate(&mut self) {
        self.scene.invalidate();
        self.revision += 1;
        self.queued = None;
        self.presented = None;
        self.raster_morphs.clear();
        self.layered_sources.clear();
        self.used_layered_sources.clear();
        self.sam2_proxy_buffer = None;
        self.sam2_proxy_ready = None;
        // In-flight resources remain alive. The old complete frame stays visible
        // until a frame for the new project revision has actually completed.
    }

    pub fn take_presented(&mut self) -> Option<Presented> {
        self.presented.take()
    }

    pub fn take_manim_updates(&mut self) -> Vec<shrimply_manim_state::Update> {
        let mut updates = self.scene.take_manim_updates();
        updates.append(&mut self.manim_updates);
        updates
    }

    pub fn needs_update(&self) -> bool {
        self.pending.is_some()
            || self.queued.is_some()
            || !self.deferred_submissions.is_empty()
            || self.scene.needs_update()
    }
    pub fn poll_deferred(&mut self) -> Result<(), String> {
        objc2::rc::autoreleasepool(|_| {
            let mut deferred_submissions = Vec::with_capacity(self.deferred_submissions.len());
            for submission in std::mem::take(&mut self.deferred_submissions) {
                if !submission.completed()? {
                    deferred_submissions.push(submission);
                }
            }
            self.deferred_submissions = deferred_submissions;
            Ok(())
        })
    }

    pub fn render_preview(
        &mut self,
        project: &Project,
        time: Time,
        accuracy: shrimply_preview_render_core::CompositeAccuracy,
    ) -> Result<Option<PreviewSubmission<Pending>>, String> {
        objc2::rc::autoreleasepool(|_| {
            if let Some(plan) = self.scene.prepare(project, time, accuracy)? {
                self.queued = Some((0, plan));
            }
            let Some((_, plan)) = self.queued.take() else {
                return Ok(None);
            };
            if self.background_alpha == 0 && plan.can_clear_preview() {
                self.sources.begin_frame();
                self.layered_sources.clear();
                self.retain_used_sources(&HashSet::new());
                return Ok(Some(PreviewSubmission::Clear(plan.audio_analysis)));
            }
            Ok(self
                .render_plan(0, plan, true)?
                .map(PreviewSubmission::Frame))
        })
    }

    pub fn update(&mut self, project: &Project, time: Time, request_id: u64) -> Result<(), String> {
        self.poll_deferred()?;
        if let Some(pending) = self.pending.take() {
            if pending.completed()? {
                if pending.revision == self.revision {
                    if pending.loading {
                        self.sam2_proxy_buffer = None;
                    } else if let Some(proxy) = self.sam2_proxy_buffer.take() {
                        self.sam2_proxy_ready = Some(proxy.copy_bytes());
                    }
                    self.presented = Some(Presented {
                        request_id: pending.request_id,
                        time: pending.time,
                        accuracy: pending.accuracy,
                        loading: pending.loading,
                        buffer: pending.buffer,
                        size: (pending.width, pending.height),
                    });
                }
            } else {
                self.pending = Some(pending);
            }
        }
        if let Some(plan) = self
            .scene
            .prepare(project, time, CompositeAccuracy::FULLY_ACCURATE)?
        {
            self.queued = Some((request_id, plan));
        }
        if self.pending.is_some() {
            return Ok(());
        }
        let Some((request_id, plan)) = self.queued.take() else {
            return Ok(());
        };
        if let Some(pending) = self.render_plan(request_id, plan, false)? {
            self.pending = Some(pending);
        }
        Ok(())
    }

    fn render_plan(
        &mut self,
        request_id: u64,
        plan: FramePlan,
        display: bool,
    ) -> Result<Option<Pending>, String> {
        if self.compute.is_none() {
            self.compute = Some(shrimply_render_metal::Renderer::new()?);
        }
        let batched = display
            && plan.accuracy.continuous_playback()
            && plan.external_layers.is_empty()
            && plan
                .layers
                .iter()
                .any(|layer| matches!(layer.source, Source::Video(_)))
            && plan.layers.iter().all(|layer| {
                !layer.has_effects()
                    && layer.morph_scene.is_none()
                    && matches!(layer.source, Source::Video(_) | Source::Image(_))
                    && shrimply_render_core::normal_rgba_layer(&layer.parameters)
            });
        if batched {
            self.compute
                .as_mut()
                .expect("initialized Metal compositor")
                .begin_preview_encoding()?;
        }
        let result = self.encode_plan(request_id, plan, display);
        if batched {
            self.compute
                .as_mut()
                .expect("initialized Metal compositor")
                .finish_preview_encoding();
        }
        result
    }

    fn encode_plan(
        &mut self,
        request_id: u64,
        plan: FramePlan,
        display: bool,
    ) -> Result<Option<Pending>, String> {
        let mut effect_submissions = Vec::new();
        self.sources.begin_frame();
        let mut used_manim = HashSet::new();
        self.used_layered_sources.clear();
        let mut external_masks = ExternalMaskBuffers::new();
        for external in &plan.external_layers {
            let Some(layers) = self.render_layers(
                &external.layers,
                (plan.width, plan.height),
                &external_masks,
                &mut effect_submissions,
                &mut used_manim,
                None,
            )?
            else {
                self.deferred_submissions.append(&mut effect_submissions);
                self.queued = Some((request_id, plan));
                return Ok(None);
            };
            let (buffer, submission) = self
                .compute
                .as_mut()
                .expect("initialized Metal compositor")
                .composite_buffers(&layers, plan.width, plan.height, 0)?
                .into_parts();
            effect_submissions.push(submission);
            external_masks.push((external.dependency.clone(), buffer));
        }
        let mut scope = None;
        let rendered = self.render_layers(
            &plan.layers,
            (plan.width, plan.height),
            &external_masks,
            &mut effect_submissions,
            &mut used_manim,
            display.then_some(&mut scope),
        )?;
        self.layered_sources
            .retain(|key, _| self.used_layered_sources.contains(key));
        let Some(mut layers) = rendered else {
            self.deferred_submissions.append(&mut effect_submissions);
            self.queued = Some((request_id, plan));
            return Ok(None);
        };
        effect_submissions.append(&mut self.deferred_submissions);
        self.retain_used_sources(&used_manim);
        let compute = self.compute.as_mut().expect("initialized Metal compositor");
        let background = u32::from(self.background_alpha) << 24;
        let buffer = if shrimply_preview_render_core::math::can_use_layer_buffer(&plan, background)
            && (display || matches!(plan.layers[0].source, Source::Image(_)))
        {
            layers.swap_remove(0).1
        } else {
            if display && plan.accuracy.continuous_playback() && !plan.accuracy.content_accurate() {
                self.sources.reuse_still_samples(
                    compute,
                    &plan.layers,
                    &mut layers,
                    [plan.width, plan.height],
                    &mut effect_submissions,
                )?;
            }
            let (buffer, submission) = compute
                .composite_buffers(&layers, plan.width, plan.height, background)?
                .into_parts();
            effect_submissions.push(submission);
            buffer
        };
        let texture = if display {
            let (texture, presentation) =
                compute.presentation_texture(&buffer, (plan.width, plan.height), true)?;
            effect_submissions.push(presentation);
            Some(texture)
        } else {
            None
        };
        let scope = if let Some((parameters, source)) = scope
            && let Some(target) = self.scene.scope_target.clone()
        {
            let size = (parameters.source_width, parameters.source_height);
            let view = if size == (plan.width, plan.height)
                && std::ptr::eq(&**source.metal(), &**buffer.metal())
            {
                texture.clone().expect("display texture for selected clip")
            } else {
                let (view, submission) = compute.presentation_texture(&source, size, false)?;
                effect_submissions.push(submission);
                view
            };
            Some((target, view))
        } else {
            None
        };
        Ok(Some(Pending {
            request_id,
            time: plan.time,
            accuracy: plan.accuracy,
            loading: plan.loading,
            contains_live_input: plan.contains_live_input,
            audio_analysis: plan.audio_analysis,
            buffer,
            texture,
            scope,
            width: plan.width,
            height: plan.height,
            revision: self.revision,
            effect_submissions,
        }))
    }

    fn retain_used_sources(&mut self, used_manim: &HashSet<uuid::Uuid>) {
        self.sources.retain_used();
        self.manim_slots
            .retain(|item_id, _| used_manim.contains(item_id));
        if let Some(manim) = &mut self.manim {
            let active = self.manim_slots.values().copied().collect::<Vec<_>>();
            manim.retain_slots(&active);
        }
    }

    fn render_layers(
        &mut self,
        source_layers: &[shrimply_preview_render_core::Layer],
        size: (u32, u32),
        external_masks: &ExternalMaskBuffers,
        effect_submissions: &mut Vec<shrimply_render_metal::Submission>,
        used_manim: &mut HashSet<uuid::Uuid>,
        mut scope: Option<&mut Option<RasterLayer>>,
    ) -> Result<Option<Vec<RasterLayer>>, String> {
        let mut layers = Vec::with_capacity(source_layers.len());
        for layer in source_layers {
            if let Source::RasterMorph(morph) = &layer.source {
                let Some(mut rendered) = self.render_raster_morph(
                    morph,
                    size,
                    external_masks,
                    used_manim,
                    effect_submissions,
                )?
                else {
                    return Ok(None);
                };
                if let Some(scope) = scope.as_deref_mut()
                    && let Some(index) = morph.scope_endpoint_index()
                {
                    *scope = Some(rendered[index].clone());
                }
                layers.append(&mut rendered);
                continue;
            }
            let mut generated_region = None;
            let (mut buffer, rgba_pitch) = match &layer.source {
                Source::Generated(frame) => {
                    let bounded = frame.canvas_bounds_supported() && layer.accepts_bounded_canvas();
                    let compute = self.compute.as_mut().expect("initialized Metal compositor");
                    if self.ebi_gpu.is_none() {
                        self.ebi_gpu =
                            Some(shrimply_visual_core::ebi::gpu::MetalOutput::new(compute)?);
                    }
                    let ((buffer, pitch), region) = self
                        .ebi_gpu
                        .as_mut()
                        .expect("Metal canvas renderer")
                        .render(compute, frame, bounded)?;
                    generated_region = bounded.then_some(region);
                    (buffer, Some(pitch))
                }
                Source::Group(children) => {
                    let Some(children) = self.render_layers(
                        children,
                        size,
                        external_masks,
                        effect_submissions,
                        used_manim,
                        scope.as_deref_mut(),
                    )?
                    else {
                        return Ok(None);
                    };
                    let (buffer, submission) = self
                        .compute
                        .as_mut()
                        .expect("initialized Metal compositor")
                        .composite_buffers(&children, size.0, size.1, 0)?
                        .into_parts();
                    effect_submissions.push(submission);
                    (buffer, None)
                }

                Source::Background(uniforms) => {
                    let (buffer, submission) = self
                        .compute
                        .as_mut()
                        .expect("initialized Metal compositor")
                        .background(uniforms)?;
                    effect_submissions.push(submission);
                    (buffer, None)
                }
                Source::Image(image) => (
                    self.sources.image(
                        self.compute.as_ref().expect("initialized Metal compositor"),
                        image,
                    )?,
                    None,
                ),
                Source::LivePreview(frame) => match &frame.pixels {
                    shrimply_preview_render_core::LivePreviewPixels::Rgba(rgba) => (
                        self.sources.live_rgba(
                            self.compute.as_ref().expect("initialized Metal compositor"),
                            frame.serial,
                            rgba,
                        )?,
                        None,
                    ),
                    shrimply_preview_render_core::LivePreviewPixels::Native(_) => {
                        return Err("Unsupported native live preview frame on Metal".into());
                    }
                },
                Source::Video(video) => (
                    self.sources.video(
                        self.compute.as_mut().expect("initialized Metal compositor"),
                        video,
                    )?,
                    None,
                ),
                Source::LayeredImage(plan) => (
                    crate::layered_image::composite(
                        self.compute
                            .as_mut()
                            .ok_or("Metal renderer is unavailable for LayeredImage")?,
                        plan,
                        &mut self.layered_sources,
                        &mut self.used_layered_sources,
                        effect_submissions,
                    )?,
                    None,
                ),
                Source::Gaussian(plan) => {
                    if self.gaussian.is_none() {
                        self.gaussian = Some(shrimply_3dgs_metal::Renderer::new(
                            self.compute.as_ref().expect("initialized Metal compositor"),
                        )?);
                    }
                    let rendered = self
                        .gaussian
                        .as_mut()
                        .expect("initialized Gaussian Metal renderer")
                        .render(
                            self.compute.as_ref().expect("initialized Metal compositor"),
                            &plan.session,
                            plan.width,
                            plan.height,
                            &plan.params,
                        )?;
                    (rendered.buffer, Some(rendered.row_bytes))
                }
                Source::Obj(plan) => {
                    let composite_background = if layers.is_empty() {
                        None
                    } else {
                        let (buffer, submission) = self
                            .compute
                            .as_mut()
                            .expect("initialized Metal compositor")
                            .composite_buffers(&layers, size.0, size.1, 0)?
                            .into_parts();
                        effect_submissions.push(submission);
                        Some(buffer)
                    };
                    if self.obj.is_none() {
                        self.obj = Some(shrimply_render_3d_metal::Renderer::new(
                            self.compute.as_ref().expect("initialized Metal compositor"),
                        )?);
                    }
                    let rendered = self
                        .obj
                        .as_mut()
                        .expect("initialized OBJ Metal renderer")
                        .render(
                            self.compute.as_ref().expect("initialized Metal compositor"),
                            plan,
                            composite_background.as_ref().map(|buffer| {
                                shrimply_render_3d_metal::CompositeBackground {
                                    buffer,
                                    width: size.0,
                                    height: size.1,
                                }
                            }),
                        )?;
                    (rendered.buffer, Some(rendered.row_bytes))
                }
                Source::Manim(frame) => {
                    used_manim.insert(frame.item_id);
                    let slot = if let Some(slot) = self.manim_slots.get(&frame.item_id) {
                        *slot
                    } else {
                        let slot = self.next_manim_slot;
                        self.next_manim_slot = self
                            .next_manim_slot
                            .checked_add(1)
                            .expect("Manim render slot overflow");
                        self.manim_slots.insert(frame.item_id, slot);
                        slot
                    };
                    let rendered = (|| {
                        if self.manim.is_none() {
                            self.manim = Some(shrimply_manim_metal::Renderer::new(
                                self.compute.as_ref().expect("initialized Metal compositor"),
                            )?);
                        }
                        self.manim
                            .as_mut()
                            .expect("initialized Manim Metal renderer")
                            .render(
                                self.compute.as_ref().expect("initialized Metal compositor"),
                                slot,
                                &frame.prepared,
                                frame.frame_index,
                            )
                    })();
                    let rendered = match rendered {
                        Ok(rendered) => {
                            self.manim_updates.push(frame.source.error(None));
                            rendered
                        }
                        Err(error) => {
                            self.manim_updates
                                .push(frame.source.error(Some(error.clone())));
                            return Err(error);
                        }
                    };
                    (rendered.buffer, Some(rendered.row_bytes))
                }
                Source::RasterMorph(_) => unreachable!("handled before source rendering"),
            };
            let mut parameters = layer.parameters;
            if let Some(region) = generated_region {
                shrimply_render_core::place_canvas_region(&mut parameters, region);
            }
            if let Some(rgba_pitch) = rgba_pitch {
                parameters.rgba_pitch = rgba_pitch;
                let packed_pitch = parameters.source_width as usize * size_of::<u32>();
                if rgba_pitch != packed_pitch {
                    let mut source = parameters;
                    source.inverse = shrimply_render_core::math::Mat3::IDENTITY;
                    source.opacity = 1.0;
                    source.blend_mode = shrimply_render_core::LayerBlendMode::Normal;
                    source.sample_method = shrimply_render_core::VideoSampleMethod::Nearest;
                    let (packed, submission) = self
                        .compute
                        .as_mut()
                        .expect("initialized Metal compositor")
                        .composite_buffers(
                            &[(source, buffer)],
                            parameters.source_width,
                            parameters.source_height,
                            0,
                        )?
                        .into_parts();
                    effect_submissions.push(submission);
                    buffer = packed;
                    parameters.rgba_pitch = packed_pitch;
                }
            }
            let rendered = if generated_region.is_some() {
                (parameters, buffer)
            } else {
                let renderer = self.compute.as_mut().expect("initialized Metal compositor");
                let (mut parameters, buffer) = super::effects::apply_layer(
                    renderer,
                    layer,
                    (parameters, buffer),
                    super::effects::LayerResources {
                        sources: &mut self.sources,
                        external_masks,
                        canvas_size: size,
                        sam2_target: self.sam2_analysis_target.as_ref(),
                        sam2_proxy: &mut self.sam2_proxy_buffer,
                    },
                    effect_submissions,
                )?;
                if matches!(layer.source, Source::Video(_)) && !layer.has_effects() {
                    parameters.kind = shrimply_render_core::LayerKind::RgbaOpaque;
                }
                (parameters, buffer)
            };
            if let Some(scope) = scope.as_deref_mut() {
                match &layer.scope_source {
                    Some(ScopeSource::Current) => *scope = Some(rendered.clone()),
                    Some(ScopeSource::VectorMorphEndpoint(endpoint)) => {
                        if self
                            .render_layers(
                                std::slice::from_ref(endpoint.as_ref()),
                                size,
                                external_masks,
                                effect_submissions,
                                used_manim,
                                Some(scope),
                            )?
                            .is_none()
                        {
                            return Ok(None);
                        }
                    }
                    None => {}
                }
            }
            layers.push(rendered);
        }
        Ok(Some(layers))
    }

    fn render_raster_morph(
        &mut self,
        morph: &shrimply_preview_render_core::RasterMorph,
        size: (u32, u32),
        external_masks: &ExternalMaskBuffers,
        used_manim: &mut HashSet<uuid::Uuid>,
        final_submissions: &mut Vec<shrimply_render_metal::Submission>,
    ) -> Result<
        Option<
            Vec<(
                shrimply_render_core::Nv12LayerParams,
                shrimply_render_metal::Buffer,
            )>,
        >,
        String,
    > {
        let state = self.raster_morphs.remove(&morph.key);
        let state = match state {
            None => {
                let mut submissions = Vec::new();
                let source = self.materialize_morph_endpoint(
                    &morph.outgoing,
                    size,
                    external_masks,
                    &mut submissions,
                    used_manim,
                )?;
                let target = self.materialize_morph_endpoint(
                    &morph.incoming,
                    size,
                    external_masks,
                    &mut submissions,
                    used_manim,
                )?;
                RasterMorphState::Materializing {
                    source,
                    target,
                    submissions,
                }
            }
            Some(state) => state,
        };
        let state = match state {
            RasterMorphState::Materializing {
                source,
                target,
                submissions,
            } => {
                let complete = submissions.iter().try_fold(true, |complete, submission| {
                    submission.completed().map(|ready| complete && ready)
                })?;
                if !complete {
                    self.raster_morphs.insert(
                        morph.key.clone(),
                        RasterMorphState::Materializing {
                            source,
                            target,
                            submissions,
                        },
                    );
                    return Ok(None);
                }
                let source_bytes = source.buffer.copy_bytes();
                let target_bytes = target.buffer.copy_bytes();
                let (sender, receiver) = mpsc::channel();
                let (width, height) = size;
                std::thread::Builder::new()
                    .name("preview-morph-flow".into())
                    .spawn(move || {
                        let result = shrimply_affine_l1_stabilization::flow_metal::estimate_rgba(
                            &source_bytes,
                            &target_bytes,
                            width,
                            height,
                        );
                        let _ = sender.send(result);
                    })
                    .map_err(|error| {
                        format!("Could not start Morph optical-flow worker: {error}")
                    })?;
                RasterMorphState::Estimating {
                    source,
                    target,
                    receiver,
                }
            }
            state => state,
        };
        let state = match state {
            RasterMorphState::Estimating {
                source,
                target,
                receiver,
            } => match receiver.try_recv() {
                Ok(Ok(flow)) => RasterMorphState::Ready {
                    source,
                    target,
                    flow,
                },
                Ok(Err(error)) => return Err(error),
                Err(TryRecvError::Empty) => {
                    self.raster_morphs.insert(
                        morph.key.clone(),
                        RasterMorphState::Estimating {
                            source,
                            target,
                            receiver,
                        },
                    );
                    return Ok(None);
                }
                Err(TryRecvError::Disconnected) => {
                    return Err("Morph optical-flow worker disconnected".into());
                }
            },
            state => state,
        };
        let RasterMorphState::Ready {
            source,
            target,
            flow,
        } = state
        else {
            unreachable!("pending Morph states returned before rendering")
        };
        let presentation = flow.presentation(morph.progress);
        let source_offsets = presentation
            .source_offsets
            .iter()
            .map(|offset| offset.to_array())
            .collect::<Vec<_>>();
        let target_offsets = presentation
            .target_offsets
            .iter()
            .map(|offset| offset.to_array())
            .collect::<Vec<_>>();
        let renderer = self.compute.as_mut().expect("initialized Metal compositor");
        let (source_output, source_submission) = renderer.mesh_flow(
            source.buffer.clone(),
            size.0,
            size.1,
            presentation.grid_size.x,
            presentation.grid_size.y,
            &source_offsets,
        )?;
        let (target_output, target_submission) = renderer.mesh_flow(
            target.buffer.clone(),
            size.0,
            size.1,
            presentation.grid_size.x,
            presentation.grid_size.y,
            &target_offsets,
        )?;
        final_submissions.push(source_submission);
        final_submissions.push(target_submission);
        let source_parameters = source.parameters;
        let mut target_parameters = target.parameters;
        target_parameters.opacity *= presentation.target_opacity;
        if morph.cacheable {
            self.raster_morphs.insert(
                morph.key.clone(),
                RasterMorphState::Ready {
                    source,
                    target,
                    flow,
                },
            );
        }
        Ok(Some(vec![
            (source_parameters, source_output),
            (target_parameters, target_output),
        ]))
    }

    fn materialize_morph_endpoint(
        &mut self,
        layer: &shrimply_preview_render_core::Layer,
        size: (u32, u32),
        external_masks: &ExternalMaskBuffers,
        submissions: &mut Vec<shrimply_render_metal::Submission>,
        used_manim: &mut HashSet<uuid::Uuid>,
    ) -> Result<MaterializedMorphEndpoint, String> {
        let Some(mut rendered) = self.render_layers(
            std::slice::from_ref(layer),
            size,
            external_masks,
            submissions,
            used_manim,
            None,
        )?
        else {
            return Err("Nested raster Morph endpoints are unsupported".into());
        };
        if rendered.len() != 1 {
            return Err("Morph endpoint did not produce one composited layer".into());
        }
        let (parameters, buffer) = rendered.pop().expect("one Morph endpoint layer");
        let (source, baked) =
            shrimply_render_core::effects::materialization(parameters, size.0, size.1);
        let (buffer, submission) = self
            .compute
            .as_mut()
            .expect("initialized Metal compositor")
            .composite_buffers(&[(source, buffer)], size.0, size.1, 0)?
            .into_parts();
        submissions.push(submission);
        Ok(MaterializedMorphEndpoint {
            buffer,
            parameters: baked,
        })
    }
}

pub(super) struct Sam2ProxyFrameSource {
    compositor: Compositor,
    request_id: u64,
    position: Option<Time>,
}

impl Sam2ProxyFrameSource {
    pub(super) fn new() -> Result<Self, String> {
        Ok(Self {
            compositor: Compositor::default(),
            request_id: 0,
            position: None,
        })
    }
}

impl shrimply_visual_core::sam2::analysis::ProxyFrameSource for Sam2ProxyFrameSource {
    fn frame(
        &mut self,
        request: shrimply_visual_core::sam2::analysis::ProxyFrameRequest<'_>,
    ) -> Result<shrimply_visual_core::sam2::analysis::ProxyFrameStatus, String> {
        self.compositor
            .set_sam2_analysis_target(request.target.clone());
        if self.position != Some(request.timeline_position) {
            self.position = Some(request.timeline_position);
            self.request_id = self.request_id.wrapping_add(1);
        }
        objc2::rc::autoreleasepool(|_| {
            self.compositor
                .update(request.project, request.timeline_position, self.request_id)?;
            shrimply_manim_state::validate_render_updates(self.compositor.take_manim_updates())?;
            if let Some(rgba) = self.compositor.take_sam2_proxy() {
                let _ = self.compositor.take_presented();
                return Ok(shrimply_visual_core::sam2::analysis::ProxyFrameStatus::Ready(rgba));
            }
            if self.compositor.take_presented().is_some_and(|presented| {
                presented.request_id == self.request_id && !presented.loading
            }) {
                return Err("SAM2 modifier did not capture a Metal proxy frame".to_string());
            }
            Ok(shrimply_visual_core::sam2::analysis::ProxyFrameStatus::Pending)
        })
    }
}
