//! Native loading cards drawn into straight-alpha RGBA frames.

use crate::{
    draw::{self, FillRule, LoadingCircle},
    gpu::{canvas::Canvas, scene::Brush},
    with_save,
};
use ika_fonts::portable::system_outlines;
use panko::{Color, Vec2};
use std::time::Duration;

const FONT_SCALE: f32 = 0.06;
const MIN_FONT_SIZE: f32 = 18.0;
const MAX_FONT_SIZE: f32 = 72.0;
const CIRCLE_GAP_EM: f32 = 0.45;
const OUTLINE_BYTE_BUDGET: usize = 64 * 1024;
const TESSELLATION_WORK_BUDGET: usize = 128 * 1024;

pub fn render(
    size @ [width, height]: [u32; 2],
    text: &str,
    background: Color<u8>,
    foreground: Color<u8>,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("loading screen dimensions must be positive".into());
    }
    let canvas = Canvas::new(size);
    if !text.trim().is_empty() && foreground.a != 0 {
        let font_size = (width.min(height) as f32 * FONT_SCALE).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        let shaped = system_outlines(text, font_size, OUTLINE_BYTE_BUDGET)?;
        let [x0, y0, x1, y1] = shaped.bounds.map(|v| v as f32);
        let offset = Vec2::new(
            (width as f32 - x0 - x1) * 0.5,
            (height as f32 - y0 - y1) * 0.5,
        );
        let fg = Color::<f32>::from(foreground);
        with_save(&canvas, || {
            canvas.translate(offset);
            canvas.fill(&draw::outline(&shaped.outline), fg, FillRule::NonZero);
        });

        let circle_bottom = offset.y + y0 - font_size * CIRCLE_GAP_EM;
        let diameter = font_size.min(circle_bottom).min(width as f32);
        let cx = width as f32 * 0.5;
        let bounds = draw::rect([
            cx - diameter * 0.5,
            circle_bottom - diameter,
            cx + diameter * 0.5,
            circle_bottom,
        ]);
        // Cached loading cards use the first phase of the animation.
        if let Some(circle) = LoadingCircle::sample(bounds, Duration::ZERO) {
            let mut work = TESSELLATION_WORK_BUDGET;
            let [track, sweep] = circle.meshes(&mut work)?;
            canvas.mesh(
                track,
                Brush::solid(fg.alpha_multiply(LoadingCircle::TRACK_OPACITY)),
                None,
            );
            canvas.mesh(sweep, Brush::solid(fg), None);
        }
    }
    canvas.read_straight_rgba(Color::from(background))
}
