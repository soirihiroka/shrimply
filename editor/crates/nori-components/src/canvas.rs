use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use cached::{Cached, stores::LruCache};
use ika::{
    draw::{self, Corners, FillRule, Path, StrokeOptions},
    gpu::canvas::Canvas,
    portable_text::{PreparedParagraph, TextRun},
};
use ika_fonts::{
    portable,
    typography::{
        FontStyle, FontWeight, HeadingLevel, SubpixelOrder, TextRole, TextStyle, Typography,
    },
};
use lyon_path::math::point;

pub use panko::{Affine2, Color};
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
    const fn role(role: TextRole) -> Self {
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
            0.0
        } else {
            text_layout(text, self, None).size.x
        }
    }

    pub fn wrapped_height(self, text: &str, width: f32) -> f32 {
        cached_layout_font(text, self, Some(width.max(1.)), TextFlow::Wrap)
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

    fn with_resolved<R>(self, f: impl FnOnce(&TextStyle, f32, FontWeight, FontStyle) -> R) -> R {
        TYPOGRAPHY.with_borrow(|typography| {
            let base = typography.resolve(self.role);
            let size = self.size.unwrap_or_else(|| sp(base.size)).max(1.);
            f(
                base,
                size,
                self.weight.unwrap_or(base.weight),
                self.style.unwrap_or(base.style),
            )
        })
    }

    pub(crate) fn resolved_size(self) -> f32 {
        self.with_resolved(|_, size, _, _| size)
    }

    pub(crate) fn resolve(self) -> TextStyle {
        self.with_resolved(|base, size, weight, style| TextStyle {
            families: base.families.clone(),
            size,
            weight,
            style,
            tracking: base.tracking,
        })
    }

    pub(crate) fn sync_style(self, target: &mut TextStyle) {
        self.with_resolved(|base, size, weight, style| {
            if target.size != size
                || target.weight != weight
                || target.style != style
                || target.tracking != base.tracking
                || (!Arc::ptr_eq(target.families.native_names(), base.families.native_names())
                    && target.families != base.families)
            {
                *target = TextStyle {
                    families: base.families.clone(),
                    size,
                    weight,
                    style,
                    tracking: base.tracking,
                };
            }
        });
    }
}

impl From<FontId> for TextStyle {
    fn from(id: FontId) -> Self {
        id.resolve()
    }
}

pub(crate) struct CachedText {
    pub(crate) paragraph: portable::Paragraph,
    runs: RefCell<Option<PreparedParagraph>>,
    pub(crate) size: Vec2,
    ink: Rect,
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub(crate) enum TextFlow {
    Ellipsize,
    Wrap,
    Block { line_height: u32, centered: bool },
}

/// A shaped block shared between measurement and paint. Lines retain the
/// original paragraph's shaping and direction, including at soft breaks.
pub struct Paragraph(Rc<CachedText>);

impl Paragraph {
    pub fn new(text: &str, font: FontId, width: f32, line_height: f32, centered: bool) -> Self {
        Self(cached_layout_font(
            text,
            font,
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
    static TEXT: RefCell<(Option<ika_fonts::FontEpoch>, TextCache, String, Option<Arc<str>>)> = RefCell::new((
        None,
        LruCache::builder().max_size(512).build().expect("valid Nori text cache"),
        String::new(),
        None,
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
        TEXT.with_borrow_mut(|(epoch, cache, _, _)| {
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
        TEXT.with_borrow_mut(|(epoch, cache, _, _)| {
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

#[derive(Clone)]
pub struct TextEnvironment {
    typography: Arc<Typography>,
    epoch: ika_fonts::FontEpoch,
    options: TextOptions,
}

impl PartialEq for TextEnvironment {
    fn eq(&self, other: &Self) -> bool {
        self.epoch == other.epoch
            && self.options == other.options
            && (Arc::ptr_eq(&self.typography, &other.typography)
                || self.typography == other.typography)
    }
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

    pub(crate) fn matches_typography(&self, typography: &Arc<Typography>) -> bool {
        self.epoch == portable::epoch()
            && self.options == TEXT_OPTIONS.get()
            && (Arc::ptr_eq(&self.typography, typography) || self.typography == *typography)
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

struct Restore<F: FnOnce()>(Option<F>);
impl<F: FnOnce()> Drop for Restore<F> {
    fn drop(&mut self) {
        if let Some(f) = self.0.take() {
            f();
        }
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
        let prev = TEXT_OPTIONS.replace(self);
        let _restore = Restore(Some(move || TEXT_OPTIONS.set(prev)));
        draw()
    }
}

/// Scale-independent pixels, following AdwLengthUnit::SP.
pub fn sp(value: f32) -> f32 {
    value * TEXT_OPTIONS.get().scale
}

/// Apply the provider's typography during text measurement and drawing.
pub fn with_typography<R>(typography: impl Into<Arc<Typography>>, draw: impl FnOnce() -> R) -> R {
    let typography = typography.into();
    if TYPOGRAPHY.with_borrow(|current| Arc::ptr_eq(current, &typography)) {
        return draw();
    }
    let prev = TYPOGRAPHY.replace(typography);
    let _restore = Restore(Some(move || drop(TYPOGRAPHY.replace(prev))));
    draw()
}

pub(crate) fn text_layout(text: &str, font: FontId, width: Option<f32>) -> Rc<CachedText> {
    cached_layout_font(text, font, width, TextFlow::Ellipsize)
}

pub(crate) fn text_layout_with_style(
    text: &str,
    font: &TextStyle,
    width: Option<f32>,
    wrap: bool,
) -> Rc<CachedText> {
    cached_layout_parts(
        text,
        font.size,
        font.weight,
        font.style,
        font.tracking,
        font.families.native_names(),
        width,
        if wrap {
            TextFlow::Wrap
        } else {
            TextFlow::Ellipsize
        },
        || font.clone(),
    )
}

pub(crate) fn cached_layout_font(
    text: &str,
    font: FontId,
    width: Option<f32>,
    flow: TextFlow,
) -> Rc<CachedText> {
    font.with_resolved(|base, size, weight, style| {
        cached_layout_parts(
            text,
            size,
            weight,
            style,
            base.tracking,
            base.families.native_names(),
            width,
            flow,
            || TextStyle {
                families: base.families.clone(),
                size,
                weight,
                style,
                tracking: base.tracking,
            },
        )
    })
}

fn ellipsize_with(
    width: f32,
    mut shape: impl FnMut(Option<f32>) -> Rc<CachedText>,
) -> Rc<CachedText> {
    let natural = shape(None);
    if natural.size.x <= width + 1. / 64. {
        natural
    } else {
        shape(Some(width))
    }
}

pub(crate) fn ellipsized_layout_font(text: &str, font: FontId, width: f32) -> Rc<CachedText> {
    ellipsize_with(width, |w| text_layout(text, font, w))
}

#[allow(clippy::too_many_arguments)]
fn cached_layout_parts(
    text: &str,
    size: f32,
    weight: FontWeight,
    style: FontStyle,
    tracking: f32,
    native_names: &Arc<str>,
    width: Option<f32>,
    flow: TextFlow,
    make_style: impl FnOnce() -> TextStyle,
) -> Rc<CachedText> {
    let epoch = Some(portable::epoch());
    let width = width.map(f32::floor);
    TEXT.with_borrow_mut(|(cached_epoch, cache, scratch, scratch_names)| {
        if *cached_epoch != epoch {
            cache.cache_clear();
            *cached_epoch = epoch;
        }
        scratch.clear();
        scratch.push_str(text);
        let names = if scratch_names
            .as_ref()
            .is_some_and(|cached| Arc::ptr_eq(cached, native_names))
        {
            scratch_names.take().unwrap()
        } else {
            Arc::clone(native_names)
        };
        let key = (
            std::mem::take(scratch),
            size.to_bits(),
            weight,
            style,
            tracking.to_bits(),
            width.map(f32::to_bits),
            flow,
            names,
        );
        if let Some(layout) = cache.cache_get(&key) {
            *scratch = key.0;
            *scratch_names = Some(key.7);
            return layout.clone();
        }
        let resolved = make_style();
        let layout = Rc::new(prepare_text(text, &resolved, width, flow));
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
        let fit = (width - shape(ellipsis).full_width()).max(0.0);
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
        let mut buf = String::with_capacity(end + ellipsis.len());
        loop {
            buf.clear();
            buf.push_str(&text[..end]);
            buf.push_str(ellipsis);
            paragraph = shape(&buf);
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
            fn into_f32(self) -> f32 { self as f32 }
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
        corners(radius, rect.size().min_element(), self.continuous)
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
        if fill.is_transparent() || rect.width() <= 0.0 || rect.height() <= 0.0 {
            return;
        }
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
        if stroke.width <= 0.0
            || stroke.color.is_transparent()
            || rect.width() <= 0.0
            || rect.height() <= 0.0
        {
            return;
        }
        self.canvas.border(
            ika_rect(rect),
            self.corners(rect, corner_radius.into_f32()),
            stroke.width,
            stroke.color,
        );
    }

    pub fn rect_bordered(
        &self,
        rect: Rect,
        corner_radius: impl CornerRadius + Copy,
        fill: Color,
        border: Color,
    ) {
        self.rect_filled(rect, corner_radius, fill);
        self.rect_stroke(
            rect,
            corner_radius,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
    }

    pub fn focus_ring(&self, rect: Rect, radius: f32, color: Color) {
        self.rect_stroke(rect, radius, Stroke::new(2.0, color), StrokeKind::Inside);
    }

    pub(crate) fn offset_shadows(
        &self,
        rect: Rect,
        radius: f32,
        base: Color,
        layers: &[(f32, f32, f32, f32)],
    ) {
        let bounds = ika_rect(rect);
        for &(y, spread, blur, alpha) in layers {
            self.canvas.offset_shadow(
                bounds,
                radius,
                vec2(0., y),
                spread,
                blur,
                base.alpha_multiply(alpha),
            );
        }
    }

    pub fn linear_gradient<const N: usize>(
        &self,
        rect: Rect,
        vertical: bool,
        corners: Corners,
        stops: [(f32, Color); N],
    ) {
        let end = if vertical {
            vec2(rect.left(), rect.bottom())
        } else {
            vec2(rect.right(), rect.top())
        };
        let axis = ika::gpu::scene::Brush::linear_axis(rect.min, end, Affine2::IDENTITY);
        let stops = stops
            .into_iter()
            .map(|(t, c)| {
                let [r, g, b, a] = c.to_array();
                [r, g, b, a, t]
            })
            .collect();
        self.canvas.rect_brush(
            ika_rect(rect),
            corners,
            ika::gpu::scene::Brush::linear(stops, axis, Default::default()),
        );
    }

    fn draw_ellipsized_core(
        &self,
        bounds: Rect,
        text: &str,
        color: Color,
        centered: bool,
        clip: Option<Rect>,
        shape: impl FnMut(Option<f32>) -> Rc<CachedText>,
    ) -> f32 {
        if text.is_empty() || bounds.width() <= 0.0 || color.is_transparent() {
            return 0.0;
        }
        let layout = ellipsize_with(bounds.width(), shape);
        let x = if centered {
            bounds.center().x - layout.size.x.ceil().min(bounds.width()) * 0.5
        } else {
            bounds.min.x
        };
        let origin = vec2(x, bounds.center().y - layout.size.y * 0.5);
        match clip {
            Some(clip) => self.draw_text_in(clip, origin, &layout, color),
            None => self.draw_text(origin, &layout, color),
        }
        layout.size.x
    }

    pub fn centered_text_ellipsized(&self, bounds: Rect, text: &str, font: FontId, color: Color) {
        self.draw_ellipsized_core(bounds, text, color, true, None, |w| {
            text_layout(text, font, w)
        });
    }

    pub(crate) fn draw_ellipsized(
        &self,
        bounds: Rect,
        text: &str,
        font: FontId,
        color: Color,
    ) -> f32 {
        self.draw_ellipsized_core(bounds, text, color, false, None, |w| {
            text_layout(text, font, w)
        })
    }

    pub(crate) fn draw_ellipsized_in(
        &self,
        clip: Rect,
        bounds: Rect,
        text: &str,
        font: FontId,
        color: Color,
    ) -> f32 {
        self.draw_ellipsized_core(bounds, text, color, false, Some(clip), |w| {
            text_layout(text, font, w)
        })
    }

    pub(crate) fn draw_centered_ellipsized_clipped(
        &self,
        clip: Rect,
        bounds: Rect,
        text: &str,
        font: FontId,
        color: Color,
    ) {
        self.draw_ellipsized_core(bounds, text, color, true, Some(clip), |w| {
            text_layout(text, font, w)
        });
    }

    pub fn text(
        &self,
        pos: Vec2,
        align: Align2,
        text: impl AsRef<str>,
        font: FontId,
        color: Color,
    ) {
        let text = text.as_ref();
        if text.is_empty() || color.is_transparent() {
            return;
        }
        let layout = text_layout(text, font, None);
        self.draw_text(align.origin(pos, &layout), &layout, color);
    }

    pub fn system_text(&self, pos: Vec2, text: impl AsRef<str>, font: FontId, color: Color) {
        self.text(pos, Align2::LeftTop, text, font, color);
    }

    pub fn system_text_ellipsized(
        &self,
        bounds: Rect,
        text: impl AsRef<str>,
        font: impl Into<TextStyle>,
        color: Color,
    ) {
        let text = text.as_ref();
        let style = font.into();
        self.draw_ellipsized_core(bounds, text, color, false, None, |w| {
            text_layout_with_style(text, &style, w, false)
        });
    }

    pub(crate) fn draw_text_in(&self, clip: Rect, origin: Vec2, layout: &CachedText, color: Color) {
        if origin.x < clip.left()
            || origin.y < clip.top()
            || origin.x + layout.size.x > clip.right()
            || origin.y + layout.size.y > clip.bottom()
        {
            self.with_clip_rect(clip).draw_text(origin, layout, color);
        } else {
            self.draw_text(origin, layout, color);
        }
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
            .filter(|(_, bg)| {
                color.a == 1.
                    && bg.a == 1.
                    && aligned
                    && scale.x.fract() == 0.0
                    && scale.y.fract() == 0.0
            });
        // Coverage masks resolve four texels per device pixel. Round the
        // scale in mask pixels so small spring overshoots reuse the same mesh.
        let required_scale = (scale.max_element().max(1.) * 4.).round() / 4.;
        let mut prepared = layout.runs.borrow_mut();
        if prepared.as_ref().is_none_or(|p| p.scale != required_scale) {
            *prepared = Some(
                PreparedParagraph::new(&layout.paragraph, required_scale, 4 * 1024 * 1024)
                    .expect("prepare Nori UI text"),
            );
        }
        for run in &prepared.as_ref().expect("prepared UI text").runs {
            match run {
                TextRun::Outline { fill, coverage } => {
                    if let Some((order, background)) = lcd {
                        let axis = match order {
                            SubpixelOrder::Rgb => Vec2::X,
                            SubpixelOrder::Bgr => -Vec2::X,
                            SubpixelOrder::VerticalRgb => Vec2::Y,
                            SubpixelOrder::VerticalBgr => -Vec2::Y,
                        };
                        self.canvas.fill_subpixel(fill, color, background, axis);
                    } else if !coverage
                        .as_ref()
                        .is_some_and(|(bounds, tile)| self.canvas.tint_tile(*bounds, tile, color))
                    {
                        // Joining glyphs overlap. Apply translucent ink once,
                        // even for runs too large to fit a cached coverage tile.
                        if color.a == 1. {
                            self.canvas.fill_prepared(fill, color);
                        } else {
                            self.canvas.save_layer(color.a);
                            self.canvas.fill_prepared(fill, color.with_alpha(1.));
                            self.canvas.restore();
                        }
                    }
                }
                TextRun::ColorLayer {
                    fill,
                    coverage,
                    color: layer_color,
                } => {
                    let ink = layer_color.with_alpha(layer_color.a * color.a);
                    if !coverage
                        .as_ref()
                        .is_some_and(|(bounds, tile)| self.canvas.tint_tile(*bounds, tile, ink))
                    {
                        self.canvas.fill_prepared(fill, ink);
                    }
                }
                TextRun::Bitmap(bitmap, bounds) => self.canvas.image(*bounds, bitmap, color.a),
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
        if radius > 0.0 && !fill.is_transparent() {
            self.canvas.circle(center, radius, fill);
        }
    }

    pub fn circle_stroke(&self, center: Vec2, radius: f32, stroke: Stroke) {
        if radius <= 0.0 || stroke.width <= 0.0 || stroke.color.is_transparent() {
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
        let has_fill = !fill.is_transparent();
        let has_stroke = stroke.width > 0.0 && !stroke.color.is_transparent();
        if !has_fill && !has_stroke {
            return;
        }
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
        if has_fill {
            self.path_filled(&path, fill);
        }
        if has_stroke {
            self.path_stroke(&path, stroke);
        }
    }

    pub fn path_filled(&self, path: &Path, fill: Color) {
        if !fill.is_transparent() {
            self.canvas.fill(path, fill, FillRule::NonZero);
        }
    }

    pub fn path_stroke(&self, path: &Path, stroke: Stroke) {
        if stroke.width > 0.0 && !stroke.color.is_transparent() {
            self.canvas.stroke(
                path,
                stroke.color,
                StrokeOptions::default().with_line_width(stroke.width),
            );
        }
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

pub(crate) fn corners(radius: f32, short: f32, continuous: bool) -> Corners {
    if continuous {
        Corners::smooth(radius, short)
    } else {
        Corners::Round(radius)
    }
}

pub fn ika_rect(bounds: Rect) -> draw::Rect {
    draw::rect([bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y])
}
