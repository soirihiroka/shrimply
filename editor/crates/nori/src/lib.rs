//! Shared editor controls and their interaction state.

#[cfg(feature = "widgets")]
pub mod adaptive;
#[cfg(feature = "widgets")]
pub mod animation;
#[cfg(feature = "widgets")]
pub mod button;
#[cfg(feature = "widgets")]
pub mod input;
#[cfg(feature = "widgets")]
mod math;
#[cfg(feature = "widgets")]
pub mod navigation;
pub mod overlay;
#[cfg(feature = "widgets")]
pub mod scrollbar;
#[cfg(feature = "widgets")]
pub mod slider;
#[cfg(feature = "surface")]
pub mod surface;

#[cfg(feature = "widgets")]
use panko::Color;
#[cfg(feature = "widgets")]
use panko_geometry::{Rect, Vec2};

#[cfg(feature = "widgets")]
fn rounded_rect(
    bounds: Rect,
    radius: f32,
    color: Color,
    stroke: Option<f32>,
) -> ika::draw::RoundedRect {
    ika::draw::RoundedRect {
        bounds: ika::draw::rect([bounds.left(), bounds.top(), bounds.right(), bounds.bottom()]),
        radius,
        color,
        stroke,
    }
}

const IDLE_THICKNESS: f32 = 3.0;
const IDLE_MARGIN: f32 = 4.0;
const END_MARGIN: f32 = 9.0;
const MIN_THUMB: f64 = 40.0;

fn thumb(track: f64, viewport: f64, range: f64, value: f64, minimum: f64) -> (f64, f64) {
    let length = (track * viewport / (viewport + range).max(viewport))
        .max(minimum)
        .min(track);
    let travel = track - length;
    let offset = if range > 0. && travel > f64::EPSILON {
        travel * (value / range).clamp(0., 1.)
    } else {
        0.
    };
    (offset, length)
}

#[cfg(feature = "widgets")]
pub mod split;

#[cfg(feature = "widgets")]
pub mod virtual_list;
