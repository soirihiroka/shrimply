use std::time::Duration;

pub use nori::input;
pub use panko::Color;
pub use panko_geometry::{Rect, Vec2};
use skia_safe::{
    Canvas, Color4f, Paint, Point, RRect, TileMode, gradient, paint::Style as PaintStyle,
};

pub mod audio_meter;
pub mod canvas;
pub mod cursor;
pub mod font_grid;
pub mod icon;
pub mod skia_font;
pub mod skia_system_font;
pub mod spinner;

pub const OVERSHOOT_MAX_DISTANCE: f64 = 100.0;
pub const OVERSHOOT_FRICTION: f64 = 20.0;
pub const OVERSHOOT_VISIBLE_DISTANCE: f64 = 0.1;

const OVERSHOOT_SMALL_LENGTH: f64 = 0.03;
const OVERSHOOT_BIG_LENGTH: f64 = 0.50;
const OVERSHOOT_SMALL_ALPHA: f32 = 0.12;
const OVERSHOOT_BIG_ALPHA: f32 = 0.05;
#[derive(Clone, Copy)]
pub enum Edge {
    Left,
    Right,
}

pub fn overshoot_distance(distance: f64, elapsed: Duration) -> f64 {
    let t = elapsed.as_secs_f64();
    let half_friction = OVERSHOOT_FRICTION / 2.0;
    distance * (-half_friction * t).exp() * (1.0 + half_friction * t)
}

pub fn draw_scrollbar(canvas: &Canvas, scrollbar: nori::scrollbar::Scrollbar) {
    nori::scrollbar::draw(scrollbar, |shape| draw_rounded_rect(canvas, shape));
}

pub fn draw_overshoot(canvas: &Canvas, viewport: Rect, edge: Edge, distance: f64, color: Color) {
    if viewport.width() <= 0.0 || viewport.height() <= 0.0 || distance <= 0.0 {
        return;
    }

    let distance = distance
        .clamp(0.0, OVERSHOOT_MAX_DISTANCE)
        .min(f64::from(viewport.width()));
    if distance <= 0.0 {
        return;
    }

    draw_overshoot_layer(
        canvas,
        viewport,
        edge,
        distance,
        OVERSHOOT_BIG_LENGTH,
        (
            &[
                color.alpha_multiply(OVERSHOOT_BIG_ALPHA),
                color.with_alpha(0.0),
            ],
            &[0.0, 1.0],
        ),
    );
    draw_overshoot_layer(
        canvas,
        viewport,
        edge,
        distance,
        OVERSHOOT_SMALL_LENGTH,
        (
            &[
                color.alpha_multiply(OVERSHOOT_SMALL_ALPHA),
                color.alpha_multiply(OVERSHOOT_SMALL_ALPHA),
                color.with_alpha(0.0),
            ],
            &[0.0, 0.85, 1.0],
        ),
    );
}

fn draw_overshoot_layer(
    canvas: &Canvas,
    viewport: Rect,
    edge: Edge,
    distance: f64,
    width_fraction: f64,
    gradient: (&[Color], &[f32]),
) {
    let width = distance * width_fraction;
    let viewport_x = f64::from(viewport.left());
    let viewport_y = f64::from(viewport.top());
    let viewport_right = f64::from(viewport.right());
    let viewport_height = f64::from(viewport.height());
    let (x, center_x) = match edge {
        Edge::Left => (viewport_x, viewport_x),
        Edge::Right => (viewport_right - width, viewport_right),
    };
    draw_elliptical_radial_gradient(
        canvas,
        Rect::from_xywh(x as f32, viewport.top(), width as f32, viewport.height()),
        Point::new(center_x as f32, (viewport_y + viewport_height / 2.0) as f32),
        width as f32,
        (viewport_height / 2.0) as f32,
        gradient.0,
        gradient.1,
    );
}

pub fn draw_rounded_rect(canvas: &Canvas, shape: ika::draw::RoundedRect) {
    let ika::draw::RoundedRect {
        bounds,
        radius,
        color,
        stroke,
    } = shape;
    if bounds.width() <= 0.0 || bounds.height() <= 0.0 || color.a <= 0.0 {
        return;
    }

    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    if let Some(width) = stroke {
        paint.set_style(PaintStyle::Stroke);
        paint.set_stroke_width(width);
    }
    paint.set_color(color);
    let rect = skia_safe::Rect::new(bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y);
    canvas.draw_rrect(RRect::new_rect_xy(rect, radius, radius), &paint);
}

fn draw_elliptical_radial_gradient(
    canvas: &Canvas,
    rect: Rect,
    center: Point,
    radius_x: f32,
    radius_y: f32,
    colors: &[Color],
    positions: &[f32],
) {
    if rect.width() <= 0.0
        || rect.height() <= 0.0
        || radius_x <= 0.0
        || radius_y <= 0.0
        || colors.len() < 2
        || colors.len() != positions.len()
        || colors.iter().all(|color| color.a <= 0.0)
    {
        return;
    }

    let colors: Vec<Color4f> = colors.iter().copied().map(Into::into).collect();
    let gradient_colors = gradient::Colors::new(&colors, Some(positions), TileMode::Clamp, None);
    let gradient = gradient::Gradient::new(gradient_colors, gradient::Interpolation::default());
    let Some(shader) =
        gradient::shaders::radial_gradient((Point::new(0.0, 0.0), 1.0), &gradient, None)
    else {
        return;
    };

    let local_rect = skia_safe::Rect::from_xywh(
        (rect.left() - center.x) / radius_x,
        (rect.top() - center.y) / radius_y,
        rect.width() / radius_x,
        rect.height() / radius_y,
    );

    canvas.save();
    canvas.clip_rect(
        skia_safe::Rect::from(rect),
        skia_safe::ClipOp::Intersect,
        true,
    );
    canvas.translate((center.x, center.y));
    canvas.scale((radius_x, radius_y));

    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    paint.set_style(PaintStyle::Fill);
    paint.set_shader(shader);
    canvas.draw_rect(local_rect, &paint);
    canvas.restore();
}
