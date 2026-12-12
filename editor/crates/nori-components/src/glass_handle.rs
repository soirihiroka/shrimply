use crate::canvas::{Color, Rect, ika_rect};
use nori_theme::GlassHandleStyle;

/// Paint the same opaque resting capsule and refractive held lens on any track.
pub struct GlassHandle {
    style: GlassHandleStyle,
    thumb: Color,
    lift: f32,
}

impl GlassHandle {
    pub fn new(style: GlassHandleStyle, thumb: Color, press: f32, held: bool) -> Self {
        Self {
            style,
            thumb,
            lift: if held { press.clamp(0., 1.) } else { 0. },
        }
    }

    pub fn paint(self, canvas: &ika::gpu::canvas::Canvas, lens: Rect, scale: f32) {
        let Self { style, thumb, lift } = self;
        let radius = lens.size().min_element() * 0.5;
        let corners = ika::draw::Corners::Round(radius);
        canvas.outer_shadow(
            ika_rect(lens),
            radius,
            scale,
            1.5 * scale,
            Color::<f32>::BLACK.alpha_multiply(0.24),
        );
        if lift <= 0. {
            canvas.rect(ika_rect(lens), corners, thumb);
            return;
        }
        paint_lens(
            canvas,
            ika_rect(lens),
            thumb.alpha_multiply(1. - 0.90 * lift),
            style.refraction * lift,
        );
        canvas.border(ika_rect(lens), corners, scale, thumb.alpha_multiply(0.66));
    }
}

pub(crate) fn paint_lens(
    canvas: &ika::gpu::canvas::Canvas,
    bounds: ika::draw::Rect,
    tint: Color,
    refraction: f32,
) {
    let radius = bounds.width().min(bounds.height()) * 0.5;
    let corners = ika::draw::Corners::Round(radius);
    let glass = ika::gpu::scene::materials::Glass {
        corners,
        tint,
        blur: 0.,
        refraction: radius * refraction * canvas.pixel_scale().x,
    };
    canvas.material(bounds, corners, glass.lens());
}
