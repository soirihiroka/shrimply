//! Map Ebi overflow settings to shared scrollbar geometry.

use crate::Overflow;
use std::time::Duration;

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

/// Scroll in the direction of the pointer outside the text viewport. Cap elapsed
/// time so a stalled frame cannot fling the selection across the document.
pub fn selection_drag_delta(point: [f32; 2], viewport: [f32; 4], elapsed: Duration) -> [f32; 2] {
    const MAX_OVERSHOOT: f32 = 120.0;
    const SPEED_PER_PIXEL: f32 = 12.0;
    let step = elapsed.min(Duration::from_millis(50)).as_secs_f32() * SPEED_PER_PIXEL;
    [0, 1].map(|axis| {
        let outside = point[axis] - point[axis].clamp(viewport[axis], viewport[axis + 2]);
        outside.clamp(-MAX_OVERSHOOT, MAX_OVERSHOOT) * step
    })
}
