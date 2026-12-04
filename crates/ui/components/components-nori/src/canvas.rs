use std::{cell::RefCell, rc::Rc};

use cached::{Cached, stores::LruCache};
use ika::{
    draw::{self, Corners, FillRule, Path, StrokeOptions},
    fonts::{Font, native::shaping},
    gpu::canvas::{Bitmap, Canvas},
};
use lyon_path::{Winding, math::point};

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
    Outline(Path, f32),
    Color {
        paragraph: pango::Layout,
        cache: RefCell<Option<(Color, Bitmap, Rect)>>,
    },
}

struct CachedText {
    glyphs: Glyphs,
    size: Vec2,
    ink: Rect,
}

type TextCache = LruCache<(String, u32, Option<u32>), Rc<CachedText>>;

fn text_layout(text: &str, font: FontId, width: Option<f32>) -> Rc<CachedText> {
    thread_local! {
        static TEXT: RefCell<(Option<ika::fonts::FontEpoch>, TextCache)> = RefCell::new((
            None,
            LruCache::builder().max_size(256).build().expect("valid Nori text cache"),
        ));
    }
    let epoch = ika::fonts::native::system_font_epoch();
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
                || Rc::new(prepare_text(text, font, width)),
            )
            .clone()
    })
}

fn prepare_text(text: &str, font: FontId, width: Option<f32>) -> CachedText {
    let options = shaping::Options::new(f64::from(font.size.max(1.0)));
    let native = shaping::layout(&Font::default(), text, &options).expect("shape Nori label");
    let paragraph = native.layout().copy();
    if let Some(width) = width {
        paragraph.set_width((width.floor().max(1.0) * pango::SCALE as f32) as i32);
        paragraph.set_height(-1);
        paragraph.set_ellipsize(pango::EllipsizeMode::End);
    }
    let (ink, logical) = paragraph.extents();
    let scale = pango::SCALE as f32;
    let ink = Rect::from_xywh(
        ink.x() as f32 / scale,
        ink.y() as f32 / scale,
        ink.width() as f32 / scale,
        ink.height() as f32 / scale,
    );
    let size = vec2(logical.width() as f32, logical.height() as f32) / scale;
    let glyphs = if native.metrics.color_glyphs {
        Glyphs::Color {
            paragraph,
            cache: RefCell::default(),
        }
    } else if width.is_some() {
        let outline =
            shaping::paragraph_outline(&paragraph).expect("outline ellipsized Nori label");
        Glyphs::Outline(draw::outline(&outline), 0.0)
    } else {
        let shaped = native.shaped().expect("outline Nori label");
        Glyphs::Outline(draw::outline(&shaped.outline), -shaped.origin[1] as f32)
    };
    CachedText { glyphs, size, ink }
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
        let offset = align.origin(pos, &layout) - pos;
        self.canvas.save();
        self.canvas.transform(Affine2::from_scale_angle_translation(
            Vec2::ONE,
            rotation_degrees.to_radians(),
            pos,
        ));
        self.draw_text(offset, &layout, color);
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

    fn draw_text(&self, origin: Vec2, layout: &CachedText, color: Color) {
        self.canvas.save();
        self.canvas.translate(origin);
        match &layout.glyphs {
            Glyphs::Outline(path, baseline) => {
                self.canvas.translate(Vec2::Y * *baseline);
                self.path_filled(path, color);
            }
            Glyphs::Color { paragraph, cache } => {
                let mut cache = cache.borrow_mut();
                let ink = color.with_alpha(1.0);
                if cache.as_ref().is_none_or(|(cached, ..)| *cached != ink) {
                    *cache = ika::fonts::native::rasterize(paragraph, ink.to_array())
                        .expect("rasterize Nori color glyphs")
                        .map(|raster| {
                            let (bitmap, bounds) = glyph_bitmap(raster);
                            (ink, bitmap, bounds)
                        });
                }
                if let Some((_, bitmap, bounds)) = cache.as_ref() {
                    self.canvas.image(ika_rect(*bounds), bitmap, color.a);
                }
            }
        }
        self.canvas.restore();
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

pub(crate) fn glyph_bitmap(raster: ika_fonts::native::RasterizedText) -> (Bitmap, Rect) {
    let mut pixels = raster.pixels;
    for pixel in pixels.as_chunks_mut::<4>().0 {
        *pixel = Color::from(*pixel).unpremultiply().to_array();
    }
    let bitmap = Bitmap::new(raster.size, pixels).expect("valid color glyph bitmap");
    let bounds = Rect::from_min_size(
        Vec2::from(raster.origin.map(|value| value as f32)),
        Vec2::from(raster.size.map(|value| value as f32)),
    );
    (bitmap, bounds)
}
