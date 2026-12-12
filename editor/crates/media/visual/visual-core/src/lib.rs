#![recursion_limit = "256"]

pub mod alpha_mask;
pub mod background;
pub mod blender;
pub mod camera_reconstruction;
pub mod clip_transition;
pub mod ebi;
pub mod gaussian;
pub mod generated;
pub mod layered_image;
pub mod modifier_cache;
pub mod modifier_input;
pub mod modifiers;
pub mod motion_blur;
pub mod obj;
pub mod paint;
pub mod raster_modifiers;
pub mod raster_morph;
pub mod sam2;
pub mod sequence;
pub mod shape;
pub mod stabilization;
pub mod svg;
pub mod text;
pub mod text_layout;
pub mod transition;
pub mod transparent_fill;
mod vector_effects;
pub mod vector_modifiers;
pub mod vector_morph;
pub mod vectorize;
mod workers;

pub use workers::shutdown_visual_workers;
