use std::time::Duration;

use ika::{
    draw::Corners,
    gpu::{canvas::Canvas, scene::Material},
};
pub use nori::input;
pub use panko::Color;
pub use panko_geometry::{Rect, Vec2};

pub mod audio_meter;
pub mod color_picker;
pub use nori_ui::canvas;
pub mod cursor;
pub mod font_grid;
pub use nori_ui::spinner;
pub mod tree;

pub const OVERSHOOT_MAX_DISTANCE: f64 = 100.0;
pub const OVERSHOOT_FRICTION: f64 = 20.0;
pub const OVERSHOOT_VISIBLE_DISTANCE: f64 = 0.1;

const OVERSHOOT_SMALL_LENGTH: f64 = 0.03;
const OVERSHOOT_BIG_LENGTH: f64 = 0.50;
const OVERSHOOT_SMALL_ALPHA: f32 = 0.12;
const OVERSHOOT_BIG_ALPHA: f32 = 0.05;
#[derive(Clone, Copy)]
pub enum Edge {
    Left,
    Right,
}

pub fn overshoot_distance(distance: f64, elapsed: Duration) -> f64 {
    let t = elapsed.as_secs_f64();
    let half_friction = OVERSHOOT_FRICTION / 2.0;
    distance * (-half_friction * t).exp() * (1.0 + half_friction * t)
}

pub fn draw_scrollbar(canvas: &Canvas, scrollbar: nori::scrollbar::Scrollbar) {
    nori::scrollbar::draw(scrollbar, |shape| canvas.rounded_rect(shape));
}

pub fn draw_overshoot(canvas: &Canvas, viewport: Rect, edge: Edge, distance: f64, color: Color) {
    if viewport.width() <= 0.0 || viewport.height() <= 0.0 || distance <= 0.0 {
        return;
    }
    let distance = distance
        .min(OVERSHOOT_MAX_DISTANCE)
        .min(f64::from(viewport.width()));
    for (length, alpha, solid) in [
        (OVERSHOOT_BIG_LENGTH, OVERSHOOT_BIG_ALPHA, 0.0),
        (OVERSHOOT_SMALL_LENGTH, OVERSHOOT_SMALL_ALPHA, 0.85),
    ] {
        let width = (distance * length) as f32;
        let (x, center_x) = match edge {
            Edge::Left => (viewport.left(), viewport.left()),
            Edge::Right => (viewport.right() - width, viewport.right()),
        };
        let rect = Rect::from_xywh(x, viewport.top(), width, viewport.height());
        canvas.material(
            canvas::ika_rect(rect),
            Corners::Round(0.0),
            Material {
                wgsl: include_str!("overshoot.wgsl"),
                inputs: [
                    [
                        center_x,
                        viewport.center().y,
                        width,
                        viewport.height() * 0.5,
                    ],
                    color.alpha_multiply(alpha).to_array(),
                    [solid, 0.0, 0.0, 0.0],
                    [0.0; 4],
                ],
                backdrop: None,
            },
        );
    }
}

pub mod theme;
