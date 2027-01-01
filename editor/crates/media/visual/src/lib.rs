#![recursion_limit = "256"]

macro_rules! native_mods {
    ($($vis:vis mod $name:ident;)*) => {
        $(#[cfg(not(target_arch = "wasm32"))] $vis mod $name;)*
    };
}

pub mod alpha_mask;
pub mod asciinema;
pub mod background;
pub mod blur;
pub mod clip_transition;
pub mod color_effects;
pub mod generated;
#[cfg(target_arch = "wasm32")]
pub mod imported_masks;
pub mod masks;
pub mod modifiers;
pub mod motion_blur;
pub mod paint;
pub mod raster_modifiers;
pub mod sequence;
pub mod shape;
pub mod text;
pub mod text_layout;
pub mod transition;
mod vector_effects;
pub mod vector_modifiers;
pub mod vector_morph;

#[cfg(target_arch = "wasm32")]
#[path = "ebi/browser.rs"]
pub mod ebi;

native_mods! {
    pub mod blender;
    pub mod web;
    pub mod camera_reconstruction;
    pub mod ebi;
    pub mod inochi;
    pub mod gaussian;
    pub mod layered_image;
    pub mod modifier_cache;
    pub mod modifier_input;
    pub mod obj;
    pub mod raster_morph;
    pub mod sam2;
    pub mod stabilization;
    pub mod svg;
    pub mod transparent_fill;
    pub mod vectorize;
    mod workers;
}

#[cfg(not(target_arch = "wasm32"))]
pub use workers::shutdown_visual_workers;
