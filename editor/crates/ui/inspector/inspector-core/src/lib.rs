pub mod alpha_mask;
mod audio_cache;
pub mod audio_generator;
mod audio_modifiers;
pub mod background;
pub mod camera_source;
pub mod caption;
pub mod comment;
pub mod document;
#[path = "video/ebi_parameters.rs"]
pub mod ebi_parameters;
mod edit_transaction;
pub mod expression_editor;
pub mod font_cache;
pub mod font_selector;
pub mod gaussian_3d;
pub mod generated;
pub mod info;
pub mod item;
pub mod keyframe_graph;
pub mod keyframe_model;
mod layered;
pub mod list;
pub mod live;
#[path = "video/manim_parameters.rs"]
pub mod manim_parameters;
mod model;
pub mod model_catalog;
pub mod paint;
pub(crate) mod present;
pub mod preview;
pub mod project;
mod refresh;
pub mod scene_3d;
mod section;
pub mod selector;
mod target;
mod timeline;
pub mod timeline_color;
pub mod timeline_text;
pub mod timeline_value;
pub mod track;
pub mod transform;
pub mod transition;
pub mod tts;
pub mod ui;
mod value;
pub use edit_transaction::{InspectorEditTransaction, InspectorGraphEdit, same_graph_control};
pub mod video;
#[cfg(not(target_arch = "wasm32"))]
pub mod video_generation;
pub mod visual_modifiers;

pub use alpha_mask::AlphaMaskPresentation;
pub use audio_cache::{
    AudioCachePreset, CacheStatusPoll, CacheStatusTracker, audio_cache_preset,
};
#[cfg(not(target_arch = "wasm32"))]
pub use audio_modifiers::voice_change_model_catalog;
pub use audio_modifiers::{
    audio_modifier_catalog, audio_modifier_section, audio_title, default_audio_modifier_effect,
    same_audio_modifier_effect,
};
pub use camera_source::CameraSourcePresentation;
pub use document::BasicInspectorAction;
pub use info::InspectorMedia;
pub use keyframe_graph::{GraphPoint, GraphSegment, InspectorGraphKind, ScalarGraph};
pub use layered::LayeredState;
pub use model::{
    AudioCacheStatus, AudioModifierChoice, AudioModifierKeyframeMove, CacheControlPresentation,
    CacheStatus, CameraAnalysis, InspectorAnalysisBackend, InspectorCapabilities, InspectorCommit,
    InspectorController, InspectorDetail, InspectorExpressionOutput, InspectorRuntime,
    VisualCacheBake, VisualCacheStatus, cache_control_presentation,
};
pub use ui::{
    CategoryIcon, HeaderCommand, InspectorCategory, InspectorDocument, InspectorItem,
    InspectorListItem, MediaBinSelection, control, media_bin_matches, property_navigation,
    property_section,
};
pub use project::{MediaFileProperties, MediaSyncAction, ProjectPresentation};
pub use section::{
    ActionButtonStyle, AnalysisControlPresentation, AnalysisTooltip, ControlKind, InspectorControl,
    InspectorControlAction, InspectorSection, KeyframeCommits, NumberConstraint, NumberMapping,
    NumberSpec, ProgressButtonPresentation, ScalarStorage, TextKeyframeCommits,
};
pub use target::InspectorTarget;
pub use track::TrackPresentation;
pub use transition::{TransitionPresentation, TransitionType};
pub use video::{VideoCard, VideoPresentation, VideoReset};
pub use visual_modifiers::{
    VisualModifierAlphaMaskPresentation, VisualModifierChoice, VisualModifierPresentation,
    default_visual_modifier_effect, visual_modifier_catalog, visual_modifier_presentations,
};

pub mod voice_models;

#[cfg(not(target_arch = "wasm32"))]
mod trust;
#[cfg(not(target_arch = "wasm32"))]
pub use audio_cache::{audio_cache_presentation, audio_cache_status};
#[cfg(not(target_arch = "wasm32"))]
pub use model::TransparentFillAnalysis;
#[cfg(not(target_arch = "wasm32"))]
pub use project::MediaFileSync;
#[cfg(not(target_arch = "wasm32"))]
pub use visual_modifiers::{sam2_analysis_control, visual_cache_status};
