use ika::{
    draw::{self, FillRule, Path, StrokeOptions},
    fonts::portable::system_outlines,
    gpu::scene::LayerEffect,
};
use lyon_path::math::point;
use panko::{Color, LayerBlendMode, Vec2};

use crate::{Paint, PreviewCanvas, Rect, Stroke};

pub use shrimply_drawing::CanvasOperation;

pub fn draw_with_operations(
    canvas: &PreviewCanvas,
    operations: &[CanvasOperation],
    mut draw: impl FnMut(&PreviewCanvas),
) {
    draw_operations(canvas, operations, &mut draw);
}

fn draw_operations(
    canvas: &PreviewCanvas,
    operations: &[CanvasOperation],
    draw: &mut impl FnMut(&PreviewCanvas),
) {
    let Some((operation, preceding)) = operations.split_last() else {
        draw(canvas);
        return;
    };
    match operation {
        CanvasOperation::Transform(transform) => {
            canvas.save();
            canvas.concat(transform.matrix);
            draw_operations(canvas, preceding, draw);
            canvas.restore();
        }
        CanvasOperation::MotionBlur(transforms) => {
            let weight = 1.0 / transforms.len().max(1) as f32;
            for transform in transforms.iter() {
                canvas.save_layer_with(weight, LayerEffect::Add);
                canvas.concat(transform.matrix);
                draw_operations(canvas, preceding, draw);
                canvas.restore();
            }
        }
        CanvasOperation::Opacity(opacity) => {
            canvas.save_layer(*opacity);
            draw_operations(canvas, preceding, draw);
            canvas.restore();
        }
        CanvasOperation::Hsv {
            hue_turns,
            saturation,
            value,
        } => {
            canvas.save_layer_with(
                1.0,
                LayerEffect::Hsv {
                    hue_turns: *hue_turns,
                    saturation: *saturation,
                    value: *value,
                },
            );
            draw_operations(canvas, preceding, draw);
            canvas.restore();
        }
        CanvasOperation::Repeat {
            copies_x,
            copies_y,
            step,
            row_offset,
        } => {
            for y in 0..(*copies_y).max(1) {
                for x in 0..(*copies_x).max(1) {
                    canvas.save();
                    canvas.translate(
                        Vec2::new(x as f32 * step.x, y as f32 * step.y) + y as f32 * *row_offset,
                    );
                    draw_operations(canvas, preceding, draw);
                    canvas.restore();
                }
            }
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
