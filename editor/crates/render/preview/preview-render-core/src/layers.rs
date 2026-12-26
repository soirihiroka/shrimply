use super::*;
use crate::items::PreparedItem;
use ika::gpu::canvas::Operation;
use shrimply_project_document::project::{CanvasSize, VideoItem, VisualClipTransitionKind};
use shrimply_property_model::timeline_value::VisitTimelines;
use std::collections::hash_map::Entry;
use std::sync::Arc;

struct MorphEndpoint {
    address: ItemAddress,
    layer: Layer,
    audio_pending: bool,
}

fn live_recording_layer(project: &Project, frame: Arc<LivePreviewFrame>) -> Layer {
    let transform = live_recording_transform(project.canvas_size, &frame).matrix();
    let inverse = shrimply_render_core::math::inverse_affine(transform).unwrap_or(Mat3::IDENTITY);
    let params = rgba_params(
        frame.width,
        frame.height,
        project.canvas_size.width,
        inverse,
        1.0,
        LayerBlendMode::Normal,
        VideoSampleMethod::Bilinear,
    );
    Layer::plain(
        params,
        transform,
        Source::LivePreview(frame),
        (project.canvas_size.width, project.canvas_size.height),
    )
}

fn push_transition_transform(
    vector: &mut Option<generated::PreparedVector>,
    transform: Mat3,
) -> Mat3 {
    if let Some(vector) = vector.as_mut().filter(|v| v.is_vector) {
        vector
            .frame
            .operations
            .push(Operation::Transform(transform).into());
        Mat3::IDENTITY
    } else {
        transform
    }
}

struct ResolvedSource {
    source: Source,
    width: u32,
    height: u32,
    presentation_time: Option<Time>,
    scale: panko::Vec2,
    raster_transform_extra: Option<Mat3>,
}

impl media::LayeredImageFrame {
    pub(super) fn prepare(
        &self,
        item: &VideoItem,
        layered: &shrimply_project_document::project::LayeredImageItem,
        content_time: Time,
        evaluation: &VisualEvaluation,
        expressions: &mut TransformExpressionCache,
    ) -> Option<Source> {
        let index = match self.document.animation {
            Some(animation) if !item.is_static_visual_media() => {
                let time = shrimply_project_document::project::video_source_time_with_duration(
                    item,
                    content_time,
                    animation.duration(),
                )?;
                animation.frame_at(time)
            }
            Some(animation) => animation.current,
            None => 0,
        };
        Some(Source::LayeredImage(Box::new(
            shrimply_visual_core::layered_image::prepare(
                self.document.clone(),
                self.source_key.clone(),
                layered,
                index,
                evaluation,
                expressions,
            ),
        )))
    }
}

impl Scene {
    #[allow(clippy::too_many_arguments)]
    fn resolve_source(
        &mut self,
        project: &Project,
        item: &VideoItem,
        address: &ItemAddress,
        lane: usize,
        audio: &FrameAudioAnalysis,
        evaluation: &VisualEvaluation,
        transform: Mat3,
        sample_time: Time,
        content_time: Time,
        capture_host: bool,
        opacity: f32,
        render_canvas: CanvasSize,
        vector: Option<generated::PreparedVector>,
        children: Option<Vec<Layer>>,
    ) -> Result<Option<ResolvedSource>, String> {
        let out = |source, width, height| {
            Ok(Some(ResolvedSource {
                source,
                width,
                height,
                presentation_time: None,
                scale: panko::Vec2::ONE,
                raster_transform_extra: None,
            }))
        };
        if let Some(vector) = vector {
            let grid = vector.frame.render_size;
            return out(
                Source::Generated(Box::new(vector.frame)),
                grid.width,
                grid.height,
            );
        }
        match &item.content {
            VideoItemContent::FoldedSequence(_) => out(
                Source::Group(children.expect("folded sequence children prepared")),
                project.canvas_size.width,
                project.canvas_size.height,
            ),
            VideoItemContent::Background(background) => {
                self.active_backgrounds.insert(item.id);
                let background = shrimply_visual_core::background::resolve(
                    background,
                    evaluation,
                    &mut self.expressions,
                );
                let local_time =
                    shrimply_project_document::project::generated_item_time(item, content_time)
                        .expect("active generated source time");
                let uniforms = shrimply_visual_core::background::uniforms(
                    project.canvas_size.width,
                    project.canvas_size.height,
                    local_time,
                    &background,
                );
                out(
                    Source::Background(Box::new(uniforms)),
                    project.canvas_size.width,
                    project.canvas_size.height,
                )
            }
            VideoItemContent::Ebi(settings) => {
                let sample = self.expressions.scene_sample(
                    evaluation,
                    sample_time,
                    &settings.connections,
                )?;
                self.ebi_active.insert(item.id);
                let files = item.project_text_path().map(|_| project.project_sources());
                use shrimply_visual_core::ebi::{Status, VideoMode};
                let mode = if self.requested_accuracy.continuous_playback() {
                    VideoMode::Playback
                } else {
                    VideoMode::Scrub
                };
                let strict = self.strict_sources;
                let span = project
                    .projected_item_times(address)
                    .unwrap_or((item.start, item.end));
                let inspect =
                    !strict && self.scope_target.as_deref() == Some(address) && opacity > 0.;
                let (status, error, token) = {
                    let revision = self
                        .expressions
                        .frame_scenes
                        .get(&item.id)
                        .and_then(|s| s.as_ref().ok())
                        .cloned();
                    let source = self.ebi_source_mut(project, item, span, files.as_ref())?;
                    source.set_video_mode(mode);
                    let status = {
                        let _m = shrimply_profiling::measure("Prepare scene / Ebi poll");
                        if let Some(prepared) = revision {
                            source.record_revision(
                                item,
                                sample,
                                project.canvas_size,
                                strict,
                                prepared,
                            )?
                        } else {
                            source.poll_in_project(
                                item,
                                sample,
                                project.canvas_size,
                                project.fps,
                                strict,
                                files.as_ref(),
                            )?
                        }
                    };
                    let token = if inspect && matches!(status, Status::Ready(_)) {
                        source.inspection(item, sample_time)
                    } else {
                        None
                    };
                    (status, source.take_error(), token)
                };
                if let Some(error) = error {
                    self.source_errors.push(error);
                }
                let frame = match status {
                    Status::Empty => return Ok(None),
                    Status::Loading => {
                        self.screens.insert(address.clone(), MediaScreen::Loading);
                        return Ok(None);
                    }
                    Status::Failed(frame) | Status::Ready(frame) => frame,
                };
                let (width, height) = (frame.width, frame.height);
                if let Some(token) = token {
                    self.ebi_sources.insert(address.clone(), token);
                    self.ebi_sources.set_element_tree(
                        address.clone(),
                        shrimply_visual_core::ebi::inspection::ElementTree {
                            recording: frame.clone(),
                            transform,
                        },
                    );
                }
                let mut operations = shrimply_visual_core::modifiers::plan(item)?
                    .vector_operations(item, evaluation, &mut self.expressions)?;
                if !capture_host && transform != Mat3::IDENTITY {
                    operations.insert(0, Operation::Transform(transform).into());
                }
                let generated = shrimply_visual_core::generated::GeneratedFrame {
                    visual: shrimply_visual_core::generated::Source::Ebi(
                        shrimply_visual_core::ebi::RecordedVisual::new(frame),
                    ),
                    operations,
                    render_size: render_canvas,
                    canvas_size: project.canvas_size,
                    viewport_raster: false,
                };
                out(Source::Generated(Box::new(generated)), width, height)
            }
            VideoItemContent::Manim(_) => {
                let fps = item.evaluation_frame_rate(project.fps);
                let source = match self.manim.entry(item.id) {
                    Entry::Occupied(entry) => entry.into_mut(),
                    Entry::Vacant(entry) => entry.insert(shrimply_manim_wgpu::Source::new(
                        item,
                        project.canvas_size,
                        fps,
                    )?),
                };
                let outcome = source.poll(
                    item,
                    project.canvas_size,
                    fps,
                    content_time,
                    self.source_waker.as_ref(),
                );
                let identity = source.identity();
                self.manim_updates.extend(source.take_updates());
                match outcome {
                    Err(error) => {
                        self.manim_updates.push(identity.error(Some(error.clone())));
                        Err(error)
                    }
                    Ok(Ok(frame)) => {
                        let (w, h) = (
                            frame.prepared.scene().width.max(1),
                            frame.prepared.scene().height.max(1),
                        );
                        out(
                            Source::Manim(ManimFrame {
                                item_id: item.id,
                                source: identity,
                                prepared: frame.prepared,
                                frame_index: frame.frame_index,
                            }),
                            w,
                            h,
                        )
                    }
                    Ok(Err(status)) => {
                        if let shrimply_manim_wgpu::SourceStatus::Loading {
                            progress: None,
                            changed: true,
                        } = status
                        {
                            self.manim_updates.push(identity.error(None));
                        }
                        self.screens.insert(address.clone(), MediaScreen::Loading);
                        Ok(None)
                    }
                }
            }
            VideoItemContent::Browser { .. }
            | VideoItemContent::WebAnimation(_)
            | VideoItemContent::Blender(_) => {
                use shrimply_visual_core::blender::Status;
                let accurate = self.requested_accuracy.content_accurate();
                let wake = self.source_waker.as_ref();
                let status = if matches!(item.content, VideoItemContent::Blender(_)) {
                    let source = match self.blender.entry(item.id) {
                        Entry::Occupied(entry) => entry.into_mut(),
                        Entry::Vacant(entry) => entry.insert(
                            shrimply_visual_core::blender::Source::new(item, project.canvas_size)?,
                        ),
                    };
                    source.poll(item, project.canvas_size, content_time, accurate, wake)?
                } else {
                    self.web_active.insert(item.id);
                    self.web.entry(item.id).or_default().poll(
                        item,
                        project.canvas_size,
                        content_time,
                        accurate,
                        wake,
                    )?
                };
                let image = match status {
                    Status::Empty => return Ok(None),
                    Status::Loading => {
                        self.screens.insert(address.clone(), MediaScreen::Loading);
                        return Ok(None);
                    }
                    Status::Ready(image) => image,
                };
                let [width, height] = image.size();
                let scale = panko::Vec2::new(
                    project.canvas_size.width as f32 / width as f32,
                    project.canvas_size.height as f32 / height as f32,
                );
                Ok(Some(ResolvedSource {
                    source: Source::RasterFrame(image),
                    width,
                    height,
                    presentation_time: None,
                    scale,
                    raster_transform_extra: None,
                }))
            }
            VideoItemContent::LayeredImage(layered) => {
                let Some(media::Frame::LayeredImage(frame)) =
                    self.media.frame(address, media::Plane::Content(lane))
                else {
                    return Err("Layered image document was not prepared".into());
                };
                let (width, height) = (frame.document.width.max(1), frame.document.height.max(1));
                let Some(source) = frame.prepare(
                    item,
                    layered,
                    content_time,
                    evaluation,
                    &mut self.expressions,
                ) else {
                    return Ok(None);
                };
                out(source, width, height)
            }
            VideoItemContent::Gaussian(_) => {
                if self
                    .gaussians
                    .get(&item.id)
                    .is_none_or(|s| !s.matches(item))
                {
                    self.gaussians
                        .insert(item.id, shrimply_visual_core::gaussian::Source::new(item)?);
                }
                let plan = self.gaussians[&item.id].prepare(
                    shrimply_visual_core::gaussian::Request {
                        project,
                        item,
                        position: content_time,
                        audio,
                        canvas: render_canvas,
                        sequence_path: address.sequence_path(),
                        track_id: address.track_id(),
                    },
                    &mut self.expressions,
                )?;
                let (w, h) = (plan.width, plan.height);
                out(Source::Gaussian(Box::new(plan)), w, h)
            }
            VideoItemContent::Obj(_) => {
                let plan = self.objs.entry(item.id).or_default().prepare(
                    shrimply_visual_core::obj::Request {
                        project,
                        item,
                        position: content_time,
                        audio_analysis: audio,
                        render_canvas,
                        content_accurate: self.requested_accuracy.content_accurate(),
                        sequence_path: address.sequence_path(),
                        track_id: address.track_id(),
                    },
                    &mut self.expressions,
                )?;
                let (w, h) = (plan.width, plan.height);
                out(Source::Obj(Box::new(plan)), w, h)
            }
            VideoItemContent::Live(_) if !item.has_recorded_live_media() => {
                let Some(mut frame) = shrimply_video_recording::live_preview::item_frame(item.id)
                else {
                    self.live_frames.remove(&item.id);
                    return Ok(None);
                };
                if let Some(interval) = panko_core::time_from_frame(1, item.frame_rate_limit()) {
                    let now = std::time::Instant::now();
                    let held = self
                        .live_frames
                        .entry(item.id)
                        .or_insert_with(|| HeldLiveFrame {
                            interval,
                            accepted: now,
                            frame: frame.clone(),
                        });
                    if held.interval != interval
                        || (held.frame.serial != frame.serial
                            && Time::from_duration(now.duration_since(held.accepted)) >= interval)
                    {
                        *held = HeldLiveFrame {
                            interval,
                            accepted: now,
                            frame: frame.clone(),
                        };
                    }
                    frame = held.frame.clone();
                }
                let (width, height) = (frame.width, frame.height);
                let extra = crate::math::live_clip_frame_transform(
                    item,
                    [width, height],
                    [frame.display_width, frame.display_height],
                    frame.rotation_degrees,
                );
                Ok(Some(ResolvedSource {
                    source: Source::LivePreview(frame),
                    width,
                    height,
                    presentation_time: None,
                    scale: panko::Vec2::ONE,
                    raster_transform_extra: Some(extra),
                }))
            }
            _ => {
                let Some(media::Frame::Image(image)) =
                    self.media.frame(address, media::Plane::Content(lane))
                else {
                    return Err(
                        "This visual source is not yet supported by the GPU compositor".into(),
                    );
                };
                let [width, height] = image.image.size();
                Ok(Some(ResolvedSource {
                    source: image.image.source(item.is_static_visual_media()),
                    width,
                    height,
                    presentation_time: image.presentation_time,
                    scale: image.display_scale,
                    raster_transform_extra: item
                        .live_item()
                        .and_then(|clip| clip.recorded_frame)
                        .map(|frame| {
                            crate::math::live_clip_frame_transform(
                                item,
                                [width, height],
                                frame.size,
                                frame.rotation_degrees,
                            )
                        }),
                }))
            }
        }
    }

    pub(super) fn layers(
        &mut self,
        project: &Project,
        audio: &FrameAudioAnalysis,
        items: Vec<PreparedItem<'_>>,
        mut live_recording: Option<(usize, Arc<LivePreviewFrame>)>,
    ) -> Result<Vec<Layer>, String> {
        let mut layers = Vec::with_capacity(items.len() + usize::from(live_recording.is_some()));
        let mut pending_morph: Option<(f32, MorphEndpoint)> = None;
        for prepared in items {
            if pending_morph
                .as_ref()
                .is_some_and(|(_, out)| out.address.track_id() != prepared.address.track_id())
                && let Some((_, out)) = pending_morph.take()
            {
                layers.push(out.layer);
            }
            if let Some((live_track_index, _)) = &live_recording
                && project
                    .video_tracks
                    .iter()
                    .position(|track| track.id == prepared.address.track_id())
                    .is_some_and(|index| index > *live_track_index)
                && let Some((_, frame)) = live_recording.take()
            {
                if let Some((_, out)) = pending_morph.take() {
                    layers.push(out.layer);
                }
                layers.push(live_recording_layer(project, frame));
            }
            let (time, sample_time, content_time) =
                (prepared.time, prepared.sample_time, prepared.content_time);
            let capture_host = prepared.capture_branch
                == shrimply_visual_core::raster_modifiers::CaptureBranch::Host;
            let modifier_input = matches!(
                &self.capture_target,
                Some(CaptureTarget::ModifierInput { .. })
            );
            let clip_transition = prepared.clip_transition;
            let paired_morph = prepared.morph_peer.is_some();
            let audio = prepared.audio.as_ref().unwrap_or(audio);
            let address = prepared.address;
            let children = prepared
                .children
                .map(|children| self.layers(project, audio, children, None))
                .transpose()?;
            if children.as_ref().is_some_and(Vec::is_empty) {
                continue;
            }

            let item = prepared.item.as_ref();
            let motion_blur_item = prepared.motion_blur_source.as_deref().unwrap_or(item);
            shrimply_project_document::project::validate_visual_transitions(item)?;
            let evaluation = VisualEvaluation::for_item_with_audio(
                project,
                motion_blur_item,
                sample_time,
                audio,
            );
            let settings = item.inochi();
            let transform = shrimply_project_evaluation::resolve_visual_transform(
                item,
                &evaluation,
                &mut self.expressions,
            );
            let motion_blur_transform = if prepared.motion_blur_source.is_some() {
                shrimply_project_evaluation::resolve_visual_transform(
                    motion_blur_item,
                    &evaluation,
                    &mut self.expressions,
                )
            } else {
                transform
            };
            let generated_transition =
                shrimply_visual_core::generated::transition(item, time, false);
            let mut motion_blur = shrimply_visual_core::motion_blur::relative_transforms(
                shrimply_visual_core::motion_blur::Request {
                    project,
                    item: motion_blur_item,
                    position: sample_time,
                    current: motion_blur_transform.composed(),
                    content_accurate: self.requested_accuracy.content_accurate(),
                },
                &mut self.expressions,
                |position| {
                    let audio = self
                        .audio_sampler
                        .sample(project, position, self.audio_revision);
                    self.sampled_audio.push(audio.clone());
                    audio
                },
            );
            let puppet = if let Some(settings) = settings {
                self.active_puppets.insert(item.id);
                let source = self.puppets.entry(item.id).or_default();
                let status = source.poll(shrimply_visual_core::inochi::Request {
                    item,
                    settings,
                    position: content_time,
                    project,
                    wake: self.source_waker.as_ref(),
                    strict: self.strict_sources || modifier_input,
                });
                match status {
                    Ok(Some(frame)) => Some(frame),
                    Ok(None) => {
                        self.screens.insert(address.clone(), MediaScreen::Loading);
                        None
                    }
                    Err(error) if !self.strict_sources => {
                        if source.report_error(&error) {
                            self.source_errors.push(error);
                        }
                        self.screens.insert(address.clone(), MediaScreen::Offline);
                        None
                    }
                    Err(error) => return Err(error),
                }
            } else {
                None
            };
            let vector_source = puppet.is_some()
                || matches!(
                    item.content,
                    VideoItemContent::Shape(_)
                        | VideoItemContent::Text(_)
                        | VideoItemContent::Paint(_)
                        | VideoItemContent::Svg
                        | VideoItemContent::Asciinema(_)
                )
                || shrimply_visual_core::vectorize::Plan::modifier_for_item(item).is_some();
            let mask_screen = prepared
                .dependencies
                .iter()
                .filter_map(|dep| self.unavailable_inputs.get(dep))
                .copied()
                .max();
            if let Some(screen) = self
                .media
                .screen(&address, prepared.lane, self.strict_sources)?
                .max(mask_screen)
            {
                self.screens.insert(address.clone(), screen);
            }
            let mut vector = (vector_source && !self.screens.contains_key(&address))
                .then(|| {
                    self.vector(generated::VectorRequest {
                        project,
                        address: &address,
                        item,
                        position: content_time,
                        scope_positions: &prepared.scope_positions,
                        require_complete_assets: modifier_input,
                        evaluation: evaluation.clone(),
                        native: project.canvas_size,
                        transform: transform.composed(),
                        transition: generated_transition,
                        morph_endpoint: paired_morph
                            && clip_transition.is_some_and(|t| {
                                t.definition.kind == VisualClipTransitionKind::Morph
                            }),
                        puppet,
                        svg: match self
                            .media
                            .frame(&address, media::Plane::Content(prepared.lane))
                        {
                            Some(media::Frame::Svg(svg)) => Some(svg.clone()),
                            _ => None,
                        },
                        asciinema: match self
                            .media
                            .frame(&address, media::Plane::Content(prepared.lane))
                        {
                            Some(media::Frame::Asciinema(rec)) => Some(Arc::clone(rec)),
                            _ => None,
                        },
                        source_time: prepared.time,
                    })
                })
                .transpose()?;
            let sampling = vector.as_ref().and_then(|v| v.sampling);
            let render_canvas = vector
                .as_ref()
                .filter(|_| sampling.is_none())
                .map_or(project.canvas_size, |v| v.frame.render_size);
            let sample_method = shrimply_visual_core::generated::sampling(
                sampling.unwrap_or_else(|| {
                    resolve(&item.sample_method, &evaluation, &mut self.expressions)
                }),
                self.requested_accuracy.content_accurate(),
            );
            // Resolve the sample grid back into project coordinates before
            // later modifiers, so a Transform retains its authored pivot.
            let mut raster_transform =
                if let Some(v) = vector.as_ref().filter(|_| sampling.is_some()) {
                    let grid = v.frame.render_size;
                    shrimply_visual_core::modifiers::math::sample_transform(
                        [render_canvas.width, render_canvas.height],
                        [grid.width, grid.height],
                    )
                } else if capture_host
                    || vector.is_some()
                    || matches!(
                        item.content,
                        VideoItemContent::Background(_)
                            | VideoItemContent::Ebi(_)
                            | VideoItemContent::Gaussian(_)
                            | VideoItemContent::Obj(_)
                    )
                {
                    Mat3::IDENTITY
                } else {
                    transform.matrix()
                };
            let mut opacity = resolve(
                &item.compositing.opacity,
                &evaluation,
                &mut self.expressions,
            )
            .clamp(0.0, 1.0);
            use shrimply_visual_core::transition;
            let is_ebi_vector = matches!(item.content, VideoItemContent::Ebi(_))
                && !capture_host
                && shrimply_visual_core::modifiers::plan(item)
                    .is_ok_and(|plan| plan.rasterize.is_none() && plan.pixels.is_empty());
            let mut ebi_extra_ops: Vec<shrimply_visual_core::generated::VectorOperation> =
                Vec::new();
            if let Some(vector) = vector.as_mut().filter(|v| v.is_vector)
                && let Some(samples) = motion_blur.take()
            {
                vector.frame.operations.push(
                    Operation::MotionBlur(samples.into_iter().map(|s| s.matrix).collect()).into(),
                );
            } else if is_ebi_vector && let Some(samples) = motion_blur.take() {
                ebi_extra_ops.push(
                    Operation::MotionBlur(samples.into_iter().map(|s| s.matrix).collect()).into(),
                );
            }
            let visual = transition::active_visual_transition(item, time);
            if let Some((_, transition, _, _)) = visual {
                use shrimply_project_document::project::VisualTransitionKind as K;
                let supported = matches!(
                    transition.kind,
                    K::Fade
                        | K::Slide
                        | K::SlideFade
                        | K::Whip
                        | K::Drop
                        | K::Rise
                        | K::Pop
                        | K::ZoomBlur
                        | K::TvPower
                        | K::Flip
                        | K::Glitch
                        | K::Zoom
                        | K::Spin
                        | K::Wipe
                        | K::Iris
                        | K::ClockWipe
                        | K::Dissolve
                        | K::TriangularFold
                        | K::StreakWipe
                        | K::Grid
                        | K::Blur
                        | K::Pixelate
                        | K::Origami
                ) || (vector.is_some() && generated_transition.is_some());
                if !supported {
                    return Err(format!(
                        "Clip {} has a transition effect not yet supported by the GPU compositor",
                        item.id
                    ));
                }
            }
            let transitions = transition::raster_stages(
                visual,
                clip_transition,
                transform.position,
                render_canvas,
                &mut opacity,
            )
            .map(|mut stage| {
                if is_ebi_vector && stage.transform != Mat3::IDENTITY {
                    ebi_extra_ops.push(Operation::Transform(stage.transform).into());
                    stage.transform = Mat3::IDENTITY;
                } else {
                    stage.transform = push_transition_transform(&mut vector, stage.transform);
                }
                stage
            })
            .collect();
            let morph_scene = vector
                .as_ref()
                .and_then(|v| v.morph_scene(project.canvas_size));
            let vector_effects = vector.as_mut().map(|v| std::mem::take(&mut v.effects));
            let resolved = if self.screens.contains_key(&address) {
                None
            } else {
                match self.resolve_source(
                    project,
                    item,
                    &address,
                    prepared.lane,
                    audio,
                    &evaluation,
                    transform.matrix(),
                    sample_time,
                    content_time,
                    capture_host,
                    opacity,
                    render_canvas,
                    vector,
                    children,
                ) {
                    Ok(resolved) => resolved,
                    Err(error)
                        if !self.strict_sources
                            && matches!(
                                item.content,
                                VideoItemContent::Blender(_)
                                    | VideoItemContent::WebAnimation(_)
                                    | VideoItemContent::Browser { .. }
                                    | VideoItemContent::Manim(_)
                                    | VideoItemContent::Ebi(_)
                            ) =>
                    {
                        tracing::warn!(%error, "Generated source unavailable");
                        self.screens.insert(address.clone(), MediaScreen::Offline);
                        None
                    }
                    Err(error) => return Err(error),
                }
            };
            let feedback = self.screens.get(&address).copied();
            let resolved = if let Some(screen) = feedback {
                if !capture_host {
                    raster_transform = transform.matrix();
                }
                let [width, height] = item_source_size(item, project.canvas_size);
                let size = CanvasSize { width, height };
                ResolvedSource {
                    source: Source::Generated(Box::new(
                        shrimply_visual_core::generated::GeneratedFrame {
                            visual: shrimply_visual_core::generated::Source::Canvas(Box::new(
                                generated::Feedback(screen),
                            )),
                            operations: Vec::new(),
                            render_size: size,
                            canvas_size: size,
                            viewport_raster: false,
                        },
                    )),
                    width,
                    height,
                    presentation_time: None,
                    scale: panko::Vec2::ONE,
                    raster_transform_extra: None,
                }
            } else if let Some(mut resolved) = resolved {
                if !ebi_extra_ops.is_empty()
                    && let Source::Generated(frame) = &mut resolved.source
                {
                    frame.operations.extend(ebi_extra_ops);
                }
                resolved
            } else {
                continue;
            };
            if let Some(extra) = resolved.raster_transform_extra {
                raster_transform *= extra;
            }
            raster_transform *= Mat3::from_scale(resolved.scale);
            let inverse = shrimply_render_core::math::inverse_affine(raster_transform)
                .unwrap_or(Mat3::IDENTITY);
            let stabilization = if item.stabilize_video && feedback.is_none() {
                let source_position = resolved
                    .presentation_time
                    .ok_or("Stabilized video frame has no presentation timestamp")?;
                match shrimply_visual_core::stabilization::frame_state(item, source_position) {
                    shrimply_visual_core::stabilization::FrameState::Disabled => None,
                    shrimply_visual_core::stabilization::FrameState::Pending => {
                        self.stabilization_pending = true;
                        return Ok(Vec::new());
                    }
                    shrimply_visual_core::stabilization::FrameState::Ready(warp) => Some(warp),
                    shrimply_visual_core::stabilization::FrameState::Failed(e) => return Err(e),
                }
            } else {
                None
            };
            let mut effects = match vector_effects {
                Some(effects) => effects,
                None => shrimply_visual_core::raster_modifiers::after_source(
                    shrimply_visual_core::raster_modifiers::ChainRequest {
                        project,
                        address: &address,
                        item,
                        position: sample_time,
                        scope_positions: &prepared.scope_positions,
                        require_complete_assets: modifier_input,
                    },
                    &evaluation,
                    &mut self.expressions,
                    self.requested_accuracy.content_accurate(),
                )?,
            };
            if mask_screen.is_some() {
                effects.retain(|m| {
                    !m.operation
                        .dependencies()
                        .any(|dep| self.unavailable_inputs.contains_key(dep))
                });
            }
            let parameters = rgba_params(
                resolved.width,
                resolved.height,
                project.canvas_size.width,
                inverse,
                opacity,
                resolve(
                    &item.compositing.blend_mode,
                    &evaluation,
                    &mut self.expressions,
                ),
                sample_method,
            );
            let layer = Layer {
                item_id: Some(item.id.as_u128()),
                clip_span: Some(
                    project
                        .projected_item_times(&address)
                        .unwrap_or((item.start, item.end)),
                ),
                animated: matches!(resolved.source, Source::Video(_) | Source::RasterFrame(_))
                    || item.transform.has_keyframes()
                    || item.compositing.opacity.has_keyframes(),
                scope_source: (self.scope_target.as_deref() == Some(&address))
                    .then_some(ScopeSource::Current),
                stabilization,
                video_mask: prepared
                    .video_mask
                    .filter(|_| feedback.is_none())
                    .map(|size| {
                        let Some(media::Frame::Image(image)) = self
                            .media
                            .frame(&address, media::Plane::Alpha(prepared.lane))
                        else {
                            return Err("Alpha video stream did not produce a raster image".into());
                        };
                        Ok::<_, String>(VideoMask {
                            image: image.image.clone(),
                            size: (size.width, size.height),
                            sampling: sample_method,
                        })
                    })
                    .transpose()?,
                alpha_mask: item
                    .compositing
                    .alpha_mask
                    .as_ref()
                    .filter(|mask| mask.enabled)
                    .map(|mask| {
                        shrimply_visual_core::alpha_mask::resolve(
                            mask,
                            &evaluation,
                            &mut self.expressions,
                        )
                    }),
                transform: raster_transform,
                motion_blur,
                parameters,
                source: resolved.source,
                transitions,
                effects,
                render_size: (render_canvas.width, render_canvas.height),
                output_transform: Mat3::from_scale(panko::Vec2::new(
                    project.canvas_size.width as f32 / render_canvas.width as f32,
                    project.canvas_size.height as f32 / render_canvas.height as f32,
                )),
                morph_scene,
            };
            if matches!(&layer.source, Source::Group(_))
                || self.scope_target.as_deref() == Some(&address)
            {
                use shrimply_visual_core::raster_modifiers::Operation;
                let mut visible = opacity > 0.0;
                let mut transform = layer.transform;
                for modifier in layer.effects.iter().filter(|m| m.alpha_mask.is_none()) {
                    match &modifier.operation {
                        Operation::Transform(spatial) => transform = spatial.matrix * transform,
                        Operation::Opacity(opacity) => visible &= *opacity > 0.0,
                        _ => {}
                    }
                }
                for transition in &layer.transitions {
                    transform = transition.transform * transform;
                }
                self.ebi_sources.transform_elements(
                    &address,
                    visible.then_some(layer.output_transform * transform),
                );
            }
            if let Some(transition) = clip_transition
                .filter(|t| paired_morph && t.definition.kind == VisualClipTransitionKind::Morph)
            {
                use shrimply_visual_core::clip_transition::ClipTransitionRole;
                let audio_pending = audio.pending();
                match transition.role {
                    ClipTransitionRole::Outgoing => {
                        if pending_morph.is_some() {
                            return Err("Overlapping outgoing Morph transitions are invalid".into());
                        }
                        pending_morph = Some((
                            transition.progress,
                            MorphEndpoint {
                                address,
                                layer,
                                audio_pending,
                            },
                        ));
                    }
                    ClipTransitionRole::Incoming => {
                        let Some((progress, outgoing)) = pending_morph.take() else {
                            layers.push(layer);
                            continue;
                        };
                        if outgoing.address.track_id() != address.track_id()
                            || progress != transition.progress
                        {
                            return Err("Morph transition endpoints do not match".into());
                        }
                        layers.push(self.morph_layer(
                            project,
                            outgoing,
                            MorphEndpoint {
                                address,
                                layer,
                                audio_pending,
                            },
                            progress,
                        )?);
                    }
                }
                continue;
            }
            if let Some((_, out)) = pending_morph.take() {
                layers.push(out.layer);
            }
            layers.push(layer);
            if let Some((color, opacity)) =
                clip_transition.and_then(shrimply_visual_core::clip_transition::color_layer)
            {
                let (w, h) = (project.canvas_size.width, project.canvas_size.height);
                let background = shrimply_visual_core::background::solid(w, h, color);
                layers.push(Layer::plain(
                    rgba_params(
                        w,
                        h,
                        w,
                        Mat3::IDENTITY,
                        opacity,
                        LayerBlendMode::Normal,
                        VideoSampleMethod::Nearest,
                    ),
                    Mat3::IDENTITY,
                    Source::Background(Box::new(background)),
                    (w, h),
                ));
            }
        }
        if let Some((_, out)) = pending_morph {
            layers.push(out.layer);
        }
        if let Some((_, frame)) = live_recording {
            layers.push(live_recording_layer(project, frame));
        }
        Ok(layers)
    }

    fn morph_layer(
        &mut self,
        project: &Project,
        outgoing: MorphEndpoint,
        incoming: MorphEndpoint,
        progress: f32,
    ) -> Result<Layer, String> {
        let cacheable = ![&outgoing.layer, &incoming.layer]
            .into_iter()
            .any(uses_live_frame)
            && !outgoing.audio_pending
            && !incoming.audio_pending
            && self.screens.is_empty();
        let (outgoing_address, incoming_address) = (outgoing.address, incoming.address);
        let (mut outgoing, mut incoming) = (outgoing.layer, incoming.layer);
        let (w, h) = (project.canvas_size.width, project.canvas_size.height);
        let key = MorphCacheKey {
            sequence_path: outgoing_address.sequence_path().to_vec(),
            track_id: outgoing_address.track_id(),
            outgoing_id: outgoing_address.item_id(),
            incoming_id: incoming_address.item_id(),
            width: w,
            height: h,
            content_revision: self.media.revision(),
            cacheable,
        };
        let is_vector_endpoint = |l: &Layer| {
            l.effects.is_empty()
                && l.alpha_mask.is_none()
                && l.video_mask.is_none()
                && l.transitions.iter().all(|s| s.effect.is_none())
                && l.morph_scene.is_some()
                && matches!(l.source, Source::Generated(_))
        };
        if is_vector_endpoint(&outgoing) && is_vector_endpoint(&incoming) {
            let source = outgoing.morph_scene.take().expect("vector morph source");
            let target = incoming.morph_scene.take().expect("vector morph target");
            let morph = if let Some(morph) = self.morphs.get(&key) {
                morph.clone()
            } else {
                let morph = std::rc::Rc::new(
                    shrimply_visual_core::vector_morph::PreparedVectorMorph::new(source, target),
                );
                if cacheable {
                    self.morphs.insert(key, morph.clone());
                }
                morph
            };
            let presentation = morph.presentation(
                progress,
                outgoing.parameters.opacity,
                incoming.parameters.opacity,
            );
            let selected = if presentation.target_side {
                &incoming
            } else {
                &outgoing
            };
            let mut parameters = selected.parameters;
            parameters.source_width = w;
            parameters.source_height = h;
            parameters.rgba_pitch = w * size_of::<u32>() as u32;
            parameters.inverse = Mat3::IDENTITY;
            parameters.opacity = presentation.opacity;
            let scope_source = if outgoing.scope_source.is_some() {
                Some(outgoing)
            } else if incoming.scope_source.is_some() {
                Some(incoming)
            } else {
                None
            };
            let mut layer = Layer::plain(
                parameters,
                Mat3::IDENTITY,
                Source::Generated(Box::new(shrimply_visual_core::generated::GeneratedFrame {
                    visual: shrimply_visual_core::generated::Source::Canvas(Box::new(
                        morph.frame(progress),
                    )),
                    operations: Vec::new(),
                    render_size: project.canvas_size,
                    canvas_size: project.canvas_size,
                    viewport_raster: true,
                })),
                (w, h),
            );
            layer.scope_source =
                scope_source.map(|e| ScopeSource::VectorMorphEndpoint(Box::new(e)));
            return Ok(layer);
        }
        Ok(Layer::plain(
            rgba_params(
                w,
                h,
                w,
                Mat3::IDENTITY,
                1.0,
                LayerBlendMode::Normal,
                VideoSampleMethod::Bilinear,
            ),
            Mat3::IDENTITY,
            Source::RasterMorph(Box::new(RasterMorph {
                key,
                outgoing: Box::new(outgoing),
                incoming: Box::new(incoming),
                progress,
                cacheable,
            })),
            (w, h),
        ))
    }
}

fn uses_live_frame(layer: &Layer) -> bool {
    match &layer.source {
        Source::LivePreview(_) => true,
        Source::Group(layers) => layers.iter().any(uses_live_frame),
        Source::RasterMorph(m) => uses_live_frame(&m.outgoing) || uses_live_frame(&m.incoming),
        _ => false,
    }
}
