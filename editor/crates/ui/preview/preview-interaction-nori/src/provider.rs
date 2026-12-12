use std::{any::Any, cell::RefCell, collections::HashMap};

use panko::Vec2;
use shrimply_preview_provider_nori::{
    PreviewBuilder, PreviewContext, PreviewExtensionKey, PreviewItemGeometry, PreviewTarget,
    PreviewViewport, Rect, SnapScene,
};
use shrimply_project_document::project::{
    ItemAddress, PreviewGuides, Project, Time, TrackedCameraPreview, VideoItemContent,
};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation};
use shrimply_property_model::timeline_value::{TimelineExpressionValue, TimelineValue};

#[derive(Clone, Copy)]
pub struct SnapPreparation<'a> {
    pub audio_analysis: &'a shrimply_project_evaluation::FrameAudioAnalysis,
    pub expression_cache: &'a RefCell<TransformExpressionCache>,
    pub extensions: &'a HashMap<PreviewExtensionKey, Box<dyn Any>>,
    pub guides: Option<&'a PreviewGuides>,
    pub radius_px: f32,
}

#[derive(Clone, Copy)]
pub struct GeometryPreparation<'a> {
    pub audio_analysis: &'a shrimply_project_evaluation::FrameAudioAnalysis,
    pub expression_cache: &'a RefCell<TransformExpressionCache>,
    pub viewport: PreviewViewport,
    pub extensions: Option<&'a HashMap<PreviewExtensionKey, Box<dyn Any>>>,
}

pub struct PreparedGeometry {
    pub evaluation: VisualEvaluation,
    pub keyframe_time: Time,
    pub geometry: PreviewItemGeometry,
    pub source_bounds: HashMap<uuid::Uuid, Rect>,
    pub tracked_camera: Option<TrackedCameraPreview>,
    pub item_id: uuid::Uuid,
}

impl PreparedGeometry {
    pub fn context<'a>(
        &'a self,
        position: Time,
        expression_cache: &'a RefCell<TransformExpressionCache>,
        viewport: PreviewViewport,
    ) -> BuildContext<'a> {
        BuildContext::new(
            &self.evaluation,
            position,
            expression_cache,
            viewport,
            &self.source_bounds,
            self.item_id,
        )
        .geometry(self.geometry)
        .tracked_camera(self.tracked_camera.as_ref())
    }
}

pub fn prepare_geometry(
    project: &Project,
    address: &ItemAddress,
    position: Time,
    preparation: GeometryPreparation<'_>,
) -> Option<PreparedGeometry> {
    let GeometryPreparation {
        audio_analysis,
        expression_cache,
        viewport,
        extensions,
    } = preparation;
    let item = project.video_item(address)?;
    let sequence_position =
        project.visual_sequence_sample_position(address.sequence_path(), position)?;
    let keyframe_time = project.keyframe_time(address, position)?;
    let evaluation = VisualEvaluation::for_item_with_audio(
        project,
        item,
        item.playback_sample_time(sequence_position),
        audio_analysis,
    );
    let mut source_bounds = HashMap::from([(item.id, item_source_bounds(project, item))]);
    update_text_source_bounds(&mut source_bounds, item, &evaluation, expression_cache);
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
        .and_then(|source| sample_camera(item.id, source, evaluation.local_time()));
    #[cfg(target_arch = "wasm32")]
    let tracked_camera = None;
    let context = BuildContext::new(
        &evaluation,
        position,
        expression_cache,
        viewport,
        &source_bounds,
        item.id,
    )
    .tracked_camera(tracked_camera.as_ref())
    .extensions(extensions);
    let geometry = item.preview_geometry(&context)?;
    Some(PreparedGeometry {
        evaluation,
        keyframe_time,
        geometry,
        source_bounds,
        tracked_camera,
        item_id: item.id,
    })
}

pub fn prepare_snap_scene(
    project: &Project,
    selected: &ItemAddress,
    position: Time,
    viewport: PreviewViewport,
    source_bounds: &mut HashMap<uuid::Uuid, Rect>,
    preparation: SnapPreparation<'_>,
) -> SnapScene {
    let mut scene = SnapScene::new(viewport, preparation.radius_px);
    if let Some(guides) = preparation.guides {
        scene.add_guides(&guides.vertical, &guides.horizontal);
    }
    let Some(tracks) = project.video_tracks_for_path(selected.sequence_path()) else {
        return scene;
    };
    let Some(sequence_position) =
        project.visual_sequence_sample_position(selected.sequence_path(), position)
    else {
        return scene;
    };
    for track in tracks.iter().filter(|track| track.enabled) {
        for item in &track.items {
            let address = ItemAddress::Video {
                sequence_path: selected.sequence_path().to_vec(),
                track_id: track.id,
                item_id: item.id,
            };
            if &address == selected {
                continue;
            }
            if sequence_position < item.start || sequence_position >= item.end {
                continue;
            }
            let evaluation = VisualEvaluation::for_item_with_audio(
                project,
                item,
                item.playback_sample_time(sequence_position),
                preparation.audio_analysis,
            );
            if !shrimply_project_evaluation::resolve_bool(
                &item.visibility,
                &evaluation,
                &mut preparation.expression_cache.borrow_mut(),
            ) {
                continue;
            }
            source_bounds
                .entry(item.id)
                .or_insert_with(|| item_source_bounds(project, item));
            update_text_source_bounds(
                source_bounds,
                item,
                &evaluation,
                preparation.expression_cache,
            );
            let context = BuildContext::new(
                &evaluation,
                position,
                preparation.expression_cache,
                viewport,
                source_bounds,
                item.id,
            )
            .extensions(Some(preparation.extensions));
            scene.add_provider(item, &context);
        }
    }
    scene
}

#[derive(Clone, Copy)]
pub struct BuildContext<'a> {
    evaluation: &'a VisualEvaluation,
    timeline_position: Time,
    expression_cache: &'a RefCell<TransformExpressionCache>,
    viewport: PreviewViewport,
    geometry: Option<PreviewItemGeometry>,
    source_bounds: &'a HashMap<uuid::Uuid, Rect>,
    snap_scene: Option<&'a SnapScene>,
    tracked_camera: Option<&'a TrackedCameraPreview>,
    extensions: Option<&'a HashMap<PreviewExtensionKey, Box<dyn Any>>>,
    item_id: uuid::Uuid,
}

impl<'a> BuildContext<'a> {
    pub fn new(
        evaluation: &'a VisualEvaluation,
        timeline_position: Time,
        expression_cache: &'a RefCell<TransformExpressionCache>,
        viewport: PreviewViewport,
        source_bounds: &'a HashMap<uuid::Uuid, Rect>,
        item_id: uuid::Uuid,
    ) -> Self {
        Self {
            evaluation,
            timeline_position,
            expression_cache,
            viewport,
            geometry: None,
            source_bounds,
            snap_scene: None,
            tracked_camera: None,
            extensions: None,
            item_id,
        }
    }

    pub fn geometry(mut self, geometry: PreviewItemGeometry) -> Self {
        self.geometry = Some(geometry);
        self
    }

    pub fn snapping(mut self, snap_scene: Option<&'a SnapScene>) -> Self {
        self.snap_scene = snap_scene;
        self
    }

    pub fn tracked_camera(mut self, tracked_camera: Option<&'a TrackedCameraPreview>) -> Self {
        self.tracked_camera = tracked_camera;
        self
    }

    pub fn extensions(
        mut self,
        extensions: Option<&'a HashMap<PreviewExtensionKey, Box<dyn Any>>>,
    ) -> Self {
        self.extensions = extensions;
        self
    }

    pub fn evaluation(&self) -> &'a VisualEvaluation {
        self.evaluation
    }

    pub fn expression_cache(&self) -> &'a RefCell<TransformExpressionCache> {
        self.expression_cache
    }

    pub fn source_bounds(&self) -> &'a HashMap<uuid::Uuid, Rect> {
        self.source_bounds
    }

    pub fn with_source_bounds<'b>(
        self,
        source_bounds: &'b HashMap<uuid::Uuid, Rect>,
    ) -> BuildContext<'b>
    where
        'a: 'b,
    {
        BuildContext {
            evaluation: self.evaluation,
            timeline_position: self.timeline_position,
            expression_cache: self.expression_cache,
            viewport: self.viewport,
            geometry: self.geometry,
            source_bounds,
            snap_scene: self.snap_scene,
            tracked_camera: self.tracked_camera,
            extensions: self.extensions,
            item_id: self.item_id,
        }
    }
}

impl PreviewContext for BuildContext<'_> {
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
        self.source_bounds.get(&item_id).copied()
    }

    fn item_geometry(&self, item_id: uuid::Uuid) -> Option<PreviewItemGeometry> {
        (item_id == self.item_id).then_some(self.geometry).flatten()
    }

    fn snapping(&self) -> Option<&SnapScene> {
        self.snap_scene
    }

    fn extension(&self, _target: PreviewTarget, key: PreviewExtensionKey) -> Option<&dyn Any> {
        if key == shrimply_project_document::project::TRACKED_CAMERA_PREVIEW {
            return self.tracked_camera.map(|camera| camera as &dyn Any);
        }
        self.extensions?.get(&key).map(|value| value.as_ref())
    }
}

impl PreviewBuilder for BuildContext<'_> {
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

#[cfg(not(target_arch = "wasm32"))]
pub fn live_frame_bounds(
    item: &shrimply_project_document::project::VideoItem,
    frame: &shrimply_video_recording::live_preview::LivePreviewFrame,
) -> Rect {
    let screen = item.live_item().is_some_and(|clip| clip.source.is_screen());
    frame.bounds_in_clip((item.source_width, item.source_height), !screen)
}

pub(crate) fn item_source_bounds(
    project: &Project,
    item: &shrimply_project_document::project::VideoItem,
) -> Rect {
    #[cfg(not(target_arch = "wasm32"))]
    use shrimply_video_recording::live_preview;

    #[cfg(not(target_arch = "wasm32"))]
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

pub fn update_text_source_bounds(
    source_bounds: &mut HashMap<uuid::Uuid, Rect>,
    item: &shrimply_project_document::project::VideoItem,
    evaluation: &VisualEvaluation,
    expression_cache: &RefCell<TransformExpressionCache>,
) {
    let VideoItemContent::Text(text) = &item.content else {
        return;
    };
    let mut expressions = expression_cache.borrow_mut();
    let content =
        shrimply_project_evaluation::resolve_text(&text.text, evaluation, &mut expressions);
    let font_size =
        shrimply_project_evaluation::resolve_scalar(&text.font_size, evaluation, &mut expressions)
            .max(1.0);
    let font_weight = shrimply_project_evaluation::resolve_scalar(
        &text.font_weight,
        evaluation,
        &mut expressions,
    );
    let tracking =
        shrimply_project_evaluation::resolve_scalar(&text.tracking, evaluation, &mut expressions);
    let line_height = shrimply_project_evaluation::resolve_scalar(
        &text.line_height,
        evaluation,
        &mut expressions,
    )
    .max(f32::EPSILON);
    #[cfg(not(target_arch = "wasm32"))]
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
    #[cfg(target_arch = "wasm32")]
    let size = {
        use ika_fonts::{
            Font,
            portable::{self, LayoutOptions},
        };
        use parley::{FontWeight, LineHeight, StyleProperty};
        let families: Vec<_> = text
            .font_families
            .iter()
            .map(|family| family.name().to_owned())
            .collect();
        let Ok(layout) = portable::layout(
            &Font::from(families),
            &content,
            LayoutOptions {
                size: font_size,
                width: None,
                overflow_wrap: None,
                max_bytes: usize::MAX,
            },
            |builder| {
                builder.push_default(StyleProperty::FontWeight(FontWeight::new(font_weight)));
                builder.push_default(StyleProperty::LetterSpacing(tracking));
                builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
                    line_height,
                )));
            },
        ) else {
            return;
        };
        Vec2::new(layout.width(), layout.height())
    };
    source_bounds.insert(
        item.id,
        Rect::from_min_size(Vec2::ZERO, size.max(Vec2::ONE)),
    );
}

#[cfg(not(target_arch = "wasm32"))]
pub fn sample_camera(
    id: uuid::Uuid,
    source: &shrimply_3dgs_core::TrackingCameraSource,
    time: shrimply_project_document::project::Time,
) -> Option<shrimply_project_document::project::TrackedCameraPreview> {
    shrimply_visual_core::camera_reconstruction::sample(id, source, time).map(|camera| {
        shrimply_project_document::project::TrackedCameraPreview {
            position: camera.position,
            rotation: camera.rotation,
            projection: camera.projection,
            vertical_fov_degrees: camera.vertical_fov_degrees,
        }
    })
}
