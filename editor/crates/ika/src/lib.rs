//! Shared rendering for Shrimply and Ebi.

#[cfg(feature = "draw")]
pub use ika_2d as draw;
#[cfg(feature = "compositing")]
pub use ika_compositing as compositing;
#[cfg(feature = "fonts")]
pub use ika_fonts as fonts;
#[cfg(feature = "image")]
pub use ika_image as image;
#[cfg(feature = "layout")]
pub use ika_layout as layout;
#[cfg(feature = "gpu")]
pub use ika_wgpu as gpu;

#[cfg(all(feature = "loading", not(target_arch = "wasm32")))]
pub mod loading_screen;
#[cfg(feature = "animation")]
pub use ika_animation as animation;
#[cfg(feature = "icons")]
pub mod icons;

#[cfg(feature = "overlay")]
pub mod overlay;

#[cfg(feature = "portable-text")]
pub mod portable_text;

#[cfg(all(feature = "media", not(target_arch = "wasm32")))]
pub mod media;

#[cfg(feature = "svg")]
pub mod svg;

#[cfg(feature = "svg-paint")]
pub mod svg_brush;

#[cfg(feature = "video")]
pub use ika_video as video;
