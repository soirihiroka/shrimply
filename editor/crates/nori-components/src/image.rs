//! Non-interactive visual children. Foreground is inherited from the parent.
use crate::{
    Component, Frame, Theme,
    canvas::{Color, Painter, Rect, Stroke, Vec2, corners, ika_rect, vec2},
    math::square_at,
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

    crate::setters!(size: f32);
    crate::setters!(some
        /// Center the glyph on a circular background filling its allocated slot.
        circle: Color,
        color: Color
    );

    /// AppKit-style continuous tile. Metrics scale from the 20pt sidebar icon.
    pub fn tile(mut self, base: Color<u8>) -> Self {
        self.tile = Some(base);
        self.color = Some(Color::WHITE);
        self.size = 20.;
        self
    }

    pub fn paint(self, painter: &Painter<'_>, bounds: Rect, foreground: Color) {
        let side = self.size.min(bounds.size().min_element());
        if side <= 0. {
            return;
        }
        if let Some(bg) = self.circle {
            painter.circle_filled(bounds.center(), bounds.size().min_element() * 0.5, bg);
        }
        let mut rect = square_at(bounds.center(), side);
        if let Some(base) = self.tile {
            let scale = side / 20.;
            let radius = 5. * scale;
            let shape = corners(radius, side, true);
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
                shape,
                [
                    (0., color.lerp(Color::WHITE, 0.12)),
                    (1., color.lerp(Color::BLACK, 0.16)),
                ],
            );
            canvas.border(
                ika_rect(rect),
                shape,
                0.5 * scale,
                Color::<f32>::WHITE.alpha_multiply(0.18),
            );
            rect = rect.outset(Vec2::splat(-3. * scale));
        }
        crate::icon(painter, self.name, rect, self.color.unwrap_or(foreground));
    }
}

impl<A, T: Theme> Component<A, T> for Icon<'_> {
    fn paint_bounds(&self, bounds: Rect) -> Option<Rect> {
        self.tile.is_none().then_some(bounds)
    }

    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        if self.tile.is_none() && self.circle.is_none() && frame.theme.header_style().glass_actions
        {
            let scale = self.size.min(bounds.size().min_element()) / Self::SIZE;
            if scale <= 0. {
                return;
            }
            let color = self.color.unwrap_or_else(|| frame.foreground());
            // Toolbar cells snap the symbol center to a logical point.
            let center = if frame.controls.scope.action_group.is_some() {
                bounds.center().round()
            } else {
                bounds.center()
            };
            let p = |x, y| center + vec2(x, y) * scale;
            match self.name {
                "go-previous-symbolic" | "go-next-symbolic" => {
                    // Toolbar chevrons span 6.5 × 12.5 pt between stroke centers.
                    let half = 6.25;
                    let x = if self.name == "go-previous-symbolic" {
                        3.25
                    } else {
                        -3.25
                    };
                    frame.painter.rounded_stroke(
                        &[p(x, -half), p(-x, 0.), p(x, half)],
                        Stroke::new(1.65 * scale, color),
                    );
                    return;
                }
                "list-add-symbolic" => {
                    // Center the three-pixel Retina strokes on pixel centers.
                    let center = p(-0.25, -0.25);
                    let stroke = Stroke::new(1.55 * scale, color);
                    for axis in [Vec2::X, Vec2::Y] {
                        let arm = axis * (6. * scale);
                        frame
                            .painter
                            .rounded_stroke(&[center - arm, center + arm], stroke);
                    }
                    return;
                }
                _ => {}
            }
        }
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
            self.0.paint(
                frame.painter.canvas(),
                ika_rect(Rect::from_center_size(bounds.center(), size * scale)),
            );
        }
    }
}
