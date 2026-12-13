use super::PreviewTexture;
use crate::gpu::{Buffer, Renderer, Submission};
use crate::gpu_compositor::{
    Backend, ExternalMasks, GeneratedOutput, RasterLayer, Shared, materialize_morph_endpoint,
    render_external_masks, render_layers,
};
use panko_core::Time;
use shrimply_preview_render_core::{
    CaptureTarget, CompositeAccuracy, FrameAudioAnalysis, FrameContent, FramePlan, ManimFrame,
    MorphCacheKey, RasterMorph, Scene, Source, capture::RgbaFrame, worker::PreviewSubmission,
};
use shrimply_project_document::project::{CanvasSize, ItemAddress, Project};
use shrimply_visual_core::{
    ebi::gpu::MetalOutput,
    gaussian::Prepared as GaussianPlan,
    generated::{CanvasExtent, GeneratedFrame, Region},
    layered_image::Prepared as LayeredImagePlan,
    obj::Prepared as ObjPlan,
    raster_morph::OpticalFlowField,
    sam2::analysis::{AnalysisTarget, ProxyFrameRequest, ProxyFrameSource, ProxyFrameStatus},
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

const FRAME_POLL_INTERVAL: Duration = Duration::from_millis(1);

fn render_generated_metal(
    renderer: &mut Renderer,
    output: &mut Option<MetalOutput>,
    frame: &GeneratedFrame,
    extent: CanvasExtent,
) -> Result<((Buffer, usize), Region), String> {
    if output.is_none() {
        *output = Some(MetalOutput::new(renderer)?);
    }
    output
        .as_mut()
        .expect("Metal canvas renderer")
        .render(renderer, frame, extent)
}

/// Accurate frame capture with cooperative cancellation between GPU polls.
pub fn render_target_rgba(
    project: &Project,
    time: Time,
    target: Option<CaptureTarget>,
    maximum_decoders: usize,
    cancelled: &AtomicBool,
) -> Result<RgbaFrame, String> {
    let mut renderer = Compositor::default();
    renderer.set_decoder_limit(maximum_decoders);
    if let Some(target) = target {
        renderer.set_capture_target(target);
    }
    renderer.render_accurate_rgba(project, time, cancelled, "Frame capture cancelled")
}

pub(super) struct Pending {
    request_id: u64,
    time: Time,
    accuracy: CompositeAccuracy,
    loading: bool,
    content: FrameContent,
    audio_analysis: FrameAudioAnalysis,
    buffer: Buffer,
    texture: Option<PreviewTexture>,
    scope: Option<(Arc<ItemAddress>, PreviewTexture)>,
    ebi_sources: Arc<shrimply_visual_core::ebi::inspection::FrameSources>,
    width: u32,
    height: u32,
    revision: u64,
    effect_submissions: Vec<Submission>,
}

impl Pending {
    pub(super) fn completed(&self) -> Result<bool, String> {
        objc2::rc::autoreleasepool(|_| {
            self.effect_submissions
                .iter()
                .try_fold(true, |ready, s| s.completed().map(|done| ready && done))
        })
    }
    pub(super) fn loading(&self) -> bool {
        self.loading
    }
    pub(super) fn settled(&self) -> bool {
        self.accuracy.settled(self.loading)
    }
    pub(super) fn into_frame(self) -> (super::Frame, FrameAudioAnalysis) {
        (
            super::Frame {
                buffer: self.buffer,
                texture: self.texture.expect("Metal preview frame texture"),
                scope: self.scope,
                ebi_sources: self.ebi_sources,
                size: (self.width, self.height),
                content: self.content,
            },
            self.audio_analysis,
        )
    }
}

enum RasterMorphState {
    Materializing {
        source: RasterLayer,
        target: RasterLayer,
        submissions: Vec<Submission>,
    },
    Estimating {
        source: RasterLayer,
        target: RasterLayer,
        receiver: mpsc::Receiver<Result<OpticalFlowField, String>>,
    },
    Ready {
        source: RasterLayer,
        target: RasterLayer,
        flow: OpticalFlowField,
    },
}

pub(super) struct Presented {
    pub request_id: u64,
    pub buffer: Buffer,
    pub size: (u32, u32),
    pub time: Time,
    pub accuracy: CompositeAccuracy,
    pub loading: bool,
}

#[derive(Default)]
pub(super) struct Compositor {
    pub(super) scene: Scene,
    manim_updates: Vec<shrimply_manim_state::Update>,
    compute: Option<Renderer>,
    ebi_gpu: Option<MetalOutput>,
    pending: Option<Pending>,
    queued: Option<(u64, FramePlan)>,
    presented: Option<Presented>,
    revision: u64,
    sources: super::sources::Sources,
    layered_sources: crate::layered_image::SourceCache,
    used_layered_sources: HashSet<String>,
    manim: Option<shrimply_manim_metal::Renderer>,
    gaussian: Option<shrimply_3dgs_metal::Renderer>,
    obj: Option<shrimply_render_3d_metal::Renderer>,
    manim_slots: HashMap<uuid::Uuid, usize>,
    used_manim: HashSet<uuid::Uuid>,
    next_manim_slot: usize,
    raster_morphs: HashMap<MorphCacheKey, RasterMorphState>,
    deferred_submissions: Vec<Submission>,
    sam2_analysis_target: Option<AnalysisTarget>,
    sam2_proxy_buffer: Option<Buffer>,
    sam2_proxy_ready: Option<Vec<u8>>,
    background_alpha: u8,
}

impl Backend for Compositor {
    fn shared(&mut self) -> Shared<'_> {
        Shared {
            renderer: self.compute.as_mut().expect("initialized Metal compositor"),
            sources: &mut self.sources,
            sam2_target: self.sam2_analysis_target.as_ref(),
            sam2_proxy: &mut self.sam2_proxy_buffer,
        }
    }

    fn render_generated(
        &mut self,
        frame: &GeneratedFrame,
        extent: CanvasExtent,
        _submissions: &mut Vec<Submission>,
    ) -> Result<GeneratedOutput, String> {
        let renderer = self.compute.as_mut().expect("initialized Metal compositor");
        let ((buffer, pitch), region) =
            render_generated_metal(renderer, &mut self.ebi_gpu, frame, extent)?;
        Ok(GeneratedOutput {
            buffer,
            pitch: Some(pitch),
            region,
            sampling: None,
        })
    }

    fn render_layered_image(
        &mut self,
        plan: &LayeredImagePlan,
        submissions: &mut Vec<Submission>,
    ) -> Result<Buffer, String> {
        let renderer = self
            .compute
            .as_mut()
            .ok_or("Metal renderer is unavailable for LayeredImage")?;
        crate::layered_image::composite(
            renderer,
            plan,
            &mut self.layered_sources,
            &mut self.used_layered_sources,
            submissions,
            |renderer, frame, _| {
                render_generated_metal(renderer, &mut self.ebi_gpu, frame, CanvasExtent::Full)
                    .map(|(output, _)| output)
            },
        )
    }

    fn render_live_native(
        &mut self,
        _frame: &shrimply_preview_render_core::LivePreviewFrame,
        _submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, bool), String> {
        Err("Unsupported native live preview frame on Metal".into())
    }

    fn render_gaussian(
        &mut self,
        plan: &GaussianPlan,
        submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, Option<usize>), String> {
        let renderer = self.compute.as_ref().expect("initialized Metal compositor");
        if self.gaussian.is_none() {
            self.gaussian = Some(shrimply_3dgs_metal::Renderer::new(renderer)?);
        }
        let rendered = self
            .gaussian
            .as_mut()
            .expect("Gaussian Metal renderer")
            .render(
                renderer,
                &plan.session,
                plan.width,
                plan.height,
                &plan.params,
            )?;
        submissions.push(rendered.submission);
        Ok((rendered.buffer, Some(rendered.row_bytes)))
    }

    fn render_obj(
        &mut self,
        plan: &ObjPlan,
        background: Option<&Buffer>,
        size: (u32, u32),
        submissions: &mut Vec<Submission>,
    ) -> Result<(Buffer, Option<usize>), String> {
        let renderer = self.compute.as_ref().expect("initialized Metal compositor");
        if self.obj.is_none() {
            self.obj = Some(shrimply_render_3d_metal::Renderer::new(renderer)?);
        }
        let rendered = self.obj.as_mut().expect("OBJ Metal renderer").render(
            renderer,
            plan,
            background.map(|buffer| shrimply_render_3d_metal::CompositeBackground {
                buffer,
                width: size.0,
                height: size.1,
            }),
        )?;
        submissions.push(rendered.submission);
        Ok((rendered.buffer, Some(rendered.row_bytes)))
    }

    fn render_manim(&mut self, frame: &ManimFrame) -> Result<(Buffer, Option<usize>), String> {
        self.used_manim.insert(frame.item_id);
        let slot = *self.manim_slots.entry(frame.item_id).or_insert_with(|| {
            let slot = self.next_manim_slot;
            self.next_manim_slot = slot.checked_add(1).expect("Manim render slot overflow");
            slot
        });
        let renderer = self.compute.as_ref().expect("initialized Metal compositor");
        let rendered = (|| {
            if self.manim.is_none() {
                self.manim = Some(shrimply_manim_metal::Renderer::new(renderer)?);
            }
            self.manim.as_mut().expect("Manim Metal renderer").render(
                renderer,
                slot,
                &frame.prepared,
                frame.frame_index,
            )
        })();
        self.manim_updates
            .push(frame.source.error(rendered.as_ref().err().cloned()));
        let rendered = rendered?;
        Ok((rendered.buffer, Some(rendered.row_bytes)))
    }

    fn render_raster_morph(
        &mut self,
        morph: &RasterMorph,
        size: (u32, u32),
        external_masks: &ExternalMasks,
        final_submissions: &mut Vec<Submission>,
    ) -> Result<Option<Vec<RasterLayer>>, String> {
        let state = match self.raster_morphs.remove(&morph.key) {
            Some(state) => state,
            None => {
                let mut submissions = Vec::new();
                let source = materialize_morph_endpoint(
                    self,
                    &morph.outgoing,
                    size,
                    external_masks,
                    &mut submissions,
                )?;
                let target = materialize_morph_endpoint(
                    self,
                    &morph.incoming,
                    size,
                    external_masks,
                    &mut submissions,
                )?;
                RasterMorphState::Materializing {
                    source,
                    target,
                    submissions,
                }
            }
        };
        let state = match state {
            RasterMorphState::Materializing {
                source,
                target,
                submissions,
            } => {
                if !submissions
                    .iter()
                    .try_fold(true, |done, s| s.completed().map(|r| done && r))?
                {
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
                let source_bytes = source.1.copy_bytes();
                let target_bytes = target.1.copy_bytes();
                let (sender, receiver) = mpsc::channel();
                let (width, height) = size;
                std::thread::Builder::new()
                    .name("preview-morph-flow".into())
                    .spawn(move || {
                        let _ = sender.send(
                            shrimply_affine_l1_stabilization::flow_metal::estimate_rgba(
                                &source_bytes,
                                &target_bytes,
                                width,
                                height,
                            ),
                        );
                    })
                    .map_err(|e| format!("Could not start Morph optical-flow worker: {e}"))?;
                RasterMorphState::Estimating {
                    source,
                    target,
                    receiver,
                }
            }
            state => state,
        };
        let RasterMorphState::Ready {
            source,
            target,
            flow,
        } = (match state {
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
        })
        else {
            unreachable!("pending Morph states returned before rendering")
        };
        let presentation = flow.presentation(morph.progress);
        let source_offsets: Vec<_> = presentation
            .source_offsets
            .iter()
            .map(|o| o.to_array())
            .collect();
        let target_offsets: Vec<_> = presentation
            .target_offsets
            .iter()
            .map(|o| o.to_array())
            .collect();
        let renderer = self.compute.as_mut().expect("initialized Metal compositor");
        let (source_output, source_submission) = renderer.mesh_flow(
            source.1.clone(),
            size.0,
            size.1,
            presentation.grid_size.x,
            presentation.grid_size.y,
            &source_offsets,
        )?;
        let (target_output, target_submission) = renderer.mesh_flow(
            target.1.clone(),
            size.0,
            size.1,
            presentation.grid_size.x,
            presentation.grid_size.y,
            &target_offsets,
        )?;
        final_submissions.push(source_submission);
        final_submissions.push(target_submission);
        let source_parameters = source.0;
        let mut target_parameters = target.0;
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
}

impl Compositor {
    pub fn set_decoder_limit(&mut self, maximum: usize) {
        self.scene.set_decoder_limit(maximum);
    }

    pub fn warmup(&mut self) -> Result<(), String> {
        let mut compute = Renderer::new()?;
        compute.warmup()?;
        self.compute = Some(compute);
        Ok(())
    }

    pub fn set_capture_target(&mut self, target: CaptureTarget) {
        if self.scene.set_capture_target(Some(target)) {
            self.invalidate();
        }
    }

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
        self.presented
            .take()
            .filter(|f| f.time == time && !f.loading && f.accuracy.content_accurate())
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

    pub fn set_sam2_analysis_target(&mut self, target: AnalysisTarget) {
        if self.sam2_analysis_target.as_ref() == Some(&target) {
            return;
        }
        self.invalidate();
        self.scene
            .set_capture_target(Some(CaptureTarget::Item(target.address.clone())));
        self.sam2_analysis_target = Some(target);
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
            let mut remaining = Vec::with_capacity(self.deferred_submissions.len());
            for submission in std::mem::take(&mut self.deferred_submissions) {
                if !submission.completed()? {
                    remaining.push(submission);
                }
            }
            self.deferred_submissions = remaining;
            Ok(())
        })
    }

    pub fn render_preview(
        &mut self,
        project: &Project,
        time: Time,
        accuracy: CompositeAccuracy,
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
                self.used_manim.clear();
                self.retain_used_sources();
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
        if let Some((request_id, plan)) = self.queued.take()
            && let Some(pending) = self.render_plan(request_id, plan, false)?
        {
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
            self.compute = Some(Renderer::new()?);
        }
        let mut effect_submissions = Vec::new();
        self.sources.begin_frame();
        self.used_manim.clear();
        self.used_layered_sources.clear();
        let size = (plan.width, plan.height);
        let Some(external_masks) =
            render_external_masks(self, &plan.external_layers, size, &mut effect_submissions)?
        else {
            self.deferred_submissions.append(&mut effect_submissions);
            self.queued = Some((request_id, plan));
            return Ok(None);
        };
        let mut scope = None;
        let rendered = render_layers(
            self,
            &plan.layers,
            size,
            &external_masks,
            &mut effect_submissions,
            display.then_some(&mut scope),
            None,
        )?;
        self.layered_sources
            .retain(|source, _| self.used_layered_sources.contains(source));
        let Some(mut layers) = rendered else {
            self.deferred_submissions.append(&mut effect_submissions);
            self.queued = Some((request_id, plan));
            return Ok(None);
        };
        effect_submissions.append(&mut self.deferred_submissions);
        self.retain_used_sources();
        let compute = self.compute.as_mut().expect("initialized Metal compositor");
        let background = u32::from(self.background_alpha) << 24;
        let buffer = if shrimply_preview_render_core::math::can_use_layer_buffer(&plan, background)
            && (display || matches!(plan.layers[0].source, Source::Image(_)))
        {
            layers.swap_remove(0).1
        } else {
            if display && plan.accuracy.realtime_playback() {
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
            let (texture, presentation) = compute.presentation_texture(&buffer, size, true)?;
            effect_submissions.push(presentation);
            Some(texture)
        } else {
            None
        };
        let scope = if let Some((parameters, source)) = scope
            && let Some(target) = self.scene.scope_target.clone()
        {
            let scope_size = (parameters.source_width, parameters.source_height);
            let view = if scope_size == size && std::ptr::eq(&**source.metal(), &**buffer.metal()) {
                texture.clone().expect("display texture for selected clip")
            } else {
                let (view, submission) =
                    compute.presentation_texture(&source, scope_size, false)?;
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
            content: plan.content,
            audio_analysis: plan.audio_analysis,
            buffer,
            texture,
            scope,
            ebi_sources: plan.ebi_sources,
            width: plan.width,
            height: plan.height,
            revision: self.revision,
            effect_submissions,
        }))
    }

    fn retain_used_sources(&mut self) {
        self.sources.retain_used();
        self.manim_slots
            .retain(|item_id, _| self.used_manim.contains(item_id));
        if let Some(manim) = &mut self.manim {
            let active: Vec<_> = self.manim_slots.values().copied().collect();
            manim.retain_slots(&active);
        }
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

impl ProxyFrameSource for Sam2ProxyFrameSource {
    fn frame(&mut self, request: ProxyFrameRequest<'_>) -> Result<ProxyFrameStatus, String> {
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
            if let Some(rgba) = self.compositor.sam2_proxy_ready.take() {
                let _ = self.compositor.presented.take();
                return Ok(ProxyFrameStatus::Ready(rgba));
            }
            if self
                .compositor
                .presented
                .take()
                .is_some_and(|p| p.request_id == self.request_id && !p.loading)
            {
                return Err("SAM2 modifier did not capture a Metal proxy frame".into());
            }
            Ok(ProxyFrameStatus::Pending)
        })
    }
}
