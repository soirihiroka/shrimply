use crate::canvas::{Color, Rect, ika_rect, vec2};
use nori_theme::{GlassHandleStyle, GlassSettings};

/// Paint the same opaque resting capsule and refractive held lens on any track.
pub struct GlassHandle {
    style: GlassHandleStyle,
    thumb: Color,
    lift: f32,
    growth: f32,
    settings: GlassSettings,
    dark: bool,
}

impl GlassHandle {
    pub fn new(style: GlassHandleStyle, thumb: Color, press: f32) -> Self {
        let lift = press.clamp(0., 1.);
        Self {
            style,
            thumb,
            lift,
            growth: lift,
            settings: GlassSettings::default(),
            dark: false,
        }
    }

    pub(crate) fn growth(mut self, growth: f32) -> Self {
        self.growth = growth;
        self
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
        canvas: &ika::gpu::canvas::Canvas,
        rect: Rect,
        neutral: Color,
        accent: Color,
        active: bool,
        lift: f32,
    ) {
        for layer in nori_theme::glass_track_layers(neutral, accent, active, lift) {
            canvas.continuous_capsule(ika_rect(rect), layer);
        }
    }

    pub fn paint(self, canvas: &ika::gpu::canvas::Canvas, lens: Rect, scale: f32) {
        let Self {
            style,
            thumb,
            lift,
            growth,
            settings,
            dark,
        } = self;
        let bounds = ika_rect(lens);
        // Native resting handles have separate contact and ambient shadows.
        let ink = Color::<f32>::BLACK.alpha_multiply(0.1 * (1. - lift));
        let lifted = lift > 0.001;
        if lifted {
            let radius = lens.size().min_element() * 0.5;
            let rim = scale.min(radius) * growth;
            let shadow = if style.refraction < 0. {
                0.1
            } else if dark {
                0.4
            } else {
                0.15
            };
            // The slider's optical parameters follow the unstrained face,
            // even when drag inertia stretches its painted bounds.
            let optical_radius = if style.refraction > 0. {
                style.size(growth).min_element() * 0.5 * scale - rim
            } else {
                radius - rim
            };
            // Reduced transparency disables the slider's inward ray while
            // preserving the face matrix, the track and the illuminated rim.
            let refraction = if settings.reduce_transparency && style.refraction > 0. {
                0.
            } else {
                optical_radius * style.refraction * canvas.pixel_scale().x
            };
            let glass = ika::gpu::scene::materials::Glass {
                corners: ika::draw::Corners::Round(optical_radius),
                tint: thumb,
                blur: 0.,
                refraction,
            };
            let material = glass.control_handle(
                lift,
                style.dispersion,
                settings.reduce_transparency,
                scale,
                shadow,
            );
            canvas.glass_handle(bounds, material);
        }
        for (offset, sigma) in [(3., 12.), (1., 2.)] {
            canvas.capsule_shadow_with_cutout(
                bounds,
                vec2(0., offset * scale),
                sigma * scale,
                ink,
                lifted || thumb.a < 1.,
            );
        }
        if !lifted {
            canvas.continuous_capsule(bounds, thumb);
        }
    }
}
