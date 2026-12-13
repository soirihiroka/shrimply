use std::{any::Any, cell::RefCell, collections::HashMap};

use panko::Vec2;
use shrimply_preview_provider_nori::{
    PointerEvent, PreviewBuilder, PreviewCanvas, PreviewContext, PreviewEditSink,
    PreviewExtensionKey, PreviewItemGeometry, PreviewProvider, PreviewRefresh, PreviewResponse,
    PreviewTarget, PreviewViewport, Rect, SnapScene,
};
use shrimply_project_document::project::{
    ItemAddress, PAINT_PREVIEW_STATE, PaintPreviewState, Project, TRACKED_CAMERA_PREVIEW, Time,
    TrackedCameraPreview, VideoItem, VideoItemContent,
};
use shrimply_project_evaluation::{FrameAudioAnalysis, TransformExpressionCache, VisualEvaluation};
use shrimply_property_model::timeline_value::{TimelineExpressionValue, TimelineValue};
use uuid::Uuid;

pub(crate) struct PreparedProvider {
    pub item: ItemAddress,
    pub target: PreviewTarget,
    pub project_revision: u64,
    pub evaluation: VisualEvaluation,
    pub keyframe_time: Time,
    pub geometry: PreviewItemGeometry,
    pub source_bounds: HashMap<Uuid, Rect>,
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
    pub source_bounds: &'a HashMap<Uuid, Rect>,
    pub override_bounds: Option<(Uuid, Rect)>,
    pub snap_scene: Option<&'a SnapScene>,
    pub tracked_camera: Option<&'a TrackedCameraPreview>,
    pub paint_state: Option<&'a PaintPreviewState>,
    pub item_id: Uuid,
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
    fn target_geometry(&self, _: PreviewTarget) -> Option<PreviewItemGeometry> {
        self.geometry
    }
    fn source_bounds(&self, item_id: Uuid) -> Option<Rect> {
        if let Some((id, rect)) = self.override_bounds
            && id == item_id
        {
            return Some(rect);
        }
        self.source_bounds.get(&item_id).copied()
    }
    fn item_geometry(&self, item_id: Uuid) -> Option<PreviewItemGeometry> {
        (item_id == self.item_id).then_some(self.geometry).flatten()
    }
    fn snapping(&self) -> Option<&SnapScene> {
        self.snap_scene
    }
    fn extension(&self, _: PreviewTarget, key: PreviewExtensionKey) -> Option<&dyn Any> {
        if key == TRACKED_CAMERA_PREVIEW {
            self.tracked_camera.map(|c| c as &dyn Any)
        } else if key == PAINT_PREVIEW_STATE {
            self.paint_state.map(|s| s as &dyn Any)
        } else {
            None
        }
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

pub(crate) struct Edits<'a> {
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
    fn updated_geometry(&self, _: PreviewTarget) -> Option<PreviewItemGeometry> {
        let item = self.project.video_item(self.item)?;
        let mut ctx = self.context;
        if let Some(rect) = text_source_bounds(item, ctx.evaluation, ctx.expression_cache) {
            ctx.override_bounds = Some((item.id, rect));
        }
        item.preview_geometry(&ctx)
    }
    fn extension_mut(
        &mut self,
        _: PreviewTarget,
        key: PreviewExtensionKey,
    ) -> Option<&mut dyn Any> {
        (key == PAINT_PREVIEW_STATE).then_some(self.paint_state as &mut dyn Any)
    }
}

impl PreparedProvider {
    pub fn invoke(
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
        cache: &RefCell<TransformExpressionCache>,
        snap: Option<(f32, bool)>,
        event: PointerEvent<'_>,
    ) -> PreviewResponse {
        if matches!(event, PointerEvent::Begin(_)) {
            self.snap_scene = snap.map(|(radius_px, guides_visible)| {
                let _t = shrimply_process_reporting::diagnostics::timing(
                    "Selected visual / gesture snapping preparation",
                );
                prepare_snap_scene(
                    project,
                    &self.item,
                    self.timeline_position,
                    self.viewport,
                    &mut self.source_bounds,
                    &self.audio_analysis,
                    cache,
                    paint_state,
                    guides_visible,
                    radius_px,
                )
            });
        }
        let mut response = self.invoke(project, paint_state, cache, true, |p, ctx, e| {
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
            shrimply_preview_provider_nori::with_control_outline(canvas, |c| {
                self.provider.on_draw(c, &context);
            });
        }
    }
}

fn update_bounds(
    project: &Project,
    item: &VideoItem,
    eval: &VisualEvaluation,
    cache: &RefCell<TransformExpressionCache>,
    bounds: &mut HashMap<Uuid, Rect>,
) {
    if let Some(rect) = text_source_bounds(item, eval, cache) {
        bounds.insert(item.id, rect);
    } else {
        bounds
            .entry(item.id)
            .or_insert_with(|| item_source_bounds(project, item));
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
    let Some(item) = project
        .video_item(address)
        .filter(|i| i.owns_preview_target(target))
    else {
        return Ok(None);
    };
    let (Some(seq_pos), Some(keyframe_time)) = (
        project.visual_sequence_sample_position(address.sequence_path(), position),
        project.keyframe_time(address, position),
    ) else {
        return Ok(None);
    };
    let geom_timing =
        shrimply_process_reporting::diagnostics::timing("Selected visual / geometry preparation");
    let evaluation = VisualEvaluation::for_item_with_audio(
        project,
        item,
        item.playback_sample_time(seq_pos),
        &audio_analysis,
    );
    let mut source_bounds = HashMap::with_capacity(1);
    update_bounds(
        project,
        item,
        &evaluation,
        expression_cache,
        &mut source_bounds,
    );
    #[cfg(not(target_arch = "wasm32"))]
    let tracked_camera = item
        .tracking_camera_source()
        .filter(|s| {
            s.track_id != address.track_id()
                && project
                    .video_tracks_for_path(address.sequence_path())
                    .into_iter()
                    .flatten()
                    .any(|t| t.id == s.track_id)
        })
        .and_then(|s| {
            shrimply_visual_core::camera_reconstruction::sample(item.id, s, evaluation.local_time())
        })
        .map(|c| TrackedCameraPreview {
            position: c.position,
            rotation: c.rotation,
            projection: c.projection,
            vertical_fov_degrees: c.vertical_fov_degrees,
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
    let built = item.preview_geometry(&context).and_then(|geometry| {
        drop(geom_timing);
        context.geometry = Some(geometry);
        let _t = shrimply_process_reporting::diagnostics::timing(
            "Selected visual / provider construction",
        );
        item.preview_provider(target, &context)
            .map(|provider| (geometry, provider))
    });
    let failures = audio_analysis.failures();
    if !failures.is_empty() {
        return Err(failures.join("\n"));
    }
    if audio_analysis.pending() {
        return Ok(None);
    }
    Ok(built.map(|(geometry, provider)| PreparedProvider {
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
    }))
}

#[allow(clippy::too_many_arguments)]
fn prepare_snap_scene(
    project: &Project,
    selected: &ItemAddress,
    position: Time,
    viewport: PreviewViewport,
    source_bounds: &mut HashMap<Uuid, Rect>,
    audio: &FrameAudioAnalysis,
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
    let (Some(tracks), Some(seq_pos)) = (
        project.video_tracks_for_path(selected.sequence_path()),
        project.visual_sequence_sample_position(selected.sequence_path(), position),
    ) else {
        return scene;
    };
    let mut targets = Vec::new();
    for track in tracks.iter().filter(|t| t.enabled) {
        for item in &track.items {
            if (item.id == selected.item_id() && track.id == selected.track_id())
                || seq_pos < item.start
                || seq_pos >= item.end
            {
                continue;
            }
            let eval = VisualEvaluation::for_item_with_audio(
                project,
                item,
                item.playback_sample_time(seq_pos),
                audio,
            );
            if !shrimply_project_evaluation::resolve_bool(
                &item.visibility,
                &eval,
                &mut expression_cache.borrow_mut(),
            ) {
                continue;
            }
            update_bounds(project, item, &eval, expression_cache, source_bounds);
            let context = EvalContext {
                evaluation: &eval,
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
                    item.live_state().is_some_and(|s| s.needs_recording()),
                )
            } else {
                live_preview::item_frame(item.id)
            };
            if let Some(frame) = frame {
                return live_frame_bounds(item, &frame);
            }
        }
    }
    let (w, h) = if item.source_width > 0 && item.source_height > 0 {
        (item.source_width, item.source_height)
    } else {
        (project.canvas_size.width, project.canvas_size.height)
    };
    Rect::from_min_size(Vec2::ZERO, Vec2::new(w as f32, h as f32).max(Vec2::ONE))
}

fn text_source_bounds(
    item: &VideoItem,
    eval: &VisualEvaluation,
    cache: &RefCell<TransformExpressionCache>,
) -> Option<Rect> {
    let VideoItemContent::Text(text) = &item.content else {
        return None;
    };
    let mut expr = cache.borrow_mut();
    let content = shrimply_project_evaluation::resolve_text(&text.text, eval, &mut expr);
    let s = |v: &TimelineValue<f32>, e: &mut TransformExpressionCache| {
        shrimply_project_evaluation::resolve_scalar(v, eval, e)
    };
    let size = shrimply_visual_core::text_layout::layout(
        text,
        &content,
        s(&text.font_size, &mut expr).max(1.0),
        s(&text.font_weight, &mut expr),
        s(&text.tracking, &mut expr),
        s(&text.line_height, &mut expr).max(f32::EPSILON),
        eval.local_time(),
    )
    .size;
    Some(Rect::from_min_size(Vec2::ZERO, size.max(Vec2::ONE)))
}
