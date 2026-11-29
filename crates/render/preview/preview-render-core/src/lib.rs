#![recursion_limit = "256"]

pub mod benchmark;
pub mod capture;
mod decode;
pub use decode::DecodedImage;
mod generated;
mod items;
mod layers;
pub mod math;
mod media;
pub use shrimply_drawing_skia::media::rgba_pixels;
pub mod playback;
pub mod worker;
pub use worker::ProjectInvalidation;

pub use shrimply_project_evaluation::FrameAudioAnalysis;
pub use shrimply_video_recording::live_preview::{LivePreviewFrame, LivePreviewPixels};

use shrimply_math_core::Time;
pub use shrimply_preview_provider_skia::accuracy::CompositeAccuracy;
use shrimply_preview_provider_skia::accuracy::{FINAL_PREVIEW_DELAY, LOCAL_SCRUB_WINDOW_SECONDS};
use shrimply_project_document::project::{
    ItemAddress, Project, TrackAddress, VideoItemContent, video_source_time_at,
};
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve_bool, resolve_scalar,
};
use shrimply_render_core::{LayerKind, Nv12LayerParams, TextureAddressMode};
use skia_safe::Image;
use std::time::Instant;

pub struct Layer {
    pub parameters: Nv12LayerParams,
    pub transform: shrimply_render_core::math::Mat3,
    pub source: Source,
    pub transitions: Vec<TransitionStage>,
    pub effects: Vec<shrimply_visual_core::raster_modifiers::Modifier>,
    pub render_size: (u32, u32),
    pub output_transform: shrimply_render_core::math::Mat3,
    pub motion_blur: Option<Vec<shrimply_math_geometry::ComposedTransform2D>>,
    pub morph_scene: Option<shrimply_visual_core::vector_morph::MorphScene>,
    pub alpha_mask: Option<shrimply_visual_core::alpha_mask::ResolvedShapeAlphaMask>,
    pub video_mask: Option<VideoMask>,
    pub stabilization: Option<shrimply_visual_core::stabilization::StabilizationWarp>,
}

impl Layer {
    pub fn has_effects(&self) -> bool {
        !self.effects.is_empty()
            || !self.transitions.is_empty()
            || self.motion_blur.is_some()
            || self.alpha_mask.is_some()
            || self.video_mask.is_some()
            || self.stabilization.is_some()
    }
}

pub struct VideoMask {
    pub image: DecodedImage,
    pub size: (u32, u32),
    pub sampling: shrimply_render_core::VideoSampleMethod,
}

pub enum Source {
    Generated(Box<shrimply_visual_core::generated::GeneratedFrame>),
    Group(Vec<Layer>),
    Image(Image),
    LivePreview(std::sync::Arc<shrimply_video_recording::live_preview::LivePreviewFrame>),
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "android"))]
    Video(std::sync::Arc<shrimply_visual_frame::VideoFrame>),
    Background(Box<shrimply_render_core::background_spirv::BackgroundUniforms>),
    Manim(ManimFrame),
    RasterMorph(Box<RasterMorph>),
    LayeredImage(Box<shrimply_visual_core::layered_image::Prepared>),
    Gaussian(Box<shrimply_visual_core::gaussian::Prepared>),
    Obj(Box<shrimply_visual_core::obj::Prepared>),
}

pub struct RasterMorph {
    pub key: MorphCacheKey,
    pub outgoing: Box<Layer>,
    pub incoming: Box<Layer>,
    pub progress: f32,
    pub cacheable: bool,
}

pub struct ManimFrame {
    pub item_id: uuid::Uuid,
    pub source: shrimply_manim_wgpu::SourceIdentity,
    pub prepared: std::sync::Arc<shrimply_manim_wgpu::PreparedAnimation>,
    pub frame_index: usize,
}

pub struct TransitionStage {
    pub transform: shrimply_render_core::math::Mat3,
    pub effect: Option<shrimply_visual_core::transition::RasterTransition>,
}

pub struct FramePlan {
    pub sanim_sources: std::sync::Arc<shrimply_visual_core::sanim::inspection::FrameSources>,
    pub time: Time,
    pub accuracy: CompositeAccuracy,
    pub loading: bool,
    pub audio_analysis: FrameAudioAnalysis,
    pub layers: Vec<Layer>,
    pub external_layers: Vec<ExternalLayers>,
    pub width: u32,
    pub height: u32,
}

pub struct ExternalLayers {
    pub dependency: shrimply_visual_core::raster_modifiers::ExternalDependency,
    pub layers: Vec<Layer>,
}

struct PreparedDependency<'a> {
    dependency: shrimply_visual_core::raster_modifiers::ExternalDependency,
    audio: FrameAudioAnalysis,
    items: Vec<items::PreparedItem<'a>>,
}

#[derive(Default)]
struct DependencyTraversal<'a> {
    stack: Vec<ItemAddress>,
    records: Vec<PreparedDependency<'a>>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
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
pub struct Scene {
    paint_caches: std::collections::HashMap<
        uuid::Uuid,
        std::rc::Rc<std::cell::RefCell<shrimply_paint_skia::PaintCache>>,
    >,
    media: media::Media,
    /// Evaluation and vector drawing share one engine and compiled-expression lifetime.
    pub expressions: TransformExpressionCache,
    previous_time: Option<Time>,
    playing: bool,
    scrubbing: bool,
    moved_at: Option<Instant>,
    accuracy: CompositeAccuracy,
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
    sanim: std::collections::HashMap<uuid::Uuid, shrimply_visual_core::sanim::Source>,
    sanim_errors: Vec<String>,
    sanim_loading: bool,
    sanim_active: std::collections::HashSet<uuid::Uuid>,
    sanim_sources: shrimply_visual_core::sanim::inspection::FrameSources,
    strict_sources: bool,
    source_waker: Option<shrimply_visual_core::generated::SourceWake>,
    manim_updates: Vec<shrimply_manim_state::Update>,
    manim_loading: bool,
    manim_pending: bool,
    blender: std::collections::HashMap<uuid::Uuid, shrimply_visual_core::blender::Source>,
    blender_images: std::collections::HashMap<
        uuid::Uuid,
        (std::sync::Arc<shrimply_visual_core::blender::Frame>, Image),
    >,
    blender_loading_image: Option<(shrimply_project_document::project::CanvasSize, Image)>,
    blender_loading: bool,
    gaussians: std::collections::HashMap<uuid::Uuid, shrimply_visual_core::gaussian::Source>,
    objs: std::collections::HashMap<uuid::Uuid, shrimply_visual_core::obj::State>,
    stabilization_pending: bool,
    live_recording_enabled: bool,
    live_recording_generation: u64,
    auto_settle: bool,
}

pub fn active_live_recording(
    project: &Project,
    time: Time,
) -> Option<(
    usize,
    std::sync::Arc<shrimply_video_recording::live_preview::LivePreviewFrame>,
)> {
    shrimply_video_recording::live_preview::current_at(time).and_then(|(track_id, frame)| {
        project
            .video_tracks
            .iter()
            .position(|track| track.id == track_id && track.enabled)
            .map(|track_index| (track_index, frame))
    })
}

pub fn live_recording_transform(
    canvas_size: shrimply_project_document::project::CanvasSize,
    frame: &shrimply_video_recording::live_preview::LivePreviewFrame,
) -> shrimply_math_geometry::ResolvedTransform2D {
    let mut transform = shrimply_math_geometry::ResolvedTransform2D::natural_size(
        canvas_size,
        frame.width,
        frame.height,
    );
    if frame.display_width != frame.width || frame.display_height != frame.height {
        transform.scale = glam::Vec2::new(
            frame.display_width.max(1) as f32 / frame.width.max(1) as f32,
            frame.display_height.max(1) as f32 / frame.height.max(1) as f32,
        );
    }
    transform.rotation_degrees = frame.rotation_degrees as f32;
    transform
}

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
    pub fn enable_auto_settle(&mut self) {
        self.auto_settle = true;
    }
    pub fn take_sanim_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.sanim_errors)
    }
    pub fn set_source_waker(&mut self, wake: Option<shrimply_visual_core::generated::SourceWake>) {
        self.media.set_source_waker(wake.clone());
        for source in self.sanim.values_mut() {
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
                .sanim
                .iter()
                .any(|(id, source)| self.sanim_active.contains(id) && source.needs_update())
            || self.audio_pending
            || self.manim_loading
            || self.manim_pending
            || self.blender_loading
            || self.stabilization_pending
            || (self.live_recording_active()
                && self.live_recording_generation
                    != shrimply_video_recording::live_preview::generation())
            || (self.auto_settle
                && self.scrubbing
                && self.requested_accuracy != CompositeAccuracy::FULLY_ACCURATE)
    }

    pub fn set_interaction(&mut self, accuracy: CompositeAccuracy) {
        self.playing = accuracy.continuous_playback();
        self.scrubbing = !accuracy.content_accurate() && !self.playing;
        self.requested_accuracy = accuracy;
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
        self.moved_at = Some(Instant::now());
        self.request_frame();
    }

    pub fn invalidate(&mut self) {
        self.media.invalidate();
        self.paint_caches.clear();
        self.expressions = TransformExpressionCache::default();
        self.previous_time = None;
        self.request_project_frame(true);
        self.moved_at = None;
        self.manim_loading = false;
        self.sanim_loading = false;
        self.manim_pending = false;
        self.blender.clear();
        self.blender_images.clear();
        self.blender_loading_image = None;
        self.blender_loading = false;
        self.gaussians.clear();
        self.objs.clear();
        self.stabilization_pending = false;
    }

    pub fn prepare(&mut self, project: &Project, time: Time) -> Result<Option<FramePlan>, String> {
        self.paint_caches.retain(|item_id, _| {
            project
                .video_item_by_id(*item_id)
                .is_some_and(|item| matches!(item.content, VideoItemContent::Paint(_)))
        });
        self.sanim.retain(|item_id, _| {
            project
                .video_item_by_id(*item_id)
                .is_some_and(|item| matches!(item.content, VideoItemContent::Sanim(_)))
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
        let now = Instant::now();
        if self.previous_time != Some(time) {
            let local = self.previous_time.is_some_and(|previous| {
                time.abs_diff(previous) <= Time::from_seconds(LOCAL_SCRUB_WINDOW_SECONDS)
            });
            self.accuracy = if local {
                CompositeAccuracy::LOCAL_TIME_ACCURATE
            } else {
                CompositeAccuracy::BEST_EFFORT
            };
            self.moved_at = Some(now);
        }
        let settled = self
            .moved_at
            .is_none_or(|moved| now.duration_since(moved) >= FINAL_PREVIEW_DELAY);
        let accuracy = if self.playing {
            self.requested_accuracy
        } else if !self.scrubbing {
            if self.requested_accuracy.content_accurate() {
                self.requested_accuracy
            } else {
                CompositeAccuracy::FULLY_ACCURATE
            }
        } else if self.auto_settle {
            if settled {
                CompositeAccuracy::FULLY_ACCURATE
            } else if self.requested_accuracy.time_accurate() {
                self.requested_accuracy
            } else {
                self.accuracy
            }
        } else {
            self.requested_accuracy
        };
        self.previous_time = Some(time);
        self.requested_accuracy = accuracy;
        let audio = self
            .audio_sampler
            .sample(project, time, self.audio_revision);
        self.sampled_audio.clear();
        let mut requests = Vec::new();
        let capture_target = self.capture_target.clone();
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
        if !self.media.request(requests)? {
            return Ok(None);
        }
        let live_recording = if self.live_recording_active() {
            self.live_recording_generation = shrimply_video_recording::live_preview::generation();
            active_live_recording(project, time)
        } else {
            None
        };
        let key = (
            time,
            self.media.revision(),
            accuracy,
            live_recording.as_ref().map(|(_, frame)| frame.serial),
        );
        if self.prepared == Some(key)
            && !self.audio_pending
            && !self.manim_loading
            && !self.blender_loading
            && !self
                .sanim
                .iter()
                .any(|(id, source)| self.sanim_active.contains(id) && source.needs_update())
        {
            return Ok(None);
        }
        self.manim_loading = false;
        self.sanim_loading = false;
        self.manim_pending = false;
        self.blender_loading = false;
        self.stabilization_pending = false;
        self.sanim_active.clear();
        self.sanim_sources = Default::default();
        let mut external_layers = Vec::with_capacity(dependency_records.len());
        for dependency in dependency_records {
            external_layers.push(ExternalLayers {
                dependency: dependency.dependency,
                layers: self.layers(project, &dependency.audio, dependency.items, None)?,
            });
        }
        let layers = self.layers(project, &audio, items, live_recording)?;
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
            sanim_sources: std::sync::Arc::new(std::mem::take(&mut self.sanim_sources)),
            time,
            accuracy,
            loading: self.manim_loading || self.blender_loading || self.sanim_loading,
            audio_analysis: audio,
            layers,
            external_layers,
            width: project.canvas_size.width,
            height: project.canvas_size.height,
        }))
    }
}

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
                position: prepared.time,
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
