//! Pure-Rust font registration, layout, hinting, COLR vector paint, and glyph outlines.
mod layout;
pub mod shaping;
mod vertical;

#[cfg(target_arch = "wasm32")]
pub use layout::configure_web_fonts;
#[cfg(any(feature = "catalog", all(target_arch = "wasm32", feature = "portable")))]
pub(crate) use layout::font_context;
#[cfg(all(feature = "system", not(target_arch = "wasm32")))]
pub use layout::preload_system_fonts;
#[cfg(feature = "system")]
pub use layout::system_outlines;
pub use layout::{
    LayoutOptions, configure_default_families, configure_locale, epoch, family_available,
    family_list, layout, layout_with, register_font_faces,
};
pub use parley::layout::{Affinity, Alignment, Cursor, Selection};
pub use skrifa::bitmap::{BitmapData, BitmapGlyph, Origin as BitmapOrigin};
pub use vertical::{VerticalCluster, VerticalColumn, VerticalGlyph, VerticalLayout};

use crate::{ShapedText, TextSegment, typography};
pub use parley::{Brush, GlyphRun, Layout};
use parley::{FontData, PositionedLayoutItem};
use shrimply_resource_pipeline::cache::Cache;
use skrifa::{
    FontRef, MetadataProvider,
    color::{Brush as ColrBrush, ColorPainter, CompositeMode, Transform as ColrTransform},
    instance::{LocationRef, NormalizedCoord, Size},
    outline::{
        DrawSettings, Engine, GlyphStyles, HintingInstance, HintingOptions, OutlinePen, SmoothMode,
        Target,
    },
    raw::TableProvider,
};
use std::{cell::RefCell, sync::Arc};

pub type Paragraph = parley::Layout<()>;

/// Shaped paragraph supporting both horizontal (Parley) and native vertical (HarfRust) text.
pub enum ShapedParagraph {
    Horizontal(Paragraph),
    Vertical(VerticalLayout),
}

impl ShapedParagraph {
    pub fn width(&self) -> f32 {
        match self {
            Self::Horizontal(p) => p.full_width(),
            Self::Vertical(v) => v.width,
        }
    }

    pub fn height(&self) -> f32 {
        match self {
            Self::Horizontal(p) => p.height(),
            Self::Vertical(v) => v.height,
        }
    }

    pub fn is_vertical(&self) -> bool {
        matches!(self, Self::Vertical(_))
    }

    pub fn visit_glyphs(
        &self,
        mut visit: impl FnMut(PositionedGlyph<'_>) -> Result<(), String>,
    ) -> Result<(), String> {
        match self {
            Self::Horizontal(p) => {
                for run in glyph_runs(p, None) {
                    walk_glyphs(&run, false, &mut visit)?;
                }
                Ok(())
            }
            Self::Vertical(v) => walk_vertical_glyphs(v, false, |_, g| visit(g)),
        }
    }

    pub fn visit_clusters(
        &self,
        mut visit: impl FnMut(std::ops::Range<usize>, PositionedGlyph<'_>) -> Result<(), String>,
    ) -> Result<(), String> {
        match self {
            Self::Horizontal(p) => {
                for run in glyph_runs(p, None) {
                    visit_clusters(&run, &mut visit)?;
                }
                Ok(())
            }
            Self::Vertical(v) => walk_vertical_glyphs(v, false, visit),
        }
    }
}

/// Maximum physical ppem where smooth vertical hinting improves stem sharpness.
const MAX_HINTED_PPEM: f32 = 48.0;

pub fn ui_layout(text: &str, style: &typography::TextStyle) -> Result<Paragraph, String> {
    ui_paragraph(text, style, None)
}

pub fn ui_paragraph(
    text: &str,
    style: &typography::TextStyle,
    width: Option<f32>,
) -> Result<Paragraph, String> {
    ui_text_block(text, style, width, None, false)
}

/// Shape one complete text block, keeping line breaks, direction and optional fixed line spacing.
pub fn ui_text_block(
    text: &str,
    style: &typography::TextStyle,
    width: Option<f32>,
    line_height: Option<f32>,
    centered: bool,
) -> Result<Paragraph, String> {
    use parley::{
        StyleProperty,
        setting::{FontFeature, FontVariation, Tag},
    };
    // The SF system face defaults to display outlines at 28 pt. Match
    // Core Text's optical size and its medium and semibold axis positions.
    let sf = style.families.native_names().split(',').next() == Some(".SF NS")
        && family_available(".SF NS")?;
    let weight = match (sf, style.weight) {
        (true, typography::FontWeight::Medium) => 510.,
        (true, typography::FontWeight::Semibold) => 590.,
        _ => style.weight as u16 as f32,
    };
    // Grade compensates for the lighter coverage of unhinted vector
    // outlines at UI sizes without altering advances or line breaks.
    let sf_axes = [
        FontVariation::new(Tag::new(b"opsz"), style.size),
        FontVariation::new(Tag::new(b"GRAD"), 495.),
    ];
    let slant = parley_style(style.style);
    let mut paragraph = layout(
        &crate::Font::from(&style.families),
        text,
        LayoutOptions {
            size: style.size,
            width,
            overflow_wrap: width.map(|_| parley::style::OverflowWrap::Anywhere),
            max_bytes: 256 * 1024,
        },
        |builder| {
            builder.push_default(StyleProperty::FontWeight(parley::FontWeight::new(weight)));
            builder.push_default(StyleProperty::FontStyle(slant));
            if sf {
                builder.push_default(StyleProperty::FontVariations(parley::FontVariations::List(
                    std::borrow::Cow::Borrowed(&sf_axes),
                )));
            }
            if style.tabular_digits {
                const TABULAR: [FontFeature; 1] = [FontFeature::new(Tag::new(b"tnum"), 1)];
                builder.push_default(StyleProperty::FontFeatures(parley::FontFeatures::List(
                    std::borrow::Cow::Borrowed(&TABULAR),
                )));
            }
            builder.push_default(StyleProperty::LetterSpacing(style.tracking));
            if let Some(height) = line_height {
                builder.push_default(StyleProperty::LineHeight(parley::LineHeight::Absolute(
                    height,
                )));
            }
        },
    )?;
    if centered {
        paragraph.set_alignment(parley::Alignment::Center, Default::default());
        paragraph.break_all_lines(width);
    }
    Ok(paragraph)
}

pub(crate) fn parley_style(style: typography::FontStyle) -> parley::FontStyle {
    match style {
        typography::FontStyle::Normal => parley::FontStyle::Normal,
        typography::FontStyle::Italic => parley::FontStyle::Italic,
        typography::FontStyle::Oblique => parley::FontStyle::Oblique(None),
    }
}

pub fn validate(bytes: &[u8]) -> Result<(), String> {
    FontRef::from_index(bytes, 0)
        .map(|_| ())
        .map_err(|e| format!("invalid font: {e}"))
}

pub fn first_baseline<B: Brush>(layout: &Layout<B>) -> f32 {
    layout.lines().next().map_or(0., |l| l.metrics().baseline)
}

pub fn outlines(layout: &Layout<()>, max_bytes: usize) -> Result<Arc<ShapedText>, String> {
    let baseline = first_baseline(layout);
    let advance = f64::from(layout.full_width());
    let mut pen = Pen {
        bounds: [
            0.,
            f64::from(-baseline),
            advance,
            f64::from(layout.height() - baseline),
        ],
        ..Pen::default()
    };
    for glyphs in glyph_runs(layout, None) {
        walk_glyphs(&glyphs, true, |glyph| match glyph {
            PositionedGlyph::Outline(glyph) => {
                glyph.append(&mut pen, [glyph.position[0], glyph.position[1] - baseline])?;
                pen.check_budget(max_bytes)
            }
            PositionedGlyph::Raster(_) => unreachable!(),
        })?;
    }
    Ok(Arc::new(ShapedText::from_outlines(
        pen.bounds,
        pen.outline,
        advance,
        [0., f64::from(-baseline)],
    )))
}

/// One vector fill layer emitted by a COLRv0/COLRv1 color glyph for GPU rendering.
#[derive(Clone, Debug)]
pub struct ColorLayer {
    pub outline: Vec<TextSegment>,
    pub color: [f32; 4],
}

pub struct RasterGlyph<'a> {
    pub font: &'a FontData,
    pub id: u32,
    pub position: [f32; 2],
    pub size: f32,
    pub coords: Arc<[NormalizedCoord]>,
}

impl RasterGlyph<'_> {
    pub fn bitmap(&self) -> Option<(BitmapGlyph<'_>, f32)> {
        let face = parse_face(self.font).ok()?;
        let bitmap = face
            .bitmap_strikes()
            .glyph_for_size(Size::new(self.size), self.id.into())?;
        let upem = face
            .metrics(Size::unscaled(), LocationRef::default())
            .units_per_em;
        Some((bitmap, self.size / f32::from(upem)))
    }

    /// Extract COLRv0/COLRv1 vector layers in layout coordinates for GPU rendering.
    pub fn colr_layers(&self, foreground: [f32; 4]) -> Option<Result<Vec<ColorLayer>, String>> {
        let face = parse_face(self.font).ok()?;
        let color_glyph = face.color_glyphs().get(self.id.into())?;
        let upem = face
            .metrics(Size::unscaled(), LocationRef::default())
            .units_per_em;
        if upem == 0 {
            return Some(Err("color font has zero units per em".into()));
        }
        let scale = self.size / f32::from(upem);
        let palette: Vec<[f32; 4]> = face
            .cpal()
            .ok()
            .and_then(|cpal| cpal.color_records_array()?.ok())
            .map(|records| {
                records
                    .iter()
                    .map(|c| {
                        [
                            f32::from(c.red) / 255.,
                            f32::from(c.green) / 255.,
                            f32::from(c.blue) / 255.,
                            f32::from(c.alpha) / 255.,
                        ]
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut painter = ColrVecPainter {
            face,
            coords: self.coords.as_ref(),
            palette: &palette,
            foreground,
            scale,
            origin: self.position,
            transforms: vec![ColrTransform::default()],
            clip_glyphs: Vec::new(),
            layers: Vec::new(),
        };
        match color_glyph.paint(LocationRef::new(self.coords.as_ref()), &mut painter) {
            Ok(()) if !painter.layers.is_empty() => Some(Ok(painter.layers)),
            Ok(()) => None,
            Err(e) => Some(Err(format!("COLR glyph paint: {e}"))),
        }
    }

    pub fn fallback_outline(&self) -> Result<Vec<TextSegment>, String> {
        let face = parse_face(self.font)?;
        let outlines = face.outline_glyphs();
        let mut pen = Pen {
            offset: self.position.map(f64::from),
            ..Pen::default()
        };
        if let Some(outline) = outlines
            .get(self.id.into())
            .or_else(|| outlines.get(0u32.into()))
        {
            pen.draw(
                &outline,
                Size::new(self.size),
                LocationRef::new(self.coords.as_ref()),
                "glyph outline",
            )?;
        }
        Ok(pen.outline)
    }
}

struct ColrVecPainter<'a> {
    face: FontRef<'a>,
    coords: &'a [NormalizedCoord],
    palette: &'a [[f32; 4]],
    foreground: [f32; 4],
    scale: f32,
    origin: [f32; 2],
    transforms: Vec<ColrTransform>,
    clip_glyphs: Vec<Option<skrifa::GlyphId>>,
    layers: Vec<ColorLayer>,
}

impl ColrVecPainter<'_> {
    fn resolve_color(&self, palette_index: u16, alpha: f32) -> [f32; 4] {
        let base = if palette_index == u16::MAX {
            self.foreground
        } else {
            self.palette
                .get(usize::from(palette_index))
                .copied()
                .unwrap_or(self.foreground)
        };
        [base[0], base[1], base[2], (base[3] * alpha).clamp(0., 1.)]
    }

    fn brush_color(&self, brush: &ColrBrush<'_>) -> [f32; 4] {
        match brush {
            ColrBrush::Solid {
                palette_index,
                alpha,
            } => self.resolve_color(*palette_index, *alpha),
            ColrBrush::LinearGradient { color_stops, .. }
            | ColrBrush::RadialGradient { color_stops, .. }
            | ColrBrush::SweepGradient { color_stops, .. } => {
                let mid = color_stops.get(color_stops.len() / 2);
                mid.map_or(self.foreground, |s| {
                    self.resolve_color(s.palette_index, s.alpha)
                })
            }
        }
    }

    fn emit_glyph(&mut self, glyph_id: skrifa::GlyphId, color: [f32; 4]) {
        if color[3] <= 0. {
            return;
        }
        let Some(outline) = self.face.outline_glyphs().get(glyph_id) else {
            return;
        };
        let t = self.transforms.last().copied().unwrap_or_default();
        let mut pen = TransformPen {
            outline: Vec::new(),
            current: [0.; 2],
            transform: t,
            scale: f64::from(self.scale),
            origin: self.origin.map(f64::from),
        };
        if outline
            .draw(
                DrawSettings::unhinted(Size::unscaled(), LocationRef::new(self.coords)),
                &mut pen,
            )
            .is_ok()
            && !pen.outline.is_empty()
        {
            self.layers.push(ColorLayer {
                outline: pen.outline,
                color,
            });
        }
    }
}

fn mul_colr(a: ColrTransform, b: ColrTransform) -> ColrTransform {
    ColrTransform {
        xx: a.xx * b.xx + a.xy * b.yx,
        yx: a.yx * b.xx + a.yy * b.yx,
        xy: a.xx * b.xy + a.xy * b.yy,
        yy: a.yx * b.xy + a.yy * b.yy,
        dx: a.xx * b.dx + a.xy * b.dy + a.dx,
        dy: a.yx * b.dx + a.yy * b.dy + a.dy,
    }
}

impl ColorPainter for ColrVecPainter<'_> {
    fn push_transform(&mut self, transform: ColrTransform) {
        let cur = self.transforms.last().copied().unwrap_or_default();
        self.transforms.push(mul_colr(cur, transform));
    }
    fn pop_transform(&mut self) {
        if self.transforms.len() > 1 {
            self.transforms.pop();
        }
    }
    fn push_clip_glyph(&mut self, glyph_id: skrifa::GlyphId) {
        self.clip_glyphs.push(Some(glyph_id));
    }
    fn push_clip_box(&mut self, _clip_box: skrifa::raw::types::BoundingBox<f32>) {
        self.clip_glyphs.push(None);
    }
    fn pop_clip(&mut self) {
        self.clip_glyphs.pop();
    }
    fn fill(&mut self, brush: ColrBrush<'_>) {
        if let Some(glyph_id) = self.clip_glyphs.iter().rev().flatten().next().copied() {
            let color = self.brush_color(&brush);
            self.emit_glyph(glyph_id, color);
        }
    }
    fn fill_glyph(
        &mut self,
        glyph_id: skrifa::GlyphId,
        _brush_transform: Option<ColrTransform>,
        brush: ColrBrush<'_>,
    ) {
        let color = self.brush_color(&brush);
        self.emit_glyph(glyph_id, color);
    }
    fn push_layer(&mut self, _composite_mode: CompositeMode) {}
}

struct TransformPen {
    outline: Vec<TextSegment>,
    current: [f64; 2],
    transform: ColrTransform,
    scale: f64,
    origin: [f64; 2],
}

impl TransformPen {
    fn pt(&self, x: f32, y: f32) -> [f64; 2] {
        let tx = f64::from(self.transform.xx * x + self.transform.xy * y + self.transform.dx);
        let ty = f64::from(self.transform.yx * x + self.transform.yy * y + self.transform.dy);
        [
            self.origin[0] + tx * self.scale,
            self.origin[1] - ty * self.scale,
        ]
    }
}

impl OutlinePen for TransformPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.current = self.pt(x, y);
        self.outline.push(TextSegment::Move(self.current));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.current = self.pt(x, y);
        self.outline.push(TextSegment::Line(self.current));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let c = self.pt(cx, cy);
        let end = self.pt(x, y);
        let cubic = |p: [f64; 2]| std::array::from_fn(|i| p[i] + (c[i] - p[i]) * (2. / 3.));
        self.outline
            .push(TextSegment::Curve(cubic(self.current), cubic(end), end));
        self.current = end;
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let (a, b) = (self.pt(ax, ay), self.pt(bx, by));
        self.current = self.pt(x, y);
        self.outline.push(TextSegment::Curve(a, b, self.current));
    }
    fn close(&mut self) {
        self.outline.push(TextSegment::Close);
    }
}

/// Seek directly to the first visible line. Parley stores lines in block order,
/// including wrapped lines. Keep both lines touching a viewport boundary.
pub fn visible_lines<B: Brush>(
    layout: &Layout<B>,
    visible_y: Option<[f32; 2]>,
) -> impl Iterator<Item = parley::layout::Line<'_, B>> {
    let [top, bottom] = visible_y.unwrap_or([f32::NEG_INFINITY, f32::INFINITY]);
    let (mut first, mut end) = (0, layout.len());
    if top > 0. {
        while first < end {
            let mid = first + (end - first) / 2;
            if layout.get(mid).unwrap().metrics().block_max_coord < top {
                first = mid + 1;
            } else {
                end = mid;
            }
        }
    }
    layout
        .lines()
        .skip(first)
        .take_while(move |line| line.metrics().block_min_coord <= bottom)
}

/// Visit styled glyphs in top-left layout coordinates and in painting order.
pub fn glyph_runs<B: Brush>(
    layout: &Layout<B>,
    visible_y: Option<[f32; 2]>,
) -> impl Iterator<Item = GlyphRun<'_, B>> {
    visible_lines(layout, visible_y)
        .flat_map(|line| line.items())
        .filter_map(|item| match item {
            PositionedLayoutItem::GlyphRun(run) => Some(run),
            _ => None,
        })
}

/// Underline bounds in paragraph coordinates, including each run's baseline.
pub fn underlines(layout: &Paragraph) -> impl Iterator<Item = [f32; 4]> + '_ {
    glyph_runs(layout, None).filter_map(|run| {
        let u = run.style().underline.as_ref()?;
        let m = run.run().font_metrics();
        let y = run.baseline() + u.offset.unwrap_or(-m.underline_offset);
        Some([
            run.offset(),
            y,
            run.offset() + run.advance(),
            y + u.size.unwrap_or(m.underline_size).max(1.),
        ])
    })
}

/// Only pass glyph indices to the platform if shaping used its system face.
/// Fallback runs (including emoji) keep their own glyph indices and outlines.
#[cfg(target_os = "macos")]
pub fn is_system_face<B: Brush>(glyphs: &GlyphRun<'_, B>) -> bool {
    let run = glyphs.run();
    if run.synthesis().skew().is_some() || run.synthesis().embolden() {
        return false;
    }
    parse_face(run.font()).is_ok_and(|face| {
        face.localized_strings(skrifa::string::StringId::POSTSCRIPT_NAME)
            .english_or_first()
            .is_some_and(|s| s.chars().eq(".SFNS-Regular".chars()))
    })
}

/// Position and color are deliberately independent of glyph geometry.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct GlyphKey {
    font: u64,
    face: u32,
    id: u32,
    size: u32,
    skew: u32,
    embolden: bool,
    coords: Arc<[NormalizedCoord]>,
}

impl GlyphKey {
    pub fn retained_bytes(&self) -> usize {
        size_of_val(self) + size_of_val(self.coords.as_ref())
    }
}

pub enum PositionedGlyph<'a> {
    Outline(OutlineGlyph<'a>),
    Raster(RasterGlyph<'a>),
}

pub struct OutlineGlyph<'a> {
    pub position: [f32; 2],
    pub key: GlyphKey,
    glyph: skrifa::outline::OutlineGlyph<'a>,
    collection: skrifa::outline::OutlineGlyphCollection<'a>,
}

// The auto-hinter classifies the entire face. Share that immutable map
// across sizes and variations, keeping instance metrics local to each draw.
type FaceStyles = Cache<(u64, u32), GlyphStyles, GlyphStyles>;
thread_local! {
    static AUTO_STYLES: RefCell<FaceStyles> = RefCell::new(Cache::new(usize::MAX, 8));
}

impl OutlineGlyph<'_> {
    fn append(&self, pen: &mut Pen, origin: [f32; 2]) -> Result<(), String> {
        let size = f32::from_bits(self.key.size);
        pen.offset = origin.map(f64::from);
        pen.skew = f32::from_bits(self.key.skew);
        pen.scale = 1.;
        pen.draw(
            &self.glyph,
            Size::new(size),
            self.key.coords.as_ref(),
            "glyph outline",
        )?;
        if self.key.embolden {
            pen.offset[0] += f64::from(size) / 24.;
            pen.draw(
                &self.glyph,
                Size::new(size),
                self.key.coords.as_ref(),
                "bold glyph outline",
            )?;
        }
        Ok(())
    }

    /// Extract a local unhinted outline (exact scalable geometry).
    pub fn outline(&self) -> Result<Vec<TextSegment>, String> {
        let mut pen = Pen::default();
        self.append(&mut pen, [0.; 2])?;
        Ok(pen.outline)
    }

    /// Extract a local outline with FreeType-equivalent smooth light vertical hinting
    /// at UI sizes while preserving exact subpixel advance widths for GPU coverage AA.
    pub fn outline_hinted(&self, scale: f32) -> Result<Vec<TextSegment>, String> {
        let size = f32::from_bits(self.key.size);
        let ppem = size * scale;
        if !scale.is_finite()
            || scale <= 0.
            // Android system faces without native instructions already have
            // subpixel coverage. Avoid classifying the entire font per new glyph.
            || (cfg!(target_os = "android") && !self.collection.prefer_interpreter())
            || ppem > MAX_HINTED_PPEM
            || self.key.embolden
            || self.key.skew != 0
        {
            return self.outline();
        }
        let engine = if self.collection.prefer_interpreter() {
            Engine::Interpreter
        } else {
            let key = (self.key.font, self.key.face);
            let styles = AUTO_STYLES.with_borrow_mut(|cache| {
                cache.get(&key).unwrap_or_else(|| {
                    let styles = GlyphStyles::new(&self.collection);
                    cache.insert(key, styles.clone(), 0);
                    styles
                })
            });
            Engine::Auto(Some(styles))
        };
        let options = HintingOptions {
            engine,
            target: Target::Smooth {
                mode: SmoothMode::Light,
                symmetric_rendering: true,
                preserve_linear_metrics: true,
            },
        };
        let Ok(hinter) = HintingInstance::new(
            &self.collection,
            Size::new(ppem),
            LocationRef::new(self.key.coords.as_ref()),
            options,
        ) else {
            return self.outline();
        };
        let mut pen = Pen {
            scale: 1. / f64::from(scale),
            ..Pen::default()
        };
        self.glyph
            .draw(DrawSettings::hinted(&hinter, false), &mut pen)
            .map_err(|e| format!("hinted glyph outline: {e}"))?;
        Ok(pen.outline)
    }
}

pub fn visit_glyphs<B: Brush>(
    glyphs: &GlyphRun<'_, B>,
    visit: impl FnMut(PositionedGlyph<'_>) -> Result<(), String>,
) -> Result<(), String> {
    walk_glyphs(glyphs, false, visit)
}

/// Visit every positioned glyph in visual order together with its source UTF-8 cluster range.
pub fn visit_clusters(
    glyphs: &GlyphRun<'_, ()>,
    mut visit: impl FnMut(std::ops::Range<usize>, PositionedGlyph<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let mut ranges = glyphs
        .run()
        .visual_clusters()
        .flat_map(|cluster| std::iter::repeat_n(cluster.text_range(), cluster.glyphs().count()));
    visit_glyphs(glyphs, |glyph| {
        visit(
            ranges.next().ok_or("missing text cluster for glyph")?,
            glyph,
        )
    })
}

/// Convert a Windows character-cell height to (em size, baseline from the top).
/// The OS/2 clipping metrics include internal leading unlike typographic metrics.
pub fn windows_cell(font: &FontData, height: f32) -> Option<(f32, f32)> {
    let face = parse_face(font).ok()?;
    let metrics = face.os2().ok()?;
    let ascent = f32::from(metrics.us_win_ascent());
    let total = ascent + f32::from(metrics.us_win_descent());
    let units = f32::from(face.head().ok()?.units_per_em());
    if total == 0. || units == 0. {
        return None;
    }
    Some((height * units / total, height * ascent / total))
}

pub(crate) fn parse_face(font: &FontData) -> Result<FontRef<'_>, String> {
    FontRef::from_index(font.data.as_ref(), font.index).map_err(|e| format!("text font: {e}"))
}

#[allow(clippy::too_many_arguments)]
fn emit_positioned_glyph<'a>(
    font: &'a FontData,
    face: &FontRef<'a>,
    glyph_id: u32,
    position: [f32; 2],
    font_size: f32,
    key: &mut GlyphKey,
    coords: &Arc<[NormalizedCoord]>,
    require_outline: bool,
    visit: &mut impl FnMut(PositionedGlyph<'a>) -> Result<(), String>,
) -> Result<(), String> {
    let outlines = face.outline_glyphs();
    let id = glyph_id.into();
    let outline = outlines.get(id);
    let size = Size::new(font_size);
    if !require_outline
        && (outline.is_none()
            || face.color_glyphs().get(id).is_some()
            || face.bitmap_strikes().glyph_for_size(size, id).is_some())
    {
        return visit(PositionedGlyph::Raster(RasterGlyph {
            font,
            id: glyph_id,
            position,
            size: font_size,
            coords: coords.clone(),
        }));
    }
    if glyph_id == 0 && require_outline {
        return Err(
            "font has a missing glyph; choose an outline font with the necessary glyphs".into(),
        );
    }
    key.id = glyph_id;
    visit(PositionedGlyph::Outline(OutlineGlyph {
        key: key.clone(),
        position,
        glyph: outline.ok_or("color and bitmap glyphs require an outline font")?,
        collection: outlines,
    }))
}

fn walk_glyphs<B: Brush>(
    glyphs: &GlyphRun<'_, B>,
    require_outline: bool,
    mut visit: impl FnMut(PositionedGlyph<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let run = glyphs.run();
    let font = run.font();
    let synthesis = run.synthesis();
    let face = parse_face(font)?;
    let coords: Arc<[NormalizedCoord]> = run
        .normalized_coords()
        .iter()
        .map(|c| NormalizedCoord::from_bits(c.to_bits()))
        .collect();
    let mut key = GlyphKey {
        font: font.data.id(),
        face: font.index,
        id: 0,
        size: run.font_size().to_bits(),
        skew: synthesis
            .skew()
            .map_or(0., |angle| angle.to_radians().tan())
            .to_bits(),
        embolden: synthesis.embolden(),
        coords: coords.clone(),
    };
    for glyph in glyphs.positioned_glyphs() {
        emit_positioned_glyph(
            font,
            &face,
            glyph.id,
            [glyph.x, glyph.y],
            run.font_size(),
            &mut key,
            &coords,
            require_outline,
            &mut visit,
        )?;
    }
    Ok(())
}

fn walk_vertical_glyphs<'a>(
    layout: &'a VerticalLayout,
    require_outline: bool,
    mut visit: impl FnMut(std::ops::Range<usize>, PositionedGlyph<'a>) -> Result<(), String>,
) -> Result<(), String> {
    let mut cached: Option<(u64, u32, FontRef<'a>)> = None;
    for glyph in &layout.glyphs {
        let font_id = glyph.font.data.id();
        let face_index = glyph.font.index;
        let face = match &cached {
            Some((id, idx, f)) if *id == font_id && *idx == face_index => f,
            _ => {
                let parsed = parse_face(&glyph.font)?;
                &cached.insert((font_id, face_index, parsed)).2
            }
        };
        let mut key = GlyphKey {
            font: font_id,
            face: face_index,
            id: glyph.id,
            size: glyph.size.to_bits(),
            skew: glyph.skew.to_bits(),
            embolden: glyph.embolden,
            coords: glyph.coords.clone(),
        };
        let cluster = glyph.cluster.clone();
        emit_positioned_glyph(
            &glyph.font,
            face,
            glyph.id,
            glyph.position,
            glyph.size,
            &mut key,
            &glyph.coords,
            require_outline,
            &mut |positioned| visit(cluster.clone(), positioned),
        )?;
    }
    Ok(())
}

#[cfg(any(feature = "catalog", all(target_arch = "wasm32", feature = "portable")))]
pub(crate) fn exact_outline(
    face: FontRef<'_>,
    text: &str,
    size: f32,
) -> Result<Option<ShapedText>, String> {
    let size = Size::new(size);
    let map = face.charmap();
    let outlines = face.outline_glyphs();
    let bitmaps = face.bitmap_strikes();
    let colors = face.color_glyphs();
    let metrics = face.glyph_metrics(size, LocationRef::default());
    let mut pen = Pen {
        bounds: [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        ..Pen::default()
    };
    for ch in text.chars() {
        let Some(glyph) = map.map(ch) else {
            return Ok(None);
        };
        if colors.get(glyph).is_some() || bitmaps.glyph_for_size(size, glyph).is_some() {
            return Ok(None);
        }
        let Some(outline) = outlines.get(glyph) else {
            return Ok(None);
        };
        pen.draw(
            &outline,
            size,
            LocationRef::default(),
            "font specimen glyph",
        )?;
        pen.offset[0] += f64::from(metrics.advance_width(glyph).unwrap_or_default());
    }
    Ok((!pen.outline.is_empty())
        .then(|| ShapedText::from_outlines(pen.bounds, pen.outline, pen.offset[0], [0.; 2])))
}

pub(crate) struct Pen {
    pub(crate) outline: Vec<TextSegment>,
    current: [f64; 2],
    pub(crate) offset: [f64; 2],
    pub(crate) skew: f32,
    pub(crate) scale: f64,
    pub(crate) bounds: [f64; 4],
}

impl Default for Pen {
    fn default() -> Self {
        Self {
            outline: Vec::new(),
            current: [0.; 2],
            offset: [0.; 2],
            skew: 0.,
            scale: 1.,
            bounds: [0.; 4],
        }
    }
}

impl Pen {
    pub(crate) fn check_budget(&self, max_bytes: usize) -> Result<(), String> {
        (self.outline.len() <= max_bytes / size_of::<TextSegment>())
            .then_some(())
            .ok_or_else(|| "text exceeds its glyph outline byte budget".into())
    }

    pub(crate) fn draw<'a>(
        &mut self,
        glyph: &skrifa::outline::OutlineGlyph<'_>,
        size: Size,
        coords: impl Into<LocationRef<'a>>,
        label: &str,
    ) -> Result<(), String> {
        glyph
            .draw(DrawSettings::unhinted(size, coords), self)
            .map(|_| ())
            .map_err(|e| format!("{label}: {e}"))
    }

    fn point(&mut self, x: f32, y: f32) -> [f64; 2] {
        let point = [
            self.offset[0] + f64::from(x + self.skew * y) * self.scale,
            self.offset[1] - f64::from(y) * self.scale,
        ];
        for (axis, value) in point.into_iter().enumerate() {
            self.bounds[axis] = self.bounds[axis].min(value);
            self.bounds[axis + 2] = self.bounds[axis + 2].max(value);
        }
        point
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.current = self.point(x, y);
        self.outline.push(TextSegment::Move(self.current));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.current = self.point(x, y);
        self.outline.push(TextSegment::Line(self.current));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let control = self.point(cx, cy);
        let end = self.point(x, y);
        let cubic = |p: [f64; 2]| std::array::from_fn(|i| p[i] + (control[i] - p[i]) * (2. / 3.));
        self.outline
            .push(TextSegment::Curve(cubic(self.current), cubic(end), end));
        self.current = end;
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let (a, b) = (self.point(ax, ay), self.point(bx, by));
        self.current = self.point(x, y);
        self.outline.push(TextSegment::Curve(a, b, self.current));
    }
    fn close(&mut self) {
        self.outline.push(TextSegment::Close);
    }
}
