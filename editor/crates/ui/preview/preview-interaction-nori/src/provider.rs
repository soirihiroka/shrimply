use std::{any::Any, cell::RefCell, collections::HashMap};

use panko::Vec2;
use shrimply_preview_provider_nori::{
    KeyboardEvent, PointerEvent, PreviewBuilder, PreviewCanvas, PreviewContext, PreviewEditSink,
    PreviewExtensionKey, PreviewItemGeometry, PreviewProvider, PreviewRefresh, PreviewResponse,
    PreviewTarget, PreviewViewport, Rect, SnapScene,
};
use shrimply_project_document::project::{
    ItemAddress, PAINT_PREVIEW_STATE, PaintPreviewState, Project, TRACKED_CAMERA_PREVIEW, Time,
    TrackedCameraPreview, VideoItem, VideoItemContent,
};
use shrimply_project_evaluation::{FrameAudioAnalysis, TransformExpressionCache, VisualEvaluation};
use shrimply_property_model::timeline_value::{TimelineExpressionValue, TimelineValue};

pub(crate) struct PreparedProvider {
    pub item: ItemAddress,
    pub target: PreviewTarget,
    pub project_revision: u64,
    pub evaluation: VisualEvaluation,
    pub keyframe_time: Time,
    pub geometry: PreviewItemGeometry,
    pub source_bounds: HashMap<uuid::Uuid, Rect>,
    pub tracked_camera: Option<TrackedCameraPreview>,
    pub timeline_position: Time,
    pub viewport: PreviewViewport,
    pub snap_scene: Option<SnapScene>,
    pub provider: Box<dyn PreviewProvider>,
    pub deferred_refresh: PreviewRefresh,
    pub audio_analysis: FrameAudioAnalysis,
}

#[derive(Clone, Copy)]
pub(crate) struct EvalContext<'a> {
    pub evaluation: &'a VisualEvaluation,
    pub timeline_position: Time,
    pub expression_cache: &'a RefCell<TransformExpressionCache>,
    pub viewport: PreviewViewport,
    pub geometry: Option<PreviewItemGeometry>,
    pub source_bounds: &'a HashMap<uuid::Uuid, Rect>,
    pub override_bounds: Option<(uuid::Uuid, Rect)>,
    pub snap_scene: Option<&'a SnapScene>,
    pub tracked_camera: Option<&'a TrackedCameraPreview>,
    pub paint_state: Option<&'a PaintPreviewState>,
    pub item_id: uuid::Uuid,
}

impl PreviewContext for EvalContext<'_> {
    fn timeline_position(&self) -> Time {
        self.timeline_position
    }

    fn local_time(&self) -> Time {
        self.evaluation.local_time()
    }

    fn viewport(&self) -> PreviewViewport {
        self.viewport
    }

    fn target_geometry(&self, _target: PreviewTarget) -> Option<PreviewItemGeometry> {
        self.geometry
    }

    fn source_bounds(&self, item_id: uuid::Uuid) -> Option<Rect> {
        if let Some((id, rect)) = self.override_bounds
            && id == item_id
        {
            return Some(rect);
        }
        self.source_bounds.get(&item_id).copied()
    }

    fn item_geometry(&self, item_id: uuid::Uuid) -> Option<PreviewItemGeometry> {
        (item_id == self.item_id).then_some(self.geometry).flatten()
    }

    fn snapping(&self) -> Option<&SnapScene> {
        self.snap_scene
    }

    fn extension(&self, _target: PreviewTarget, key: PreviewExtensionKey) -> Option<&dyn Any> {
        if key == TRACKED_CAMERA_PREVIEW {
            return self.tracked_camera.map(|camera| camera as &dyn Any);
        }
        if key == PAINT_PREVIEW_STATE {
            return self.paint_state.map(|state| state as &dyn Any);
        }
        None
    }
}

impl PreviewBuilder for EvalContext<'_> {
    fn resolve<T: TimelineExpressionValue>(&self, value: &TimelineValue<T>) -> T {
        shrimply_project_evaluation::resolve(
            value,
            self.evaluation,
            &mut self.expression_cache.borrow_mut(),
        )
    }

    fn resolve_at<T: TimelineExpressionValue>(&self, value: &TimelineValue<T>, time: Time) -> T {
        shrimply_project_evaluation::resolve(
            value,
            &self.evaluation.at_local_time(time),
            &mut self.expression_cache.borrow_mut(),
        )
    }
}

struct Edits<'a> {
    project: &'a mut Project,
    paint_state: &'a mut PaintPreviewState,
    item: &'a ItemAddress,
    keyframe_time: Time,
    context: EvalContext<'a>,
}

impl PreviewEditSink for Edits<'_> {
    fn keyframe_time(&self) -> Time {
        self.keyframe_time
    }

    fn target_mut(&mut self, target: PreviewTarget) -> &mut dyn Any {
        self.project
            .preview_target_mut(target)
            .expect("preview target is missing")
    }

    fn updated_geometry(&self, _target: PreviewTarget) -> Option<PreviewItemGeometry> {
        let item = self.project.video_item(self.item)?;
        let mut context = self.context;
        if let Some(rect) = text_source_bounds(item, context.evaluation, context.expression_cache) {
            context.override_bounds = Some((item.id, rect));
        }
        item.preview_geometry(&context)
    }

    fn extension_mut(
        &mut self,
        _target: PreviewTarget,
        key: PreviewExtensionKey,
    ) -> Option<&mut dyn Any> {
        (key == PAINT_PREVIEW_STATE).then_some(self.paint_state as &mut dyn Any)
    }
}

impl PreparedProvider {
    fn invoke(
        &mut self,
        project: &mut Project,
        paint_state: &mut PaintPreviewState,
        expression_cache: &RefCell<TransformExpressionCache>,
        invalidate_sam2: bool,
        run: impl FnOnce(&mut dyn PreviewProvider, &EvalContext<'_>, &mut Edits<'_>) -> PreviewResponse,
    ) -> PreviewResponse {
        let context = EvalContext {
            evaluation: &self.evaluation,
            timeline_position: self.timeline_position,
            expression_cache,
            viewport: self.viewport,
            geometry: Some(self.geometry),
            source_bounds: &self.source_bounds,
            override_bounds: None,
            snap_scene: self.snap_scene.as_ref(),
            tracked_camera: self.tracked_camera.as_ref(),
            paint_state: None,
            item_id: self.item.item_id(),
        };
        let mut edits = Edits {
            project,
            paint_state,
            item: &self.item,
            keyframe_time: self.keyframe_time,
            context,
        };
        let response = run(&mut *self.provider, &context, &mut edits);
        let _ = invalidate_sam2;
        #[cfg(not(target_arch = "wasm32"))]
        if invalidate_sam2
            && response.edit.changed()
            && let Some(item) = edits.project.video_item(&self.item)
        {
            shrimply_visual_core::sam2::invalidate_item_analysis(
                &self.item,
                item,
                self.target.owner_id(),
            );
        }
        response
    }

    pub fn pointer(
        &mut self,
        project: &mut Project,
        paint_state: &mut PaintPreviewState,
        expression_cache: &RefCell<TransformExpressionCache>,
        snap: Option<(f32, bool)>,
        event: PointerEvent<'_>,
    ) -> PreviewResponse {
        if matches!(event, PointerEvent::Begin(_)) {
            self.snap_scene = snap.map(|(radius_px, guides_visible)| {
                let _timing = shrimply_process_reporting::diagnostics::timing(
                    "Selected visual / gesture snapping preparation",
                );
                prepare_snap_scene(
                    project,
                    &self.item,
                    self.timeline_position,
                    self.viewport,
                    &mut self.source_bounds,
                    &self.audio_analysis,
                    expression_cache,
                    paint_state,
                    guides_visible,
                    radius_px,
                )
            });
        }
        let mut response =
            self.invoke(project, paint_state, expression_cache, true, |p, ctx, e| {
                p.on_pointer(event, ctx, e)
            });
        if matches!(event, PointerEvent::Cancel) {
            response.edit = response.edit.canceled();
        }
        let terminal = matches!(event, PointerEvent::End(_) | PointerEvent::Cancel);
        if response.edit.changed() && !response.edit.commits() && !terminal {
            self.deferred_refresh |= response.edit.refresh;
        } else if response.edit.commits() || terminal {
            response.edit.refresh |= self.deferred_refresh;
            self.deferred_refresh = PreviewRefresh::NONE;
        }
        response
    }

    pub fn keyboard(
        &mut self,
        project: &mut Project,
        paint_state: &mut PaintPreviewState,
        expression_cache: &RefCell<TransformExpressionCache>,
        event: KeyboardEvent,
    ) -> PreviewResponse {
        self.invoke(project, paint_state, expression_cache, true, |p, ctx, e| {
            p.on_keyboard(event, ctx, e)
        })
    }

    pub fn cancel(
        &mut self,
        project: &mut Project,
        paint_state: &mut PaintPreviewState,
        expression_cache: &RefCell<TransformExpressionCache>,
    ) -> PreviewResponse {
        let mut response = self.invoke(
            project,
            paint_state,
            expression_cache,
            false,
            |p, ctx, e| p.on_cancel(ctx, e),
        );
        response.edit.refresh |= self.deferred_refresh;
        self.deferred_refresh = PreviewRefresh::NONE;
        response.edit = response.edit.canceled();
        response
    }

    pub fn draw(
        &mut self,
        canvas: &PreviewCanvas,
        expression_cache: &RefCell<TransformExpressionCache>,
        paint_state: &PaintPreviewState,
    ) {
        let context = EvalContext {
            evaluation: &self.evaluation,
            timeline_position: self.timeline_position,
            expression_cache,
            viewport: self.viewport,
            geometry: Some(self.geometry),
            source_bounds: &self.source_bounds,
            override_bounds: None,
            snap_scene: self.snap_scene.as_ref(),
            tracked_camera: self.tracked_camera.as_ref(),
            paint_state: Some(paint_state),
            item_id: self.item.item_id(),
        };
        if self.provider.base_frame_exclusion().is_some() {
            self.provider.on_draw(canvas, &context);
        } else {
            shrimply_preview_provider_nori::with_control_outline(canvas, |canvas| {
                self.provider.on_draw(canvas, &context);
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_target(
    project: &Project,
    address: &ItemAddress,
    target: PreviewTarget,
    position: Time,
    project_revision: u64,
    viewport: PreviewViewport,
    audio_analysis: FrameAudioAnalysis,
    expression_cache: &RefCell<TransformExpressionCache>,
    paint_state: &PaintPreviewState,
) -> Result<Option<PreparedProvider>, String> {
    let built = (|| {
        let item = project.video_item(address)?;
        if !item.owns_preview_target(target) {
            return None;
        }
        let geometry_timing = shrimply_process_reporting::diagnostics::timing(
            "Selected visual / geometry preparation",
        );
        let sequence_position =
            project.visual_sequence_sample_position(address.sequence_path(), position)?;
        let keyframe_time = project.keyframe_time(address, position)?;
        let evaluation = VisualEvaluation::for_item_with_audio(
            project,
            item,
            item.playback_sample_time(sequence_position),
            &audio_analysis,
        );
        let bounds = text_source_bounds(item, &evaluation, expression_cache)
            .unwrap_or_else(|| item_source_bounds(project, item));
        let source_bounds = HashMap::from([(item.id, bounds)]);
        #[cfg(not(target_arch = "wasm32"))]
        let tracked_camera = item
            .tracking_camera_source()
            .filter(|source| {
                source.track_id != address.track_id()
                    && project
                        .video_tracks_for_path(address.sequence_path())
                        .into_iter()
                        .flatten()
                        .any(|track| track.id == source.track_id)
            })
            .and_then(|source| {
                shrimply_visual_core::camera_reconstruction::sample(
                    item.id,
                    source,
                    evaluation.local_time(),
                )
                .map(|camera| TrackedCameraPreview {
                    position: camera.position,
                    rotation: camera.rotation,
                    projection: camera.projection,
                    vertical_fov_degrees: camera.vertical_fov_degrees,
                })
            });
        #[cfg(target_arch = "wasm32")]
        let tracked_camera = None;
        let mut context = EvalContext {
            evaluation: &evaluation,
            timeline_position: position,
            expression_cache,
            viewport,
            geometry: None,
            source_bounds: &source_bounds,
            override_bounds: None,
            snap_scene: None,
            tracked_camera: tracked_camera.as_ref(),
            paint_state: Some(paint_state),
            item_id: item.id,
        };
        let geometry = item.preview_geometry(&context)?;
        drop(geometry_timing);
        context.geometry = Some(geometry);
        let provider = {
            let _timing = shrimply_process_reporting::diagnostics::timing(
                "Selected visual / provider construction",
            );
            item.preview_provider(target, &context)?
        };
        Some((
            evaluation,
            keyframe_time,
            geometry,
            source_bounds,
            tracked_camera,
            provider,
        ))
    })();
    let failures = audio_analysis.failures();
    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }
    if audio_analysis.pending() {
        return Ok(None);
    }
    Ok(built.map(
        |(evaluation, keyframe_time, geometry, source_bounds, tracked_camera, provider)| {
            PreparedProvider {
                item: address.clone(),
                target,
                project_revision,
                evaluation,
                keyframe_time,
                geometry,
                source_bounds,
                tracked_camera,
                timeline_position: position,
                viewport,
                snap_scene: None,
                provider,
                deferred_refresh: PreviewRefresh::NONE,
                audio_analysis,
            }
        },
    ))
}

#[allow(clippy::too_many_arguments)]
fn prepare_snap_scene(
    project: &Project,
    selected: &ItemAddress,
    position: Time,
    viewport: PreviewViewport,
    source_bounds: &mut HashMap<uuid::Uuid, Rect>,
    audio_analysis: &FrameAudioAnalysis,
    expression_cache: &RefCell<TransformExpressionCache>,
    paint_state: &PaintPreviewState,
    guides_visible: bool,
    radius_px: f32,
) -> SnapScene {
    let mut scene = SnapScene::new(viewport, radius_px);
    if guides_visible {
        scene.add_guides(
            &project.preview_guides.vertical,
            &project.preview_guides.horizontal,
        );
    }
    let Some(tracks) = project.video_tracks_for_path(selected.sequence_path()) else {
        return scene;
    };
    let Some(sequence_position) =
        project.visual_sequence_sample_position(selected.sequence_path(), position)
    else {
        return scene;
    };
    let mut targets = Vec::new();
    for track in tracks.iter().filter(|track| track.enabled) {
        for item in &track.items {
            if (item.id == selected.item_id() && track.id == selected.track_id())
                || sequence_position < item.start
                || sequence_position >= item.end
            {
                continue;
            }
            let evaluation = VisualEvaluation::for_item_with_audio(
                project,
                item,
                item.playback_sample_time(sequence_position),
                audio_analysis,
            );
            if !shrimply_project_evaluation::resolve_bool(
                &item.visibility,
                &evaluation,
                &mut expression_cache.borrow_mut(),
            ) {
                continue;
            }
            if let Some(rect) = text_source_bounds(item, &evaluation, expression_cache) {
                source_bounds.insert(item.id, rect);
            } else {
                source_bounds
                    .entry(item.id)
                    .or_insert_with(|| item_source_bounds(project, item));
            }
            let context = EvalContext {
                evaluation: &evaluation,
                timeline_position: position,
                expression_cache,
                viewport,
                geometry: None,
                source_bounds,
                override_bounds: None,
                snap_scene: None,
                tracked_camera: None,
                paint_state: Some(paint_state),
                item_id: item.id,
            };
            scene.add_provider_with(item, &context, &mut targets);
        }
    }
    scene
}

#[cfg(not(target_arch = "wasm32"))]
pub fn live_frame_bounds(
    item: &VideoItem,
    frame: &shrimply_video_recording::live_preview::LivePreviewFrame,
) -> Rect {
    let screen = item.live_item().is_some_and(|clip| clip.source.is_screen());
    frame.bounds_in_clip((item.source_width, item.source_height), !screen)
}

pub(crate) fn item_source_bounds(project: &Project, item: &VideoItem) -> Rect {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use shrimply_video_recording::live_preview;
        if item.is_live() && live_preview::is_enabled() {
            let frame = if item.has_recorded_live_media() {
                live_preview::recording_frame(
                    item.id,
                    item.live_state()
                        .is_some_and(|state| state.needs_recording()),
                )
            } else {
                live_preview::item_frame(item.id)
            };
            if let Some(frame) = frame {
                return live_frame_bounds(item, &frame);
            }
        }
    }
    let size = if item.source_width > 0 && item.source_height > 0 {
        Vec2::new(item.source_width as f32, item.source_height as f32)
    } else {
        Vec2::new(
            project.canvas_size.width as f32,
            project.canvas_size.height as f32,
        )
    };
    Rect::from_min_size(Vec2::ZERO, size.max(Vec2::ONE))
}

fn text_source_bounds(
    item: &VideoItem,
    evaluation: &VisualEvaluation,
    expression_cache: &RefCell<TransformExpressionCache>,
) -> Option<Rect> {
    let VideoItemContent::Text(text) = &item.content else {
        return None;
    };
    let mut expressions = expression_cache.borrow_mut();
    let content =
        shrimply_project_evaluation::resolve_text(&text.text, evaluation, &mut expressions);
    let scalar = |value: &TimelineValue<f32>, expressions: &mut TransformExpressionCache| {
        shrimply_project_evaluation::resolve_scalar(value, evaluation, expressions)
    };
    let font_size = scalar(&text.font_size, &mut expressions).max(1.0);
    let font_weight = scalar(&text.font_weight, &mut expressions);
    let tracking = scalar(&text.tracking, &mut expressions);
    let line_height = scalar(&text.line_height, &mut expressions).max(f32::EPSILON);
    let size = shrimply_visual_core::text_layout::layout(
        text,
        &content,
        font_size,
        font_weight,
        tracking,
        line_height,
        evaluation.local_time(),
    )
    .size;
    Some(Rect::from_min_size(Vec2::ZERO, size.max(Vec2::ONE)))
}
