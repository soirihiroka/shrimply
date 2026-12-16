//! Shared editor controls and their interaction state.

#[cfg(feature = "surface")]
pub mod adaptive;
#[cfg(feature = "surface")]
pub mod animation;
#[cfg(feature = "surface")]
pub mod button;
#[cfg(feature = "canvas")]
pub mod canvas;
#[cfg(any(feature = "surface", feature = "canvas"))]
pub use nori_input as input;
#[cfg(feature = "surface")]
mod math;
#[cfg(feature = "surface")]
pub mod navigation;
pub mod overlay;
#[cfg(feature = "surface")]
pub mod scrollbar;
#[cfg(feature = "surface")]
pub mod slider;
#[cfg(feature = "surface")]
pub mod surface;

#[cfg(feature = "surface")]
use panko::Color;
#[cfg(feature = "surface")]
use panko_geometry::{Rect, Vec2};

fn thumb(
    track: f64,
    viewport: f64,
    range: f64,
    value: f64,
    minimum: f64,
    maximum_fraction: f64,
) -> (f64, f64) {
    let length = (track * viewport / (viewport + range).max(viewport))
        .max(minimum)
        .min(track * maximum_fraction);
    let travel = track - length;
    let offset = if range > 0. && travel > f64::EPSILON {
        travel * (value / range).clamp(0., 1.)
    } else {
        0.
    };
    (offset, length)
}

#[cfg(feature = "surface")]
pub mod split;

#[cfg(feature = "surface")]
pub mod virtual_list;
