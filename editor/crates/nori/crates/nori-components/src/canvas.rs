use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use cached::{Cached, stores::LruCache};
use ika::{
    draw::{Corners, FillRule, Path, StrokeOptions},
    gpu::canvas::{Canvas, GlyphBlend},
    portable_text::{PreparedParagraph, TextPaint},
};
use ika_fonts::{
    portable,
    typography::{
        FontStyle, FontWeight, HeadingLevel, SubpixelOrder, TextRole, TextStyle, Typography,
    },
};
use lyon_path::math::point;

pub use nori::surface::ika_rect;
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

    pub(crate) fn is_visible(self) -> bool {
        self.width > 0.0 && !self.color.is_transparent()
    }
}

#[derive(Clone, Copy)]
pub enum TextAnchor {
    LeftTop,
    LeftCenter,
    Center,
}

#[derive(Clone, Copy)]
pub struct FontId {
    role: TextRole,
    size: Option<f32>,
    weight: Option<FontWeight>,
    style: Option<FontStyle>,
    tabular_digits: bool,
}

impl FontId {
    const fn role(role: TextRole) -> Self {
        Self {
            role,
            size: None,
            weight: None,
            style: None,
            tabular_digits: false,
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
            size: Some(size),
            ..Self::role(TextRole::Body)
        }
    }

    pub fn tabular_digits(mut self) -> Self {
        self.tabular_digits = true;
        self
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
            let base = if self.tabular_digits {
                &TextStyle {
                    tabular_digits: true,
                    ..base.clone()
                }
            } else {
                base
            };
            let size = self.size.unwrap_or_else(|| sp(base.size)).max(1.);
            f(
                base,
                size,
                self.weight.unwrap_or(base.weight),
                self.style.unwrap_or(base.style),
            )
        })
    }

    pub(crate) fn glass_action(mut self, height: f32, prominent: bool) -> Self {
        if !prominent && self.role == TextRole::Label && self.weight.is_none() {
            self.role = TextRole::Body;
        }
        if height < 22. && self.size.is_none() {
            self.size = Some(sp(if height <= 16. { 9. } else { 11. }));
        }
        self
    }

    pub(crate) fn resolved_size(self) -> f32 {
        self.with_resolved(|_, size, _, _| size)
    }

    pub(crate) fn resolve(self) -> TextStyle {
        self.with_resolved(make_text_style)
    }

    pub(crate) fn sync_style(self, target: &mut TextStyle) {
        self.with_resolved(|base, size, weight, style| {
            if target.size != size
                || target.weight != weight
                || target.style != style
                || target.tracking != base.tracking
                || target.tabular_digits != base.tabular_digits
                || (!Arc::ptr_eq(target.families.native_names(), base.families.native_names())
                    && target.families != base.families)
            {
                *target = make_text_style(base, size, weight, style);
            }
        });
    }
}

fn make_text_style(base: &TextStyle, size: f32, weight: FontWeight, style: FontStyle) -> TextStyle {
    TextStyle {
        size,
        weight,
        style,
        ..base.clone()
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
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub(crate) enum TextFlow {
    Ellipsize,
    EllipsizeStart,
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

    pub fn draw(&self, painter: &Painter<'_>, origin: Vec2, color: Color) {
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
    bool,
);
type TextCacheState = (
    Option<ika_fonts::FontEpoch>,
    TextCache,
    String,
    Option<Arc<str>>,
);
type TextCache = LruCache<TextKey, Rc<CachedText>>;
thread_local! {
    static TEXT: RefCell<TextCacheState> = RefCell::new((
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
        self.matches(other.epoch, other.options, &other.typography)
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

    fn matches(
        &self,
        epoch: ika_fonts::FontEpoch,
        options: TextOptions,
        typography: &Arc<Typography>,
    ) -> bool {
        self.epoch == epoch
            && self.options == options
            && (Arc::ptr_eq(&self.typography, typography) || self.typography == *typography)
    }

    pub(crate) fn matches_typography(&self, typography: &Arc<Typography>) -> bool {
        self.matches(portable::epoch(), TEXT_OPTIONS.get(), typography)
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
    let flow = if wrap {
        TextFlow::Wrap
    } else {
        TextFlow::Ellipsize
    };
    cached_layout(text, font, font.size, font.weight, font.style, width, flow)
}

pub(crate) fn cached_layout_font(
    text: &str,
    font: FontId,
    width: Option<f32>,
    flow: TextFlow,
) -> Rc<CachedText> {
    font.with_resolved(|base, size, weight, style| {
        cached_layout(text, base, size, weight, style, width, flow)
    })
}

const TEXT_WIDTH_EPSILON: f32 = 1. / 64.;

fn ellipsize_with(
    width: f32,
    mut shape: impl FnMut(Option<f32>) -> Rc<CachedText>,
) -> Rc<CachedText> {
    let natural = shape(None);
    if natural.size.x <= width + TEXT_WIDTH_EPSILON {
        natural
    } else {
        shape(Some(width))
    }
}

pub(crate) fn ellipsized_layout_font(
    text: &str,
    font: FontId,
    width: f32,
) -> Option<Rc<CachedText>> {
    if text.is_empty() || width <= 0. {
        return None;
    }
    let layout = ellipsize_with(width, |w| text_layout(text, font, w));
    // The ellipsis itself may be too wide for the space next to an icon.
    (layout.size.x <= width + TEXT_WIDTH_EPSILON).then_some(layout)
}

fn cached_layout(
    text: &str,
    base: &TextStyle,
    size: f32,
    weight: FontWeight,
    style: FontStyle,
    width: Option<f32>,
    flow: TextFlow,
) -> Rc<CachedText> {
    let epoch = Some(portable::epoch());
    let width = width.map(f32::floor);
    let flow = if width.is_none() && flow == TextFlow::EllipsizeStart {
        TextFlow::Ellipsize
    } else {
        flow
    };
    let native_names = base.families.native_names();
    let lookup = TEXT.with_borrow_mut(|(cached_epoch, cache, scratch, scratch_names)| {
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
            base.tracking.to_bits(),
            width.map(f32::to_bits),
            flow,
            names,
            base.tabular_digits,
        );
        if let Some(layout) = cache.cache_get(&key) {
            *scratch = key.0;
            *scratch_names = Some(key.7);
            return Ok(layout.clone());
        }
        Err(key)
    });
    let key = match lookup {
        Ok(layout) => return layout,
        Err(key) => key,
    };
    // A constrained line can reuse the measured line and ellipsis. Release the
    // thread-local borrow first so these lookups share the same font cache.
    let resolved = make_text_style(base, size, weight, style);
    let layout = prepare_text(text, &resolved, width, flow);
    // Natural lines and bare ellipses already have a key. PreparedText moves
    // each entry to the UI thread by taking exclusive ownership of its Rc.
    if Rc::strong_count(&layout) == 1 {
        TEXT.with_borrow_mut(|(_, cache, _, _)| cache.cache_set(key, layout.clone()));
    }
    layout
}

fn prepare_text(
    text: &str,
    font: &TextStyle,
    width: Option<f32>,
    flow: TextFlow,
) -> Rc<CachedText> {
    let paragraph = if let Some(width) = width
        && matches!(flow, TextFlow::Ellipsize | TextFlow::EllipsizeStart)
    {
        let natural = text_layout_with_style(text, font, None, false);
        if natural.size.x <= width {
            return natural;
        }
        let ellipsis = "…";
        let tail = text_layout_with_style(ellipsis, font, None, false);
        if tail.size.x >= width {
            return tail;
        }
        let fit = width - tail.size.x;
        let paragraph = &natural.paragraph;
        let from_start = flow == TextFlow::EllipsizeStart;
        let x = if paragraph.is_rtl() ^ from_start {
            (paragraph.full_width() - fit).max(0.0)
        } else {
            fit
        };
        let index = portable::Cursor::from_point(paragraph, x, 0.0)
            .index()
            .min(text.len());
        let mut buf = String::with_capacity(text.len() + ellipsis.len());
        let mut split = if from_start {
            text.ceil_char_boundary(index)
        } else {
            text.floor_char_boundary(index)
        };
        loop {
            if (from_start && split == text.len()) || (!from_start && split == 0) {
                return tail;
            }
            buf.clear();
            if from_start {
                buf.push_str(ellipsis);
                buf.push_str(&text[split..]);
            } else {
                buf.push_str(&text[..split]);
                buf.push_str(ellipsis);
            }
            let line = portable::ui_layout(&buf, font).expect("shape Nori UI text");
            if line.full_width() <= width {
                break line;
            }
            split = if from_start {
                text.ceil_char_boundary(split + 1)
            } else {
                text.floor_char_boundary(split - 1)
            };
        }
    } else {
        match flow {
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
            TextFlow::Ellipsize | TextFlow::EllipsizeStart => portable::ui_layout(text, font),
        }
        .expect("shape Nori UI text")
    };
    Rc::new(CachedText {
        size: vec2(paragraph.full_width(), paragraph.height()),
        paragraph,
        runs: Default::default(),
    })
}

#[derive(Clone, Copy)]
pub struct Painter<'a> {
    canvas: &'a Canvas,
    text_background: Option<Color>,
    continuous: bool,
    pub(crate) device_scale: f32,
    glass_labels: bool,
    dark: bool,
    pub(crate) dim_opacity: f32,
    pub(crate) label_transform: Option<Affine2>,
    pub(crate) label_blend: Option<(Color, GlyphBlend)>,
}

impl<'a> Painter<'a> {
    pub fn new(canvas: &'a Canvas) -> Self {
        Self {
            canvas,
            text_background: None,
            continuous: false,
            device_scale: canvas.pixel_scale().max_element(),
            glass_labels: false,
            dark: false,
            dim_opacity: 0.62,
            label_transform: None,
            label_blend: None,
        }
    }

    pub fn themed(canvas: &'a Canvas, theme: &impl crate::Theme) -> Self {
        Self::new(canvas).with_theme(theme)
    }

    pub(crate) fn with_theme(mut self, theme: &impl crate::Theme) -> Self {
        self.continuous = theme.continuous_corners();
        self.glass_labels = theme.header_style().glass_actions;
        let palette = theme.palette();
        self.dark = palette.dark;
        self.dim_opacity = palette.dim_opacity;
        self
    }

    /// Fully rounded controls keep circular ends regardless of the theme.
    pub fn corners(&self, rect: Rect, radius: f32) -> Corners {
        corners(radius, rect.size().min_element(), self.continuous)
    }

    pub fn on_text_background(&self, background: Color) -> Self {
        Self {
            text_background: Some(background),
            ..*self
        }
    }

    pub fn canvas(&self) -> &'a Canvas {
        self.canvas
    }

    pub fn rect_filled(&self, rect: Rect, radius: f32, fill: Color) {
        self.canvas
            .rect(ika_rect(rect), self.corners(rect, radius), fill);
    }

    pub fn rect_stroke(&self, rect: Rect, radius: f32, stroke: Stroke) {
        self.stroke_inside(rect, radius, stroke.width, stroke.color);
    }

    pub(crate) fn stroke_inside(&self, rect: Rect, radius: f32, width: f32, color: Color) {
        self.canvas
            .border(ika_rect(rect), self.corners(rect, radius), width, color);
    }

    pub fn rect_bordered(&self, rect: Rect, corner_radius: f32, fill: Color, border: Color) {
        self.rect_filled(rect, corner_radius, fill);
        self.stroke_inside(rect, corner_radius, 1.0, border);
    }

    pub fn focus_ring(&self, rect: Rect, radius: f32, color: Color) {
        self.stroke_inside(rect, radius, 2.0, color);
    }

    pub(crate) fn focus_ring_if(
        &self,
        focused: bool,
        rect: Rect,
        radius: f32,
        outset: f32,
        color: Color,
    ) {
        if focused {
            self.focus_ring(rect.outset(Vec2::splat(outset)), radius + outset, color);
        }
    }

    pub(crate) fn popover_shadows(
        &self,
        shape: ika::gpu::scene::materials::Popover,
        body: ika::draw::Rect,
        layers: &[(f32, f32, f32, f32)],
    ) {
        for &(y, spread, blur, alpha) in layers {
            let pad = Canvas::shadow_padding(vec2(0., y), spread, blur);
            self.canvas.popover_shadow(
                body.inflate(pad, pad),
                shape.panel,
                shape.radius,
                shape.shadow(Color::<f32>::BLACK.alpha_multiply(alpha), y, spread, blur),
            );
        }
    }

    pub(crate) fn offset_shadows(
        &self,
        rect: Rect,
        radius: f32,
        base: Color,
        layers: &[(f32, f32, f32, f32)],
    ) {
        let bounds = ika_rect(rect);
        let corners = self.corners(rect, radius);
        for &(y, spread, blur, alpha) in layers {
            self.canvas.offset_shadow(
                bounds,
                corners,
                vec2(0., y),
                spread,
                blur,
                base.alpha_multiply(alpha),
            );
        }
    }

    pub fn linear_gradient(
        &self,
        rect: Rect,
        vertical: bool,
        corners: Corners,
        stops: impl IntoIterator<Item = (f32, Color)>,
    ) {
        let end = if vertical {
            vec2(rect.left(), rect.bottom())
        } else {
            vec2(rect.right(), rect.top())
        };
        self.linear_gradient_along(rect, rect.min, end, corners, stops);
    }

    pub fn linear_gradient_along(
        &self,
        rect: Rect,
        start: Vec2,
        end: Vec2,
        corners: Corners,
        stops: impl IntoIterator<Item = (f32, Color)>,
    ) {
        let axis = ika::gpu::scene::Brush::linear_axis(start, end, Affine2::IDENTITY);
        let stops: Vec<[f32; 5]> = stops
            .into_iter()
            .map(|(t, c)| {
                let [r, g, b, a] = c.to_array();
                [r, g, b, a, t]
            })
            .collect();
        if stops.is_empty() {
            return;
        }
        self.canvas.rect_brush(
            ika_rect(rect),
            corners,
            ika::gpu::scene::Brush::linear(stops, axis, Default::default()),
        );
    }

    /// Width and top of a vertically centered, single-line label.
    pub(crate) fn label_placement(
        &self,
        layout: &CachedText,
        max_width: f32,
        center_y: f32,
    ) -> (f32, f32) {
        // Center the system font using its unrounded typographic bounds.
        // Only the final device baseline is snapped when drawing the glyphs.
        if self.glass_labels
            && layout.paragraph.len() == 1
            && let Some(line) = layout.paragraph.lines().next()
            && let Some(run) = line.runs().next()
        {
            let metrics = run.font_metrics();
            let baseline = center_y + (metrics.ascent - metrics.descent) * 0.5;
            return (
                layout.size.x.min(max_width),
                baseline - line.metrics().baseline,
            );
        }
        (
            layout.size.x.ceil().min(max_width),
            center_y - layout.size.y * 0.5,
        )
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
        let (width, y) = self.label_placement(&layout, bounds.width(), bounds.center().y);
        let x = if centered {
            bounds.center().x - width * 0.5
        } else {
            bounds.min.x
        };
        let origin = vec2(x, y);
        match clip {
            Some(clip) => self.draw_text_in(clip, origin, &layout, color),
            None => self.draw_text(origin, &layout, color),
        }
        layout.size.x
    }

    pub fn trailing_text_ellipsized(&self, bounds: Rect, text: &str, font: FontId, color: Color) {
        if let Some(layout) = ellipsized_layout_font(text, font, bounds.width()) {
            let (_, y) = self.label_placement(&layout, bounds.width(), bounds.center().y);
            self.draw_text(vec2(bounds.right() - layout.size.x, y), &layout, color);
        }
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

    pub(crate) fn draw_ellipsized_clipped(
        &self,
        clip: Rect,
        bounds: Rect,
        text: &str,
        font: FontId,
        color: Color,
        centered: bool,
    ) -> f32 {
        self.draw_ellipsized_core(bounds, text, color, centered, Some(clip), |w| {
            text_layout(text, font, w)
        })
    }

    pub fn text(
        &self,
        pos: Vec2,
        align: TextAnchor,
        text: impl AsRef<str>,
        font: FontId,
        color: Color,
    ) {
        let text = text.as_ref();
        if text.is_empty() || color.is_transparent() {
            return;
        }
        let layout = text_layout(text, font, None);
        let origin = match align {
            TextAnchor::LeftTop => pos,
            TextAnchor::LeftCenter | TextAnchor::Center => {
                let (_, y) = self.label_placement(&layout, layout.size.x, pos.y);
                let x = if matches!(align, TextAnchor::Center) {
                    pos.x - layout.size.x * 0.5
                } else {
                    pos.x
                };
                vec2(x, y)
            }
        };
        self.draw_text(origin, &layout, color);
    }

    pub fn text_at(&self, pos: Vec2, text: impl AsRef<str>, font: FontId, color: Color) {
        self.text(pos, TextAnchor::LeftTop, text, font, color);
    }

    fn text_ellipsized_flow(
        &self,
        bounds: Rect,
        text: &str,
        style: TextStyle,
        color: Color,
        flow: TextFlow,
    ) {
        self.draw_ellipsized_core(bounds, text, color, false, None, |w| {
            cached_layout(text, &style, style.size, style.weight, style.style, w, flow)
        });
    }

    pub fn text_ellipsized(
        &self,
        bounds: Rect,
        text: impl AsRef<str>,
        font: impl Into<TextStyle>,
        color: Color,
    ) {
        self.text_ellipsized_flow(
            bounds,
            text.as_ref(),
            font.into(),
            color,
            TextFlow::Ellipsize,
        );
    }

    pub fn text_ellipsized_start(
        &self,
        bounds: Rect,
        text: impl AsRef<str>,
        font: impl Into<TextStyle>,
        color: Color,
    ) {
        self.text_ellipsized_flow(
            bounds,
            text.as_ref(),
            font.into(),
            color,
            TextFlow::EllipsizeStart,
        );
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
        let transform = self
            .label_transform
            .unwrap_or_else(|| self.canvas.local_to_device());
        let aligned = transform.matrix2.x_axis.y == 0.0 && transform.matrix2.y_axis.x == 0.0;
        let blend = self
            .label_blend
            .filter(|(ink, _)| self.glass_labels && *ink == color)
            .map_or(GlyphBlend::Normal, |(_, blend)| blend);
        let mut origin = origin;
        // AppKit centers tinted alert text a quarter point to the right.
        // Move the glyphs only, leaving the icon and hit target in place.
        if matches!(blend, GlyphBlend::Tinted(_)) {
            origin.x += 0.25;
        }
        if aligned && transform.matrix2.y_axis.y > 0. {
            // Round the baseline before the button's presentation transform.
            let baseline = transform
                .transform_point2(origin + Vec2::Y * portable::first_baseline(&layout.paragraph))
                .y;
            origin.y += (baseline.round() - baseline) / transform.matrix2.y_axis.y;
        }
        self.canvas.save();
        self.canvas.translate(origin);
        let paint = if cfg!(target_os = "android")
            || (cfg!(target_os = "macos")
                && self.glass_labels
                && aligned
                && transform.matrix2.y_axis.y > 0.
                && transform.matrix2.x_axis.x == transform.matrix2.y_axis.y)
        {
            // Keep coverage at the original device scale through transient transforms.
            #[cfg(target_os = "android")]
            let (scale, phase) = (self.device_scale, 0.);
            #[cfg(not(target_os = "android"))]
            let (scale, phase) = {
                let scale = transform.matrix2.y_axis.y;
                let x = transform.transform_point2(origin).x;
                (scale, (x - x.round()) / scale)
            };
            TextPaint::System {
                scale,
                dark: self.dark,
                phase,
                blend,
            }
        } else {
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
            lcd.map_or(TextPaint::All, |(order, bg)| TextPaint::Subpixel(order, bg))
        };
        PreparedParagraph::draw(
            &layout.paragraph,
            &layout.runs,
            self.canvas,
            color,
            paint,
            4 * 1024 * 1024,
        )
        .expect("prepare Nori UI text");
        self.canvas.restore();
    }

    pub fn line_segment(&self, segment: [Vec2; 2], stroke: Stroke) {
        self.stroke_segments([segment], stroke);
    }

    /// Batch independent lines without materializing a second vertex buffer.
    pub fn stroke_segments(&self, segments: impl IntoIterator<Item = [Vec2; 2]>, stroke: Stroke) {
        if !stroke.is_visible() {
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
        self.canvas.outline(
            ika_rect(crate::math::square_at(center, radius * 2.)),
            Corners::Round(radius),
            stroke.width,
            stroke.color,
        );
    }

    pub fn polygon_filled(&self, points: &[Vec2], fill: Color) {
        self.convex_polygon(points, fill, Stroke::none());
    }

    pub fn convex_polygon(&self, points: &[Vec2], fill: Color, stroke: Stroke) {
        if !points.is_empty() && (!fill.is_transparent() || stroke.is_visible()) {
            let path = ika::draw::polyline(points, true);
            self.path_filled(&path, fill);
            self.path_stroke(&path, stroke);
        }
    }

    pub fn path_filled(&self, path: &Path, fill: Color) {
        self.canvas.fill(path, fill, FillRule::NonZero);
    }

    pub(crate) fn rounded_stroke(&self, points: &[Vec2], stroke: Stroke) {
        use ika::draw::{LineCap, LineJoin};
        self.canvas.stroke(
            &ika::draw::polyline(points, false),
            stroke.color,
            StrokeOptions::default()
                .with_line_width(stroke.width)
                .with_line_cap(LineCap::Round)
                .with_line_join(LineJoin::Round),
        );
    }

    pub fn path_stroke(&self, path: &Path, stroke: Stroke) {
        if stroke.is_visible() {
            self.canvas.stroke(
                path,
                stroke.color,
                StrokeOptions::default().with_line_width(stroke.width),
            );
        }
    }

    pub fn with_clip_rect(&self, rect: Rect) -> ClippedPainter<'_, 'a> {
        self.canvas.save();
        self.canvas.clip_rect(ika_rect(rect), Corners::SQUARE);
        ClippedPainter(self)
    }
}

/// The guard owns one saved canvas state, even when the clip is empty.
#[must_use]
pub struct ClippedPainter<'p, 'a>(&'p Painter<'a>);

impl<'a> std::ops::Deref for ClippedPainter<'_, 'a> {
    type Target = Painter<'a>;

    fn deref(&self) -> &Self::Target {
        self.0
    }
}

impl Drop for ClippedPainter<'_, '_> {
    fn drop(&mut self) {
        self.0.canvas.restore();
    }
}

pub(crate) fn corners(radius: f32, short: f32, continuous: bool) -> Corners {
    if continuous {
        Corners::smooth(radius, short)
    } else {
        Corners::Round(radius)
    }
}
