use std::{cell::RefCell, rc::Rc};

use cached::{Cached, stores::LruCache};
use ika::{
    draw::{self, Corners, FillRule, Path, StrokeOptions},
    fonts::native,
    gpu::canvas::{Bitmap, Canvas, ImageSampling},
};
use lyon_path::{Winding, math::point};
use pango::prelude::FontMapExt;

use panko::Affine2;
pub use panko::Color;
pub use panko_geometry::{Rect, UVec2, Vec2, vec2};

#[derive(Clone, Copy)]
pub struct Stroke {
    pub width: f32,
    pub color: Color,
}

impl Stroke {
    pub fn none() -> Self {
        Self::new(0.0, Color::TRANSPARENT)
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

    fn origin(self, position: Vec2, layout: &CachedText) -> Vec2 {
        match self {
            Self::LeftTop => position,
            Self::LeftCenter => position - vec2(layout.ink.min.x, layout.ink.center().y),
            Self::CenterCenter => position - layout.size * 0.5,
        }
    }
}

#[derive(Clone, Copy)]
pub struct FontId {
    size: f32,
}

impl FontId {
    pub fn proportional(size: f32) -> Self {
        Self { size }
    }

    pub fn width(self, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        text_layout(text, self, None).size.x
    }
}

enum Glyphs {
    Outline(Path),
    Bitmap {
        bitmap: Bitmap,
        bounds: Rect,
        reduced: bool,
    },
}

struct CachedText {
    paragraph: pango::Layout,
    glyphs: RefCell<GlyphCache>,
    size: Vec2,
    ink: Rect,
}

type TextCache = LruCache<(String, u32, Option<u32>), Rc<CachedText>>;
type GlyphCache = LruCache<([u32; 4], [u32; 2]), Glyphs>;

fn text_layout(text: &str, font: FontId, width: Option<f32>) -> Rc<CachedText> {
    thread_local! {
        static TEXT: RefCell<(Option<u32>, TextCache)> = RefCell::new((
            None,
            LruCache::builder().max_size(256).build().expect("valid Nori text cache"),
        ));
    }
    let map = native::PlatformFontMap::default();
    let epoch = Some(map.serial());
    let width = width.map(f32::floor);
    TEXT.with_borrow_mut(|(cached_epoch, cache)| {
        if *cached_epoch != epoch {
            cache.cache_clear();
            *cached_epoch = epoch;
        }
        cache
            .cache_get_or_set_with(
                (
                    text.to_owned(),
                    font.size.to_bits(),
                    width.map(f32::to_bits),
                ),
                || Rc::new(prepare_text(&map, text, font, width)),
            )
            .clone()
    })
}

fn prepare_text(map: &pango::FontMap, text: &str, font: FontId, width: Option<f32>) -> CachedText {
    let paragraph =
        native::ui_layout(map, text, font.size.max(1.0), width).expect("shape Nori label");
    let (ink, logical) = paragraph.extents();
    let scale = pango::SCALE as f32;
    let ink = Rect::from_xywh(
        ink.x() as f32 / scale,
        ink.y() as f32 / scale,
        ink.width() as f32 / scale,
        ink.height() as f32 / scale,
    );
    let size = vec2(logical.width() as f32, logical.height() as f32) / scale;
    CachedText {
        paragraph,
        glyphs: RefCell::new(
            LruCache::builder()
                .max_size(2)
                .build()
                .expect("valid Ika label texture cache"),
        ),
        size,
        ink,
    }
}

pub struct TimelinePainter<'a> {
    canvas: &'a Canvas,
    restore_clip: bool,
}

pub trait CornerRadius {
    fn into_f32(self) -> f32;
}

macro_rules! corner_radius {
    ($($number:ty),+ $(,)?) => {$(
        impl CornerRadius for $number {
            fn into_f32(self) -> f32 {
                self as f32
            }
        }
    )+};
}

corner_radius!(f64, f32, i32, u8);

impl Clone for TimelinePainter<'_> {
    fn clone(&self) -> Self {
        Self {
            canvas: self.canvas,
            restore_clip: false,
        }
    }
}

impl<'a> TimelinePainter<'a> {
    pub fn new(canvas: &'a Canvas) -> Self {
        Self {
            canvas,
            restore_clip: false,
        }
    }

    pub fn canvas(&self) -> &'a Canvas {
        self.canvas
    }

    pub fn rect_filled(&self, rect: Rect, corner_radius: impl CornerRadius, fill: Color) {
        self.canvas.rect(
            ika_rect(rect),
            Corners::Round(corner_radius.into_f32()),
            fill,
        );
    }

    pub fn rect_stroke(
        &self,
        rect: Rect,
        corner_radius: impl CornerRadius,
        stroke: Stroke,
        _kind: StrokeKind,
    ) {
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return;
        }
        self.path_stroke(
            &draw::rounded_rect(ika_rect(rect), corner_radius.into_f32()),
            stroke,
        );
    }

    pub fn text(
        &self,
        pos: Vec2,
        align: Align2,
        text: impl AsRef<str>,
        font: FontId,
        color: Color,
    ) {
        self.text_rotated(pos, align, text, font, color, 0.0);
    }

    pub fn text_rotated(
        &self,
        pos: Vec2,
        align: Align2,
        text: impl AsRef<str>,
        font: FontId,
        color: Color,
        rotation_degrees: f32,
    ) {
        let text = text.as_ref();
        if text.is_empty() || color.is_transparent() {
            return;
        }
        let layout = text_layout(text, font, None);
        let origin = align.origin(pos, &layout);
        if rotation_degrees == 0.0 {
            self.draw_text(origin, &layout, color);
            return;
        }
        self.canvas.save();
        self.canvas.transform(Affine2::from_scale_angle_translation(
            Vec2::ONE,
            rotation_degrees.to_radians(),
            pos,
        ));
        self.draw_text(origin - pos, &layout, color);
        self.canvas.restore();
    }

    pub fn system_text(&self, pos: Vec2, text: impl AsRef<str>, font: FontId, color: Color) {
        let text = text.as_ref();
        if !text.is_empty() && !color.is_transparent() {
            self.draw_text(pos, &text_layout(text, font, None), color);
        }
    }

    pub fn system_text_ellipsized(
        &self,
        bounds: Rect,
        text: impl AsRef<str>,
        font: FontId,
        color: Color,
    ) {
        let text = text.as_ref();
        if text.is_empty() || bounds.width() <= 0.0 || color.is_transparent() {
            return;
        }
        let layout = text_layout(text, font, Some(bounds.width()));
        let origin = vec2(bounds.min.x, bounds.center().y - layout.size.y * 0.5);
        self.draw_text(origin, &layout, color);
    }

    fn draw_text(&self, mut origin: Vec2, layout: &CachedText, color: Color) {
        let scale = self.canvas.pixel_scale();
        if layout.ink.size().min_element() <= 0.0
            || !scale.is_finite()
            || scale.min_element() <= 0.0
        {
            return;
        }
        let transform = self.canvas.local_to_device();
        let axes = transform.matrix2;
        let sampling = if axes.x_axis.y == 0.0 && axes.y_axis.x == 0.0 {
            let device = transform.transform_point2(origin);
            origin += (device.round() - device) / vec2(axes.x_axis.x, axes.y_axis.y);
            ImageSampling::Nearest
        } else {
            ImageSampling::Linear
        };
        let ink = color.with_alpha(1.0);
        let mut cache = layout.glyphs.borrow_mut();
        let key = (
            ink.to_array().map(f32::to_bits),
            scale.to_array().map(f32::to_bits),
        );
        match cache.cache_get_or_set_with(key, || rasterize_label(layout, scale, ink)) {
            Glyphs::Bitmap {
                bitmap,
                bounds,
                reduced,
            } => {
                let bounds = bounds.translated(origin);
                let sampling = if *reduced {
                    ImageSampling::Linear
                } else {
                    sampling
                };
                self.canvas
                    .image_sampled(ika_rect(bounds), bitmap, color.a, sampling);
            }
            Glyphs::Outline(path) => {
                self.canvas.save();
                self.canvas.translate(origin);
                self.path_filled(path, color);
                self.canvas.restore();
            }
        }
    }

    pub fn line_segment(&self, segment: [Vec2; 2], stroke: Stroke) {
        self.line_segments(&segment, stroke);
    }

    pub fn line_segments(&self, segments: &[Vec2], stroke: Stroke) {
        if segments.len() < 2 || stroke.width <= 0.0 || stroke.color.is_transparent() {
            return;
        }
        let mut path = Path::builder();
        for [start, end] in segments.as_chunks::<2>().0 {
            path.begin(point(start.x, start.y));
            path.line_to(point(end.x, end.y));
            path.end(false);
        }
        self.path_stroke(&path.build(), stroke);
    }

    pub fn circle_filled(&self, center: Vec2, radius: f32, fill: Color) {
        self.canvas.circle(center, radius, fill);
    }

    pub fn circle_stroke(&self, center: Vec2, radius: f32, stroke: Stroke) {
        if radius <= 0.0 {
            return;
        }
        let mut path = Path::builder();
        path.add_circle(point(center.x, center.y), radius, Winding::Positive);
        self.path_stroke(&path.build(), stroke);
    }

    pub fn convex_polygon(&self, points: &[Vec2], fill: Color, stroke: Stroke) {
        let Some((first, rest)) = points.split_first() else {
            return;
        };
        let mut path = Path::builder();
        path.begin(point(first.x, first.y));
        for next in rest {
            path.line_to(point(next.x, next.y));
        }
        path.end(true);
        let path = path.build();
        self.path_filled(&path, fill);
        self.path_stroke(&path, stroke);
    }

    pub fn layout_no_wrap(&self, text: &str, font: FontId, _color: Color) -> TimelineTextLayout {
        TimelineTextLayout {
            size: if text.is_empty() {
                Vec2::ZERO
            } else {
                text_layout(text, font, None).size
            },
        }
    }

    pub fn layout_system_text_no_wrap(
        &self,
        text: &str,
        font: FontId,
        color: Color,
    ) -> TimelineTextLayout {
        self.layout_no_wrap(text, font, color)
    }

    pub fn path_filled(&self, path: &Path, fill: Color) {
        self.canvas.fill(path, fill, FillRule::NonZero);
    }

    pub fn path_stroke(&self, path: &Path, stroke: Stroke) {
        self.canvas.stroke(
            path,
            stroke.color,
            StrokeOptions::default().with_line_width(stroke.width),
        );
    }

    pub fn with_clip_rect(&self, rect: Rect) -> Self {
        let mut painter = self.clone();
        if rect.width() > 0.0 && rect.height() > 0.0 {
            self.canvas.save();
            self.canvas.clip_rect(ika_rect(rect), Corners::Round(0.0));
            painter.restore_clip = true;
        }
        painter
    }
}

impl Drop for TimelinePainter<'_> {
    fn drop(&mut self) {
        if self.restore_clip {
            self.canvas.restore();
        }
    }
}

pub struct TimelineTextLayout {
    size: Vec2,
}

impl TimelineTextLayout {
    pub fn size(&self) -> Vec2 {
        self.size
    }
}

pub fn ika_rect(bounds: Rect) -> draw::Rect {
    draw::rect([bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y])
}

fn rasterize_label(layout: &CachedText, scale: Vec2, color: Color) -> Glyphs {
    const PAD: f32 = 1.0;
    const MAX_SIDE: f32 = 4096.0 - 2.0 * (PAD + 1.0);
    const MAX_PIXELS: f32 = 256.0 * 1024.0;
    let extent = layout.ink.size() * scale;
    let fit = (MAX_SIDE / extent.max_element())
        .min((MAX_PIXELS / (extent.x * extent.y)).sqrt())
        .min(1.0);
    let reduced = fit < 1.0;
    if reduced
        && !layout
            .paragraph
            .lines_readonly()
            .iter()
            .flat_map(pango::LayoutLine::runs)
            .any(|run| {
                run.glyph_string()
                    .glyph_info()
                    .iter()
                    .any(native::glyph_is_color)
            })
    {
        // Large outlines stay sharp without requiring oversized textures.
        let outline =
            native::shaping::paragraph_outline(&layout.paragraph).expect("outline large Ika label");
        return Glyphs::Outline(draw::outline(&outline));
    }

    let scale = scale * fit;
    // Leave room for hinting and texture filtering beyond the measured ink.
    let start = (layout.ink.min * scale).floor() - Vec2::splat(PAD);
    let end = (layout.ink.max * scale).ceil() + Vec2::splat(PAD);
    let size = end - start;
    let raster = native::rasterize_region(
        &layout.paragraph,
        [start.x as i32, start.y as i32, size.x as i32, size.y as i32],
        color.to_array(),
        |cairo| cairo.scale(f64::from(scale.x), f64::from(scale.y)),
    )
    .expect("rasterize Ika label")
    .expect("positive Ika label bitmap dimensions");
    let (bitmap, bounds) = glyph_bitmap(raster);
    Glyphs::Bitmap {
        bitmap,
        bounds: Rect::from_min_max(bounds.min / scale, bounds.max / scale),
        reduced,
    }
}

pub(crate) fn glyph_bitmap(raster: ika_fonts::native::RasterizedText) -> (Bitmap, Rect) {
    let bitmap =
        Bitmap::from_premultiplied(raster.size, raster.pixels).expect("valid glyph bitmap");
    let bounds = Rect::from_min_size(
        Vec2::from(raster.origin.map(|value| value as f32)),
        Vec2::from(raster.size.map(|value| value as f32)),
    );
    (bitmap, bounds)
}
