//! Adwaita and Shrimply icons for rendering and platform adapters.

pub use ika_icons::{
    ALL, ALL_PNG, VectorIcon, VectorPath, png, svg, tinted_svg, vector, vector_json,
};

#[cfg(feature = "icon-draw")]
mod vector_draw;
#[cfg(feature = "icon-draw")]
pub use vector_draw::{IconDraw, draw, draw_commands};
