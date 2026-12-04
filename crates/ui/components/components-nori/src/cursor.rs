use ika::gpu::canvas::{Bitmap, Canvas, ImageSampling};

use crate::{
    Vec2,
    canvas::{Color, Rect, Stroke, TimelinePainter, ika_rect, vec2},
};

pub struct SoftwareCursor {
    image: Bitmap,
    hot_spot: Vec2,
    size: Vec2,
}

impl SoftwareCursor {
    pub fn new(image: Bitmap, hot_spot: Vec2, size: Vec2) -> Self {
        Self {
            image,
            hot_spot,
            size,
        }
    }

    pub fn from_rgba_premultiplied(
        pixels: &[u8],
        width: u32,
        height: u32,
        hot_spot: Vec2,
        size: Vec2,
    ) -> Option<Self> {
        let mut rgba = pixels.to_vec();
        for pixel in rgba.as_chunks_mut::<4>().0 {
            *pixel = Color::from(*pixel).unpremultiply().to_array();
        }
        let image = Bitmap::new([width, height], rgba).ok()?;
        Some(Self::new(image, hot_spot, size))
    }

    pub fn draw(&self, canvas: &Canvas, position: Vec2) {
        let top_left = position.round() - self.hot_spot;
        canvas.image_sampled(
            ika_rect(Rect::from_min_size(top_left, self.size)),
            &self.image,
            1.0,
            ImageSampling::Bicubic,
        );
    }
}

pub struct PlayheadStyle {
    pub ruler_height: f64,
    pub frame_y: Option<f64>,
    pub handle_width: f64,
    pub handle_height: f64,
    pub handle_top: f64,
    pub triangle_height: f64,
}

pub fn draw_playhead(
    painter: &TimelinePainter,
    playhead_x: f64,
    frame_width: f64,
    height: f64,
    color: Color,
    style: PlayheadStyle,
) {
    if height <= 0.0 {
        return;
    }

    let frame_width = frame_width.max(1.0);
    let frame_y = style.frame_y.unwrap_or(style.ruler_height - 5.0);
    let handle_left = playhead_x - style.handle_width / 2.0;
    let handle_bottom = style.handle_top + style.handle_height;
    let triangle_tip_y = handle_bottom + style.triangle_height;

    painter.rect_filled(
        rect(
            handle_left,
            style.handle_top,
            style.handle_width,
            style.handle_height,
        ),
        1,
        color,
    );
    painter.convex_polygon(
        &[
            vec2(handle_left as f32, handle_bottom as f32),
            vec2(
                (handle_left + style.handle_width) as f32,
                handle_bottom as f32,
            ),
            vec2(playhead_x as f32, triangle_tip_y as f32),
        ],
        color,
        Stroke::none(),
    );
    painter.rect_filled(rect(playhead_x, frame_y, frame_width, 4.0), 0, color);
    painter.rect_filled(
        rect(
            playhead_x - 1.0,
            triangle_tip_y,
            2.0,
            height - triangle_tip_y,
        ),
        0,
        color,
    );
}

fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
    Rect::from_min_size(
        vec2(x as f32, y as f32),
        vec2(width.max(0.0) as f32, height.max(0.0) as f32),
    )
}
