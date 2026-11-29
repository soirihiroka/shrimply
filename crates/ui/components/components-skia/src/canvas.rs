use cached::{Cached, stores::LruCache};
use std::{cell::RefCell, ptr::NonNull};

use skia_safe::{Paint, PathBuilder, Point, RRect, TextBlob, paint::Style as PaintStyle};

pub use shrimply_math_color::Color;
pub use shrimply_math_geometry::{Rect, UVec2, Vec2, vec2};

pub type TimelinePainter = TimelinePainterInner;

#[derive(Clone, Copy)]
pub struct Stroke {
    pub width: f32,
    pub color: Color,
}

impl Stroke {
    pub fn none() -> Self {
        Self {
            width: 0.0,
            color: Color::<f32>::TRANSPARENT,
        }
    }

    pub fn new(width: f32, color: Color) -> Self {
        Self { width, color }
    }
}

#[derive(Clone, Copy)]
pub enum StrokeKind {
    Inside,
}

#[derive(Clone, Copy)]
pub enum Align2 {
    LeftTop,
    LeftCenter,
    CenterCenter,
}

impl Align2 {
    pub const LEFT_TOP: Self = Self::LeftTop;
    pub const CENTER_CENTER: Self = Self::CenterCenter;

    fn baseline_origin(self, pos: Vec2, layout: &CachedText) -> Vec2 {
        match self {
            Self::LeftTop => pos + vec2(0.0, layout.baseline),
            Self::LeftCenter => pos - vec2(layout.ink_bounds.left, layout.ink_bounds.center_y()),
            Self::CenterCenter => pos - layout.size * 0.5 + vec2(0.0, layout.baseline),
        }
    }
}

#[derive(Clone)]
pub struct FontId {
    size: f32,
}

impl FontId {
    pub fn proportional(size: f32) -> Self {
        Self { size }
    }

    pub fn skia_font(&self) -> skia_safe::Font {
        crate::skia_font::font_with_families(&[], 400.0, self.size)
    }
}

const MAX_TEXT_CACHE_ENTRIES: usize = 256;

#[derive(Clone)]
struct CachedText {
    blob: TextBlob,
    size: Vec2,
    baseline: f32,
    ink_bounds: skia_safe::Rect,
}

type TextCache = LruCache<(String, u32), CachedText>;

fn text_layout(text: &str, font_id: FontId) -> CachedText {
    thread_local! {
        static TEXT: RefCell<(u64,TextCache)> = RefCell::new((0,
            LruCache::builder().max_size(MAX_TEXT_CACHE_ENTRIES).build().expect("valid text cache size")));
    }
    let generation = crate::skia_font::font_generation();
    TEXT.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.0 != generation {
            cache.1.cache_clear();
            cache.0 = generation;
        }
        cache
            .1
            .cache_get_or_set_with((text.to_owned(), font_id.size.to_bits()), || {
                let font = font_id.skia_font();
                let (width, bounds) = font.measure_str(text, None);
                let (_, metrics) = font.metrics();
                CachedText {
                    blob: TextBlob::from_str(text, &font)
                        .expect("nonempty text must produce a glyph blob"),
                    size: vec2(width, bounds.height().max(font_id.size.max(1.0))),
                    baseline: -metrics.ascent,
                    ink_bounds: bounds,
                }
            })
            .clone()
    })
}

pub struct TimelinePainterInner {
    canvas: NonNull<skia_safe::Canvas>,
    restore_clip: bool,
}

pub trait CornerRadius {
    fn into_f64(self) -> f64;
}

impl CornerRadius for f64 {
    fn into_f64(self) -> f64 {
        self
    }
}

impl CornerRadius for f32 {
    fn into_f64(self) -> f64 {
        f64::from(self)
    }
}

impl CornerRadius for i32 {
    fn into_f64(self) -> f64 {
        f64::from(self)
    }
}

impl CornerRadius for u8 {
    fn into_f64(self) -> f64 {
        f64::from(self)
    }
}

impl Clone for TimelinePainterInner {
    fn clone(&self) -> Self {
        Self {
            canvas: self.canvas,
            restore_clip: false,
        }
    }
}

impl TimelinePainterInner {
    pub fn new(canvas: &skia_safe::Canvas) -> Self {
        Self {
            canvas: NonNull::from(canvas),
            restore_clip: false,
        }
    }

    pub fn canvas(&self) -> &skia_safe::Canvas {
        unsafe { self.canvas.as_ref() }
    }

    pub fn rect_filled(&self, rect: Rect, corner_radius: impl CornerRadius, fill: Color) {
        if rect.width() <= 0.0 || rect.height() <= 0.0 || fill.is_transparent() {
            return;
        }
        let corner_radius = corner_radius.into_f64();

        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(PaintStyle::Fill);
        paint.set_color(fill);
        self.draw_rect_shape(rect, corner_radius, &paint, false);
    }

    pub fn rect_stroke(
        &self,
        rect: Rect,
        corner_radius: impl CornerRadius,
        stroke: Stroke,
        _kind: StrokeKind,
    ) {
        if rect.width() <= 0.0 || rect.height() <= 0.0 || stroke.width <= 0.0 {
            return;
        }
        let corner_radius = corner_radius.into_f64();

        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(PaintStyle::Stroke);
        paint.set_stroke_width(stroke.width);
        paint.set_color(stroke.color);
        self.draw_rect_shape(rect, corner_radius, &paint, true);
    }

    pub fn text(
        &self,
        pos: Vec2,
        align: Align2,
        text: impl AsRef<str>,
        font_id: FontId,
        color: Color,
    ) {
        self.text_rotated(pos, align, text, font_id, color, 0.0);
    }

    pub fn text_rotated(
        &self,
        pos: Vec2,
        align: Align2,
        text: impl AsRef<str>,
        font_id: FontId,
        color: Color,
        rotation_degrees: f32,
    ) {
        let text = text.as_ref();
        if text.is_empty() {
            return;
        }

        let layout = text_layout(text, font_id);
        if layout.size.x <= 0.0 {
            return;
        }
        let origin = align.baseline_origin(pos, &layout);
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_color(color);
        self.canvas().save();
        self.canvas()
            .rotate(rotation_degrees, Some((pos.x, pos.y).into()));
        self.canvas()
            .draw_text_blob(&layout.blob, point(origin), &paint);
        self.canvas().restore();
    }

    pub fn system_text(&self, pos: Vec2, text: impl AsRef<str>, font_id: FontId, color: Color) {
        let text = text.as_ref();
        if text.is_empty() {
            return;
        }

        crate::skia_system_font::paragraph(text, font_id.size, color)
            .paint(self.canvas(), point(pos));
    }

    pub fn system_text_ellipsized(
        &self,
        bounds: Rect,
        text: impl AsRef<str>,
        font_id: FontId,
        color: Color,
    ) {
        let text = text.as_ref();
        let width = bounds.width();
        if text.is_empty() || width <= 0.0 {
            return;
        }

        let paragraph =
            crate::skia_system_font::ellipsized_paragraph(text, font_id.size, color, width);
        paragraph.paint(
            self.canvas(),
            (bounds.min.x, bounds.center().y - paragraph.height() / 2.0),
        );
    }

    pub fn line_segment(&self, segment: [Vec2; 2], stroke: Stroke) {
        if stroke.width <= 0.0 || stroke.color.is_transparent() {
            return;
        }
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(PaintStyle::Stroke);
        paint.set_stroke_width(stroke.width);
        paint.set_color(stroke.color);
        self.canvas()
            .draw_line(point(segment[0]), point(segment[1]), &paint);
    }

    pub fn line_segments(&self, segments: &[Vec2], stroke: Stroke) {
        if segments.len() < 2 || stroke.width <= 0.0 || stroke.color.is_transparent() {
            return;
        }
        // Ganesh expands draw_points(Lines) into a separate path draw per segment
        // with coverage antialiasing or a scaled canvas (including Retina displays).
        let mut path = PathBuilder::new();
        for segment in segments.as_chunks::<2>().0 {
            path.move_to(point(segment[0]));
            path.line_to(point(segment[1]));
        }
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(PaintStyle::Stroke);
        paint.set_stroke_width(stroke.width);
        paint.set_color(stroke.color);
        self.canvas().draw_path(&path.snapshot(), &paint);
    }

    pub fn circle_filled(&self, center: Vec2, radius: f32, fill: Color) {
        if radius <= 0.0 || fill.is_transparent() {
            return;
        }

        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(PaintStyle::Fill);
        paint.set_color(fill);
        self.canvas()
            .draw_circle((center.x, center.y), radius, &paint);
    }

    pub fn circle_stroke(&self, center: Vec2, radius: f32, stroke: Stroke) {
        if radius <= 0.0 || stroke.width <= 0.0 || stroke.color.is_transparent() {
            return;
        }

        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(PaintStyle::Stroke);
        paint.set_stroke_width(stroke.width);
        paint.set_color(stroke.color);
        self.canvas()
            .draw_circle((center.x, center.y), radius, &paint);
    }

    pub fn convex_polygon(&self, points: &[Vec2], fill: Color, stroke: Stroke) {
        if points.is_empty() {
            return;
        }

        let mut path_builder = PathBuilder::new();
        let first = points[0];
        path_builder.move_to(point(first));
        for next in points.iter().skip(1).copied() {
            path_builder.line_to(point(next));
        }
        path_builder.close();
        let path = path_builder.snapshot();

        if !fill.is_transparent() {
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            paint.set_style(PaintStyle::Fill);
            paint.set_color(fill);
            self.canvas().draw_path(&path, &paint);
        }
        if stroke.width > 0.0 && !stroke.color.is_transparent() {
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            paint.set_style(PaintStyle::Stroke);
            paint.set_stroke_width(stroke.width);
            paint.set_color(stroke.color);
            self.canvas().draw_path(&path, &paint);
        }
    }

    pub fn layout_no_wrap(&self, text: &str, font_id: FontId, _color: Color) -> TimelineTextLayout {
        if text.is_empty() {
            return TimelineTextLayout::zero();
        }

        let layout = text_layout(text, font_id);
        TimelineTextLayout::new(layout.size.x, layout.size.y)
    }

    pub fn layout_system_text_no_wrap(
        &self,
        text: &str,
        font_id: FontId,
        color: Color,
    ) -> TimelineTextLayout {
        if text.is_empty() {
            return TimelineTextLayout::zero();
        }

        let paragraph = crate::skia_system_font::paragraph(text, font_id.size, color);
        TimelineTextLayout::new(paragraph.longest_line(), paragraph.height())
    }

    pub fn path_filled(&self, path: &skia_safe::Path, fill: Color) {
        if fill.is_transparent() {
            return;
        }

        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(PaintStyle::Fill);
        paint.set_color(fill);
        self.canvas().draw_path(path, &paint);
    }

    pub fn path_stroke(&self, path: &skia_safe::Path, stroke: Stroke) {
        if stroke.width <= 0.0 || stroke.color.is_transparent() {
            return;
        }

        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(PaintStyle::Stroke);
        paint.set_stroke_width(stroke.width);
        paint.set_color(stroke.color);
        self.canvas().draw_path(path, &paint);
    }

    pub fn with_clip_rect(&self, rect: Rect) -> Self {
        let mut painter = self.clone();
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return painter;
        }

        painter.canvas().save();
        painter.canvas().clip_rect(
            skia_safe::Rect::from(rect),
            skia_safe::ClipOp::Intersect,
            true,
        );
        painter.restore_clip = true;
        painter
    }

    fn draw_rect_shape(&self, rect: Rect, corner_radius: f64, paint: &Paint, _stroke: bool) {
        let sk_rect = skia_safe::Rect::from(rect);
        if corner_radius > 0.0 {
            let corner_radius = corner_radius.max(0.0) as f32;
            let rounded = RRect::new_rect_xy(sk_rect, corner_radius, corner_radius);
            self.canvas().draw_rrect(rounded, paint);
            return;
        }
        self.canvas().draw_rect(sk_rect, paint);
    }
}

impl Drop for TimelinePainterInner {
    fn drop(&mut self) {
        if self.restore_clip {
            self.canvas().restore();
        }
    }
}

pub struct TimelineTextLayout {
    size: Vec2,
}

impl TimelineTextLayout {
    fn new(width: f32, height: f32) -> Self {
        Self {
            size: Vec2::new(width.max(0.0), height.max(0.0)),
        }
    }

    fn zero() -> Self {
        Self { size: Vec2::ZERO }
    }

    pub fn size(&self) -> Vec2 {
        self.size
    }
}

fn point(pos: Vec2) -> Point {
    Point::new(pos.x, pos.y)
}
