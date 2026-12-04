//! Map Ebi overflow settings to shared scrollbar geometry.

use crate::Overflow;

pub use nori::overlay::{
    CSS_PIXEL_PT, GUTTER, OUTLINE, OUTLINE_ALPHA, Scrollbar, THICKNESS, THUMB_ALPHA,
};

pub fn bars(
    viewport: [f64; 4],
    range: [f64; 2],
    offset: [f64; 2],
    overflow: [Overflow; 2],
) -> Vec<Scrollbar> {
    let shown = std::array::from_fn(|axis| {
        overflow[axis] == Overflow::Scroll || overflow[axis] == Overflow::Auto && range[axis] > 0.
    });
    nori::overlay::bars(viewport, range, offset, shown)
}
