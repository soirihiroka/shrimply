pub mod about;
pub mod color;
#[cfg(feature = "copilot")]
pub mod copilot;
pub mod layered;
pub mod layout;
pub mod math;
pub mod number;
pub mod performance;
pub mod presentation;
pub mod project_settings;
pub mod selector;

use ika::gpu::canvas::Canvas;
pub use nori::{input, virtual_list::VirtualList};
pub use nori_ui::scroll_effect::{
    Edge, EdgeOverscroll, OVERSHOOT_MAX_DISTANCE, OVERSHOOT_VISIBLE_DISTANCE, draw_overshoot,
    overshoot_distance,
};
pub use panko::Color;
pub use panko_geometry::{Rect, Vec2};

pub mod audio_meter;
pub mod color_picker;
pub use nori_ui::canvas;
pub mod cursor;
pub mod font_grid;
pub mod live_performance;
pub use nori_ui::spinner;
pub mod tree;

pub fn draw_scrollbar(canvas: &Canvas, scrollbar: nori::scrollbar::Scrollbar) {
    nori::scrollbar::draw(scrollbar, |shape| canvas.rounded_rect(shape));
}

pub mod theme;
