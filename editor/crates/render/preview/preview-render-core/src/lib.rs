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
pub use shrimply_components_nori::MediaScreen;
pub type MediaScreens = std::collections::HashMap<ItemAddress, MediaScreen>;

pub use shrimply_preview_interaction_nori::provider::item_source_size;
pub mod scopes;
#[cfg(not(target_arch = "wasm32"))]
pub mod worker;
#[cfg(not(target_arch = "wasm32"))]
pub use worker::ProjectInvalidation;

#[cfg(not(target_arch = "wasm32"))]
pub use ika::image::Raster;
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_preview_provider_nori::accuracy::CompositeAccuracy;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) const fn is_interactive_scrub(accuracy: CompositeAccuracy) -> bool {
    !accuracy.continuous_playback()
        && (!accuracy.time_accurate() || (accuracy.local_scrub() && !accuracy.content_accurate()))
}
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_project_evaluation::FrameAudioAnalysis;
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_video_recording::live_preview::{LivePreviewFrame, LivePreviewPixels};
#[cfg(not(target_arch = "wasm32"))]
pub use shrimply_visual_core::shutdown_visual_workers;

#[cfg(not(target_arch = "wasm32"))]
use panko_core::Time;
use shrimply_project_document::project::{ItemAddress, Project};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::{TrackAddress, VideoItemContent, video_source_time_at};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve, resolve_bool,
};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_render_core::{LayerBlendMode, Nv12LayerParams, VideoSampleMethod, math::Mat3};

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
mod native {
    use super::*;
    use std::{
        borrow::Cow,
        cell::RefCell,
        collections::{HashMap, HashSet},
        rc::Rc,
        sync::Arc,
        time::Instant,
    };

    /// Playhead-proximity eviction priority. Larger values are evicted first.
    ///
    /// - Clips overlapping `playhead` are protected (tier 0).
    /// - During continuous forward playback (`forward == true`), clips behind the playhead are
    ///   evicted before clips ahead (furthest behind first, then furthest ahead).
    /// - When paused or scrubbing (`forward == false`), active clips stay protected (tier 0)
    ///   and non-active clips evict by recency (`stamp`) so random jumps across distant regions
    ///   of the timeline keep the recently visited working set hot instead of thrashing.
    /// - Ties break by recency (`stamp`, older evicted first).
    pub fn eviction_rank(
        span: Option<(Time, Time)>,
        playhead: Time,
        forward: bool,
        stamp: u64,
    ) -> (u8, Time, u64) {
        let age = u64::MAX - stamp;
        let Some((start, end)) = span else {
            return (3, Time::ZERO, age);
        };
        if start <= playhead && playhead < end {
            (0, Time::ZERO, age)
        } else if !forward {
            (1, Time::ZERO, age)
        } else if end <= playhead {
            (2, playhead.saturating_sub(end), age)
        } else {
            (1, start.saturating_sub(playhead), age)
        }
    }

    pub struct Layer {
        // Grouping hint only. Retention always uses the evaluated drawing and opacity.
        pub(crate) animated: bool,
        pub item_id: Option<u128>,
        pub clip_span: Option<(Time, Time)>,
        pub scope_source: Option<ScopeSource>,
        pub parameters: Nv12LayerParams,
        pub transform: Mat3,
        pub source: Source,
        pub transitions: Vec<TransitionStage>,
        pub effects: Vec<shrimply_visual_core::raster_modifiers::Modifier>,
        pub render_size: (u32, u32),
        pub output_transform: Mat3,
        pub motion_blur: Option<Vec<panko_geometry::ComposedTransform2D>>,
        pub morph_scene: Option<shrimply_visual_core::vector_morph::MorphScene>,
        pub alpha_mask: Option<shrimply_visual_core::alpha_mask::ResolvedShapeAlphaMask>,
        pub video_mask: Option<VideoMask>,
        pub stabilization: Option<shrimply_visual_core::stabilization::StabilizationWarp>,
    }

    pub enum ScopeSource {
        Current,
        VectorMorphEndpoint(Box<Layer>),
    }

    pub(crate) use shrimply_visual_core::raster_modifiers::rgba_params;

    impl Layer {
        pub(crate) fn plain(
            parameters: Nv12LayerParams,
            transform: Mat3,
            source: Source,
            render_size: (u32, u32),
        ) -> Self {
            Self {
                animated: false,
                item_id: None,
                clip_span: None,
                scope_source: None,
                parameters,
                transform,
                source,
                transitions: Vec::new(),
                effects: Vec::new(),
                render_size,
                output_transform: Mat3::IDENTITY,
                motion_blur: None,
                morph_scene: None,
                alpha_mask: None,
                video_mask: None,
                stabilization: None,
            }
        }

        pub fn cache_tag(&self) -> Option<(u128, (Time, Time))> {
            Some((self.item_id?, self.clip_span?))
        }

        pub fn has_effects(&self) -> bool {
            !self.effects.is_empty()
                || !self.transitions.is_empty()
                || self.motion_blur.is_some()
                || self.alpha_mask.is_some()
                || self.video_mask.is_some()
                || self.stabilization.is_some()
        }

        pub fn accepts_bounded_canvas(&self) -> bool {
            !self.has_effects()
                && self.transform == Mat3::IDENTITY
                && self.output_transform == Mat3::IDENTITY
                && shrimply_render_core::normal_texel_layer(&self.parameters)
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
                CanvasExtent::Tight
            } else {
                CanvasExtent::Tiled
            }
        }
    }

    pub struct VideoMask {
        pub image: DecodedImage,
        pub size: (u32, u32),
        pub sampling: VideoSampleMethod,
    }

    pub enum Source {
        Generated(Box<shrimply_visual_core::generated::GeneratedFrame>),
        Group(Vec<Layer>),
        CanvasStack(Vec<Layer>),
        Image(Raster),
        // Time-dependent pixels, including software-decoded video with alpha.
        RasterFrame(Raster),
        LivePreview(Arc<LivePreviewFrame>),
        Video(Arc<shrimply_visual_frame::VideoFrame>),
        Background(Box<shrimply_render_core::background_shader::BackgroundUniforms>),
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

    impl RasterMorph {
        pub fn scope_endpoint_index(&self) -> Option<usize> {
            [&self.outgoing, &self.incoming]
                .into_iter()
                .position(|layer| layer.scope_source.is_some())
        }
    }

    pub struct ManimFrame {
        pub item_id: uuid::Uuid,
        pub source: shrimply_manim_wgpu::SourceIdentity,
        pub prepared: Arc<shrimply_manim_wgpu::PreparedAnimation>,
        pub frame_index: usize,
    }

    pub use shrimply_visual_core::transition::TransitionStage;

    /// What can be isolated by sampling this completed frame without recompositing.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum FrameContent {
        Live,
        Composite,
        Track {
            track: uuid::Uuid,
            only_item: Option<uuid::Uuid>,
        },
    }

    pub struct FramePlan {
        pub ebi_sources: Arc<shrimply_visual_core::ebi::inspection::FrameSources>,
        pub time: Time,
        pub accuracy: CompositeAccuracy,
        pub screens: MediaScreens,
        pub content: FrameContent,
        pub audio_analysis: FrameAudioAnalysis,
        pub layers: Vec<Layer>,
        pub external_layers: Vec<ExternalLayers>,
        pub width: u32,
        pub height: u32,
    }

    impl FramePlan {
        pub fn can_clear_preview(&self) -> bool {
            self.content != FrameContent::Live
                && self.layers.is_empty()
                && self.external_layers.is_empty()
        }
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
        stack: Vec<(ItemAddress, Option<uuid::Uuid>)>,
        records: Vec<PreparedDependency<'a>>,
    }

    #[derive(Clone, Debug, Eq, Hash, PartialEq)]
    pub struct MorphCacheKey {
        pub(crate) sequence_path: Vec<uuid::Uuid>,
        pub(crate) track_id: uuid::Uuid,
        pub(crate) outgoing_id: uuid::Uuid,
        pub(crate) incoming_id: uuid::Uuid,
        pub(crate) width: u32,
        pub(crate) height: u32,
        pub(crate) content_revision: u64,
        pub(crate) cacheable: bool,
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

    pub(crate) struct HeldLiveFrame {
        pub(crate) interval: Time,
        pub(crate) accepted: Instant,
        pub(crate) frame: Arc<LivePreviewFrame>,
    }

    use shrimply_visual_core::ebi::PrewarmState;

    struct EbiClip {
        source: shrimply_visual_core::ebi::Source,
        span: (Time, Time),
        last_used: u64,
    }

    struct UpcomingMedia<'a> {
        start: Time,
        position: Time,
        item: &'a shrimply_project_document::VideoItem,
        address: ItemAddress,
    }

    impl<'a> UpcomingMedia<'a> {
        // Only descend through layers visible at the cut. Decode requests use
        // local sample times but cache retention uses the projected root span.
        fn collect(
            self,
            project: &'a Project,
            ancestors: &mut Vec<uuid::Uuid>,
            remaining: &mut usize,
            out: &mut Vec<Self>,
        ) {
            use shrimply_visual_core::sequence;
            let VideoItemContent::FoldedSequence(reference) = self.item.content else {
                if !self.item.file.as_os_str().is_empty() {
                    out.push(self);
                }
                return;
            };
            let item =
                shrimply_visual_core::clip_transition::held_item(self.item, self.position, true);
            let sample = self.item.playback_sample_time(self.position);
            let Ok(Some((sequence, position))) =
                sequence::resolve(project, &item, reference, sample, ancestors)
            else {
                return;
            };
            ancestors.push(reference.sequence_id);
            let ItemAddress::Video {
                mut sequence_path, ..
            } = self.address
            else {
                unreachable!()
            };
            sequence_path.push(self.item.id);
            let items = sequence::active_tracks(&sequence.video_tracks, position, None);
            for (index, active) in items.iter().enumerate() {
                if *remaining == 0 {
                    break;
                }
                *remaining -= 1;
                Self {
                    start: self.start,
                    position: sequence::morph_endpoint(&items, index)
                        .map_or(position, |entry| entry.sample_time),
                    item: active.item,
                    address: ItemAddress::Video {
                        sequence_path: sequence_path.clone(),
                        track_id: active.track_id,
                        item_id: active.item.id,
                    },
                }
                .collect(project, ancestors, remaining, out);
            }
            ancestors.pop();
        }
    }

    /// Shared media scheduling and evaluated layer inputs.
    #[derive(Default)]
    pub struct Scene {
        pub scope_target: Option<Arc<ItemAddress>>,
        pub preview_extent: Option<[u32; 2]>,
        pub(crate) paint_caches:
            HashMap<uuid::Uuid, Rc<RefCell<shrimply_paint_render::PaintCache>>>,
        pub(crate) media: media::Media,
        pub(crate) screens: MediaScreens,
        pub(crate) unavailable_inputs:
            HashMap<shrimply_visual_core::raster_modifiers::ExternalDependency, MediaScreen>,
        loading_delay: shrimply_components_nori::LoadingDelay,
        pub expressions: TransformExpressionCache,
        pub(crate) requested_accuracy: CompositeAccuracy,
        prune_stills: bool,
        prepared: Option<(Time, u64, CompositeAccuracy, Option<u64>)>,
        pub(crate) excluded_item_id: Option<uuid::Uuid>,
        pub(crate) capture_target: Option<CaptureTarget>,
        pub(crate) audio_sampler: shrimply_audio_engine::streaming::FrameAudioSampler,
        pub(crate) audio_revision: u64,
        audio_pending: bool,
        pub(crate) signal_pending: bool,
        pub(crate) sampled_audio: Vec<FrameAudioAnalysis>,
        pub(crate) morphs:
            HashMap<MorphCacheKey, Rc<shrimply_visual_core::vector_morph::PreparedVectorMorph>>,
        pub(crate) manim: HashMap<uuid::Uuid, shrimply_manim_wgpu::Source>,
        ebi: HashMap<uuid::Uuid, EbiClip>,
        // An export can revisit an idle producer after its GPU resources were evicted.
        ebi_pins: HashMap<uuid::Uuid, Arc<shrimply_visual_core::ebi::Prepared>>,
        ebi_use_seq: u64,
        // Track and item offsets from the playback look-ahead scan, validated by ID on use.
        ebi_upcoming: HashMap<uuid::Uuid, (usize, usize)>,
        pub(crate) ebi_video_backend: Option<shrimply_visual_core::ebi::VideoBackend>,
        pub(crate) source_errors: Vec<String>,
        pub(crate) puppets: HashMap<uuid::Uuid, shrimply_visual_core::inochi::Source>,
        pub(crate) active_puppets: HashSet<uuid::Uuid>,
        pub(crate) ebi_active: HashSet<uuid::Uuid>,
        pub(crate) active_backgrounds: HashSet<uuid::Uuid>,
        playhead: Time,
        pub(crate) ebi_sources: shrimply_visual_core::ebi::inspection::FrameSources,
        last_scene_cache_states: Vec<(u128, shrimply_profiling::ClipCacheState)>,
        cache_states_scratch: Vec<(u128, shrimply_profiling::ClipCacheState)>,
        pub(crate) strict_sources: bool,
        pub(crate) source_waker: Option<shrimply_visual_core::generated::SourceWake>,
        pub(crate) manim_updates: Vec<shrimply_manim_state::Update>,
        loading: bool,
        pub(crate) blender: HashMap<uuid::Uuid, shrimply_visual_core::blender::Source>,
        pub(crate) web: HashMap<uuid::Uuid, shrimply_visual_core::web::Source>,
        pub(crate) web_active: HashSet<uuid::Uuid>,
        pub(crate) gaussians: HashMap<uuid::Uuid, shrimply_visual_core::gaussian::Source>,
        pub(crate) objs: HashMap<uuid::Uuid, shrimply_visual_core::obj::State>,
        pub(crate) stabilization_pending: bool,
        live_recording_enabled: bool,
        live_recording_generation: u64,
        pub(crate) live_frames: HashMap<uuid::Uuid, HeldLiveFrame>,
    }

    fn active_live_recording(
        project: &Project,
        time: Time,
        items: &[items::PreparedItem<'_>],
    ) -> Option<(usize, Arc<LivePreviewFrame>)> {
        let (track_id, frame) = shrimply_video_recording::live_preview::active_at(time)?;
        // A committed take or a concurrent edit takes precedence over the temporary preview.
        if items.iter().any(|item| item.address.track_id() == track_id) {
            return None;
        }
        let index = project
            .video_tracks
            .iter()
            .position(|track| track.id == track_id && track.enabled)?;
        Some((index, frame))
    }

    pub fn live_preview_item(
        item: Cow<'_, shrimply_project_document::VideoItem>,
        enabled: bool,
    ) -> Option<Cow<'_, shrimply_project_document::VideoItem>> {
        if !item.is_live() {
            return Some(item);
        }
        if !item.has_recorded_live_media() {
            return enabled.then_some(item);
        }
        let needs = item.live_state().is_some_and(|s| s.needs_recording());
        if enabled
            && shrimply_video_recording::live_preview::recording_frame(item.id, needs).is_some()
        {
            let mut live = item.into_owned();
            live.file = Default::default();
            live.alpha_mask_video = None;
            live.stabilize_video = false;
            return Some(Cow::Owned(live));
        }
        Some(item)
    }

    pub fn live_recording_transform(
        canvas_size: shrimply_project_document::project::CanvasSize,
        frame: &LivePreviewFrame,
    ) -> panko_geometry::ResolvedTransform2D {
        let mut transform = panko_geometry::ResolvedTransform2D::natural_size(
            canvas_size,
            frame.width,
            frame.height,
        );
        if frame.display_width != frame.width || frame.display_height != frame.height {
            transform.scale = panko::Vec2::new(
                frame.display_width.max(1) as f32 / frame.width.max(1) as f32,
                frame.display_height.max(1) as f32 / frame.height.max(1) as f32,
            );
        }
        transform.rotation_degrees = frame.rotation_degrees as f32;
        transform
    }

    fn retain_items<V>(
        map: &mut HashMap<uuid::Uuid, V>,
        project: &Project,
        pred: impl Fn(&shrimply_project_document::VideoItem, &V) -> bool,
    ) {
        map.retain(|id, value| {
            project
                .video_item_by_id(*id)
                .is_some_and(|item| pred(item, value))
        });
    }

    impl Scene {
        pub(crate) fn live_recording_active(&self) -> bool {
            self.live_recording_enabled && self.capture_target.is_none() && !self.strict_sources
        }

        pub fn enable_live_recording(&mut self) {
            self.live_recording_enabled = true;
            if let Some(wake) = &self.source_waker {
                shrimply_video_recording::live_preview::register_waker(Arc::downgrade(wake));
            }
        }

        pub fn take_source_errors(&mut self) -> Vec<String> {
            std::mem::take(&mut self.source_errors)
        }

        pub fn set_ebi_video_backend(&mut self, backend: shrimply_visual_core::ebi::VideoBackend) {
            for EbiClip { source, .. } in self.ebi.values_mut() {
                source.set_video_backend(backend.clone());
            }
            self.ebi_video_backend = Some(backend);
        }

        pub fn source_waker(&self) -> Option<&shrimply_visual_core::generated::SourceWake> {
            self.source_waker.as_ref()
        }

        pub fn set_source_waker(
            &mut self,
            wake: Option<shrimply_visual_core::generated::SourceWake>,
        ) {
            self.media.set_source_waker(wake.clone());
            for EbiClip { source, .. } in self.ebi.values_mut() {
                source.set_waker(wake.clone());
            }
            if self.live_recording_enabled
                && let Some(wake) = &wake
            {
                shrimply_video_recording::live_preview::register_waker(Arc::downgrade(wake));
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

        pub(crate) fn inspection_position(&self, project: &Project, position: Time) -> Time {
            let Some(CaptureTarget::Item(item)) = &self.capture_target else {
                return position;
            };
            let Some((start, end)) = project.projected_item_times(item) else {
                return position;
            };
            if position < start {
                start
            } else if position >= end {
                shrimply_editor_state::player_state::last_frame_time(end, project.fps).max(start)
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

        pub(crate) fn ebi_source_mut(
            &mut self,
            project: &Project,
            item: &shrimply_project_document::VideoItem,
            span: (Time, Time),
            files: Option<&shrimply_project_document::project::ProjectSources>,
        ) -> Result<&mut shrimply_visual_core::ebi::Source, String> {
            use std::collections::hash_map::Entry;
            self.ebi_use_seq = self.ebi_use_seq.wrapping_add(1);
            let last_used = self.ebi_use_seq;
            let clip = match self.ebi.entry(item.id) {
                Entry::Occupied(entry) => {
                    let clip = entry.into_mut();
                    clip.span = span;
                    clip.last_used = last_used;
                    clip
                }
                Entry::Vacant(entry) => {
                    let mut source = shrimply_visual_core::ebi::Source::for_project(
                        item,
                        shrimply_visual_core::ebi::Viewport {
                            width: project.canvas_size.width,
                            height: project.canvas_size.height,
                            rate: project.fps,
                            ..Default::default()
                        },
                        files,
                    )?;
                    if let Some(backend) = &self.ebi_video_backend {
                        source.set_video_backend(backend.clone());
                    }
                    source.set_waker(self.source_waker.clone());
                    if self.strict_sources {
                        let _ = source.exchange_export(self.ebi_pins.remove(&item.id));
                    }
                    entry.insert(EbiClip {
                        source,
                        span,
                        last_used,
                    })
                }
            };
            Ok(&mut clip.source)
        }

        fn evict_idle_ebi(&mut self) {
            const MAX_WARM_EBI_SOURCES: usize = 16;
            for &id in self.ebi_active.iter().chain(self.ebi_upcoming.keys()) {
                if let Some(clip) = self.ebi.get_mut(&id) {
                    self.ebi_use_seq = self.ebi_use_seq.wrapping_add(1);
                    clip.last_used = self.ebi_use_seq;
                }
            }
            if self.ebi.len() <= MAX_WARM_EBI_SOURCES {
                return;
            }
            let playhead = self.playhead;
            let forward = self.requested_accuracy.continuous_playback();
            let mut idle: Vec<((u8, Time, u64), uuid::Uuid)> = self
                .ebi
                .iter()
                .filter(|&(id, _)| {
                    !self.ebi_active.contains(id)
                        && !self.ebi_upcoming.contains_key(id)
                        && !self.expressions.frame_scenes.contains_key(id)
                })
                .map(|(&id, clip)| {
                    (
                        eviction_rank(Some(clip.span), playhead, forward, clip.last_used),
                        id,
                    )
                })
                .collect();
            idle.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
            let excess = self.ebi.len().saturating_sub(MAX_WARM_EBI_SOURCES);
            for (_, id) in idle.into_iter().take(excess) {
                if let Some(mut clip) = self.ebi.remove(&id)
                    && self.strict_sources
                    && let Some(prepared) = clip.source.exchange_export(None)
                {
                    self.ebi_pins.insert(id, prepared);
                }
            }
        }

        pub fn update_gpu_cache_states(&mut self, cached_items: &[u128]) {
            self.media.update_gpu_cache_states(cached_items);
        }

        fn sync_clip_cache_states(
            &mut self,
            canvas_size: shrimply_project_document::project::CanvasSize,
        ) {
            if !self.media.has_playback_observer() {
                return;
            }
            use shrimply_profiling::ClipCacheState;
            self.cache_states_scratch.clear();
            for req in self.media.requested() {
                let state = match self.media.frame(req.address(), req.plane()) {
                    Some(media::Frame::Offline(_)) => continue,
                    Some(media::Frame::Loading(_)) | None => ClipCacheState::Warming,
                    Some(_) => ClipCacheState::Active,
                };
                self.cache_states_scratch.push((req.item_id(), state));
            }
            for (&id, clip) in &self.ebi {
                let state = match clip.source.prewarm_state(canvas_size) {
                    PrewarmState::Failed => continue,
                    PrewarmState::Ready if self.ebi_active.contains(&id) => ClipCacheState::Active,
                    PrewarmState::Ready => ClipCacheState::Cached,
                    _ => ClipCacheState::Warming,
                };
                self.cache_states_scratch.push((id.as_u128(), state));
            }
            for &id in &self.active_backgrounds {
                self.cache_states_scratch
                    .push((id.as_u128(), ClipCacheState::Active));
            }
            for &id in self.ebi_upcoming.keys() {
                if !self.ebi.contains_key(&id) {
                    self.cache_states_scratch
                        .push((id.as_u128(), ClipCacheState::Warming));
                }
            }
            shrimply_profiling::normalize_clip_cache(&mut self.cache_states_scratch);
            if self.cache_states_scratch != self.last_scene_cache_states {
                self.last_scene_cache_states.clear();
                self.last_scene_cache_states
                    .extend_from_slice(&self.cache_states_scratch);
                self.media
                    .update_scene_cache_states(&self.last_scene_cache_states);
            }
        }

        // Share one bounded look-ahead scan between scene compilation and media decoding.
        fn upcoming(&mut self, project: &Project, time: Time) -> Vec<media::Request> {
            const LOOKAHEAD_SECONDS: i64 = 8;
            const MAX_FAR_VIDEO_SECONDS: i64 = 20;
            const UPCOMING_EBI_MAX: usize = 6;
            const UPCOMING_VIDEO_MAX: usize = 6;
            const UPCOMING_STILL_MAX: usize = 12;
            // A paused step can go either way. Warm only the adjacent project
            // frames across cuts, using the same exact sample policy as the step.
            let stepping = self.requested_accuracy == CompositeAccuracy::LOCAL_FULLY_ACCURATE;
            let (previous, horizon, far_horizon) = if stepping {
                let step = project.frame_step();
                let next = time.saturating_add(step);
                (time.saturating_sub(step), next, next)
            } else {
                (
                    time,
                    time.saturating_add(Time::from_seconds(LOOKAHEAD_SECONDS)),
                    time.saturating_add(Time::from_seconds(MAX_FAR_VIDEO_SECONDS)),
                )
            };
            let mut ebi_candidates = Vec::new();
            let mut candidates = Vec::new();
            let mut folded = Vec::new();
            let mut far_video: Option<UpcomingMedia<'_>> = None;
            for (track_index, track) in project.video_tracks.iter().enumerate() {
                if !track.enabled {
                    continue;
                }
                let mut first = track.items.partition_point(|item| item.start <= previous);
                if stepping {
                    first = first.saturating_sub(1);
                }
                for (index, item) in track.items.iter().enumerate().skip(first) {
                    if item.start > far_horizon {
                        break;
                    }
                    if Some(item.id) == self.excluded_item_id {
                        continue;
                    }
                    let adjacent = if item.end <= time { previous } else { horizon };
                    let span = item.start..item.end;
                    if stepping && (span.contains(&time) || !span.contains(&adjacent)) {
                        continue;
                    }
                    let within_horizon = item.start <= horizon;
                    if within_horizon && matches!(item.content, VideoItemContent::Ebi(_)) {
                        ebi_candidates.push((item, (track_index, index)));
                    } else if !item.file.as_os_str().is_empty()
                        || (within_horizon
                            && matches!(item.content, VideoItemContent::FoldedSequence(_)))
                    {
                        let start = if stepping {
                            adjacent
                        } else {
                            let entry = crate::math::clip_entry(&track.items, index);
                            if entry <= time {
                                continue;
                            }
                            entry
                        };
                        let candidate = UpcomingMedia {
                            start,
                            position: start,
                            item,
                            address: ItemAddress::Video {
                                sequence_path: Vec::new(),
                                track_id: track.id,
                                item_id: item.id,
                            },
                        };
                        if within_horizon {
                            if matches!(item.content, VideoItemContent::FoldedSequence(_)) {
                                folded.push(candidate);
                            } else {
                                candidates.push(candidate);
                            }
                        } else if item.is_video_media()
                            && far_video.as_ref().is_none_or(|best| start < best.start)
                        {
                            far_video = Some(candidate);
                        }
                    }
                }
            }
            // A shared sequence can be instanced exponentially. Charge hosts
            // as well as leaves against the available media lookahead slots.
            let mut remaining = UPCOMING_VIDEO_MAX + UPCOMING_STILL_MAX;
            folded.sort_by_key(|entry| entry.start);
            let mut ancestors = Vec::new();
            for entry in folded {
                if remaining == 0 {
                    break;
                }
                remaining -= 1;
                entry.collect(project, &mut ancestors, &mut remaining, &mut candidates);
            }
            if let Some(next) = far_video
                && !candidates.iter().any(|entry| entry.item.is_video_media())
            {
                candidates.push(next);
            }
            ebi_candidates.sort_by_key(|(item, _)| item.start);
            self.ebi_upcoming.clear();
            let files = std::cell::LazyCell::new(|| project.project_sources());
            let mut pending = 0;
            for (item, location) in ebi_candidates {
                let ready = self
                    .ebi
                    .get(&item.id)
                    .is_some_and(|clip| clip.source.prewarm_state(project.canvas_size).finished());
                if !ready && pending == UPCOMING_EBI_MAX {
                    continue;
                }
                self.ebi_upcoming.insert(item.id, location);
                if ready {
                    continue;
                }
                pending += 1;
                let item_files = item.project_text_path().map(|_| &*files);
                if let Ok(source) =
                    self.ebi_source_mut(project, item, (item.start, item.end), item_files)
                {
                    let _ = source.start_prewarm_in_project(
                        item,
                        item.start,
                        project.canvas_size,
                        project.fps,
                        item_files,
                    );
                }
            }
            let make_request = |candidate: &UpcomingMedia<'_>| {
                let start = candidate.position;
                let item = candidate.item;
                let span = if candidate.address.sequence_path().is_empty() {
                    (item.start, item.end)
                } else {
                    project
                        .projected_item_times(&candidate.address)
                        .unwrap_or((item.start, item.end))
                };
                let item = shrimply_visual_core::clip_transition::held_item(item, start, true);
                let time = if item.is_video_media() {
                    let position = shrimply_visual_core::transparent_fill::render_position(
                        project,
                        &item,
                        item.playback_sample_time(start),
                    );
                    video_source_time_at(&item, position)?
                } else {
                    Time::ZERO
                };
                media::Request::new(
                    &item,
                    candidate.address.clone(),
                    time,
                    span,
                    self.requested_accuracy,
                    media::Plane::Content(0),
                )
            };
            candidates.sort_by_key(|entry| entry.start);
            let mut result: Vec<_> = candidates
                .iter()
                .filter(|entry| entry.item.is_video_media())
                .filter_map(&make_request)
                .filter(media::Request::can_warm)
                .take(UPCOMING_VIDEO_MAX)
                .collect();
            result.extend(
                candidates
                    .iter()
                    .filter(|entry| !entry.item.is_video_media())
                    .filter_map(&make_request)
                    .filter(media::Request::can_warm)
                    .take(UPCOMING_STILL_MAX),
            );
            result
        }

        /// Record the initial frame of at most one already-built upcoming Ebi scene
        /// during idle gaps between playback frames so `prepare()` stays non-blocking.
        pub fn prewarm_next_ebi(&mut self, project: &Project) -> bool {
            let canvas = project.canvas_size;
            let mut candidates: Vec<_> = self
                .ebi_upcoming
                .iter()
                .filter_map(|(id, &(track, index))| {
                    let lane = project.video_tracks.get(track)?;
                    let item = lane.items.get(index)?;
                    (lane.enabled
                        && item.id == *id
                        && self.ebi.get(id)?.source.prewarm_state(canvas)
                            == PrewarmState::Recordable)
                        .then_some((item, track, index))
                })
                .collect();
            candidates.sort_unstable_by_key(|(item, track, index)| (item.start, *track, *index));
            let files = std::cell::LazyCell::new(|| project.project_sources());
            let mut state_changed = false;
            for (item, _, _) in candidates {
                let item_files = item.project_text_path().map(|_| &*files);
                let Some(EbiClip { source, .. }) = self.ebi.get_mut(&item.id) else {
                    continue;
                };
                match source.finish_prewarm_in_project(
                    item,
                    item.start,
                    canvas,
                    project.fps,
                    item_files,
                ) {
                    Ok(true) => {
                        self.sync_clip_cache_states(canvas);
                        return true;
                    }
                    Ok(false) => {
                        state_changed |= source.prewarm_state(canvas).finished();
                    }
                    Err(error) => {
                        tracing::debug!(item_id = %item.id, %error, "Could not prewarm Ebi clip");
                        let progressed = source.prewarm_state(canvas) != PrewarmState::Recordable;
                        self.sync_clip_cache_states(canvas);
                        if progressed {
                            return true;
                        }
                    }
                }
            }
            if state_changed {
                self.sync_clip_cache_states(canvas);
            }
            false
        }

        pub fn ready_ebi_animations(
            &self,
        ) -> impl Iterator<Item = (&str, &shrimply_visual_core::ebi::Animation)> {
            let mut ready: Vec<_> = self
                .ebi
                .values()
                .filter_map(|clip| Some((clip.span.0, clip.source.prepared_animation()?)))
                .collect();
            ready.sort_by_key(|(start, _)| *start);
            ready.into_iter().map(|(_, animation)| animation)
        }

        pub fn still_upcoming(&self, id: u128) -> bool {
            self.media.upcoming(id)
        }

        pub fn next_upload(
            &mut self,
            project: &Project,
            raster_only: bool,
        ) -> Option<(u128, (Time, Time), Source)> {
            let (address, frame) = self.media.next_upload(raster_only)?;
            let item = project.video_item(&address)?;
            let span = project
                .projected_item_times(&address)
                .unwrap_or((item.start, item.end));
            let source = match frame {
                media::Frame::Image(media::ImageFrame {
                    image: DecodedImage::Raster(image),
                    ..
                }) => Source::Image(image),
                media::Frame::LayeredImage(frame) => {
                    let VideoItemContent::LayeredImage(layered) = &item.content else {
                        return None;
                    };
                    if !item.is_static_visual_media() {
                        return None;
                    }
                    let evaluation = VisualEvaluation::for_item(project, item, item.start);
                    frame.prepare(
                        item,
                        layered,
                        item.start,
                        &evaluation,
                        &mut self.expressions,
                    )?
                }
                _ => return None,
            };
            Some((address.item_id().as_u128(), span, source))
        }

        fn generated_needs_update(&self) -> bool {
            self.puppets
                .values()
                .any(shrimply_visual_core::inochi::Source::needs_update)
                || self
                    .web
                    .values()
                    .any(shrimply_visual_core::web::Source::needs_update)
                || self.ebi.iter().any(|(id, clip)| {
                    if self.ebi_active.contains(id) {
                        clip.source.needs_update()
                    } else {
                        self.expressions.frame_scenes.contains_key(id)
                            && clip.source.revision_changed()
                    }
                })
        }

        pub fn needs_update(&self) -> bool {
            self.media.needs_update()
                || self.generated_needs_update()
                || self.audio_pending
                || self.loading
                || self.stabilization_pending
                || (self.live_recording_active()
                    && self.live_recording_generation
                        != shrimply_video_recording::live_preview::generation())
        }

        pub fn request_frame(&mut self) {
            self.prepared = None;
        }

        pub fn request_project_frame(&mut self, audio_changed: bool) {
            self.ebi_pins.clear();
            self.puppets
                .retain(|_, source| source.reusable_after_edit());
            if audio_changed {
                self.audio_revision = self.audio_revision.wrapping_add(1);
                self.audio_pending = false;
                self.sampled_audio.clear();
            }
            self.morphs.clear();
            self.prune_stills = true;
            self.request_frame();
        }

        pub(crate) fn refresh_ebi_sources(&mut self, project: &Project) {
            if self.ebi.is_empty() {
                return;
            }
            let files = project.project_sources();
            for item in project.video_tracks.iter().flat_map(|track| &track.items) {
                if matches!(item.content, VideoItemContent::Ebi(_))
                    && let Some(clip) = self.ebi.get_mut(&item.id)
                {
                    clip.span = (item.start, item.end);
                }
            }
            for item in project.video_items() {
                if matches!(item.content, VideoItemContent::Ebi(_))
                    && let Some(EbiClip { source, .. }) = self.ebi.get_mut(&item.id)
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
            self.ebi_upcoming.clear();
            self.active_backgrounds.clear();
            self.last_scene_cache_states.clear();
            self.media.clear_scene_cache_states();
            self.media.invalidate();
            self.paint_caches.clear();
            self.expressions = TransformExpressionCache::default();
            self.request_project_frame(true);
            self.screens.clear();
            self.loading = false;
            self.loading_delay = Default::default();
            self.blender.clear();
            self.web.clear();
            self.puppets.clear();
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
            self.signal_pending = false;
            self.expressions.frame_scenes.clear();
            if !self.strict_sources {
                self.ebi_pins.clear();
            }
            let native_fps = shrimply_project_document::project::native_playback_fps();
            retain_items(&mut self.live_frames, project, |i, _| {
                i.is_live() && i.frame_rate_limit() != native_fps
            });
            retain_items(&mut self.paint_caches, project, |i, _| {
                matches!(i.content, VideoItemContent::Paint(_))
            });
            retain_items(&mut self.ebi, project, |i, _| {
                matches!(i.content, VideoItemContent::Ebi(_))
            });
            retain_items(&mut self.manim, project, |i, _| {
                matches!(i.content, VideoItemContent::Manim(_))
            });
            retain_items(&mut self.blender, project, |i, _| {
                matches!(i.content, VideoItemContent::Blender(_))
            });
            retain_items(&mut self.gaussians, project, |i, s| s.matches(i));
            retain_items(&mut self.objs, project, |i, _| {
                matches!(i.content, VideoItemContent::Obj(_))
            });

            if self.prune_stills {
                self.prune_stills = false;
                self.media.prune_stills(project);
            }
            let media_rev = self.media.revision();
            self.morphs.retain(|k, _| k.content_revision == media_rev);
            if self.morphs.len() > 32 {
                self.morphs.clear();
            }
            self.requested_accuracy = accuracy;
            self.playhead = time;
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
            for (dependency, dependency_audio) in external_dependencies(&items, &audio) {
                self.collect_external_dependency(
                    project,
                    time,
                    dependency,
                    dependency_audio,
                    &mut requests,
                    &mut traversal,
                )?;
            }
            if self.signal_pending {
                self.loading = true;
                return Ok(None);
            }
            let dependency_records = traversal.records;
            let upcoming = if (accuracy.continuous_playback()
                || accuracy == CompositeAccuracy::LOCAL_FULLY_ACCURATE)
                && !self.strict_sources
                && self.capture_target.is_none()
            {
                self.upcoming(project, time)
            } else {
                self.ebi_upcoming.clear();
                Vec::new()
            };
            let samples_ready =
                self.media
                    .request(requests, time, accuracy.continuous_playback(), upcoming)?;
            if !samples_ready
                && (self.strict_sources || self.media.awaiting_sample(accuracy.realtime_playback()))
            {
                self.sync_clip_cache_states(project.canvas_size);
                return Ok(None);
            }
            self.live_recording_generation = live_generation;
            let live_recording = self
                .live_recording_active()
                .then(|| active_live_recording(project, time, &items))
                .flatten();
            let contains_live_input = live_recording.is_some()
                || items.iter().any(items::PreparedItem::uses_live_input)
                || dependency_records
                    .iter()
                    .any(|d| d.items.iter().any(items::PreparedItem::uses_live_input));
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
                && !self.loading
                && !self.generated_needs_update()
            {
                self.sync_clip_cache_states(project.canvas_size);
                return Ok(None);
            }
            self.screens.clear();
            self.loading = false;
            self.stabilization_pending = false;
            self.web_active.clear();
            self.active_puppets.clear();
            self.ebi_active.clear();
            self.active_backgrounds.clear();
            self.ebi_sources = Default::default();
            let mut external_layers = Vec::with_capacity(dependency_records.len());
            self.unavailable_inputs.clear();
            // Dependencies are in postorder. Pass failures through the graph instead
            // of ever sampling a feedback graphic as a modifier input.
            for dependency in dependency_records {
                let layers = self.layers(project, &dependency.audio, dependency.items, None)?;
                if let Some(screen) = self.screens.values().copied().max() {
                    self.unavailable_inputs
                        .insert(dependency.dependency, screen);
                    self.screens.clear();
                } else {
                    external_layers.push(ExternalLayers {
                        dependency: dependency.dependency,
                        layers,
                    });
                }
            }
            let layers = self.layers(project, &audio, items, live_recording)?;
            self.puppets
                .retain(|id, _| self.active_puppets.contains(id));
            self.web.retain(|id, _| self.web_active.contains(id));
            self.evict_idle_ebi();
            self.sync_clip_cache_states(project.canvas_size);
            self.loading = MediaScreen::loading(&self.screens);
            if self.loading_delay.hold(self.loading)
                || self.stabilization_pending
                || (!samples_ready && self.screens.is_empty())
                || (self.strict_sources && self.loading)
            {
                return Ok(None);
            }
            let failures: Vec<_> = std::iter::once(&audio)
                .chain(&self.sampled_audio)
                .flat_map(FrameAudioAnalysis::failures)
                .collect();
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
                ebi_sources: Arc::new(std::mem::take(&mut self.ebi_sources)),
                time,
                accuracy,
                screens: std::mem::take(&mut self.screens),
                content,
                audio_analysis: audio,
                layers,
                external_layers,
                width: project.canvas_size.width,
                height: project.canvas_size.height,
            }))
        }

        fn collect_external_dependency<'a>(
            &mut self,
            project: &'a Project,
            root_time: Time,
            dependency: shrimply_visual_core::raster_modifiers::ExternalDependency,
            audio: FrameAudioAnalysis,
            requests: &mut Vec<media::Request>,
            traversal: &mut DependencyTraversal<'a>,
        ) -> Result<(), String> {
            if traversal.records.iter().any(|r| r.dependency == dependency) {
                return Ok(());
            }
            // Re-entering the same clip is valid only at an earlier stack boundary.
            let boundary = (dependency.address.clone(), dependency.before);
            if traversal.stack.contains(&boundary) {
                return Err("Cyclic visual modifier input".into());
            }
            let size = project.canvas_size;
            shrimply_visual_core::raster_modifiers::check_input_budget(
                [size.width, size.height],
                traversal.records.len() + traversal.stack.len() + 1,
            )?;
            traversal.stack.push(boundary);
            let audio = if dependency.before.is_some()
                && dependency.address.sequence_path().is_empty()
            {
                let sample =
                    self.audio_sampler
                        .sample(project, dependency.position(), self.audio_revision);
                self.sampled_audio.push(sample.clone());
                sample
            } else {
                audio
            };
            let dependency_items = self.items(
                project,
                &project.video_tracks,
                &audio,
                &items::Scope {
                    time: root_time,
                    before: dependency.before,
                    // Concurrent times of the same source must never share a decode slot.
                    lane: requests.len() + 1,
                    ..Default::default()
                },
                Some(items::Target::Item {
                    address: &dependency.address,
                    scope_positions: Some(&dependency.scope_positions),
                    modifier_input: dependency.before.map(|_| false),
                }),
                requests,
            )?;
            for (child, child_audio) in external_dependencies(&dependency_items, &audio) {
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

    fn push_unique<T: PartialEq, U>(list: &mut Vec<(T, U)>, item: (T, U)) {
        if !list.iter().any(|(existing, _)| existing == &item.0) {
            list.push(item);
        }
    }

    fn external_dependencies(
        items: &[items::PreparedItem<'_>],
        audio: &FrameAudioAnalysis,
    ) -> Vec<(
        shrimply_visual_core::raster_modifiers::ExternalDependency,
        FrameAudioAnalysis,
    )> {
        let mut dependencies = Vec::new();
        for prepared in items {
            let item_audio = prepared.audio.as_ref().unwrap_or(audio);
            if let Some(children) = &prepared.children {
                for dep in external_dependencies(children, item_audio) {
                    push_unique(&mut dependencies, dep);
                }
            }
            for dep in &prepared.dependencies {
                push_unique(&mut dependencies, (dep.clone(), item_audio.clone()));
            }
        }
        dependencies
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
