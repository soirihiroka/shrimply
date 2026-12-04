use ika::{
    draw::{self, FillRule, Path, StrokeOptions},
    fonts::portable::system_outlines,
    gpu::scene::LayerEffect,
};
use lyon_path::math::point;
use panko::{Color, LayerBlendMode, Vec2};

use crate::{PreviewCanvas, Rect};

pub use ika::gpu::canvas::Operation as CanvasOperation;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width: f32,
}

impl Stroke {
    pub const fn new(color: Color, width: f32) -> Self {
        Self { color, width }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paint {
    pub fill: Option<Color>,
    pub stroke: Option<Stroke>,
}

impl Paint {
    pub const fn fill(color: Color) -> Self {
        Self {
            fill: Some(color),
            stroke: None,
        }
    }

    pub const fn stroke(stroke: Stroke) -> Self {
        Self {
            fill: None,
            stroke: Some(stroke),
        }
    }
}

pub fn draw_composited(
    canvas: &PreviewCanvas,
    opacity: f32,
    blend_mode: LayerBlendMode,
    draw: impl FnOnce(&PreviewCanvas),
) {
    canvas.save_layer_with(opacity, LayerEffect::Blend(blend_mode));
    draw(canvas);
    canvas.restore();
}

pub fn line(canvas: &PreviewCanvas, start: Vec2, end: Vec2, stroke: Stroke) {
    polyline(canvas, &[start, end], false, Paint::stroke(stroke));
}

pub fn polyline(canvas: &PreviewCanvas, points: &[Vec2], closed: bool, paint: Paint) {
    paint_path(canvas, &polyline_path(points, closed), paint);
}

pub(crate) fn polyline_path(points: &[Vec2], closed: bool) -> Path {
    let mut path = Path::builder();
    if let Some((first, rest)) = points.split_first() {
        path.begin(point(first.x, first.y));
        for p in rest {
            path.line_to(point(p.x, p.y));
        }
        path.end(closed);
    }
    path.build()
}

pub fn rect(canvas: &PreviewCanvas, bounds: Rect, corner_radius: f32, paint: Paint) {
    paint_path(
        canvas,
        &draw::rounded_rect(path_rect(bounds), corner_radius),
        paint,
    );
}

pub fn circle(canvas: &PreviewCanvas, center: Vec2, radius: f32, paint: Paint) {
    if radius > 0.0 {
        paint_path(canvas, &circle_path(center, radius), paint);
    }
}

pub(crate) fn circle_path(center: Vec2, radius: f32) -> Path {
    let mut path = Path::builder();
    path.add_circle(
        point(center.x, center.y),
        radius,
        lyon_path::Winding::Positive,
    );
    path.build()
}

fn paint_path(canvas: &PreviewCanvas, path: &Path, paint: Paint) {
    if let Some(fill) = paint.fill {
        canvas.fill(path, fill, FillRule::NonZero);
    }
    if let Some(stroke) = paint.stroke {
        canvas.stroke(
            path,
            stroke.color,
            StrokeOptions::default().with_line_width(stroke.width),
        );
    }
}

pub fn text(canvas: &PreviewCanvas, center: Vec2, text: &str, size: f32, color: Color) {
    draw_text(canvas, center, text, size, color, true);
}

pub fn text_at(canvas: &PreviewCanvas, top_left: Vec2, text: &str, size: f32, color: Color) {
    draw_text(canvas, top_left, text, size, color, false);
}

fn draw_text(
    canvas: &PreviewCanvas,
    position: Vec2,
    text: &str,
    size: f32,
    color: Color,
    centered: bool,
) {
    if text.is_empty() || size <= 0.0 || color.is_transparent() {
        return;
    }
    let shaped = system_outlines(text, size, 1024 * 1024).expect("shape preview control label");
    let [_, top, _, bottom] = shaped.bounds;
    let offset = if centered {
        Vec2::new(shaped.advance as f32, (top + bottom) as f32) * 0.5
    } else {
        Vec2::Y * shaped.origin[1] as f32
    };
    canvas.save();
    canvas.translate(position - offset);
    canvas.fill(&draw::outline(&shaped.outline), color, FillRule::NonZero);
    canvas.restore();
}

pub fn path_rect(bounds: Rect) -> draw::Rect {
    draw::rect([bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y])
}
