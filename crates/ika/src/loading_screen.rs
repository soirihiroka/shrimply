//! Native loading cards drawn into straight-alpha RGBA frames.

use crate::{
    draw::{self, FillRule, LoadingCircle},
    gpu::{
        scene::{Brush, Geometry, headless_renderer},
        wgpu,
    },
};
use ika_fonts::portable::system_outlines;
use panko::Color;
use panko::{Affine2, Vec2};
use std::{sync::Arc, time::Duration};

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
    let mut commands = Vec::new();
    if !text.trim().is_empty() && foreground.a != 0 {
        let font_size = (width.min(height) as f32 * FONT_SCALE).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        let shaped = system_outlines(text, font_size, OUTLINE_BYTE_BUDGET)?;
        let bounds = shaped.bounds.map(|value| value as f32);
        let [x0, y0, x1, y1] = bounds;
        let offset = Vec2::new(
            (width as f32 - x0 - x1) * 0.5,
            (height as f32 - y0 - y1) * 0.5,
        );
        let path = draw::outline(&shaped.outline);
        let mut work = TESSELLATION_WORK_BUDGET;
        let mesh = draw::tessellate(&path, None, FillRule::NonZero, 0.25, &mut work)?;
        let [r, g, b, a] = foreground.to_srgba();
        let geometry = |mesh, bounds, transform, opacity| Geometry {
            mesh,
            depth: None,
            normal: None,
            transform,
            clips: Arc::default(),
            brush: Brush {
                stops: vec![[r, g, b, a, 0.]],
                axis: [0.; 3],
            },
            opacity,
            bounds,
        };
        commands.push(geometry(
            mesh,
            draw::rect(bounds),
            Affine2::from_translation(offset),
            1.,
        ));

        let circle_bottom = offset.y + y0 - font_size * CIRCLE_GAP_EM;
        let diameter = font_size.min(circle_bottom).min(width as f32);
        let center_x = width as f32 * 0.5;
        let circle_bounds = draw::rect([
            center_x - diameter * 0.5,
            circle_bottom - diameter,
            center_x + diameter * 0.5,
            circle_bottom,
        ]);
        // Cached loading cards use the first phase of the animation.
        if let Some(circle) = LoadingCircle::sample(circle_bounds, Duration::ZERO) {
            let [track, sweep] = circle.meshes(&mut work)?;
            let bounds = circle.bounds();
            commands.push(geometry(
                track,
                bounds,
                Affine2::IDENTITY,
                LoadingCircle::TRACK_OPACITY,
            ));
            commands.push(geometry(sweep, bounds, Affine2::IDENTITY, 1.));
        }
    }

    let [r, g, b, a] = Color::<f32>::from(background)
        .premultiply()
        .to_array()
        .map(f64::from);
    let mut gpu = headless_renderer()?;
    let (readback, submission) = gpu.copy_frame(size, &commands, wgpu::Color { r, g, b, a })?;
    readback.wait(gpu.device(), submission)?;
    drop(gpu);
    readback.into_straight_pixels()
}
