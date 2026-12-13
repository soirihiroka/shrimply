use hashbrown::HashSet;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

use panko::{UVec2, Vec2};
use panko_core::{Fraction, GenericFraction};
pub use panko_geometry::{ResolvedTransform2D as ResolvedTransform, Transform2D};
pub use panko_interpolation::Interpolation;
use serde::{Deserialize, Serialize};
pub use shrimply_asset::{Asset, AssetSnapshot, ProjectSources};
pub use shrimply_property_model::{
    Color, FRACTION_ZERO, LayerBlendMode, TextureAddressMode, Time, VideoSampleMethod, VisualEdges,
    deserialize_fraction, fraction_as_f64, fraction_as_label, fraction_denominator,
    fraction_from_integer, fraction_new, fraction_numerator, serialize_fraction,
};
use uuid::Uuid;

use shrimply_audio_modifiers::{AudioModifier, GainModifier};
use shrimply_property_model::modifier_model::{
    ModifierModel, TimelineVisitor, TimelineVisitorMut, VisitTimelines, ensure_unique_id,
    impl_visit_timelines,
};
use shrimply_property_model::timeline_value::*;
use shrimply_visual_modifiers::ModifierEffect;

mod asset_files;
#[cfg(not(target_arch = "wasm32"))]
mod atomic_file;
mod audio_generator;
mod changes;
mod codec;
mod comment;
mod conversion;
#[cfg(feature = "editor")]
pub mod creation;
mod generated;
#[cfg(feature = "editor")]
mod gesture;
#[cfg(feature = "editor")]
mod history;
mod item_address;
mod lifecycle;
mod live;
#[cfg(not(target_arch = "wasm32"))]
mod ownership;
mod paint;
#[cfg(feature = "preview")]
mod preview;
mod session;
mod text_files;
mod timing;

pub use crate::caption::{
    CaptionEdgeStyle, CaptionFont, CaptionItem, CaptionWritingDirection, HorizontalAlign,
    VerticalAlign,
};
pub use asset_files::AssetOrigin;
pub use audio_generator::{
    AudioGenerator, AudioWaveform, DEFAULT_AUDIO_GENERATOR_FREQUENCY_HZ,
    DEFAULT_AUDIO_GENERATOR_PULSE_WIDTH,
};
pub use changes::{ChangeError, ProjectChanges};
pub use codec::{decode_shrimp, encode_shrimp, is_project_path, with_project_extension};
pub use comment::{CommentColor, CommentItem, CommentTrack};
pub use conversion::from_shared_document as decode_shared_document;
pub use generated::VisualSource as VideoItemContent;
pub use generated::{
    BlenderItem, BlenderPreviewDownsample, BlenderRenderMethod, DEFAULT_TEXT_FONT_FAMILY,
    DynamicControl, EbiItem, FontFamily, FontVariation, LayerVisibility, LayeredImageItem,
    MANIM_ANTI_ALIASING_KEY, ManimItem, ManimParameter, ManimParameterValue, PdfItem, ShapeItem,
    ShapeKind, ShapeRoundingStrategy, TextDirection, TextFontStyle, TextHorizontalAlign, TextItem,
    VisualSource,
};
#[cfg(feature = "editor")]
pub use gesture::{
    ProvisionalGesture, begin_provisional_gesture, provisional_gesture_active,
    with_provisional_edit,
};
#[cfg(feature = "editor")]
pub use history::*;
pub use item_address::{
    ItemAddress, ItemKind, ItemMut, ItemRef, ProjectItem, SequenceScopeId, TrackAddress, TrackMut,
    TrackRef,
};
pub use lifecycle::*;
pub use live::{
    LiveAutomation, LiveClip, LiveClipPlacement, LiveClipState, LiveDeviceRef, LiveInput,
};
#[cfg(not(target_arch = "wasm32"))]
pub use ownership::{
    ProjectLoadError, ProjectLockError, ProjectLockOwner, acquire_project_lock,
    clear_project_file_locks, current_project_lock_owner, normalized_project_path,
    project_lock_owner, project_lock_record, release_project_lock,
};
#[cfg(feature = "preview")]
pub use preview::{
    COMPOSITING_ALPHA_MASK_PREVIEW_FACET, DEFAULT_PAINT_ERASER_SCALE, ITEM_PREVIEW_FACET,
    MODIFIER_ALPHA_MASK_PREVIEW_FACET, PAINT_PREVIEW_FACET, PAINT_PREVIEW_STATE, PaintPreviewState,
    SHAPE_APPEARANCE_PREVIEW_FACET, SHAPE_CONTENT_PREVIEW_FACET, TEXT_APPEARANCE_PREVIEW_FACET,
    TRACKED_CAMERA_PREVIEW, TrackedCameraPreview,
};
pub use session::ProjectSession;
pub use shrimply_background::{
    Background, BackgroundGenerator, BackgroundKind, CenteredLines, Checkerboard, ColorGradient,
    Curve, GradientMode, Grid, GridLineStyle, NoiseColorMode, NoiseDistribution, PerlinMode,
    PerlinNoise, Rainbow, RainbowBands, RainbowFill, SolidColor, Voronoi, VoronoiFill,
    VoronoiMetric, WhiteNoise,
};
pub use shrimply_paint_model::{
    DEFAULT_FILL_CLOSURE_TOLERANCE, DEFAULT_STROKE_WIDTH, DEFAULT_STROKE_WIDTH_SCALE, PaintDrawing,
    PaintDrawingKeyframe, PaintFill, PaintFillOptions, PaintItem, PaintPaletteEntry, PaintPoint,
    PaintStroke, PaintStrokeEndOptions, PaintStrokeOptions, PaintTaper, PaintTextureOptions,
    PaintTransform, ResolvedPaintFillOptions, ResolvedPaintStrokeEndOptions,
    ResolvedPaintStrokeOptions, ResolvedPaintTextureOptions,
};
pub use shrimply_path_core::{
    active_project_path, project_directory, recording_directory, set_active_project_path,
};
pub use shrimply_project_types::{
    AudioClipTransitionCurve, COMMON_FRAME_RATES, CanvasSize, DEFAULT_CANVAS_SIZE,
    DEFAULT_PROJECT_FPS, FrameRate, ItemKey, MAX_CANVAS_DIMENSION, MIN_CANVAS_DIMENSION,
    PROJECT_PRESETS, ProjectPreset, TrackGap, TrackKey, TrackKind, TransitionSide,
    clamp_item_end_to_next_start, frame_rate_choices,
};
pub use shrimply_project_types::tags::{TagEdit, edit_tags, normalize_tags};
use shrimply_project_types::tags::{deserialize_tags, serialize_tags};
pub use text_files::{MAX_TEXT_FILE_BYTES, TextFiles, text_digest, validate_text_path};
pub use timing::*;

pub const PROJECT_FORMAT_VERSION: u32 = 34;
pub const DEFAULT_MOTION_BLUR_SHUTTER_ANGLE_DEGREES: u32 = 180;
pub const DEFAULT_MOTION_BLUR_SHUTTER_PHASE_DEGREES: i32 = -90;
pub const DEFAULT_MOTION_BLUR_SAMPLES: u32 = 8;
pub const MIN_MOTION_BLUR_SHUTTER_ANGLE_DEGREES: u32 = 1;
pub const MAX_MOTION_BLUR_SHUTTER_ANGLE_DEGREES: u32 = 720;
pub const MIN_MOTION_BLUR_SHUTTER_PHASE_DEGREES: i32 = -360;
pub const MAX_MOTION_BLUR_SHUTTER_PHASE_DEGREES: i32 = 360;
pub const MIN_MOTION_BLUR_SAMPLES: u32 = 2;
pub const MAX_MOTION_BLUR_SAMPLES: u32 = 64;
pub const MAX_VISUAL_CLIP_TRANSITION_SOFTNESS: f32 = 0.5;
pub const MAX_VISUAL_CLIP_TRANSITION_CLOCK_SOFTNESS: f32 = 0.25;
pub const MAX_VISUAL_CLIP_TRANSITION_DISSOLVE_GRAIN_SIZE: u32 = 64;
pub const MAX_VISUAL_CLIP_TRANSITION_ZOOM_SCALE: f32 = 2.0;
pub const AUDIO_TRACK_GAIN_MIN_DB: f32 = -60.0;
pub const AUDIO_TRACK_GAIN_MAX_DB: f32 = 36.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub format_version: u32,
    pub name: String,
    #[serde(
        deserialize_with = "deserialize_tags",
        serialize_with = "serialize_tags"
    )]
    pub tags: Vec<String>,
    #[serde(
        deserialize_with = "deserialize_fraction",
        serialize_with = "serialize_fraction"
    )]
    pub fps: Fraction,
    pub canvas_size: CanvasSize,
    #[serde(alias = "subtitle_tracks")]
    pub caption_tracks: Vec<CaptionTrack>,
    pub comment_tracks: Vec<CommentTrack>,
    #[serde(rename = "visual_tracks", alias = "video_tracks")]
    pub video_tracks: Vec<VisualTrack>,
    pub audio_tracks: Vec<AudioTrack>,
    pub folded_sequences: Vec<FoldedSequence>,
    pub text_files: TextFiles,
    pub asset_files: std::sync::Arc<std::collections::BTreeMap<String, Asset>>,
    pub asset_origins: std::sync::Arc<std::collections::BTreeMap<String, AssetOrigin>>,
    pub asset_ids: std::sync::Arc<std::collections::BTreeMap<String, uuid::Uuid>>,
    pub asset_originals: std::sync::Arc<std::collections::BTreeMap<String, Asset>>,
    #[serde(skip)]
    pub asset_import_sources: std::collections::BTreeMap<uuid::Uuid, std::path::PathBuf>,
    #[serde(skip)]
    pub asset_source_revision: u64,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub captured_http_assets: std::collections::BTreeMap<String, Asset>,
    #[serde(skip)]
    pub project_http_assets: Option<shrimply_asset::ProjectHttpAssets>,
    pub expanded_sequence_paths: Vec<Vec<Uuid>>,
    pub cursor_position: Option<Time>,
    pub timeline_zoom: Option<Time>,
    pub preview_guides: Box<PreviewGuides>,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            format_version: PROJECT_FORMAT_VERSION,
            name: "Untitled Project".to_string(),
            tags: Vec::new(),
            fps: DEFAULT_PROJECT_FPS,
            canvas_size: DEFAULT_CANVAS_SIZE,
            caption_tracks: Vec::new(),
            comment_tracks: Vec::new(),
            video_tracks: Vec::new(),
            audio_tracks: Vec::new(),
            folded_sequences: Vec::new(),
            text_files: TextFiles::default(),
            asset_files: Default::default(),
            asset_origins: Default::default(),
            asset_ids: Default::default(),
            asset_originals: Default::default(),
            asset_import_sources: Default::default(),
            asset_source_revision: 0,
            captured_http_assets: Default::default(),
            project_http_assets: None,
            expanded_sequence_paths: Vec::new(),
            cursor_position: None,
            timeline_zoom: None,
            preview_guides: Default::default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PreviewGuides {
    pub vertical: Vec<f32>,
    pub horizontal: Vec<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FoldedSequence {
    pub id: Uuid,
    pub video_tracks: Vec<VisualTrack>,
    pub audio_tracks: Vec<AudioTrack>,
}

impl Default for FoldedSequence {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            video_tracks: Vec::new(),
            audio_tracks: Vec::new(),
        }
    }
}

impl FoldedSequence {
    pub fn duration(&self) -> Time {
        self.video_tracks
            .iter()
            .flat_map(|t| &t.items)
            .map(|i| i.end)
            .chain(self.audio_tracks.iter().flat_map(|t| &t.items).map(|i| i.end))
            .max()
            .unwrap_or(Time::ZERO)
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct SequenceReference {
    pub sequence_id: Uuid,
    #[serde(default = "Uuid::new_v4")]
    pub instance_id: Uuid,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptionTrack {
    pub id: Uuid,
    pub enabled: bool,
    pub language: Option<String>,
    pub items: Vec<CaptionItem>,
}

pub fn caption_languages() -> &'static BTreeSet<String> {
    static LANGUAGES: OnceLock<BTreeSet<String>> = OnceLock::new();
    LANGUAGES.get_or_init(|| {
        let langs =
            icu_locale::fallback::provider::Baked::SINGLETON_LOCALE_LIKELY_SUBTAGS_LANGUAGE_V1;
        let subtags = icu_locale::provider::Baked::SINGLETON_LOCALE_LIKELY_SUBTAGS_SCRIPT_REGION_V1;
        let ext = icu_locale::provider::Baked::SINGLETON_LOCALE_LIKELY_SUBTAGS_EXTENDED_V1;
        let mut out = BTreeSet::new();
        let mut push = |lang: &str, reg: &str| {
            out.insert(format!("{lang}_{reg}"));
        };
        for (l, (_, r)) in langs.language.iter_copied().chain(ext.language.iter_copied()) {
            if let Ok(l) = l.try_into_tinystr() {
                push(l.as_str(), r.as_str());
            }
        }
        for (r, (l, _)) in subtags.region.iter_copied().chain(ext.region.iter_copied()) {
            if let Ok(r) = r.try_into_tinystr() {
                push(l.as_str(), r.as_str());
            }
        }
        for ((l, r), _) in langs
            .language_region
            .iter_copied()
            .chain(ext.language_region.iter_copied())
        {
            if let (Ok(l), Ok(r)) = (l.try_into_tinystr(), r.try_into_tinystr()) {
                push(l.as_str(), r.as_str());
            }
        }
        out
    })
}

pub fn supported_caption_language(language: &Option<String>) -> Option<String> {
    language
        .as_ref()
        .filter(|language| caption_languages().contains(language.as_str()))
        .cloned()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualTrack {
    pub id: Uuid,
    pub enabled: bool,
    pub items: Vec<VisualItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioTrack {
    pub id: Uuid,
    pub enabled: bool,
    pub gain_db: f32,
    pub items: Vec<AudioItem>,
}

impl Default for CaptionTrack {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            enabled: true,
            language: None,
            items: Vec::new(),
        }
    }
}

impl Default for VisualTrack {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            enabled: true,
            items: Vec::new(),
        }
    }
}

impl Default for AudioTrack {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            enabled: true,
            gain_db: 0.0,
            items: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct SvgColorOverride {
    pub kind: SvgPaintKind,
    pub original: Color<u8>,
    pub replacement: Color<u8>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum SvgPaintKind {
    Fill,
    Stroke,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Serialize,
    Deserialize,
    Eq,
    PartialEq,
    schemars::JsonSchema,
    strum::Display,
    strum::EnumIter,
)]
#[serde(rename_all = "snake_case")]
pub enum RepeatStrategy {
    Repeat,
    #[strum(to_string = "Ping Pong")]
    PingPong,
    #[default]
    Hold,
    Empty,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoStabilizationMethod {
    Off,
    #[default]
    L1,
    MeshFlow,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeshFlowAdaptiveWeights {
    #[default]
    Original,
    Flipped,
    ConstantHigh,
    ConstantLow,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualItem {
    pub id: Uuid,
    pub start: Time,
    pub end: Time,
    pub time_offset: Time,
    pub source_duration: Time,
    #[serde(
        deserialize_with = "deserialize_fraction",
        serialize_with = "serialize_fraction"
    )]
    pub playback_speed: Fraction,
    #[serde(
        deserialize_with = "deserialize_fraction",
        serialize_with = "serialize_fraction"
    )]
    pub playback_fps: Fraction,
    pub frame_rate_limit: Option<ClipFrameRate>,
    pub repeat_strategy: RepeatStrategy,
    pub stabilize_video: bool,
    pub stabilization_method: VideoStabilizationMethod,
    pub stabilization_crop_ratio: f32,
    pub stabilization_first_derivative_weight: f32,
    pub stabilization_second_derivative_weight: f32,
    pub stabilization_third_derivative_weight: f32,
    pub mesh_flow_rows: u32,
    pub mesh_flow_columns: u32,
    pub mesh_flow_smoothing_radius: u32,
    pub mesh_flow_iterations: u32,
    pub mesh_flow_adaptive_weights: MeshFlowAdaptiveWeights,
    pub animation_time_offset: Time,
    pub motion_blur: VisualMotionBlur,
    pub transform: Transform,
    pub modifiers: Vec<VisualModifier>,
    pub sample_method: TimelineValue<VideoSampleMethod>,
    pub compositing: VisualCompositing,
    pub visibility: TimelineValue<TimelineBool>,
    pub alpha_mask_video: Option<u32>,
    pub transitions: VisualTransitions,
    pub svg_color_overrides: Vec<SvgColorOverride>,
    pub source_width: u32,
    pub source_height: u32,
    pub default_transform: Option<Transform>,
    pub group_id: Option<u64>,
    pub render_canvas_size: Option<CanvasSize>,
    pub content: VisualSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video_generation: Option<Box<shrimply_video_generation::VideoGenerationSettings>>,
    pub track_id: u32,
    pub file: Asset,
}

impl Default for VisualItem {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            start: Time::ZERO,
            end: Time::ZERO,
            time_offset: Time::ZERO,
            source_duration: Time::ZERO,
            playback_speed: default_playback_speed(),
            playback_fps: native_playback_fps(),
            frame_rate_limit: None,
            repeat_strategy: RepeatStrategy::default(),
            stabilize_video: false,
            stabilization_method: VideoStabilizationMethod::default(),
            stabilization_crop_ratio: default_video_stabilization_crop_ratio(),
            stabilization_first_derivative_weight:
                default_video_stabilization_first_derivative_weight(),
            stabilization_second_derivative_weight:
                default_video_stabilization_second_derivative_weight(),
            stabilization_third_derivative_weight:
                default_video_stabilization_third_derivative_weight(),
            mesh_flow_rows: default_mesh_flow_rows(),
            mesh_flow_columns: default_mesh_flow_columns(),
            mesh_flow_smoothing_radius: default_mesh_flow_smoothing_radius(),
            mesh_flow_iterations: default_mesh_flow_iterations(),
            mesh_flow_adaptive_weights: MeshFlowAdaptiveWeights::default(),
            animation_time_offset: Time::ZERO,
            motion_blur: VisualMotionBlur::default(),
            transform: Transform::from_resolved(ResolvedTransform::IDENTITY),
            modifiers: Vec::new(),
            sample_method: Default::default(),
            compositing: VisualCompositing::default(),
            visibility: TimelineValue::default(),
            alpha_mask_video: None,
            transitions: Default::default(),
            svg_color_overrides: Vec::new(),
            source_width: 0,
            source_height: 0,
            default_transform: None,
            group_id: None,
            render_canvas_size: None,
            content: VisualSource::default(),
            video_generation: None,
            track_id: 0,
            file: Asset::default(),
        }
    }
}

pub type VideoTrack = VisualTrack;
pub type VideoItem = VisualItem;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClipFrameRate(
    #[serde(
        deserialize_with = "deserialize_fraction",
        serialize_with = "serialize_fraction"
    )]
    pub Fraction,
);

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(default)]
pub struct VisualMotionBlur {
    pub enabled: bool,
    pub shutter_angle_degrees: u32,
    pub shutter_phase_degrees: i32,
    pub samples: u32,
}

impl Default for VisualMotionBlur {
    fn default() -> Self {
        Self {
            enabled: false,
            shutter_angle_degrees: DEFAULT_MOTION_BLUR_SHUTTER_ANGLE_DEGREES,
            shutter_phase_degrees: DEFAULT_MOTION_BLUR_SHUTTER_PHASE_DEGREES,
            samples: DEFAULT_MOTION_BLUR_SAMPLES,
        }
    }
}

pub fn default_video_stabilization_crop_ratio() -> f32 {
    0.7
}
pub fn default_video_stabilization_first_derivative_weight() -> f32 {
    10.0
}
pub fn default_video_stabilization_second_derivative_weight() -> f32 {
    1.0
}
pub fn default_video_stabilization_third_derivative_weight() -> f32 {
    100.0
}
pub fn default_mesh_flow_rows() -> u32 {
    16
}
pub fn default_mesh_flow_columns() -> u32 {
    16
}
pub fn default_mesh_flow_smoothing_radius() -> u32 {
    10
}
pub fn default_mesh_flow_iterations() -> u32 {
    100
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisualModifier {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub alpha_mask: Option<VisualAlphaMask>,
    pub effect: ModifierEffect,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualCompositing {
    pub opacity: TimelineValue<f32>,
    #[serde(deserialize_with = "deserialize_timeline_value")]
    pub blend_mode: TimelineValue<LayerBlendMode>,
    pub alpha_mask: Option<VisualAlphaMask>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlphaMaskShape {
    #[default]
    Rectangle,
    Ellipse,
    Polygon,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisualAlphaMaskTarget {
    Compositing,
    Modifier(Uuid),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualAlphaMask {
    pub enabled: bool,
    pub shape: AlphaMaskShape,
    pub center: TimelineValue<panko::Vec2>,
    pub size: TimelineValue<panko::Vec2>,
    pub rotation_degrees: TimelineValue<f32>,
    pub feather: TimelineValue<f32>,
    pub rounding: TimelineValue<f32>,
    pub vertices: Vec<panko::Vec2>,
    pub invert: bool,
}

impl Default for VisualAlphaMask {
    fn default() -> Self {
        Self::new(AlphaMaskShape::Rectangle, Vec2::splat(0.5), Vec2::ONE)
    }
}

impl VisualAlphaMask {
    pub fn new(shape: AlphaMaskShape, center: Vec2, size: Vec2) -> Self {
        Self {
            enabled: true,
            shape,
            center: TimelineValue::new_const(center),
            size: TimelineValue::new_const(size.max(Vec2::ZERO)),
            rotation_degrees: TimelineValue::new_const(0.0),
            feather: TimelineValue::new_const(0.0),
            rounding: TimelineValue::new_const(0.0),
            vertices: vec![
                Vec2::new(-0.5, -0.5),
                Vec2::new(0.5, -0.5),
                Vec2::new(0.5, 0.5),
                Vec2::new(-0.5, 0.5),
            ],
            invert: false,
        }
    }

    pub fn number(&self, id: Uuid) -> Option<&TimelineValue<f32>> {
        self.timeline(id)
    }

    pub fn number2(&self, id: Uuid) -> Option<&TimelineValue<Vec2>> {
        self.timeline(id)
    }
}

impl_visit_timelines!(VisualAlphaMask, fields: [center, size, rotation_degrees, feather, rounding]);
impl_visit_timelines!(VisualCompositing, fields: [opacity, blend_mode, alpha_mask]);
impl_visit_timelines!(VisualModifier, ids: [id], fields: [alpha_mask, effect]);
impl_visit_timelines!(
    VisualItem,
    fields: [transform, compositing, visibility, sample_method, modifiers, default_transform, content]
);

impl VisitTimelines for AudioSource {
    fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
        match self {
            Self::Live(x) => x.visit_timelines(v),
            Self::Generator(x) => x.visit_timelines(v),
            _ => {}
        }
    }
    fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        match self {
            Self::Live(x) => x.visit_timelines_mut(v),
            Self::Generator(x) => x.visit_timelines_mut(v),
            _ => {}
        }
    }
}

impl VisitTimelines for AudioItem {
    fn visit_timelines<'a, V: TimelineVisitor<'a>>(&'a self, v: &mut V) {
        self.source.visit_timelines(v);
        self.gain.visit_timelines(v);
        for modifier in &self.modifiers {
            modifier.effect.visit_timelines(v);
        }
    }
    fn visit_timelines_mut<'a, V: TimelineVisitorMut<'a>>(&'a mut self, v: &mut V) {
        self.source.visit_timelines_mut(v);
        self.gain.visit_timelines_mut(v);
        for modifier in &mut self.modifiers {
            v.visit_id(&mut modifier.id);
            modifier.effect.visit_timelines_mut(v);
        }
    }
}

impl Default for VisualCompositing {
    fn default() -> Self {
        Self {
            opacity: TimelineValue::new_const(1.0),
            blend_mode: TimelineValue::new_const(LayerBlendMode::Normal),
            alpha_mask: None,
        }
    }
}

impl VisualModifier {
    pub fn new(effect: ModifierEffect) -> Self {
        Self {
            id: Uuid::new_v4(),
            enabled: true,
            alpha_mask: None,
            effect,
        }
    }

    pub fn number(&self, id: Uuid) -> Option<&TimelineValue<f32>> {
        self.timeline(id)
    }

    pub fn number2(&self, id: Uuid) -> Option<&TimelineValue<Vec2>> {
        self.timeline(id)
    }
}

impl VisualItem {
    pub fn stabilization_method(&self) -> VideoStabilizationMethod {
        if self.stabilize_video {
            self.stabilization_method
        } else {
            VideoStabilizationMethod::Off
        }
    }

    fn alpha_mask_slot_mut(
        &mut self,
        target: VisualAlphaMaskTarget,
    ) -> Option<&mut Option<VisualAlphaMask>> {
        match target {
            VisualAlphaMaskTarget::Compositing => Some(&mut self.compositing.alpha_mask),
            VisualAlphaMaskTarget::Modifier(id) => {
                Some(&mut self.modifiers.iter_mut().find(|m| m.id == id)?.alpha_mask)
            }
        }
    }

    pub fn alpha_mask(&self, target: VisualAlphaMaskTarget) -> Option<&VisualAlphaMask> {
        match target {
            VisualAlphaMaskTarget::Compositing => self.compositing.alpha_mask.as_ref(),
            VisualAlphaMaskTarget::Modifier(id) => self
                .modifiers
                .iter()
                .find(|m| m.id == id)?
                .alpha_mask
                .as_ref(),
        }
    }

    pub fn alpha_mask_mut(
        &mut self,
        target: VisualAlphaMaskTarget,
    ) -> Option<&mut VisualAlphaMask> {
        self.alpha_mask_slot_mut(target)?.as_mut()
    }

    pub fn set_alpha_mask(
        &mut self,
        target: VisualAlphaMaskTarget,
        mask: Option<VisualAlphaMask>,
    ) -> bool {
        let Some(slot) = self.alpha_mask_slot_mut(target) else {
            return false;
        };
        *slot = mask;
        true
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum AudioSpeedMethod {
    Naive,
    #[default]
    PreservePitch,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum AudioSource {
    #[default]
    Media,
    FoldedSequence(SequenceReference),
    Tts(Box<shrimply_tts::TtsSettings>),
    Generator(Box<AudioGenerator>),
    Live(Box<LiveClip>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioItem {
    pub id: Uuid,
    pub start: Time,
    pub end: Time,
    pub time_offset: Time,
    pub source_duration: Time,
    #[serde(
        deserialize_with = "deserialize_fraction",
        serialize_with = "serialize_fraction"
    )]
    pub playback_speed: Fraction,
    pub repeat_strategy: RepeatStrategy,
    pub speed_method: AudioSpeedMethod,
    pub enabled: bool,
    pub gain: Box<GainModifier>,
    pub beat_detection: bool,
    pub group_id: Option<u64>,
    pub source: AudioSource,
    pub track_id: u32,
    pub modifiers: Vec<AudioModifier>,
    pub transitions: AudioTransitions,
    pub file: Asset,
}

impl Default for AudioItem {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            start: Time::ZERO,
            end: Time::ZERO,
            time_offset: Time::ZERO,
            source_duration: Time::ZERO,
            playback_speed: default_playback_speed(),
            repeat_strategy: RepeatStrategy::default(),
            speed_method: AudioSpeedMethod::default(),
            enabled: true,
            gain: Default::default(),
            beat_detection: false,
            group_id: None,
            source: AudioSource::default(),
            track_id: 0,
            modifiers: Vec::new(),
            transitions: Default::default(),
            file: Default::default(),
        }
    }
}

impl AudioItem {
    pub fn uses_file_asset(&self) -> bool {
        matches!(self.source, AudioSource::Media | AudioSource::Tts(_))
            || self.has_recorded_live_media()
    }

    pub fn builder(start: Time, end: Time) -> AudioItemBuilder {
        AudioItemBuilder {
            item: Self {
                start,
                end,
                ..Self::default()
            },
        }
    }

    pub fn source_builder(&self) -> AudioItemBuilder {
        Self::builder(Time::ZERO, self.source_duration)
            .id(Uuid::nil())
            .source_duration(self.source_duration)
            .repeat_strategy(RepeatStrategy::Empty)
            .speed_method(AudioSpeedMethod::Naive)
            .source(self.source.clone())
            .track_id(self.track_id)
            .file(self.file.clone())
    }

    pub fn transition_gain(&self, position: Time) -> f32 {
        let transitions = [
            self.transitions
                .intro
                .as_ref()
                .map(|t| (TransitionSide::Intro, t.duration, t.interpolation)),
            self.transitions
                .outro
                .as_ref()
                .map(|t| (TransitionSide::Outro, t.duration, t.interpolation)),
        ]
        .into_iter()
        .flatten();
        panko_media::audio_transition_gain(self.start, self.end, transitions, position)
    }
}

pub struct AudioItemBuilder {
    item: AudioItem,
}

macro_rules! audio_builder_setters {
    ($($field:ident: $ty:ty),+ $(,)?) => {
        $(pub fn $field(mut self, $field: $ty) -> Self {
            self.item.$field = $field;
            self
        })+
    };
}

impl AudioItemBuilder {
    audio_builder_setters!(
        id: Uuid, time_offset: Time, source_duration: Time, playback_speed: Fraction,
        repeat_strategy: RepeatStrategy, speed_method: AudioSpeedMethod,
        group_id: Option<u64>, source: AudioSource, track_id: u32,
    );

    pub fn file(mut self, file: impl Into<Asset>) -> Self {
        self.item.file = file.into();
        self
    }

    pub fn build(self) -> AudioItem {
        self.item
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualTransitions {
    pub intro: Option<VisualTransition>,
    pub outro: Option<VisualTransition>,
    pub to_next: Option<VisualClipTransition>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioTransitions {
    pub intro: Option<AudioTransition>,
    pub outro: Option<AudioTransition>,
    pub to_next: Option<Box<AudioClipTransition>>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualClipTransition {
    pub target_item_id: Uuid,
    pub duration: Time,
    pub kind: VisualClipTransitionKind,
    pub interpolation: Interpolation,
    pub direction_degrees: f32,
    pub softness: f32,
    pub center: panko::Vec2,
    pub iris_from_inside: bool,
    pub clockwise: bool,
    pub fade_color: Color<u8>,
    pub dissolve_grain_size: u32,
    pub zoom_start_scale: f32,
    pub fade_opacity: bool,
}

impl Default for VisualClipTransition {
    fn default() -> Self {
        Self {
            target_item_id: Uuid::nil(),
            duration: Time::ZERO,
            kind: VisualClipTransitionKind::CrossFade,
            interpolation: Interpolation::Linear,
            direction_degrees: 0.0,
            softness: 0.05,
            center: Vec2::splat(0.5),
            iris_from_inside: true,
            clockwise: true,
            fade_color: Color::default(),
            dissolve_grain_size: 4,
            zoom_start_scale: 0.0,
            fade_opacity: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioClipTransition {
    pub target_item_id: Uuid,
    pub duration: Time,
    pub curve: AudioClipTransitionCurve,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualClipTransitionKind {
    #[default]
    CrossFade,
    #[serde(alias = "fade_through_white")]
    FadeThroughColor,
    Wipe,
    Morph,
    Iris,
    ClockWipe,
    Dissolve,
    Slide,
    Push,
    Zoom,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualTransition {
    pub duration: Time,
    pub kind: VisualTransitionKind,
    pub interpolation: Interpolation,
    pub slide_rotation_degrees: f32,
    pub slide_distance: f32,
    pub write_ordering: WriteOrdering,
    pub drawing_stroke_overlap: f32,
    pub drawing_stroke_length_weight: f32,
    pub drawing_fill_mode: DrawingFillMode,
    pub morph_unit: MorphUnit,
    pub effect_amount: f32,
    pub effect_detail: f32,
    pub effect_angle_degrees: f32,
    pub effect_softness: f32,
    pub circle_direction_strength: f32,
    pub circle_growth_feather: f32,
    pub iris_center: panko::Vec2,
    pub effect_fade: bool,
    pub effect_evolve_seed: bool,
    pub effect_seed_frequency: u32,
}

impl Default for VisualTransition {
    fn default() -> Self {
        Self {
            duration: Time::ZERO,
            kind: VisualTransitionKind::Fade,
            interpolation: Interpolation::Linear,
            slide_rotation_degrees: 0.0,
            slide_distance: 0.0,
            write_ordering: WriteOrdering::Sequential,
            drawing_stroke_overlap: 0.0,
            drawing_stroke_length_weight: 0.0,
            drawing_fill_mode: DrawingFillMode::FadeTogether,
            morph_unit: MorphUnit::Letter,
            effect_amount: 1.0,
            effect_detail: 1.0,
            effect_angle_degrees: 0.0,
            effect_softness: 0.0,
            circle_direction_strength: 0.0,
            circle_growth_feather: 0.0,
            iris_center: Vec2::splat(0.5),
            effect_fade: true,
            effect_evolve_seed: false,
            effect_seed_frequency: 12,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioTransition {
    pub duration: Time,
    pub kind: AudioTransitionKind,
    pub interpolation: Interpolation,
}

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum VisualTransitionKind {
    #[default]
    Fade,
    Slide,
    SlideFade,
    Morph,
    Write,
    Drawing,
    Create,
    FacetAssembly,
    Coalesce,
    ContourCurrent,
    SoftRefraction,
    MorphologicalResolve,
    LivingFill,
    Diffusion,
    ReverseDiffusion,
    Wipe,
    Iris,
    ClockWipe,
    Zoom,
    Spin,
    Blur,
    Pixelate,
    Dissolve,
    TriangularFold,
    Origami,
    StreakWipe,
    Circles,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioTransitionKind {
    #[default]
    Fade,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WriteOrdering {
    #[default]
    Sequential,
    Simultaneous,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawingFillMode {
    #[default]
    FadeTogether,
    FadeSequentially,
    Direct,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MorphUnit {
    #[default]
    Letter,
    Word,
}

impl VisualTransition {
    pub fn new(side: TransitionSide, duration: Time, canvas_size: CanvasSize) -> Self {
        Self {
            duration,
            interpolation: visual_transition_default_interpolation(
                side,
                VisualTransitionKind::Fade,
            ),
            slide_rotation_degrees: 90.0,
            slide_distance: canvas_size.height.max(1) as f32,
            ..Self::default()
        }
    }

    pub fn set_kind(&mut self, side: TransitionSide, kind: VisualTransitionKind) {
        let defaults = Self::default();
        self.kind = kind;
        self.interpolation = visual_transition_default_interpolation(side, kind);
        (
            self.effect_amount,
            self.effect_detail,
            self.effect_angle_degrees,
            self.effect_softness,
        ) = visual_transition_effect_defaults(kind);
        self.circle_direction_strength = defaults.circle_direction_strength;
        self.circle_growth_feather = defaults.circle_growth_feather;
        self.effect_fade = defaults.effect_fade;
        self.effect_evolve_seed = defaults.effect_evolve_seed;
        self.effect_seed_frequency = defaults.effect_seed_frequency;
    }
}

impl VisualClipTransition {
    pub fn new(target_item_id: Uuid, duration: Time) -> Self {
        let mut t = Self {
            target_item_id,
            duration,
            ..Self::default()
        };
        t.set_kind(VisualClipTransitionKind::CrossFade);
        t
    }

    pub fn set_kind(&mut self, kind: VisualClipTransitionKind) {
        let is_clock = kind == VisualClipTransitionKind::ClockWipe;
        *self = Self {
            target_item_id: self.target_item_id,
            duration: self.duration,
            kind,
            interpolation: visual_clip_transition_default_interpolation(kind),
            direction_degrees: if is_clock { -90.0 } else { 0.0 },
            softness: if is_clock {
                0.02
            } else {
                Self::default().softness
            },
            fade_color: Color::<u8>::WHITE,
            fade_opacity: kind == VisualClipTransitionKind::Zoom,
            ..Self::default()
        };
    }
}

pub fn visual_clip_transition_default_interpolation(
    kind: VisualClipTransitionKind,
) -> Interpolation {
    use VisualClipTransitionKind as K;
    match kind {
        K::Morph => Interpolation::ManimSmooth,
        K::Iris | K::Slide | K::Push | K::Zoom => Interpolation::SineInOut,
        K::CrossFade | K::FadeThroughColor | K::Wipe | K::ClockWipe | K::Dissolve => {
            Interpolation::Linear
        }
    }
}

pub fn visual_transition_effect_defaults(kind: VisualTransitionKind) -> (f32, f32, f32, f32) {
    use VisualTransitionKind as K;
    match kind {
        K::Coalesce => (1.0, 3.0, 0.0, 0.0),
        K::ContourCurrent => (1.0, 0.24, 0.0, 0.0),
        K::MorphologicalResolve => (1.0, 0.5, 0.0, 0.0),
        K::LivingFill => (0.16, 0.5, 12.0, 0.0),
        K::Wipe | K::Iris => (1.0, 0.05, 0.0, 0.0),
        K::ClockWipe => (1.0, 0.02, -90.0, 0.0),
        K::Zoom => (0.0, 1.0, 0.0, 0.0),
        K::Spin => (0.0, 1.0, 360.0, 0.0),
        K::Blur => (24.0, 1.0, 0.0, 0.0),
        K::Pixelate => (48.0, 1.0, 0.0, 0.0),
        K::Dissolve => (1.0, 4.0, 0.0, 0.0),
        K::TriangularFold => (0.85, 144.0, 25.0, 0.0),
        K::Origami => (0.95, 4.0, 25.0, 0.0),
        K::StreakWipe => (0.65, 12.0, 0.0, 2.0),
        K::Circles => (0.0, 96.0, 0.0, 0.0),
        _ => (1.0, 1.0, 0.0, 0.0),
    }
}

impl AudioTransition {
    pub fn new(_side: TransitionSide, duration: Time) -> Self {
        Self {
            duration,
            kind: AudioTransitionKind::Fade,
            interpolation: Interpolation::Linear,
        }
    }
}

pub fn visual_transition_default_interpolation(
    side: TransitionSide,
    kind: VisualTransitionKind,
) -> Interpolation {
    use VisualTransitionKind as K;
    match kind {
        K::Fade | K::Write | K::Drawing | K::Dissolve | K::ClockWipe => Interpolation::Linear,
        K::Morph | K::Create => Interpolation::ManimSmooth,
        K::FacetAssembly | K::MorphologicalResolve => Interpolation::CubicOut,
        K::Coalesce
        | K::ContourCurrent
        | K::SoftRefraction
        | K::LivingFill
        | K::Blur
        | K::Pixelate
        | K::TriangularFold
        | K::Origami
        | K::Circles
        | K::Diffusion
        | K::ReverseDiffusion => Interpolation::SineInOut,
        _ => match side {
            TransitionSide::Intro => Interpolation::ExpoOut,
            TransitionSide::Outro => Interpolation::ExpoIn,
        },
    }
}

pub type Transform = Transform2D<TimelineValue<panko::Vec2>, TimelineValue<f32>>;

impl VideoItem {
    pub fn source_visual_kind(&self) -> shrimply_visual_modifiers::VisualKind {
        use shrimply_visual_modifiers::VisualKind as VK;
        match self.content {
            VideoItemContent::Svg
            | VideoItemContent::Ebi(_)
            | VideoItemContent::Text(_)
            | VideoItemContent::Shape(_)
            | VideoItemContent::Paint(_) => VK::Vector,
            VideoItemContent::Manim(_) => VK::Manim,
            VideoItemContent::Background(_) => VK::Background,
            VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_) => VK::Scene3d,
            _ => VK::Raster,
        }
    }

    pub fn modifier_output_kind(&self) -> Result<shrimply_visual_modifiers::VisualKind, String> {
        self.modifier_output_state().map(|state| state.kind)
    }

    pub fn modifier_output_state(
        &self,
    ) -> Result<shrimply_visual_modifiers::ModifierState, String> {
        self.modifier_output_state_for(&self.modifiers)
    }

    pub fn modifier_output_state_for(
        &self,
        modifiers: &[VisualModifier],
    ) -> Result<shrimply_visual_modifiers::ModifierState, String> {
        if matches!(self.content, VideoItemContent::Ebi(_))
            && modifiers.iter().any(|m| {
                m.enabled
                    && matches!(
                        &m.effect,
                        ModifierEffect::Vector(effect)
                            if matches!(**effect, shrimply_visual_modifiers::VectorModifierEffect::ShakyPath(_))
                    )
            })
        {
            return Err("Shaky Path cannot deform recorded Ebi drawing commands; remove this modifier".into());
        }
        use shrimply_visual_modifiers::ModifierSource as MS;
        let source = match self.content {
            VideoItemContent::Image => MS::Image,
            VideoItemContent::Paint(_) => MS::Paint,
            VideoItemContent::Text(_) => MS::Text,
            VideoItemContent::Obj(_) => MS::Obj,
            _ => MS::Other,
        };
        shrimply_visual_modifiers::chain_output(
            shrimply_visual_modifiers::ModifierState {
                source,
                kind: self.source_visual_kind(),
                pristine: true,
            },
            modifiers.iter().map(|m| (m.enabled, &m.effect)),
        )
    }

    pub fn rendered_canvas_size(&self, native: CanvasSize) -> CanvasSize {
        match self
            .modifier_output_kind()
            .unwrap_or_else(|_| self.source_visual_kind())
        {
            shrimply_visual_modifiers::VisualKind::Raster => native,
            _ => self.render_canvas_size.unwrap_or(native),
        }
    }

    pub fn natural_transform(&self, canvas_size: CanvasSize) -> Transform {
        if matches!(
            self.content,
            VideoItemContent::Background(_) | VideoItemContent::FoldedSequence(_)
        ) {
            return Transform::fill(canvas_size);
        }
        if !self.is_video_media() {
            return Transform::natural_size(canvas_size, self.source_width, self.source_height);
        }
        let canvas = Vec2::new(
            canvas_size.width.max(1) as f32,
            canvas_size.height.max(1) as f32,
        );
        video_item_media_size(self, canvas)
            .map(|media| {
                let size = media_size_components(media);
                Transform::natural_size(canvas_size, size.x, size.y)
            })
            .unwrap_or_else(|| Transform::fill(canvas_size))
    }
}

pub(crate) fn default_true() -> bool {
    true
}

pub fn ensure_alpha_mask_ids(mask: &mut VisualAlphaMask, seen: &mut HashSet<Uuid>) {
    mask.ensure_ids(seen);
}

#[derive(Clone, Copy)]
enum MediaTransformNormalization {
    CanvasAnchor,
    LegacyCanvasTransform,
}

fn media_transform_normalization(
    transform: &Transform,
    canvas: Vec2,
    media: Vec2,
) -> Option<MediaTransformNormalization> {
    if !vec2_nearly_eq(transform.anchor.fallback(), canvas * 0.5) {
        return None;
    }
    let scale = transform.scale.fallback();
    if vec2_nearly_eq(scale, media / canvas) {
        Some(MediaTransformNormalization::LegacyCanvasTransform)
    } else if vec2_nearly_eq(scale, Vec2::ONE) {
        Some(MediaTransformNormalization::CanvasAnchor)
    } else {
        None
    }
}

fn video_item_media_size(item: &VideoItem, canvas: Vec2) -> Option<Vec2> {
    if item.source_width > 0 && item.source_height > 0 {
        return Some(Vec2::new(
            item.source_width as f32,
            item.source_height as f32,
        ));
    }
    let infer = |t: &Transform| {
        if !vec2_nearly_eq(t.anchor.fallback(), canvas * 0.5) {
            return None;
        }
        let scale = t.scale.fallback();
        let media = canvas * scale;
        (scale.x > 0.0 && scale.y > 0.0 && media.is_finite()).then_some(media.max(Vec2::ONE))
    };
    item.default_transform
        .as_ref()
        .and_then(infer)
        .or_else(|| infer(&item.transform))
}

fn media_size_components(media: Vec2) -> UVec2 {
    let clamp = |v: f32| v.round().clamp(1.0, u32::MAX as f32) as u32;
    UVec2::new(clamp(media.x), clamp(media.y))
}

fn normalize_transform_to_media(
    transform: &mut Transform,
    mode: MediaTransformNormalization,
    canvas: Vec2,
    media: Vec2,
) {
    scale_timeline_vector(&mut transform.anchor, media / canvas);
    if matches!(mode, MediaTransformNormalization::LegacyCanvasTransform) {
        scale_timeline_vector(&mut transform.scale, canvas / media);
    }
}

fn scale_timeline_vector(value: &mut TimelineValue<Vec2>, factor: Vec2) {
    match &mut value.base {
        TimelineBase::Const(v) => *v *= factor,
        TimelineBase::Keyframes(kfs) => kfs.iter_mut().for_each(|kf| kf.value *= factor),
    }
}

fn vec2_nearly_eq(left: Vec2, right: Vec2) -> bool {
    (left - right).abs().cmple(Vec2::splat(0.01)).all()
}
