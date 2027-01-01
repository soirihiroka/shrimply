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

use shrimply_audio_modifiers::{AudioModifier, AudioModifierEffect, GainModifier};
use shrimply_property_model::modifier_model::{
    TimelineVisitor, TimelineVisitorMut, VisitTimelines, ensure_unique_id, impl_visit_timelines,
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
mod sequence_view;
pub use sequence_view::SequenceView;
mod session;
mod text_files;
mod timing;
mod track_items;

pub use crate::caption::{
    CaptionEdgeStyle, CaptionFont, CaptionItem, CaptionWritingDirection, HorizontalAlign,
    VerticalAlign,
};
pub use asset_files::AssetOrigin;
pub use audio_generator::{
    AudioGenerator, AudioWaveform, DEFAULT_AUDIO_GENERATOR_FREQUENCY_HZ,
    DEFAULT_AUDIO_GENERATOR_PULSE_WIDTH, Keyboard, KeyboardNote, KeyboardSound,
};
pub use changes::{ChangeError, ProjectChanges};
pub use codec::*;
pub use comment::{ClipMarker, CommentColor, CommentItem, CommentTrack};
pub use conversion::from_shared_document as decode_shared_document;
pub use generated::VisualSource as VideoItemContent;
pub use generated::{
    AsciinemaCursorStyle, AsciinemaItem, BlenderItem, BlenderPreviewDownsample,
    BlenderRenderMethod, BrowserUrl, CodeTheme, DEFAULT_TEXT_FONT_FAMILY, DynamicControl, EbiItem,
    FontFamily, FontVariation, KritaMode, LayerVisibility, LayeredImageItem,
    MANIM_ANTI_ALIASING_KEY, ManimItem, ManimParameter, ManimParameterValue, PdfItem, ShapeItem,
    ShapeKind, ShapeRoundingStrategy, TextDirection, TextFontStyle, TextHorizontalAlign, TextItem,
    VisualSource, WebAnimationItem,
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
    RecordedFrame,
};
#[cfg(not(target_arch = "wasm32"))]
pub use ownership::{
    ProjectLoadError, ProjectLockError, ProjectLockOwner, acquire_project_lock,
    clear_project_file_locks, current_project_lock_owner, normalized_project_path,
    project_lock_owner, project_lock_record, release_project_lock,
};
#[cfg(feature = "preview")]
pub use preview::{
    COMPOSITING_ALPHA_MASK_PREVIEW_FACET, ITEM_PREVIEW_FACET, MODIFIER_ALPHA_MASK_PREVIEW_FACET,
    PAINT_PREVIEW_FACET, PaintPreviewState, PreviewInputs, SHAPE_APPEARANCE_PREVIEW_FACET,
    SHAPE_CONTENT_PREVIEW_FACET, TEXT_APPEARANCE_PREVIEW_FACET, TrackedCameraPreview,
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
pub use shrimply_paths::{
    active_project_path, project_directory, project_directory_for, recording_directory,
    set_active_project_path,
};
pub use shrimply_project_types::tags::{TagEdit, edit_tags, normalize_tags};
use shrimply_project_types::tags::{deserialize_tags, serialize_tags};
pub use shrimply_project_types::{
    AudioClipTransitionCurve, COMMON_FRAME_RATES, CanvasSize, DEFAULT_CANVAS_SIZE,
    DEFAULT_PROJECT_FPS, FrameRate, GridShape, ItemKey, MAX_CANVAS_DIMENSION, MIN_CANVAS_DIMENSION,
    PROJECT_PRESETS, ProjectPreset, TrackGap, TrackKey, TrackKind, TransitionSide,
    clamp_item_end_to_next_start, frame_rate_choices,
};
pub use text_files::{MAX_TEXT_FILE_BYTES, TextFiles, text_digest, validate_text_path};
pub use timing::*;
pub use track_items::TrackItems;

pub const PROJECT_FORMAT_VERSION: u32 = 35;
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

default_struct! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    #[serde(remote = "Self")]
    pub struct Project {
        pub format_version: u32 = PROJECT_FORMAT_VERSION,
        pub name: String = "Untitled Project".to_string(),
        #[serde(
            deserialize_with = "deserialize_tags",
            serialize_with = "serialize_tags"
        )]
        pub tags: Vec<String>,
        #[serde(
            deserialize_with = "deserialize_fraction",
            serialize_with = "serialize_fraction"
        )]
        pub fps: Fraction = DEFAULT_PROJECT_FPS,
        pub canvas_size: CanvasSize = DEFAULT_CANVAS_SIZE,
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
        // Shared by local undo snapshots and the asynchronous publication worker.
        #[serde(skip)]
        pub shared_revision: Option<std::sync::Arc<std::sync::atomic::AtomicU64>>,
        #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
        pub captured_http_assets: std::collections::BTreeMap<String, Asset>,
        #[serde(skip)]
        pub project_http_assets: Option<shrimply_asset::ProjectHttpAssets>,
        #[serde(skip)]
        pub sequence_view: Option<Box<SequenceView>>,
        pub cursor_position: Option<Time>,
        pub timeline_zoom: Option<Time>,
        pub preview_guides: Box<PreviewGuides>,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PreviewGuides {
    pub vertical: Vec<f32>,
    pub horizontal: Vec<f32>,
}

default_struct! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct FoldedSequence {
        #[serde(skip_serializing_if = "str::is_empty")]
        pub name: Box<str>,
        pub id: Uuid = Uuid::new_v4(),
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub comment_tracks: Vec<CommentTrack>,
        pub video_tracks: Vec<VisualTrack>,
        pub audio_tracks: Vec<AudioTrack>,
    }
}

impl FoldedSequence {
    pub fn duration(&self) -> Time {
        [
            max_track_end(&self.video_tracks),
            max_track_end(&self.audio_tracks),
        ]
        .into_iter()
        .max()
        .unwrap_or(Time::ZERO)
    }
}

fn max_track_end<T: item_address::TimelineTrack>(tracks: &[T]) -> Time {
    tracks
        .iter()
        .flat_map(item_address::TimelineTrack::items)
        .map(item_address::TimelineItem::end)
        .max()
        .unwrap_or(Time::ZERO)
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct SequenceReference {
    pub sequence_id: Uuid,
    #[serde(default = "Uuid::new_v4")]
    pub instance_id: Uuid,
}

default_struct! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct CaptionTrack {
        pub id: Uuid = Uuid::new_v4(),
        pub enabled: bool = true,
        pub language: Option<String>,
        pub items: TrackItems<CaptionItem>,
    }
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
        for (l, (_, r)) in langs
            .language
            .iter_copied()
            .chain(ext.language.iter_copied())
        {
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

default_struct! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct VisualTrack {
        pub id: Uuid = Uuid::new_v4(),
        pub enabled: bool = true,
        pub items: TrackItems<VisualItem>,
    }
}

default_struct! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct AudioTrack {
        pub id: Uuid = Uuid::new_v4(),
        pub enabled: bool = true,
        pub gain_db: f32,
        pub items: TrackItems<AudioItem>,
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct SvgColorOverride {
    pub kind: SvgPaintKind,
    pub original: Color<u8>,
    pub replacement: Color<u8>,
}

#[shrimply_property_model::model_enum(no_default)]
pub enum SvgPaintKind {
    Fill,
    Stroke,
}

snake_enum! {
    #[derive(schemars::JsonSchema, strum::Display, strum::EnumIter)]
    pub enum RepeatStrategy {
        Repeat,
        #[strum(to_string = "Ping Pong")]
        PingPong,
        #[default]
        Hold,
        Empty,
    }
}

snake_enum! {
    pub enum VideoStabilizationMethod {
        Off,
        #[default]
        L1,
        MeshFlow,
    }
}

snake_enum! {
    pub enum MeshFlowAdaptiveWeights {
        #[default]
        Original,
        Flipped,
        ConstantHigh,
        ConstantLow,
    }
}

default_struct! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct VisualItem {
        pub id: Uuid = Uuid::new_v4(),
        pub start: Time,
        pub end: Time,
        pub time_offset: Time,
        pub source_duration: Time,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        pub playback_speed: PlaybackSpeed = default_playback_speed_timeline(),
        #[serde(
            deserialize_with = "deserialize_fraction",
            serialize_with = "serialize_fraction"
        )]
        pub playback_fps: Fraction = native_playback_fps(),
        pub frame_rate_limit: Option<ClipFrameRate>,
        pub repeat_strategy: RepeatStrategy,
        pub stabilize_video: bool,
        pub stabilization_method: VideoStabilizationMethod,
        pub stabilization_crop_ratio: f32 = default_video_stabilization_crop_ratio(),
        pub stabilization_first_derivative_weight: f32 =
            default_video_stabilization_first_derivative_weight(),
        pub stabilization_second_derivative_weight: f32 =
            default_video_stabilization_second_derivative_weight(),
        pub stabilization_third_derivative_weight: f32 =
            default_video_stabilization_third_derivative_weight(),
        pub mesh_flow_rows: u32 = default_mesh_flow_rows(),
        pub mesh_flow_columns: u32 = default_mesh_flow_columns(),
        pub mesh_flow_smoothing_radius: u32 = default_mesh_flow_smoothing_radius(),
        pub mesh_flow_iterations: u32 = default_mesh_flow_iterations(),
        pub mesh_flow_adaptive_weights: MeshFlowAdaptiveWeights,
        pub animation_time_offset: Time,
        pub motion_blur: VisualMotionBlur,
        pub transform: Transform = Transform::from_resolved(ResolvedTransform::IDENTITY),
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
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub markers: Vec<ClipMarker>,
        pub file: Asset,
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

default_struct! {
    #[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
    pub struct VisualMotionBlur {
        pub enabled: bool,
        pub shutter_angle_degrees: u32 = DEFAULT_MOTION_BLUR_SHUTTER_ANGLE_DEGREES,
        pub shutter_phase_degrees: i32 = DEFAULT_MOTION_BLUR_SHUTTER_PHASE_DEGREES,
        pub samples: u32 = DEFAULT_MOTION_BLUR_SAMPLES,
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

impl VisualModifier {
    pub fn contract(&self) -> shrimply_visual_modifiers::ModifierContract {
        if self.effect.shared().is_some() && self.alpha_mask.as_ref().is_some_and(|m| m.enabled) {
            shrimply_visual_modifiers::ModifierContract::RASTER
        } else {
            self.effect.contract()
        }
    }
}

timeline_struct! {
    #[serde(default)]
    pub struct VisualCompositing {
        tl opacity: f32 = 1.0,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        tl blend_mode: LayerBlendMode = LayerBlendMode::Normal,
        sub alpha_mask: Option<VisualAlphaMask> = None,
    }
}

snake_enum! {
    pub enum AlphaMaskShape {
        #[default]
        Rectangle,
        Ellipse,
        Polygon,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisualAlphaMaskTarget {
    Compositing,
    Modifier(Uuid),
}

timeline_struct! {
    #[serde(default)]
    pub struct VisualAlphaMask {
        plain enabled: bool = true,
        plain shape: AlphaMaskShape = AlphaMaskShape::Rectangle,
        tl center: panko::Vec2 = Vec2::splat(0.5),
        tl size: panko::Vec2 = Vec2::ONE,
        tl rotation_degrees: f32 = 0.0,
        tl feather: f32 = 0.0,
        tl rounding: f32 = 0.0,
        plain vertices: Vec<panko::Vec2> = vec![
            Vec2::new(-0.5, -0.5),
            Vec2::new(0.5, -0.5),
            Vec2::new(0.5, 0.5),
            Vec2::new(-0.5, 0.5),
        ],
        plain invert: bool = false,
    }
}

impl VisualAlphaMask {
    pub fn new(shape: AlphaMaskShape, center: Vec2, size: Vec2) -> Self {
        Self {
            shape,
            center: TimelineValue::new_const(center),
            size: TimelineValue::new_const(size.max(Vec2::ZERO)),
            ..Self::default()
        }
    }
}

impl_visit_timelines!(VisualModifier, ids: [id], fields: [alpha_mask, effect]);
impl_visit_timelines!(
    VisualItem,
    fields: [playback_speed, transform, compositing, visibility, sample_method, modifiers, default_transform, content]
);
impl_visit_timelines!(AudioItem, fields: [playback_speed, source, modifiers]);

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

impl VisualModifier {
    pub fn new(effect: ModifierEffect) -> Self {
        Self {
            id: Uuid::new_v4(),
            enabled: true,
            alpha_mask: None,
            effect,
        }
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

snake_enum! {
    pub enum AudioRole {
        #[default]
        Primary,
        Background,
    }
}

snake_enum! {
    pub enum AudioSpeedMethod {
        Naive,
        #[default]
        PreservePitch,
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum AudioSource {
    #[default]
    Media,
    FoldedSequence(SequenceReference),
    Tts(Box<shrimply_tts::TtsSettings>),
    Generator(Box<AudioGenerator>),
    Keyboard(Box<Keyboard>),
    Ebi(Box<EbiItem>),
    Live(Box<LiveClip>),
}

default_struct! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct AudioItem {
        pub id: Uuid = Uuid::new_v4(),
        pub start: Time,
        pub end: Time,
        pub time_offset: Time,
        pub source_duration: Time,
        #[serde(deserialize_with = "deserialize_timeline_value")]
        pub playback_speed: PlaybackSpeed = default_playback_speed_timeline(),
        pub repeat_strategy: RepeatStrategy,
        pub speed_method: AudioSpeedMethod,
        pub role: AudioRole,
        pub enabled: bool = true,
        pub beat_detection: bool,
        pub group_id: Option<u64>,
        pub source: AudioSource,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub audio_generation: Option<Box<shrimply_video_generation::VideoGenerationSettings>>,
        pub track_id: u32,
        pub modifiers: Vec<AudioModifier>,
        pub transitions: AudioTransitions,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        pub markers: Vec<ClipMarker>,
        pub file: Asset,
    }
}

impl AudioItem {
    pub fn needs_project_mix(&self) -> bool {
        matches!(
            self.source,
            AudioSource::FoldedSequence(_) | AudioSource::Ebi(_) | AudioSource::Keyboard(_)
        )
    }
    pub fn project_text_path(&self) -> Option<&str> {
        match &self.source {
            AudioSource::Ebi(settings) => settings.project_file.as_deref(),
            _ => None,
        }
    }
    pub fn uses_file_asset(&self) -> bool {
        matches!(self.source, AudioSource::Media | AudioSource::Tts(_))
            || matches!(self.source, AudioSource::Ebi(_)) && self.project_text_path().is_none()
            || self.has_recorded_live_media()
    }

    pub fn audio_generation_item(start: Time, end: Time) -> Self {
        Self {
            audio_generation: Some(Box::default()),
            ..Self::builder(start, end).source(AudioSource::Media).build()
        }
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

    pub fn gains(&self) -> impl DoubleEndedIterator<Item = &GainModifier> {
        self.modifiers
            .iter()
            .filter_map(|modifier| match &modifier.effect {
                AudioModifierEffect::Gain(gain) if modifier.enabled => Some(gain),
                _ => None,
            })
    }

    /// The clip-level editing command targets the last enabled Gain in the stack.
    pub fn gain_mut_or_insert(&mut self) -> &mut GainModifier {
        let index = self
            .modifiers
            .iter()
            .rposition(|m| m.enabled && matches!(m.effect, AudioModifierEffect::Gain(_)))
            .unwrap_or_else(|| {
                self.modifiers
                    .push(AudioModifier::new(AudioModifierEffect::Gain(
                        Default::default(),
                    )));
                self.modifiers.len() - 1
            });
        let AudioModifierEffect::Gain(gain) = &mut self.modifiers[index].effect else {
            unreachable!()
        };
        gain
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
        id: Uuid, time_offset: Time, source_duration: Time,
        repeat_strategy: RepeatStrategy, speed_method: AudioSpeedMethod, role: AudioRole,
        group_id: Option<u64>, source: AudioSource, track_id: u32,
    );

    pub fn playback_speed(mut self, playback_speed: impl Into<PlaybackSpeed>) -> Self {
        self.item.playback_speed = playback_speed.into();
        self
    }

    pub fn gain_db(mut self, db: f32) -> Self {
        self.item.gain_mut_or_insert().decibels.base = TimelineBase::Const(db);
        self
    }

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

default_struct! {
    #[derive(Clone, Copy, Debug, Serialize, Deserialize)]
    pub struct VisualClipTransition {
        pub target_item_id: Uuid = Uuid::nil(),
        pub duration: Time,
        pub kind: VisualClipTransitionKind,
        pub interpolation: Interpolation = Interpolation::Linear,
        pub direction_degrees: f32,
        pub softness: f32 = 0.05,
        pub center: panko::Vec2 = Vec2::splat(0.5),
        pub iris_from_inside: bool = true,
        pub clockwise: bool = true,
        pub fade_color: Color<u8>,
        pub dissolve_grain_size: u32 = 4,
        pub zoom_start_scale: f32,
        pub fade_opacity: bool,
        pub strength: f32 = 0.5,
        #[serde(skip_serializing_if = "Option::is_none")]
        pub incoming: Option<ClipMotion>,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioClipTransition {
    pub target_item_id: Uuid,
    pub duration: Time,
    pub curve: AudioClipTransitionCurve,
}

snake_enum! {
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
        WhipPan,
        CrashZoom,
        Spin,
        BouncePush,
        Flip,
        Glitch,
    }
}

/// A cut shares one motion until its incoming side is customized.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ClipMotion {
    pub kind: VisualClipTransitionKind,
    pub interpolation: Interpolation,
    pub direction_degrees: f32,
    pub strength: f32,
}

impl VisualClipTransitionKind {
    pub fn is_motion(self) -> bool {
        use VisualClipTransitionKind::*;
        matches!(
            self,
            WhipPan | CrashZoom | Spin | BouncePush | Flip | Glitch
        )
    }
}

default_struct! {
    #[derive(Clone, Debug, Serialize, Deserialize)]
    pub struct VisualTransition {
        pub duration: Time,
        pub kind: VisualTransitionKind,
        pub interpolation: Interpolation = Interpolation::Linear,
        pub slide_rotation_degrees: f32,
        pub slide_distance: f32,
        pub write_ordering: WriteOrdering,
        pub drawing_stroke_overlap: f32,
        pub drawing_stroke_length_weight: f32,
        pub drawing_fill_mode: DrawingFillMode,
        pub morph_unit: MorphUnit,
        pub effect_amount: f32 = 1.0,
        pub effect_detail: f32 = 1.0,
        pub effect_angle_degrees: f32,
        pub effect_softness: f32,
        pub grid_shape: GridShape,
        pub grid_midpoint_radius: f32 = 0.5,
        #[serde(alias = "circle_direction_strength")]
        pub grid_direction_strength: f32 = 0.5,
        #[serde(alias = "circle_growth_feather")]
        pub grid_growth_feather: f32,
        pub iris_center: panko::Vec2 = Vec2::splat(0.5),
        pub effect_fade: bool = true,
        pub effect_evolve_seed: bool,
        pub effect_seed_frequency: u32 = 12,
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AudioTransition {
    pub duration: Time,
    pub kind: AudioTransitionKind,
    pub interpolation: Interpolation,
}

snake_enum! {
    #[derive(schemars::JsonSchema)]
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
        #[serde(alias = "circles")]
        Grid,
        Whip,
        Drop,
        Rise,
        Pop,
        ZoomBlur,
        TvPower,
        Flip,
        Glitch,
    }
}

snake_enum! {
    pub enum AudioTransitionKind {
        #[default]
        Fade,
    }
}

snake_enum! {
    pub enum WriteOrdering {
        #[default]
        Sequential,
        Simultaneous,
    }
}

snake_enum! {
    pub enum DrawingFillMode {
        #[default]
        FadeTogether,
        FadeSequentially,
        Direct,
    }
}

snake_enum! {
    pub enum MorphUnit {
        #[default]
        Letter,
        Word,
    }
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
        ) = visual_transition_effect_defaults(side, kind);
        self.grid_shape = defaults.grid_shape;
        self.grid_midpoint_radius = defaults.grid_midpoint_radius;
        self.grid_direction_strength = defaults.grid_direction_strength;
        self.grid_growth_feather = defaults.grid_growth_feather;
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

    pub fn motion(&self) -> ClipMotion {
        ClipMotion {
            kind: self.kind,
            interpolation: self.interpolation,
            direction_degrees: self.direction_degrees,
            strength: self.strength,
        }
    }

    pub fn set_kind(&mut self, kind: VisualClipTransitionKind) {
        let is_clock = kind == VisualClipTransitionKind::ClockWipe;
        *self = Self {
            target_item_id: self.target_item_id,
            duration: self.duration,
            kind,
            interpolation: visual_clip_transition_default_interpolation(kind),
            direction_degrees: match kind {
                VisualClipTransitionKind::ClockWipe => -90.0,
                VisualClipTransitionKind::Spin => 180.0,
                _ => 0.0,
            },
            incoming: self.incoming.filter(|_| kind.is_motion()),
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
        K::WhipPan => Interpolation::CubicInOut,
        K::BouncePush => Interpolation::BackOut,
        K::Iris | K::Slide | K::Push | K::Zoom | K::CrashZoom | K::Spin => Interpolation::SineInOut,
        K::Flip
        | K::Glitch
        | K::CrossFade
        | K::FadeThroughColor
        | K::Wipe
        | K::ClockWipe
        | K::Dissolve => Interpolation::Linear,
    }
}

pub fn visual_transition_effect_defaults(
    side: TransitionSide,
    kind: VisualTransitionKind,
) -> (f32, f32, f32, f32) {
    use VisualTransitionKind as K;
    let intro = side == TransitionSide::Intro;
    match kind {
        K::Coalesce => (1.0, 3.0, 0.0, 0.0),
        K::ContourCurrent => (1.0, 0.24, 0.0, 0.0),
        K::MorphologicalResolve => (1.0, 0.5, 0.0, 0.0),
        K::LivingFill => (0.16, 0.5, 12.0, 0.0),
        K::Wipe | K::Iris => (1.0, 0.05, 0.0, 0.0),
        K::ClockWipe => (1.0, 0.02, -90.0, 0.0),
        K::Whip => (1.0, 80.0, if intro { 180.0 } else { 0.0 }, 0.0),
        K::Drop => (1.0, 0.0, if intro { -90.0 } else { 90.0 }, 0.0),
        K::Rise => (0.12, 0.0, if intro { 90.0 } else { -90.0 }, 0.0),
        K::Pop => (0.0, 0.0, -12.0, 0.0),
        K::ZoomBlur => (1.75, 0.25, 0.0, 0.0),
        K::TvPower => (0.02, 0.0, 0.0, 0.0),
        K::Flip | K::Glitch => (0.5, 0.0, 0.0, 0.0),
        K::Zoom => (0.0, 1.0, 0.0, 0.0),
        K::Spin => (0.0, 1.0, 360.0, 0.0),
        K::Blur => (24.0, 1.0, 0.0, 0.0),
        K::Pixelate => (48.0, 1.0, 0.0, 0.0),
        K::Dissolve => (1.0, 4.0, 0.0, 0.0),
        K::TriangularFold => (0.85, 144.0, 25.0, 0.0),
        K::Origami => (0.95, 4.0, 25.0, 0.0),
        K::StreakWipe => (0.65, 12.0, 0.0, 2.0),
        K::Grid => (0.0, 96.0, 0.0, 0.0),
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
    let directional = |intro, outro| match side {
        TransitionSide::Intro => intro,
        TransitionSide::Outro => outro,
    };
    match kind {
        K::Fade | K::Write | K::Drawing | K::Dissolve | K::ClockWipe | K::TvPower | K::Glitch => {
            Interpolation::Linear
        }
        K::Pop => directional(Interpolation::ElasticOut, Interpolation::ElasticIn),
        K::Drop => directional(Interpolation::BounceOut, Interpolation::BounceIn),
        K::Whip | K::Rise | K::ZoomBlur | K::Flip => {
            directional(Interpolation::CubicOut, Interpolation::CubicIn)
        }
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
        | K::Grid
        | K::Diffusion
        | K::ReverseDiffusion => Interpolation::SineInOut,
        _ => directional(Interpolation::ExpoOut, Interpolation::ExpoIn),
    }
}

pub type Transform = Transform2D<TimelineValue<panko::Vec2>, TimelineValue<f32>>;

impl VideoItem {
    pub fn inochi(&self) -> Option<&shrimply_visual_modifiers::inochi::Inochi2DModifier> {
        match &self.modifiers.iter().find(|m| m.enabled)?.effect {
            ModifierEffect::Inochi2D(m) if m.file.is_some() => Some(m),
            _ => None,
        }
    }

    pub fn source_visual_kind(&self) -> shrimply_visual_modifiers::VisualKind {
        use shrimply_visual_modifiers::VisualKind as VK;
        match self.content {
            VideoItemContent::Svg
            | VideoItemContent::Asciinema(_)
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
        self.visit_modifier_stages(modifiers, |_, _, _| {})
    }

    pub fn visit_modifier_stages(
        &self,
        modifiers: &[VisualModifier],
        mut visit: impl FnMut(
            usize,
            shrimply_visual_modifiers::VisualKind,
            shrimply_visual_modifiers::VisualKind,
        ),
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
            VideoItemContent::Media => MS::Video,
            VideoItemContent::Image => MS::Image,
            VideoItemContent::Paint(_) => MS::Paint,
            VideoItemContent::Text(_) => MS::Text,
            VideoItemContent::Obj(_) => MS::Obj,
            _ => MS::Other,
        };
        use shrimply_visual_modifiers::{ModifierLifecycle, ModifierState};
        let mut lifecycle = ModifierLifecycle::new(ModifierState {
            source,
            kind: self.source_visual_kind(),
            pristine: true,
        });
        for (index, modifier) in modifiers.iter().enumerate().filter(|(_, m)| m.enabled) {
            let before = lifecycle.state().kind;
            lifecycle.apply(index, modifier.contract())?;
            visit(index, before, lifecycle.state().kind);
        }
        Ok(lifecycle.state())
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
            VideoItemContent::Background(_)
                | VideoItemContent::Browser { .. }
                | VideoItemContent::FoldedSequence(_)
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
