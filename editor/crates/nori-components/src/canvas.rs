use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use cached::{Cached, stores::LruCache};
use ika::{
    draw::{self, Corners, FillRule, Path, StrokeOptions},
    gpu::canvas::{Bitmap, Canvas, PreparedFill, VectorTile},
};
use ika_fonts::{
    portable,
    typography::{
        FontStyle, FontWeight, HeadingLevel, SubpixelOrder, TextRole, TextStyle, Typography,
    },
};
use lyon_path::math::point;

pub use panko::Affine2;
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
    role: TextRole,
    size: Option<f32>,
    weight: Option<FontWeight>,
    style: Option<FontStyle>,
}

impl FontId {
    fn role(role: TextRole) -> Self {
        Self {
            role,
            size: None,
            weight: None,
            style: None,
        }
    }

    pub fn body() -> Self {
        Self::role(TextRole::Body)
    }

    pub fn label() -> Self {
        Self::role(TextRole::Label)
    }

    pub fn heading(level: HeadingLevel) -> Self {
        Self::role(TextRole::Heading(level))
    }

    pub fn supporting() -> Self {
        Self::role(TextRole::Supporting)
    }

    pub fn monospace() -> Self {
        Self::role(TextRole::Monospace)
    }

    pub const fn proportional(size: f32) -> Self {
        Self {
            role: TextRole::Body,
            size: Some(size),
            weight: None,
            style: None,
        }
    }

    pub fn semibold(self) -> Self {
        self.weight(FontWeight::Semibold)
    }

    pub fn weight(mut self, weight: FontWeight) -> Self {
        self.weight = Some(weight);
        self
    }

    pub fn italic(self) -> Self {
        self.style(FontStyle::Italic)
    }

    pub fn style(mut self, style: FontStyle) -> Self {
        self.style = Some(style);
        self
    }

    pub fn width(self, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        text_layout(text, self, None).size.x
    }

    pub fn wrapped_height(self, text: &str, width: f32) -> f32 {
        text_layout_with_style(text, &self.resolve(), Some(width.max(1.)), true)
            .size
            .y
    }

    pub fn line_height(self) -> f32 {
        text_layout("", self, None).size.y
    }

    pub fn family(self, name: &str) -> TextStyle {
        let mut style = self.resolve();
        style.families = style.families.prefer(name);
        style
    }

    pub(crate) fn resolve(self) -> TextStyle {
        let mut font = TYPOGRAPHY.with_borrow(|typography| typography.resolve(self.role).clone());
        // Explicit pixels are used for canvas annotations such as timeline
        // ticks. Role-based UI fonts follow the host's text size preference.
        font.size = self.size.unwrap_or_else(|| sp(font.size)).max(1.);
        if let Some(weight) = self.weight {
            font.weight = weight;
        }
        if let Some(style) = self.style {
            font.style = style;
        }
        font
    }
}

impl From<FontId> for TextStyle {
    fn from(id: FontId) -> Self {
        id.resolve()
    }
}

struct TextOutline {
    path: Path,
    mesh: RefCell<Option<PreparedTextOutline>>,
}

struct PreparedTextOutline {
    scale: f32,
    fill: PreparedFill,
    coverage: Option<(ika::draw::Rect, VectorTile)>,
}

enum TextRun {
    Outline(TextOutline),
    Bitmap(Bitmap, Rect),
}

impl TextRun {
    fn outline(path: Path) -> Self {
        Self::Outline(TextOutline {
            path,
            mesh: RefCell::new(None),
        })
    }
}

pub(crate) struct CachedText {
    pub(crate) paragraph: portable::Paragraph,
    runs: std::cell::OnceCell<Vec<TextRun>>,
    pub(crate) size: Vec2,
    ink: Rect,
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum TextFlow {
    Ellipsize,
    Wrap,
    Block { line_height: u32, centered: bool },
}

/// A shaped block shared between measurement and paint. Lines retain the
/// original paragraph's shaping and direction, including at soft breaks.
pub struct Paragraph(Rc<CachedText>);

impl Paragraph {
    pub fn new(text: &str, font: FontId, width: f32, line_height: f32, centered: bool) -> Self {
        Self(cached_layout(
            text,
            &font.resolve(),
            Some(width.max(1.)),
            TextFlow::Block {
                line_height: line_height.to_bits(),
                centered,
            },
        ))
    }
    pub fn extent(&self) -> f32 {
        if self.0.paragraph.is_empty() || self.0.paragraph.text_len() == 0 {
            0.
        } else {
            self.0.size.y
        }
    }
    pub fn draw(&self, painter: &TimelinePainter<'_>, origin: Vec2, color: Color) {
        painter.draw_text(origin, &self.0, color);
    }
}

type TextKey = (
    String,
    u32,
    FontWeight,
    FontStyle,
    u32,
    Option<u32>,
    TextFlow,
    Arc<str>,
);
type TextCache = LruCache<TextKey, Rc<CachedText>>;
thread_local! {
    static TEXT: RefCell<(Option<ika_fonts::FontEpoch>, TextCache, String)> = RefCell::new((
        None,
        LruCache::builder().max_size(256).build().expect("valid Nori text cache"),String::new(),
    ));
}

/// Text measurements, paths and GPU-ready fills prepared during a worker
/// layout pass. The UI thread only takes ownership of completed entries.
pub struct PreparedText {
    epoch: Option<ika_fonts::FontEpoch>,
    entries: Vec<(TextKey, CachedText)>,
}

impl PreparedText {
    pub(crate) fn collect(draw: impl FnOnce()) -> Self {
        draw();
        TEXT.with_borrow_mut(|(epoch, cache, _)| {
            let entries = cache
                .key_order()
                .into_iter()
                .filter_map(|key| {
                    let layout = Rc::try_unwrap(cache.cache_remove(&key)?).ok()?;
                    Some((key, layout))
                })
                .collect();
            Self {
                epoch: *epoch,
                entries,
            }
        })
    }

    pub fn install(self) {
        if self.epoch != Some(portable::epoch()) {
            return;
        }
        TEXT.with_borrow_mut(|(epoch, cache, _)| {
            if *epoch != self.epoch {
                cache.cache_clear();
                *epoch = self.epoch;
            }
            for (key, layout) in self.entries.into_iter().rev() {
                cache.cache_get_or_set_with(key, || Rc::new(layout));
            }
        })
    }
}

thread_local! {
    static TYPOGRAPHY: RefCell<Arc<Typography>> = RefCell::default();
    static TEXT_OPTIONS: Cell<TextOptions> = Cell::default();
}

#[derive(Clone, PartialEq)]
pub struct TextEnvironment {
    typography: Arc<Typography>,
    epoch: ika_fonts::FontEpoch,
    options: TextOptions,
}

impl TextEnvironment {
    pub(crate) fn new(typography: Arc<Typography>) -> Self {
        Self {
            typography,
            epoch: portable::epoch(),
            options: TEXT_OPTIONS.get(),
        }
    }
    pub fn current() -> Self {
        Self::new(TYPOGRAPHY.with_borrow(Arc::clone))
    }
}

/// Host text settings, separate from the display's device pixel ratio.
/// Scope the same options around layout, painting and worker preflight.
#[derive(Clone, Copy, PartialEq)]
pub struct TextOptions {
    scale: f32,
    pub subpixel: Option<SubpixelOrder>,
}

impl Default for TextOptions {
    fn default() -> Self {
        Self::new(1.)
    }
}

impl TextOptions {
    pub fn new(scale: f32) -> Self {
        assert!(scale.is_finite() && scale > 0.);
        Self {
            scale,
            subpixel: None,
        }
    }

    pub fn scope<R>(self, draw: impl FnOnce() -> R) -> R {
        struct Restore(TextOptions);
        impl Drop for Restore {
            fn drop(&mut self) {
                TEXT_OPTIONS.set(self.0);
            }
        }
        let _restore = Restore(TEXT_OPTIONS.replace(self));
        draw()
    }
}

/// Scale-independent pixels, following AdwLengthUnit::SP.
pub fn sp(value: f32) -> f32 {
    value * TEXT_OPTIONS.get().scale
}

/// Apply the provider's typography during text measurement and drawing.
pub fn with_typography<R>(typography: impl Into<Arc<Typography>>, draw: impl FnOnce() -> R) -> R {
    struct Restore(Option<Arc<Typography>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            drop(TYPOGRAPHY.replace(self.0.take().expect("saved typography")));
        }
    }
    let _restore = Restore(Some(TYPOGRAPHY.replace(typography.into())));
    draw()
}

pub(crate) fn text_layout(text: &str, font: FontId, width: Option<f32>) -> Rc<CachedText> {
    text_layout_with_style(text, &font.resolve(), width, false)
}

pub(crate) fn text_layout_with_style(
    text: &str,
    font: &TextStyle,
    width: Option<f32>,
    wrap: bool,
) -> Rc<CachedText> {
    cached_layout(
        text,
        font,
        width,
        if wrap {
            TextFlow::Wrap
        } else {
            TextFlow::Ellipsize
        },
    )
}

fn cached_layout(
    text: &str,
    font: &TextStyle,
    width: Option<f32>,
    flow: TextFlow,
) -> Rc<CachedText> {
    let epoch = Some(portable::epoch());
    let width = width.map(f32::floor);
    TEXT.with_borrow_mut(|(cached_epoch, cache, scratch)| {
        if *cached_epoch != epoch {
            cache.cache_clear();
            *cached_epoch = epoch;
        }
        // The LRU owns keys on misses. On hits reuse one per-thread buffer
        // across measurement, painting, selection and cursor movement.
        scratch.clear();
        scratch.push_str(text);
        let key = (
            std::mem::take(scratch),
            font.size.to_bits(),
            font.weight,
            font.style,
            font.tracking.to_bits(),
            width.map(f32::to_bits),
            flow,
            font.families.native_names().clone(),
        );
        if let Some(layout) = cache.cache_get(&key) {
            *scratch = key.0;
            return layout.clone();
        }
        let layout = Rc::new(prepare_text(text, font, width, flow));
        cache.cache_set(key, layout.clone());
        layout
    })
}

fn prepare_text(text: &str, font: &TextStyle, width: Option<f32>, flow: TextFlow) -> CachedText {
    let shape = |text: &str| portable::ui_layout(text, font).expect("shape Nori UI text");
    let mut paragraph = match flow {
        TextFlow::Block {
            line_height,
            centered,
        } => portable::ui_text_block(
            text,
            font,
            width,
            Some(f32::from_bits(line_height)),
            centered,
        ),
        TextFlow::Wrap => portable::ui_paragraph(text, font, width),
        TextFlow::Ellipsize => portable::ui_layout(text, font),
    }
    .expect("shape Nori UI text");
    if let Some(width) =
        width.filter(|width| flow == TextFlow::Ellipsize && paragraph.full_width() > *width)
    {
        let ellipsis = "…";
        let ellipsis_width = shape(ellipsis).full_width();
        let fit = (width - ellipsis_width).max(0.0);
        let cursor = portable::Cursor::from_point(
            &paragraph,
            if paragraph.is_rtl() {
                paragraph.full_width() - fit
            } else {
                fit
            },
            0.0,
        );
        let mut end = cursor.index().min(text.len());
        loop {
            paragraph = shape(&format!("{}{ellipsis}", &text[..end]));
            if paragraph.full_width() <= width || end == 0 {
                break;
            }
            end = text[..end]
                .char_indices()
                .next_back()
                .map_or(0, |(index, _)| index);
        }
    }
    let size = vec2(paragraph.full_width(), paragraph.height());
    CachedText {
        paragraph,
        size,
        runs: Default::default(),
        ink: Rect::from_min_size(Vec2::ZERO, size),
    }
}

fn prepare_runs(paragraph: &portable::Paragraph) -> Vec<TextRun> {
    let mut runs = Vec::new();
    portable::visit_runs(paragraph, None, 4 * 1024 * 1024, |_, glyphs| {
        match glyphs {
            portable::GlyphDrawing::Outline(outline) => {
                runs.push(TextRun::outline(draw::outline(outline)))
            }
            portable::GlyphDrawing::Raster(glyph) => {
                if let Some((bitmap, units_scale)) = glyph.bitmap()
                    && !matches!(bitmap.data, portable::BitmapData::Mask(_))
                {
                    let scale = vec2(glyph.size / bitmap.ppem_x, glyph.size / bitmap.ppem_y);
                    let size = vec2(bitmap.width as f32, bitmap.height as f32) * scale;
                    let mut origin = Vec2::from_array(glyph.position)
                        + vec2(bitmap.bearing_x, -bitmap.bearing_y) * units_scale
                        + vec2(bitmap.inner_bearing_x, -bitmap.inner_bearing_y) * scale;
                    if bitmap.placement_origin == portable::BitmapOrigin::BottomLeft {
                        origin.y -= size.y;
                    }
                    runs.push(TextRun::Bitmap(
                        ika::portable_text::glyph_bitmap(bitmap, Color::WHITE)?,
                        Rect::from_min_size(origin, size),
                    ));
                } else {
                    runs.push(TextRun::outline(draw::outline(&glyph.fallback_outline()?)));
                }
            }
        }
        Ok(())
    })
    .expect("draw Nori UI text");
    runs
}

pub struct TimelinePainter<'a> {
    canvas: &'a Canvas,
    restore_clip: bool,
    text_background: Option<Color>,
    continuous: bool,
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
            text_background: self.text_background,
            continuous: self.continuous,
        }
    }
}

impl<'a> TimelinePainter<'a> {
    pub fn new(canvas: &'a Canvas) -> Self {
        Self {
            canvas,
            restore_clip: false,
            text_background: None,
            continuous: false,
        }
    }

    pub fn themed(canvas: &'a Canvas, theme: &impl crate::Theme) -> Self {
        Self::new(canvas).with_theme(theme)
    }

    pub(crate) fn with_theme(mut self, theme: &impl crate::Theme) -> Self {
        self.continuous = theme.continuous_corners();
        self
    }

    /// Fully rounded controls keep circular ends regardless of the theme.
    pub fn corners(&self, rect: Rect, radius: f32) -> Corners {
        if self.continuous {
            Corners::smooth(radius, rect.size().min_element())
        } else {
            Corners::Round(radius)
        }
    }

    pub fn on_text_background(&self, background: Color) -> Self {
        Self {
            text_background: Some(background),
            ..self.clone()
        }
    }

    pub fn canvas(&self) -> &'a Canvas {
        self.canvas
    }

    pub fn rect_filled(&self, rect: Rect, corner_radius: impl CornerRadius, fill: Color) {
        self.canvas.rect(
            ika_rect(rect),
            self.corners(rect, corner_radius.into_f32()),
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
        self.canvas.border(
            ika_rect(rect),
            self.corners(rect, corner_radius.into_f32()),
            stroke.width,
            stroke.color,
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
        font: impl Into<TextStyle>,
        color: Color,
    ) {
        let text = text.as_ref();
        if text.is_empty() || bounds.width() <= 0.0 || color.is_transparent() {
            return;
        }
        let style = font.into();
        let natural = text_layout_with_style(text, &style, None, false);
        // Compare logical advances before quantizing the cache key. Subtracting a
        // measured run from a right edge can lose a fraction of a pixel.
        let layout = if natural.size.x <= bounds.width() + 1. / 64. {
            natural
        } else {
            text_layout_with_style(text, &style, Some(bounds.width()), false)
        };
        let origin = vec2(bounds.min.x, bounds.center().y - layout.size.y * 0.5);
        self.draw_text(origin, &layout, color);
    }

    pub(crate) fn draw_text(&self, origin: Vec2, layout: &CachedText, color: Color) {
        if color.is_transparent() {
            return;
        }
        let transform = self.canvas.local_to_device();
        let aligned = transform.matrix2.x_axis.y == 0.0 && transform.matrix2.y_axis.x == 0.0;
        let mut origin = origin;
        if aligned && transform.matrix2.y_axis.y > 0. {
            // Like GSK, align the baseline in device pixels, preserving the
            // shaped horizontal advances and fractional scrolling position.
            let baseline = transform
                .transform_point2(origin + Vec2::Y * portable::first_baseline(&layout.paragraph))
                .y;
            origin.y += (baseline.round() - baseline) / transform.matrix2.y_axis.y;
        }
        self.canvas.save();
        self.canvas.translate(origin);
        let scale = self.canvas.pixel_scale();
        let lcd = TEXT_OPTIONS
            .get()
            .subpixel
            .zip(self.text_background)
            .filter(|_| aligned && scale.x.fract() == 0.0 && scale.y.fract() == 0.0);
        for run in layout.runs.get_or_init(|| prepare_runs(&layout.paragraph)) {
            match run {
                TextRun::Outline(outline) => {
                    // The mask resolve filter spans four texels per device pixel.
                    // Never keep a 2x mask after a spring overshoots 1x by a few percent.
                    let required_scale = (scale.max_element().max(1.) * 4.).round() / 4.;
                    let mut mesh = outline.mesh.borrow_mut();
                    if mesh
                        .as_ref()
                        .is_none_or(|prepared| prepared.scale != required_scale)
                    {
                        let scale = required_scale;
                        let fill =
                            PreparedFill::for_coverage(&outline.path, FillRule::NonZero, scale)
                                .expect("tessellate UI text");
                        let coverage = fill.coverage_tile(scale);
                        *mesh = Some(PreparedTextOutline {
                            scale,
                            fill,
                            coverage,
                        });
                    }
                    let prepared = mesh.as_ref().expect("prepared UI text");
                    if let Some((order, background)) = lcd {
                        let axis = match order {
                            SubpixelOrder::Rgb => Vec2::X,
                            SubpixelOrder::Bgr => -Vec2::X,
                            SubpixelOrder::VerticalRgb => Vec2::Y,
                            SubpixelOrder::VerticalBgr => -Vec2::Y,
                        };
                        self.canvas
                            .fill_subpixel(&prepared.fill, color, background, axis);
                    } else if !prepared
                        .coverage
                        .as_ref()
                        .is_some_and(|(bounds, tile)| self.canvas.tint_tile(*bounds, tile, color))
                    {
                        self.canvas.fill_prepared(&prepared.fill, color);
                    }
                }
                TextRun::Bitmap(bitmap, bounds) => {
                    self.canvas.image(ika_rect(*bounds), bitmap, color.a)
                }
            }
        }
        self.canvas.restore();
    }

    pub fn line_segment(&self, segment: [Vec2; 2], stroke: Stroke) {
        self.line_segments(&segment, stroke);
    }

    pub fn line_segments(&self, segments: &[Vec2], stroke: Stroke) {
        self.stroke_segments(segments.as_chunks::<2>().0.iter().copied(), stroke);
    }

    /// Batch independent lines without materializing a second vertex buffer.
    pub fn stroke_segments(&self, segments: impl IntoIterator<Item = [Vec2; 2]>, stroke: Stroke) {
        if stroke.width <= 0.0 || stroke.color.is_transparent() {
            return;
        }
        let mut segments = segments.into_iter().peekable();
        if segments.peek().is_none() {
            return;
        }
        let mut path = Path::builder();
        for [start, end] in segments {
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
        let outer = radius + stroke.width * 0.5;
        self.canvas.border(
            ika_rect(Rect::from_center_size(center, Vec2::splat(outer * 2.))),
            outer,
            stroke.width,
            stroke.color,
        );
    }

    pub fn polygon_filled(&self, points: &[Vec2], fill: Color) {
        self.convex_polygon(points, fill, Stroke::none());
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
        if stroke.width > 0. {
            self.path_stroke(&path, stroke);
        }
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
