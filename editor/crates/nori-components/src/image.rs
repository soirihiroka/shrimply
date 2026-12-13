//! Non-interactive visual children. Foreground is inherited from the parent.
use crate::{
    Component, Frame, Theme,
    canvas::{Color, Rect, Vec2, ika_rect},
};
use ika::gpu::{scene::ImageSampling, wgpu::TextureView};

#[derive(Clone, Copy)]
#[must_use]
pub struct Icon<'a> {
    name: &'a str,
    size: f32,
    color: Option<Color>,
    tile: Option<Color<u8>>,
    circle: Option<Color>,
}

impl<'a> Icon<'a> {
    pub const SIZE: f32 = 16.;
    pub fn new(name: &'a str) -> Self {
        Self {
            name,
            size: Self::SIZE,
            color: None,
            tile: None,
            circle: None,
        }
    }
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
    /// Center the glyph on a circular background filling its allocated slot.
    pub fn circle(mut self, background: Color) -> Self {
        self.circle = Some(background);
        self
    }
    /// AppKit-style continuous tile. Metrics scale from the 20pt sidebar icon.
    pub fn tile(mut self, base: Color<u8>) -> Self {
        self.tile = Some(base);
        self.color = Some(Color::WHITE);
        self.size = 20.;
        self
    }

    pub fn paint(
        self,
        painter: &crate::canvas::TimelinePainter<'_>,
        bounds: Rect,
        foreground: Color,
    ) {
        let side = self.size.min(bounds.size().min_element());
        if side <= 0. {
            return;
        }
        if let Some(background) = self.circle {
            painter.circle_filled(
                bounds.center(),
                bounds.size().min_element() * 0.5,
                background,
            );
        }
        let mut rect = Rect::from_center_size(bounds.center(), Vec2::splat(side));
        if let Some(base) = self.tile {
            let scale = side / 20.;
            let radius = 5. * scale;
            let corners = crate::canvas::corners(radius, side, true);
            let canvas = painter.canvas();
            let [h, s, v, _] = base.to_hsva();
            let color =
                Color::<f32>::from(Color::from_hsv(h, (s + 0.12).min(1.), (v + 0.09).min(1.)));
            canvas.offset_shadow(
                ika_rect(rect),
                radius,
                Vec2::Y * scale,
                0.,
                3. * scale,
                Color::<f32>::BLACK.alpha_multiply(0.28),
            );
            painter.linear_gradient(
                rect,
                true,
                corners,
                [
                    (0., color.lerp(Color::WHITE, 0.12)),
                    (1., color.lerp(Color::BLACK, 0.16)),
                ],
            );
            canvas.border(
                ika_rect(rect),
                corners,
                0.5 * scale,
                Color::<f32>::WHITE.alpha_multiply(0.18),
            );
            rect = rect.outset(Vec2::splat(-3. * scale));
        }
        crate::icon(painter, self.name, rect, self.color.unwrap_or(foreground));
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

impl<A, T: Theme> Component<A, T> for Icon<'_> {
    fn paint_bounds(&self, bounds: Rect) -> Option<Rect> {
        self.tile.is_none().then_some(bounds)
    }

    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        self.paint(&frame.painter, bounds, frame.foreground());
    }
}

/// Display an existing GPU texture with its aspect ratio preserved.
#[must_use]
pub struct Image<'a, I = TextureView>(pub &'a I);

trait ImageSource {
    fn dimensions(&self) -> [u32; 2];
    fn paint(&self, canvas: &ika::gpu::canvas::Canvas, rect: ika::draw::Rect);
}

impl ImageSource for ika::gpu::canvas::Bitmap {
    fn dimensions(&self) -> [u32; 2] {
        self.size()
    }
    fn paint(&self, canvas: &ika::gpu::canvas::Canvas, rect: ika::draw::Rect) {
        canvas.image(rect, self, 1.);
    }
}

impl ImageSource for TextureView {
    fn dimensions(&self) -> [u32; 2] {
        let texture = self.texture();
        [texture.width(), texture.height()]
    }
    fn paint(&self, canvas: &ika::gpu::canvas::Canvas, rect: ika::draw::Rect) {
        canvas.image_view(rect, self, 1., ImageSampling::Linear);
    }
}

impl<A, T, I: ImageSource> Component<A, T> for Image<'_, I> {
    fn paint_bounds(&self, bounds: Rect) -> Option<Rect> {
        Some(bounds)
    }

    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let size = Vec2::from_array(self.0.dimensions().map(|n| n as f32));
        let scale = (bounds.size() / size).min_element();
        if scale > 0. {
            let rect = Rect::from_center_size(bounds.center(), size * scale);
            self.0.paint(frame.painter.canvas(), ika_rect(rect));
        }
    }
}
