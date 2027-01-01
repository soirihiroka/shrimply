mod alpha_mask;
mod audio_cache;
mod audio_modifiers;
mod background;
mod camera_source;
mod caption;
mod comment;
pub mod document;
#[path = "video/ebi_parameters.rs"]
mod ebi_parameters;
mod edit_transaction;
pub mod expression_editor;
pub mod font_cache;
pub mod font_selector;
mod gaussian_3d;
mod generated;
pub mod info;
pub mod item;
pub mod keyframe_graph;
pub mod keyframe_model;
mod layered;
pub mod list;
mod live;
#[path = "video/manim_parameters.rs"]
mod manim_parameters;
mod model;
mod model_catalog;
mod paint;
pub(crate) mod present;
pub mod preview;
pub mod project;
mod refresh;
mod scene_3d;
mod section;
mod selector;
mod signals;
mod target;
mod timeline;
mod track;
mod transform;
mod transition;
#[cfg(not(target_arch = "wasm32"))]
mod trust;
pub mod tts;
mod ui;
pub mod video;
#[cfg(not(target_arch = "wasm32"))]
mod video_generation;
mod visual_modifiers;
mod voice_models;

pub use document::BasicInspectorAction;
pub use edit_transaction::{InspectorEditTransaction, InspectorGraphEdit, same_graph_control};
pub use info::InspectorMedia;
pub use keyframe_graph::{InspectorGraphKind, ScalarGraph};
pub use layered::LayeredState;
pub use manim_parameters::{ManimParametersReset, ManimReset};
#[cfg(not(target_arch = "wasm32"))]
pub use model::TransparentFillAnalysis;
pub use model::{
    CameraAnalysis, InspectorAnalysisBackend, InspectorCommit, InspectorController,
    InspectorDetail, InspectorExpressionOutput, InspectorRuntime, ParametricEqBandEdit,
    VisualCacheBake,
};
#[cfg(not(target_arch = "wasm32"))]
pub use project::MediaFileSync;
pub use project::MediaSyncAction;
pub use section::{
    ActionButtonStyle, AnalysisControlPresentation, AnalysisTooltip, ControlKind, ControlTree,
    InspectorControl, InspectorControlAction, InspectorSection, KeyframeCommits, NumberConstraint,
    NumberMapping, NumberSpec, ProgressButtonPresentation, ScalarStorage,
};
pub use target::InspectorTarget;
pub use ui::{
    CategoryIcon, HeaderCommand, InspectorCategory, InspectorDocument, InspectorItem,
    InspectorListItem, MediaBinSelection, control, media_bin_matches, property_navigation,
    property_section, saved_project_properties,
};
pub use video::VideoReset;
