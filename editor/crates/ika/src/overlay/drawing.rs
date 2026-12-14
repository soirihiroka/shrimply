use crate::{
    draw::{self, Corners, FillRule, Path, StrokeOptions},
    fonts::portable::system_outlines,
    gpu::{
        canvas::{Canvas, PreparedFill},
        scene::LayerEffect,
    },
    with_layer, with_save,
};
use panko::{Color, LayerBlendMode, Vec2};
use panko_geometry::Rect;
use shrimply_resource_pipeline::cache::Cache;
use std::{
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

pub use crate::gpu::canvas::Operation as CanvasOperation;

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
    canvas: &Canvas,
    opacity: f32,
    blend_mode: LayerBlendMode,
    draw: impl FnOnce(&Canvas),
) {
    with_layer(canvas, opacity, LayerEffect::Blend(blend_mode), || {
        draw(canvas)
    });
}

pub fn line(canvas: &Canvas, start: Vec2, end: Vec2, stroke: Stroke) {
    polyline(canvas, &[start, end], false, Paint::stroke(stroke));
}

pub fn polyline(canvas: &Canvas, points: &[Vec2], closed: bool, paint: Paint) {
    paint_path(canvas, &draw::polyline(points, closed), paint);
}

pub fn rect(canvas: &Canvas, bounds: Rect, corner_radius: f32, paint: Paint) {
    let r = path_rect(bounds);
    if let Some(fill) = paint.fill {
        canvas.rect(r, Corners::Round(corner_radius), fill);
    }
    if let Some(s) = paint.stroke {
        canvas.stroke(
            &draw::rounded_rect(r, corner_radius),
            s.color,
            StrokeOptions::default().with_line_width(s.width),
        );
    }
}

pub fn circle(canvas: &Canvas, center: Vec2, radius: f32, paint: Paint) {
    if radius <= 0.0 {
        return;
    }
    if let Some(fill) = paint.fill {
        canvas.circle(center, radius, fill);
    }
    if let Some(s) = paint.stroke {
        canvas.stroke(
            &draw::ellipse(center, Vec2::splat(radius)),
            s.color,
            StrokeOptions::default().with_line_width(s.width),
        );
    }
}

fn paint_path(canvas: &Canvas, path: &Path, paint: Paint) {
    if let Some(fill) = paint.fill {
        canvas.fill(path, fill, FillRule::NonZero);
    }
    if let Some(s) = paint.stroke {
        canvas.stroke(
            path,
            s.color,
            StrokeOptions::default().with_line_width(s.width),
        );
    }
}

pub fn text(canvas: &Canvas, center: Vec2, text: &str, size: f32, color: Color) {
    draw_text(canvas, center, text, size, color, true);
}

pub fn text_at(canvas: &Canvas, top_left: Vec2, text: &str, size: f32, color: Color) {
    draw_text(canvas, top_left, text, size, color, false);
}

fn draw_text(canvas: &Canvas, position: Vec2, text: &str, size: f32, color: Color, centered: bool) {
    let scale = canvas.pixel_scale().max_element();
    if text.is_empty()
        || size <= 0.0
        || color.is_transparent()
        || !scale.is_finite()
        || scale <= 0.0
    {
        return;
    }
    let mut h = DefaultHasher::new();
    (text, size.to_bits()).hash(&mut h);
    let key = (h.finish(), scale.to_bits(), crate::fonts::portable::epoch());
    type LabelKey = (u64, u32, crate::fonts::FontEpoch);
    type LabelEntry = (Box<str>, PreparedFill, [Vec2; 2]);
    thread_local! {
        static LABELS: RefCell<Cache<LabelKey, LabelEntry>> =
            RefCell::new(Cache::new(2 * 1024 * 1024, 128));
    }
    let label = LABELS.with_borrow_mut(|cache| {
        if let Some(label) = cache.get(&key)
            && label.0.as_ref() == text
        {
            return label;
        }
        let shaped = system_outlines(text, size, 1024 * 1024).expect("shape preview control label");
        let [_, top, _, bottom] = shaped.bounds;
        let fill = PreparedFill::new(&draw::outline(&shaped.outline), FillRule::NonZero, scale)
            .expect("tessellate preview control label");
        let bytes =
            size_of::<(Box<str>, PreparedFill, [Vec2; 2])>() + text.len() + fill.retained_bytes();
        let entry = Arc::new((
            text.into(),
            fill,
            [
                Vec2::Y * shaped.origin[1] as f32,
                Vec2::new(shaped.advance as f32, (top + bottom) as f32) * 0.5,
            ],
        ));
        cache.insert(key, entry.clone(), bytes);
        entry
    });
    with_save(canvas, || {
        canvas.translate(position - label.2[usize::from(centered)]);
        canvas.fill_prepared(&label.1, color);
    });
}

pub fn path_rect(bounds: Rect) -> draw::Rect {
    draw::rect([bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y])
}
