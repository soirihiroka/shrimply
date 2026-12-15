use crate::canvas::{Color, Rect, ika_rect, vec2};
use nori_theme::{GlassHandleStyle, GlassSettings};

/// Paint the same opaque resting capsule and refractive held lens on any track.
pub struct GlassHandle {
    style: GlassHandleStyle,
    thumb: Color,
    lift: f32,
    settings: GlassSettings,
    dark: bool,
}

impl GlassHandle {
    pub fn new(style: GlassHandleStyle, thumb: Color, press: f32) -> Self {
        Self {
            style,
            thumb,
            lift: press.clamp(0., 1.),
            settings: GlassSettings::default(),
            dark: false,
        }
    }

    pub fn settings(mut self, settings: GlassSettings) -> Self {
        self.settings = settings;
        self
    }

    pub(crate) fn theme(mut self, theme: &impl crate::Theme) -> Self {
        self.dark = theme.palette().dark;
        self.settings(theme.glass_settings())
    }

    pub(crate) fn paint_track(
        &self,
        canvas: &ika::gpu::canvas::Canvas,
        rect: Rect,
        neutral: Color,
        accent: Color,
        active: bool,
    ) {
        for layer in nori_theme::glass_track_layers(neutral, accent, active, self.lift) {
            canvas.continuous_capsule(ika_rect(rect), layer);
        }
    }

    pub fn paint(self, canvas: &ika::gpu::canvas::Canvas, lens: Rect, scale: f32) {
        let Self {
            style,
            thumb,
            lift,
            settings,
            dark,
        } = self;
        let bounds = ika_rect(lens);
        // Native resting handles have separate contact and ambient shadows.
        let ink = Color::<f32>::BLACK.alpha_multiply(0.1 * (1. - lift));
        if lift > 0.001 {
            let radius = lens.size().min_element() * 0.5;
            let rim = scale.min(radius) * lift;
            let shadow = if style.refraction < 0. {
                0.1
            } else if dark {
                0.4
            } else {
                0.15
            };
            // Reduced transparency disables the slider's inward ray while
            // preserving the face matrix, the track and the illuminated rim.
            let refraction = if settings.reduce_transparency && style.refraction > 0. {
                0.
            } else {
                (radius - rim) * style.refraction * canvas.pixel_scale().x
            };
            let glass = ika::gpu::scene::materials::Glass {
                corners: ika::draw::Corners::SQUARE,
                tint: thumb,
                blur: 0.,
                refraction,
            };
            canvas.material(
                bounds,
                None,
                glass.control_handle(
                    lift,
                    style.dispersion,
                    settings.reduce_transparency,
                    scale,
                    shadow,
                ),
            );
            canvas.capsule_ring_shadow(
                bounds,
                scale,
                rim,
                Color::<f32>::BLACK.alpha_multiply(shadow * lift),
            );
        }
        canvas.capsule_shadow(bounds, vec2(0., 3. * scale), 12. * scale, ink);
        canvas.capsule_shadow(bounds, vec2(0., scale), 2. * scale, ink);
        if lift <= 0.001 {
            canvas.continuous_capsule(bounds, thumb);
        }
    }
}
