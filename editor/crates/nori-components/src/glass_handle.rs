use crate::canvas::{Color, Rect, ika_rect, vec2};
use nori_theme::{GlassHandleStyle, GlassSettings};

/// Paint the same opaque resting capsule and refractive held lens on any track.
pub struct GlassHandle {
    style: GlassHandleStyle,
    thumb: Color,
    lift: f32,
    settings: GlassSettings,
}

impl GlassHandle {
    pub fn new(style: GlassHandleStyle, thumb: Color, press: f32) -> Self {
        Self {
            style,
            thumb,
            lift: press.clamp(0., 1.),
            settings: GlassSettings::default(),
        }
    }

    pub fn settings(mut self, settings: GlassSettings) -> Self {
        self.settings = settings;
        self
    }

    pub fn paint(self, canvas: &ika::gpu::canvas::Canvas, lens: Rect, scale: f32) {
        let Self {
            style,
            thumb,
            lift,
            settings,
        } = self;
        let bounds = ika_rect(lens);
        let radius = lens.size().min_element() * 0.5;
        let corners = ika::draw::Corners::Round(radius);
        let draw_shadows = || {
            // The shadow separates from the lens as it rises.
            canvas.offset_shadow(
                bounds,
                radius,
                vec2(0., (1. + 5. * lift) * scale),
                0.,
                (7. + lift) * scale,
                Color::<f32>::BLACK.alpha_multiply(0.11 - 0.04 * lift),
            );
        };
        if lift <= 0.001 {
            draw_shadows();
            canvas.rect(bounds, corners, thumb);
            return;
        }
        // Unlike a floating panel the lifted control retains its colored
        // track in both transparency modes. Seal any window alpha underneath.
        let pixel_scale = canvas.pixel_scale().x;
        let glass = ika::gpu::scene::materials::Glass {
            corners,
            tint: thumb.alpha_multiply(1. - lift),
            blur: 0.,
            refraction: radius * style.refraction * pixel_scale,
        };
        canvas.material(
            bounds,
            corners,
            glass.handle(lift, style.dispersion, settings.reduce_transparency),
        );
        draw_shadows();
    }
}
