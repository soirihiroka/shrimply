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
            use ika::gpu::scene::Brush;
            let scale = side / 20.;
            let radius = 5. * scale;
            let corners = ika::draw::Corners::smooth(radius, side);
            let canvas = painter.canvas();
            let [h, s, v, _] = base.to_hsva();
            let color =
                Color::<f32>::from(Color::from_hsv(h, (s + 0.12).min(1.), (v + 0.09).min(1.)));
            let top = color.lerp(Color::WHITE, 0.12);
            let bottom = color.lerp(Color::BLACK, 0.16);
            let axis = Brush::linear_axis(
                rect.min,
                rect.min + Vec2::Y * side,
                panko::Affine2::IDENTITY,
            );
            let gradient = Brush::linear(
                vec![
                    [top.r, top.g, top.b, 1., 0.],
                    [bottom.r, bottom.g, bottom.b, 1., 1.],
                ],
                axis,
                Default::default(),
            );
            canvas.offset_shadow(
                ika_rect(rect),
                radius,
                Vec2::Y * scale,
                0.,
                3. * scale,
                Color::<f32>::BLACK.alpha_multiply(0.28),
            );
            canvas.rect_brush(ika_rect(rect), corners, gradient);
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

fn contain(bounds: Rect, size: [u32; 2]) -> Option<Rect> {
    let size = Vec2::from_array(size.map(|n| n as f32));
    let scale = (bounds.size() / size).min_element();
    (scale > 0.).then(|| Rect::from_center_size(bounds.center(), size * scale))
}

impl<A, T> Component<A, T> for Image<'_, ika::gpu::canvas::Bitmap> {
    fn paint_bounds(&self, bounds: Rect) -> Option<Rect> {
        Some(bounds)
    }

    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        if let Some(rect) = contain(bounds, self.0.size()) {
            frame.painter.canvas().image(ika_rect(rect), self.0, 1.);
        }
    }
}
impl<A, T> Component<A, T> for Image<'_> {
    fn paint_bounds(&self, bounds: Rect) -> Option<Rect> {
        Some(bounds)
    }

    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let texture = self.0.texture();
        if let Some(rect) = contain(bounds, [texture.width(), texture.height()]) {
            frame
                .painter
                .canvas()
                .image_view(ika_rect(rect), self.0, 1., ImageSampling::Linear);
        }
    }
}
