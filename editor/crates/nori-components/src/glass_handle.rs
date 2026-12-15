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
            // Two-layer macOS elevation shadow (exterior cutout only, drawn after
            // glass material so outward refraction never samples the drop shadow).
            canvas.offset_shadow(
                bounds,
                radius,
                vec2(0., (1.5 + 1.5 * lift) * scale),
                0.,
                (5. + 5. * lift) * scale,
                Color::<f32>::BLACK.alpha_multiply(0.14 + 0.04 * lift),
            );
            canvas.offset_shadow(
                bounds,
                radius,
                vec2(0., 0.5 * scale),
                0.,
                1.5 * scale,
                Color::<f32>::BLACK.alpha_multiply(0.14),
            );
        };
        if lift <= 0.001 || settings.reduce_transparency {
            draw_shadows();
            canvas.rect(bounds, corners, thumb);
            if settings.reduce_transparency && lift > 0.001 {
                canvas.border(
                    bounds,
                    corners,
                    0.5 * scale,
                    Color::<f32>::BLACK.alpha_multiply(0.14),
                );
            }
            return;
        }
        // Apple LiftLayer (switches & sliders) stays crystal-clear regardless of
        // NSGlassTintAmount (`inputBlurRadius = 0`, `inputBlurFillNormalOpacity = 0`);
        // only Reduce Transparency turns it opaque.
        let pixel_scale = canvas.pixel_scale().x;
        let glass = ika::gpu::scene::materials::Glass {
            corners,
            tint: thumb.alpha_multiply(1. - 0.96 * lift),
            blur: 0.,
            refraction: radius * style.refraction * lift * pixel_scale,
        };
        canvas.material(
            bounds,
            corners,
            glass.lens_with_dispersion(lift, style.dispersion),
        );
        draw_shadows();
    }
}
