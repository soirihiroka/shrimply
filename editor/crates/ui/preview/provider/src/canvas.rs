use ika::{
    draw::{self, Corners},
    gpu::scene::Material,
};

use crate::{Color, PreviewCanvas, Rect};

#[derive(Clone, Copy, PartialEq)]
pub struct Appearance {
    pub content_rect: Rect,
    pub clip_rect: Rect,
    pub background: Color,
    pub shadow_size: u32,
    pub pixel_scale: f32,
}

pub fn draw_background(canvas: &PreviewCanvas, appearance: Appearance) {
    let scale = appearance.pixel_scale;
    let [width, height] = canvas.size().map(|pixels| pixels as f32 / scale);
    let rect = Rect::from_min_max(
        appearance.content_rect.min.max(appearance.clip_rect.min),
        appearance.content_rect.max.min(appearance.clip_rect.max),
    );
    canvas.material(
        draw::rect([0.0, 0.0, width, height]),
        Corners::Round(0.0),
        Material {
            wgsl: include_str!("../shaders/canvas.wgsl"),
            inputs: [
                [rect.min.x, rect.min.y, rect.width(), rect.height()],
                appearance.background.to_array(),
                [appearance.shadow_size as f32, scale, 0.0, 0.0],
                [0.0; 4],
            ],
            backdrop: None,
        },
    );
}
