#![recursion_limit = "256"]

#[cfg(not(target_arch = "wasm32"))]
pub mod benchmark;
#[cfg(not(target_arch = "wasm32"))]
pub mod capture;
#[cfg(not(target_arch = "wasm32"))]
mod decode;
#[cfg(not(target_arch = "wasm32"))]
pub use decode::DecodedImage;
#[cfg(not(target_arch = "wasm32"))]
mod generated;
#[cfg(not(target_arch = "wasm32"))]
mod items;
#[cfg(not(target_arch = "wasm32"))]
mod layers;
#[cfg(not(target_arch = "wasm32"))]
pub mod math;
#[cfg(not(target_arch = "wasm32"))]
mod media;
pub mod playback;
pub mod scopes;
#[cfg(not(target_arch = "wasm32"))]
pub mod worker;
#[cfg(not(target_arch = "wasm32"))]
pub use worker::ProjectInvalidation;

#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_project_evaluation::FrameAudioAnalysis;
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_video_recording::live_preview::{LivePreviewFrame, LivePreviewPixels};
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_visual_core::shutdown_visual_workers;

#[cfg(not(target_arch = "wasm32"))]
pub use ika::image::Raster;
#[cfg(not(target_arch = "wasm32"))]
use panko_core::Time;
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_preview_provider_nori::accuracy::CompositeAccuracy;
use shrimply_project_document::project::{ItemAddress, Project};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::{TrackAddress, VideoItemContent, video_source_time_at};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve_bool, resolve_scalar,
};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_render_core::{LayerKind, Nv12LayerParams, TextureAddressMode};

/// Match the focused visual clip, falling back to the first selected visual clip.
pub fn scope_clip(
    project: &Project,
    selection: &shrimply_timeline_edit::selection_state::SharedSelectionState,
) -> Option<ItemAddress> {
    use shrimply_timeline_edit::selection_state;
    selection_state::focused_video_address(selection, project)
        .filter(|address| project.video_item(address).is_some())
        .or_else(|| {
            selection_state::selected_item_addresses(selection, project)
                .into_iter()
                .find(|address| project.video_item(address).is_some())
        })
}

#[cfg(not(target_arch = "wasm32"))]
pub struct Layer {
    pub scope_source: Option<ScopeSource>,
    pub parameters: Nv12LayerParams,
    pub transform: shrimply_render_core::math::Mat3,
    pub source: Source,
    pub transitions: Vec<TransitionStage>,
    pub effects: Vec<shrimply_visual_core::raster_modifiers::Modifier>,
    pub render_size: (u32, u32),
    pub output_transform: shrimply_render_core::math::Mat3,
    pub motion_blur: Option<Vec<panko_geometry::ComposedTransform2D>>,
    pub morph_scene: Option<shrimply_visual_core::vector_morph::MorphScene>,
    pub alpha_mask: Option<shrimply_visual_core::alpha_mask::ResolvedShapeAlphaMask>,
    pub video_mask: Option<VideoMask>,
    pub stabilization: Option<shrimply_visual_core::stabilization::StabilizationWarp>,
}

#[cfg(not(target_arch = "wasm32"))]
pub enum ScopeSource {
    Current,
    VectorMorphEndpoint(Box<Layer>),
}

#[cfg(not(target_arch = "wasm32"))]
impl Layer {
    pub fn has_effects(&self) -> bool {
        !self.effects.is_empty()
            || !self.transitions.is_empty()
            || self.motion_blur.is_some()
            || self.alpha_mask.is_some()
            || self.video_mask.is_some()
            || self.stabilization.is_some()
    }

    pub fn accepts_bounded_canvas(&self) -> bool {
        use shrimply_render_core::{math::Mat3, normal_texel_layer};
        !self.has_effects()
            && self.transform == Mat3::IDENTITY
            && self.output_transform == Mat3::IDENTITY
            && normal_texel_layer(&self.parameters)
            && self
                .parameters
                .sample_method
                .samples_texel_centers_exactly()
    }

    pub fn canvas_extent(
        &self,
        bounds_supported: bool,
    ) -> shrimply_visual_core::generated::CanvasExtent {
        use shrimply_visual_core::generated::CanvasExtent;
        if !bounds_supported || !self.accepts_bounded_canvas() {
            CanvasExtent::Full
        } else if self.scope_source.is_some() {
            // The waveform uses the clip's exact extent for its sampling grid.
            CanvasExtent::Tight
        } else {
            CanvasExtent::Tiled
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct VideoMask {
    pub image: DecodedImage,
    pub size: (u32, u32),
    pub sampling: shrimply_render_core::VideoSampleMethod,
}

#[cfg(not(target_arch = "wasm32"))]
pub enum Source {
    Generated(Box<shrimply_visual_core::generated::GeneratedFrame>),
    Group(Vec<Layer>),
    Image(Raster),
    LivePreview(std::sync::Arc<shrimply_video_recording::live_preview::LivePreviewFrame>),
    #[cfg(any(
        target_os = "linux",
        windows,
        target_os = "macos",
        target_os = "android"
    ))]
    Video(std::sync::Arc<shrimply_visual_frame::VideoFrame>),
    Background(Box<shrimply_render_core::background_shader::BackgroundUniforms>),
    Manim(ManimFrame),
    RasterMorph(Box<RasterMorph>),
    LayeredImage(Box<shrimply_visual_core::layered_image::Prepared>),
    Gaussian(Box<shrimply_visual_core::gaussian::Prepared>),
    Obj(Box<shrimply_visual_core::obj::Prepared>),
}

#[cfg(not(target_arch = "wasm32"))]
pub struct RasterMorph {
    pub key: MorphCacheKey,
    pub outgoing: Box<Layer>,
    pub incoming: Box<Layer>,
    pub progress: f32,
    pub cacheable: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl RasterMorph {
    pub fn scope_endpoint_index(&self) -> Option<usize> {
        [&self.outgoing, &self.incoming]
            .into_iter()
            .position(|layer| layer.scope_source.is_some())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct ManimFrame {
    pub item_id: uuid::Uuid,
    pub source: shrimply_manim_wgpu::SourceIdentity,
    pub prepared: std::sync::Arc<shrimply_manim_wgpu::PreparedAnimation>,
    pub frame_index: usize,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct TransitionStage {
    pub transform: shrimply_render_core::math::Mat3,
    pub effect: Option<shrimply_visual_core::transition::RasterTransition>,
}

/// What can be isolated by sampling this completed frame without recompositing.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameContent {
    Live,
    Composite,
    Track {
        track: uuid::Uuid,
        only_item: Option<uuid::Uuid>,
    },
}

#[cfg(not(target_arch = "wasm32"))]
pub struct FramePlan {
    pub ebi_sources: std::sync::Arc<shrimply_visual_core::ebi::inspection::FrameSources>,
    pub time: Time,
    pub accuracy: CompositeAccuracy,
    pub loading: bool,
    pub content: FrameContent,
    pub audio_analysis: FrameAudioAnalysis,
    pub layers: Vec<Layer>,
    pub external_layers: Vec<ExternalLayers>,
    pub width: u32,
    pub height: u32,
}

#[cfg(not(target_arch = "wasm32"))]
impl FramePlan {
    pub fn can_clear_preview(&self) -> bool {
        !self.loading
            && self.content != FrameContent::Live
            && self.layers.is_empty()
            && self.external_layers.is_empty()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct ExternalLayers {
    pub dependency: shrimply_visual_core::raster_modifiers::ExternalDependency,
    pub layers: Vec<Layer>,
}

#[cfg(not(target_arch = "wasm32"))]
struct PreparedDependency<'a> {
    dependency: shrimply_visual_core::raster_modifiers::ExternalDependency,
    audio: FrameAudioAnalysis,
    items: Vec<items::PreparedItem<'a>>,
}

#[derive(Default)]
#[cfg(not(target_arch = "wasm32"))]
struct DependencyTraversal<'a> {
    stack: Vec<ItemAddress>,
    records: Vec<PreparedDependency<'a>>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
#[cfg(not(target_arch = "wasm32"))]
pub struct MorphCacheKey {
    sequence_path: Vec<uuid::Uuid>,
    track_id: uuid::Uuid,
    outgoing_id: uuid::Uuid,
    incoming_id: uuid::Uuid,
    width: u32,
    height: u32,
    content_revision: u64,
    cacheable: bool,
}

/// Selects capture output while retaining the full project for external dependencies.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg(not(target_arch = "wasm32"))]
pub enum CaptureTarget {
    Items(Vec<uuid::Uuid>),
    Item(ItemAddress),
    Track(TrackAddress),
    ModifierInput {
        address: ItemAddress,
        snap_content: bool,
    },
}

/// Shared media scheduling and evaluated layer inputs. Pixel rendering belongs to
/// the shared Slang kernels dispatched by the selected GPU backend.
#[derive(Default)]
#[cfg(not(target_arch = "wasm32"))]
pub struct Scene {
    pub scope_target: Option<std::sync::Arc<ItemAddress>>,
    pub preview_extent: Option<[u32; 2]>,
    paint_caches: std::collections::HashMap<
        uuid::Uuid,
        std::rc::Rc<std::cell::RefCell<shrimply_paint_render::PaintCache>>,
    >,
    media: media::Media,
    /// Evaluation and vector drawing share one engine and compiled-expression lifetime.
    pub expressions: TransformExpressionCache,
    requested_accuracy: CompositeAccuracy,
    prepared: Option<(Time, u64, CompositeAccuracy, Option<u64>)>,
    excluded_item_id: Option<uuid::Uuid>,
    capture_target: Option<CaptureTarget>,
    audio_sampler: shrimply_audio_engine::streaming::FrameAudioSampler,
    audio_revision: u64,
    audio_pending: bool,
    sampled_audio: Vec<FrameAudioAnalysis>,
    morphs: std::collections::HashMap<
        MorphCacheKey,
        std::rc::Rc<shrimply_visual_core::vector_morph::PreparedVectorMorph>,
    >,
    manim: std::collections::HashMap<uuid::Uuid, shrimply_manim_wgpu::Source>,
    ebi: std::collections::HashMap<uuid::Uuid, shrimply_visual_core::ebi::Source>,
    ebi_video_backend: Option<shrimply_visual_core::ebi::VideoBackend>,
    ebi_errors: Vec<String>,
    ebi_loading: bool,
    ebi_active: std::collections::HashSet<uuid::Uuid>,
    ebi_sources: shrimply_visual_core::ebi::inspection::FrameSources,
    strict_sources: bool,
    source_waker: Option<shrimply_visual_core::generated::SourceWake>,
    manim_updates: Vec<shrimply_manim_state::Update>,
    manim_loading: bool,
    manim_pending: bool,
    blender: std::collections::HashMap<uuid::Uuid, shrimply_visual_core::blender::Source>,
    blender_images: std::collections::HashMap<
        uuid::Uuid,
        (std::sync::Arc<shrimply_visual_core::blender::Frame>, Raster),
    >,
    blender_loading_image: Option<(shrimply_project_document::project::CanvasSize, Raster)>,
    blender_loading: bool,
    gaussians: std::collections::HashMap<uuid::Uuid, shrimply_visual_core::gaussian::Source>,
    objs: std::collections::HashMap<uuid::Uuid, shrimply_visual_core::obj::State>,
    stabilization_pending: bool,
    live_recording_enabled: bool,
    live_recording_generation: u64,
    live_frames: std::collections::HashMap<uuid::Uuid, HeldLiveFrame>,
}

#[cfg(not(target_arch = "wasm32"))]
struct HeldLiveFrame {
    interval: Time,
    accepted: std::time::Instant,
    frame: std::sync::Arc<LivePreviewFrame>,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn active_live_recording(
    project: &Project,
    time: Time,
) -> Option<(usize, Option<std::sync::Arc<LivePreviewFrame>>)> {
    shrimply_video_recording::live_preview::active_at(time).and_then(|(track_id, frame)| {
        project
            .video_tracks
            .iter()
            .position(|track| track.id == track_id && track.enabled)
            .map(|track_index| (track_index, frame))
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn live_preview_item(
    item: std::borrow::Cow<'_, shrimply_project_document::VideoItem>,
    enabled: bool,
) -> Option<std::borrow::Cow<'_, shrimply_project_document::VideoItem>> {
    use std::borrow::Cow;
    if !item.is_live() {
        return Some(item);
    }
    if !item.has_recorded_live_media() {
        return enabled.then_some(item);
    }
    use shrimply_video_recording::live_preview::recording_frame;
    if enabled
        && recording_frame(
            item.id,
            item.live_state()
                .is_some_and(|state| state.needs_recording()),
        )
        .is_some()
    {
        let mut live = item.into_owned();
        live.file = Default::default();
        live.alpha_mask_video = None;
        live.stabilize_video = false;
        return Some(Cow::Owned(live));
    }
    Some(item)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn live_clip_frame_transform(
    item: &shrimply_project_document::VideoItem,
    frame: &shrimply_video_recording::live_preview::LivePreviewFrame,
) -> panko::Mat3 {
    use panko::{Mat3, Vec2};

    let pixels = Vec2::new(frame.width as f32, frame.height as f32).max(Vec2::ONE);
    let bounds = shrimply_preview_interaction_nori::provider::live_frame_bounds(item, frame);
    let oriented_pixels = frame.oriented_size(pixels);
    Mat3::from_translation(bounds.min)
        * Mat3::from_scale(bounds.size() / oriented_pixels)
        * panko_geometry::ResolvedTransform2D {
            position: oriented_pixels * 0.5,
            anchor: pixels * 0.5,
            rotation_degrees: frame.rotation_degrees as f32,
            ..panko_geometry::ResolvedTransform2D::IDENTITY
        }
        .matrix()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn live_recording_transform(
    canvas_size: shrimply_project_document::project::CanvasSize,
    frame: &shrimply_video_recording::live_preview::LivePreviewFrame,
) -> panko_geometry::ResolvedTransform2D {
    let mut transform =
        panko_geometry::ResolvedTransform2D::natural_size(canvas_size, frame.width, frame.height);
    if frame.display_width != frame.width || frame.display_height != frame.height {
        transform.scale = panko::Vec2::new(
            frame.display_width.max(1) as f32 / frame.width.max(1) as f32,
            frame.display_height.max(1) as f32 / frame.height.max(1) as f32,
        );
    }
    transform.rotation_degrees = frame.rotation_degrees as f32;
    transform
}

#[cfg(not(target_arch = "wasm32"))]
impl Scene {
    fn live_recording_active(&self) -> bool {
        self.live_recording_enabled && self.capture_target.is_none() && !self.strict_sources
    }

    pub fn enable_live_recording(&mut self) {
        self.live_recording_enabled = true;
        if let Some(wake) = &self.source_waker {
            shrimply_video_recording::live_preview::register_waker(std::sync::Arc::downgrade(wake));
        }
    }
    pub fn take_ebi_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.ebi_errors)
    }
    pub fn set_ebi_video_backend(&mut self, backend: shrimply_visual_core::ebi::VideoBackend) {
        for source in self.ebi.values_mut() {
            source.set_video_backend(backend.clone());
        }
        self.ebi_video_backend = Some(backend);
    }
    pub fn set_source_waker(&mut self, wake: Option<shrimply_visual_core::generated::SourceWake>) {
        self.media.set_source_waker(wake.clone());
        for source in self.ebi.values_mut() {
            source.set_waker(wake.clone());
        }
        if self.live_recording_enabled
            && let Some(wake) = &wake
        {
            shrimply_video_recording::live_preview::register_waker(std::sync::Arc::downgrade(wake));
        }
        self.source_waker = wake;
    }
    pub fn set_strict_sources(&mut self, value: bool) {
        if self.strict_sources != value {
            self.strict_sources = value;
            self.prepared = None;
        }
    }
    pub fn set_decoder_limit(&mut self, maximum: usize) {
        self.media.set_decoder_limit(maximum);
    }

    pub fn take_manim_updates(&mut self) -> Vec<shrimply_manim_state::Update> {
        std::mem::take(&mut self.manim_updates)
    }

    pub fn set_exclusion(&mut self, excluded_item_id: Option<uuid::Uuid>) {
        if self.excluded_item_id != excluded_item_id {
            self.excluded_item_id = excluded_item_id;
            self.prepared = None;
        }
    }

    fn inspection_position(&self, project: &Project, position: Time) -> Time {
        let Some(CaptureTarget::Item(item)) = &self.capture_target else {
            return position;
        };
        let Some((start, end)) = project.projected_item_times(item) else {
            return position;
        };
        if position < start {
            start
        } else if position >= end {
            // End is exclusive. Keep the last visible frame when the playhead leaves a clip.
            let last_frame = end.as_frame_ceil(project.fps).saturating_sub(1);
            panko_core::time_from_frame(last_frame, project.fps)
                .unwrap_or(start)
                .max(start)
        } else {
            position
        }
    }

    pub fn set_capture_target(&mut self, target: Option<CaptureTarget>) -> bool {
        if self.capture_target == target {
            return false;
        }
        self.capture_target = target;
        self.prepared = None;
        true
    }

    pub fn needs_update(&self) -> bool {
        self.media.needs_update()
            || self
                .ebi
                .iter()
                .any(|(id, source)| self.ebi_active.contains(id) && source.needs_update())
            || self.audio_pending
            || self.manim_loading
            || self.manim_pending
            || self.blender_loading
            || self.stabilization_pending
            || (self.live_recording_active()
                && self.live_recording_generation
                    != shrimply_video_recording::live_preview::generation())
    }

    /// Request another frame without discarding decoder or source caches.
    pub fn request_frame(&mut self) {
        self.prepared = None;
    }

    /// Rebuild the composition and its derived morph data. Keep the media
    /// cache, whose requests identify their individual sources.
    pub fn request_project_frame(&mut self, audio_changed: bool) {
        if audio_changed {
            self.audio_revision = self.audio_revision.wrapping_add(1);
            self.audio_pending = false;
            self.sampled_audio.clear();
        }
        self.morphs.clear();
        self.request_frame();
    }

    fn refresh_ebi_sources(&mut self, project: &Project) {
        if self.ebi.is_empty() {
            return;
        }
        let files = project.project_sources();
        for item in project.video_items() {
            if matches!(item.content, VideoItemContent::Ebi(_))
                && let Some(source) = self.ebi.get_mut(&item.id)
                && let Err(error) = source.refresh_project(
                    item,
                    project.canvas_size,
                    project.fps,
                    false,
                    Some(&files),
                )
            {
                tracing::warn!(item_id = %item.id, %error, "Could not refresh Ebi clip timing");
            }
        }
    }

    pub fn invalidate(&mut self) {
        self.media.invalidate();
        self.paint_caches.clear();
        self.expressions = TransformExpressionCache::default();
        self.request_project_frame(true);
        self.manim_loading = false;
        self.ebi_loading = false;
        self.manim_pending = false;
        self.blender.clear();
        self.blender_images.clear();
        self.blender_loading_image = None;
        self.blender_loading = false;
        self.gaussians.clear();
        self.objs.clear();
        self.live_frames.clear();
        self.stabilization_pending = false;
    }

    pub fn prepare(
        &mut self,
        project: &Project,
        time: Time,
        accuracy: CompositeAccuracy,
    ) -> Result<Option<FramePlan>, String> {
        self.live_frames.retain(|id, _| {
            project.video_item_by_id(*id).is_some_and(|item| {
                item.is_live()
                    && item.frame_rate_limit()
                        != shrimply_project_document::project::native_playback_fps()
            })
        });
        self.paint_caches.retain(|item_id, _| {
            project
                .video_item_by_id(*item_id)
                .is_some_and(|item| matches!(item.content, VideoItemContent::Paint(_)))
        });
        self.ebi.retain(|item_id, _| {
            project
                .video_item_by_id(*item_id)
                .is_some_and(|item| matches!(item.content, VideoItemContent::Ebi(_)))
        });
        self.manim.retain(|item_id, _| {
            project
                .video_item_by_id(*item_id)
                .is_some_and(|item| matches!(item.content, VideoItemContent::Manim(_)))
        });
        self.blender.retain(|item_id, _| {
            project
                .video_item_by_id(*item_id)
                .is_some_and(|item| matches!(item.content, VideoItemContent::Blender(_)))
        });
        self.blender_images
            .retain(|item_id, _| self.blender.contains_key(item_id));
        self.gaussians.retain(|item_id, source| {
            project
                .video_item_by_id(*item_id)
                .is_some_and(|item| source.matches(item))
        });
        self.objs.retain(|item_id, state| {
            project
                .video_item_by_id(*item_id)
                .is_some_and(|item| state.matches(item))
        });
        self.requested_accuracy = accuracy;
        let audio = self
            .audio_sampler
            .sample(project, time, self.audio_revision);
        self.sampled_audio.clear();
        let mut requests = Vec::new();
        let capture_target = self.capture_target.clone();
        let live_generation = shrimply_video_recording::live_preview::generation();
        let items = self.items(
            project,
            &project.video_tracks,
            &audio,
            &items::Scope {
                time,
                ..Default::default()
            },
            capture_target.as_ref().map(|target| match target {
                CaptureTarget::Items(ids) => items::Target::Items(ids),
                CaptureTarget::Item(address) => items::Target::Item {
                    address,
                    scope_positions: None,
                    modifier_input: None,
                },
                CaptureTarget::ModifierInput {
                    address,
                    snap_content,
                } => items::Target::Item {
                    address,
                    scope_positions: None,
                    modifier_input: Some(*snap_content),
                },
                CaptureTarget::Track(address) => items::Target::Track(address),
            }),
            &mut requests,
        )?;
        let mut traversal = DependencyTraversal::default();
        for (dependency, dependency_audio) in external_dependencies(project, &items, &audio)? {
            self.collect_external_dependency(
                project,
                time,
                dependency,
                dependency_audio,
                &mut requests,
                &mut traversal,
            )?;
        }
        let dependency_records = traversal.records;
        if !self
            .media
            .request(requests, accuracy.continuous_playback().then_some(time))?
        {
            return Ok(None);
        }
        self.live_recording_generation = live_generation;
        let live_recording = self
            .live_recording_active()
            .then(|| active_live_recording(project, time))
            .flatten();
        let contains_live_input = live_recording.is_some()
            || items.iter().any(items::PreparedItem::uses_live_input)
            || dependency_records.iter().any(|dependency| {
                dependency
                    .items
                    .iter()
                    .any(items::PreparedItem::uses_live_input)
            });
        // Decide from the evaluated layers, before they are consumed. This travels
        // with the submitted frame, even if the clock has moved across a cut.
        let content = if contains_live_input {
            FrameContent::Live
        } else if self.excluded_item_id.is_some() || self.capture_target.is_some() {
            FrameContent::Composite
        } else {
            FrameContent::from_items(&items)
        };
        let key = (
            time,
            self.media.revision(),
            accuracy,
            self.live_recording_active().then_some(live_generation),
        );
        if self.prepared == Some(key)
            && !self.audio_pending
            && !self.manim_loading
            && !self.blender_loading
            && !self
                .ebi
                .iter()
                .any(|(id, source)| self.ebi_active.contains(id) && source.needs_update())
        {
            return Ok(None);
        }
        self.manim_loading = false;
        self.ebi_loading = false;
        self.manim_pending = false;
        self.blender_loading = false;
        self.stabilization_pending = false;
        self.ebi_active.clear();
        self.ebi_sources = Default::default();
        let mut external_layers = Vec::with_capacity(dependency_records.len());
        for dependency in dependency_records {
            external_layers.push(ExternalLayers {
                dependency: dependency.dependency,
                layers: self.layers(project, &dependency.audio, dependency.items, None)?,
            });
        }
        let live_layer =
            live_recording.and_then(|(track, frame)| frame.map(|frame| (track, frame)));
        let layers = self.layers(project, &audio, items, live_layer)?;
        if self.manim_pending || self.stabilization_pending {
            return Ok(None);
        }
        let failures = std::iter::once(&audio)
            .chain(&self.sampled_audio)
            .flat_map(FrameAudioAnalysis::failures)
            .collect::<Vec<_>>();
        if !failures.is_empty() {
            return Err(failures.join("\n"));
        }
        self.audio_pending = std::iter::once(&audio)
            .chain(&self.sampled_audio)
            .any(FrameAudioAnalysis::pending);
        if self.audio_pending && accuracy.content_accurate() {
            return Ok(None);
        }
        self.prepared = Some(key);
        Ok(Some(FramePlan {
            ebi_sources: std::sync::Arc::new(std::mem::take(&mut self.ebi_sources)),
            time,
            accuracy,
            loading: self.manim_loading || self.blender_loading || self.ebi_loading,
            content,
            audio_analysis: audio,
            layers,
            external_layers,
            width: project.canvas_size.width,
            height: project.canvas_size.height,
        }))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn external_dependencies(
    project: &Project,
    items: &[items::PreparedItem<'_>],
    audio: &FrameAudioAnalysis,
) -> Result<
    Vec<(
        shrimply_visual_core::raster_modifiers::ExternalDependency,
        FrameAudioAnalysis,
    )>,
    String,
> {
    let mut dependencies = Vec::new();
    for prepared in items {
        let item_audio = prepared.audio.as_ref().unwrap_or(audio);
        if let Some(children) = &prepared.children {
            for dependency in external_dependencies(project, children, item_audio)? {
                if !dependencies
                    .iter()
                    .any(|(current, _)| current == &dependency.0)
                {
                    dependencies.push(dependency);
                }
            }
        }
        for dependency in shrimply_visual_core::raster_modifiers::external_dependencies(
            shrimply_visual_core::raster_modifiers::ChainRequest {
                project,
                address: &prepared.address,
                item: &prepared.item,
                position: prepared.sample_time,
                scope_positions: &prepared.scope_positions,
                require_complete_assets: false,
            },
        )? {
            if !dependencies
                .iter()
                .any(|(current, _)| current == &dependency)
            {
                dependencies.push((dependency, item_audio.clone()));
            }
        }
    }
    Ok(dependencies)
}

#[cfg(not(target_arch = "wasm32"))]
impl Scene {
    fn collect_external_dependency<'a>(
        &mut self,
        project: &'a Project,
        root_time: Time,
        dependency: shrimply_visual_core::raster_modifiers::ExternalDependency,
        audio: FrameAudioAnalysis,
        requests: &mut Vec<media::Request>,
        traversal: &mut DependencyTraversal<'a>,
    ) -> Result<(), String> {
        if traversal
            .records
            .iter()
            .any(|record| record.dependency == dependency)
        {
            return Ok(());
        }
        if traversal.stack.contains(&dependency.address) {
            return Err("cyclic mask reference".to_string());
        }
        traversal.stack.push(dependency.address.clone());
        let dependency_items = self.items(
            project,
            &project.video_tracks,
            &audio,
            &items::Scope {
                time: root_time,
                ..Default::default()
            },
            Some(items::Target::Item {
                address: &dependency.address,
                scope_positions: Some(&dependency.scope_positions),
                modifier_input: None,
            }),
            requests,
        )?;
        for (child, child_audio) in external_dependencies(project, &dependency_items, &audio)? {
            self.collect_external_dependency(
                project,
                root_time,
                child,
                child_audio,
                requests,
                traversal,
            )?;
        }
        traversal.stack.pop();
        traversal.records.push(PreparedDependency {
            dependency,
            audio,
            items: dependency_items,
        });
        Ok(())
    }
}
