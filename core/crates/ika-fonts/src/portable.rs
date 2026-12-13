//! Portable font registration, layout, and glyph outlines.

mod layout;
#[cfg(target_arch = "wasm32")]
pub use layout::configure_web_fonts;
#[cfg(any(feature = "catalog", all(target_arch = "wasm32", feature = "portable")))]
pub(crate) use layout::font_context;
#[cfg(all(feature = "system", not(target_arch = "wasm32")))]
pub use layout::preload_system_fonts;
#[cfg(feature = "system")]
pub use layout::system_outlines;
pub use layout::{
    LayoutOptions, epoch, family_available, layout, layout_with, register_font_faces,
};
pub use parley::layout::{Affinity, Cursor, Selection};
pub type Paragraph = parley::Layout<()>;

pub fn ui_layout(text: &str, style: &crate::typography::TextStyle) -> Result<Paragraph, String> {
    ui_paragraph(text, style, None)
}

pub fn ui_paragraph(
    text: &str,
    style: &crate::typography::TextStyle,
    width: Option<f32>,
) -> Result<Paragraph, String> {
    ui_text_block(text, style, width, None, false)
}

/// Shape one complete text block, keeping line breaks, direction and the
/// optional fixed line spacing in the same layout used for painting.
pub fn ui_text_block(
    text: &str,
    style: &crate::typography::TextStyle,
    width: Option<f32>,
    line_height: Option<f32>,
    centered: bool,
) -> Result<Paragraph, String> {
    use crate::typography::{FontStyle, FontWeight};
    use parley::StyleProperty;
    let font = crate::Font::from(&style.families);
    let weight = match style.weight {
        FontWeight::Thin => 100.,
        FontWeight::ExtraLight => 200.,
        FontWeight::Light => 300.,
        FontWeight::Normal => 400.,
        FontWeight::Medium => 500.,
        FontWeight::Semibold => 600.,
        FontWeight::Bold => 700.,
        FontWeight::ExtraBold => 800.,
        FontWeight::Black => 900.,
    };
    let slant = match style.style {
        FontStyle::Normal => parley::FontStyle::Normal,
        FontStyle::Italic => parley::FontStyle::Italic,
        FontStyle::Oblique => parley::FontStyle::Oblique(None),
    };
    let mut paragraph = layout(
        &font,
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

use crate::{ShapedText, TextSegment};
use parley::{Brush, FontData, GlyphRun, Layout, PositionedLayoutItem};
use skrifa::{
    FontRef, MetadataProvider,
    instance::Size,
    outline::{DrawSettings, OutlinePen},
};
use std::sync::Arc;

pub fn validate(bytes: &[u8]) -> Result<(), String> {
    FontRef::from_index(bytes, 0)
        .map(|_| ())
        .map_err(|error| format!("invalid font: {error}"))
}

pub fn first_baseline<B: Brush>(layout: &Layout<B>) -> f32 {
    layout
        .lines()
        .next()
        .map_or(0., |line| line.metrics().baseline)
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
        append_run(&mut pen, &glyphs, baseline, max_bytes, None)?;
    }
    Ok(Arc::new(ShapedText::from_outlines(
        pen.bounds,
        pen.outline,
        advance,
        [0., f64::from(-baseline)],
    )))
}

/// A styled outline batch or a glyph that needs its font's paint or bitmap tables.
pub enum GlyphDrawing<'a> {
    Outline(&'a [TextSegment]),
    Raster(RasterGlyph<'a>),
}

pub struct RasterGlyph<'a> {
    pub font: &'a FontData,
    pub id: u32,
    pub position: [f32; 2],
    pub size: f32,
}

pub use skrifa::bitmap::{BitmapData, BitmapGlyph, Origin as BitmapOrigin};

impl RasterGlyph<'_> {
    pub fn bitmap(&self) -> Option<(BitmapGlyph<'_>, f32)> {
        let face = FontRef::from_index(self.font.data.as_ref(), self.font.index).ok()?;
        let bitmap = face
            .bitmap_strikes()
            .glyph_for_size(Size::new(self.size), self.id.into())?;
        Some((
            bitmap,
            self.size
                / f32::from(
                    face.metrics(Size::unscaled(), skrifa::instance::LocationRef::default())
                        .units_per_em,
                ),
        ))
    }
    pub fn fallback_outline(&self) -> Result<Vec<TextSegment>, String> {
        let face = FontRef::from_index(self.font.data.as_ref(), self.font.index)
            .map_err(|error| error.to_string())?;
        let outlines = face.outline_glyphs();
        let mut pen = Pen {
            offset: self.position.map(f64::from),
            ..Pen::default()
        };
        if let Some(outline) = outlines
            .get(self.id.into())
            .or_else(|| outlines.get(0u32.into()))
        {
            outline
                .draw(
                    DrawSettings::unhinted(
                        Size::new(self.size),
                        skrifa::instance::LocationRef::default(),
                    ),
                    &mut pen,
                )
                .map_err(|error| error.to_string())?;
        }
        Ok(pen.outline)
    }
}

/// Visit styled glyphs in top-left layout coordinates and in painting order.
pub fn visit_runs<B: Brush>(
    layout: &Layout<B>,
    visible_y: Option<[f32; 2]>,
    max_bytes: usize,
    mut visit: impl FnMut(&B, GlyphDrawing<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let mut pen = Pen::default();
    let mut remaining = max_bytes;
    for glyphs in glyph_runs(layout, visible_y) {
        let brush = &glyphs.style().brush;
        let budget = remaining;
        append_run(
            &mut pen,
            &glyphs,
            0.,
            budget,
            Some(&mut |pen, glyph| {
                visit_outline(&mut visit, brush, pen, &mut remaining)?;
                visit(brush, GlyphDrawing::Raster(glyph))
            }),
        )?;
        visit_outline(&mut visit, brush, &mut pen, &mut remaining)?;
    }
    Ok(())
}

fn visit_outline<B>(
    visit: &mut impl FnMut(&B, GlyphDrawing<'_>) -> Result<(), String>,
    brush: &B,
    pen: &mut Pen,
    remaining: &mut usize,
) -> Result<(), String> {
    if !pen.outline.is_empty() {
        *remaining = remaining
            .checked_sub(pen.outline.len() * std::mem::size_of::<TextSegment>())
            .ok_or("text exceeds its glyph outline byte budget")?;
        visit(brush, GlyphDrawing::Outline(&pen.outline))?;
        pen.outline.clear();
    }
    Ok(())
}

type GlyphFallback<'a> = dyn FnMut(&mut Pen, RasterGlyph<'_>) -> Result<(), String> + 'a;

fn append_run<B: Brush>(
    pen: &mut Pen,
    glyphs: &GlyphRun<'_, B>,
    baseline: f32,
    max_bytes: usize,
    mut fallback: Option<&mut GlyphFallback<'_>>,
) -> Result<(), String> {
    walk_glyphs(glyphs, fallback.is_none(), |glyph| match glyph {
        PositionedGlyph::Outline(glyph) => {
            let [x, y] = glyph.position;
            glyph.append(pen, [x, y - baseline])?;
            if pen.outline.len() > max_bytes / size_of::<TextSegment>() {
                return Err("text exceeds its glyph outline byte budget".into());
            }
            Ok(())
        }
        PositionedGlyph::Raster(glyph) => fallback.as_mut().expect("raster visitor")(pen, glyph),
    })
}

pub fn glyph_runs<B: Brush>(
    layout: &Layout<B>,
    visible_y: Option<[f32; 2]>,
) -> impl Iterator<Item = GlyphRun<'_, B>> {
    layout
        .lines()
        .filter(move |line| {
            let metrics = line.metrics();
            visible_y.is_none_or(|[top, bottom]| {
                metrics.block_max_coord >= top && metrics.block_min_coord <= bottom
            })
        })
        .flat_map(|line| line.items())
        .filter_map(|item| match item {
            PositionedLayoutItem::GlyphRun(run) => Some(run),
            _ => None,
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
    coords: Arc<[skrifa::instance::NormalizedCoord]>,
}

pub enum PositionedGlyph<'a> {
    Outline(OutlineGlyph<'a>),
    Raster(RasterGlyph<'a>),
}

pub struct OutlineGlyph<'a> {
    pub position: [f32; 2],
    pub key: GlyphKey,
    glyph: skrifa::outline::OutlineGlyph<'a>,
}

impl OutlineGlyph<'_> {
    fn append(&self, pen: &mut Pen, origin: [f32; 2]) -> Result<(), String> {
        let size = f32::from_bits(self.key.size);
        let settings = || DrawSettings::unhinted(Size::new(size), self.key.coords.as_ref());
        pen.offset = origin.map(f64::from);
        pen.skew = f32::from_bits(self.key.skew);
        self.glyph
            .draw(settings(), pen)
            .map_err(|error| format!("glyph outline: {error}"))?;
        if self.key.embolden {
            pen.offset[0] += f64::from(size) / 24.;
            self.glyph
                .draw(settings(), pen)
                .map_err(|error| format!("bold glyph outline: {error}"))?;
        }
        Ok(())
    }

    /// Extract a local outline only on a cache miss.
    pub fn outline(&self) -> Result<Vec<TextSegment>, String> {
        let mut pen = Pen::default();
        self.append(&mut pen, [0.; 2])?;
        Ok(pen.outline)
    }
}

pub fn visit_glyphs<B: Brush>(
    glyphs: &GlyphRun<'_, B>,
    visit: impl FnMut(PositionedGlyph<'_>) -> Result<(), String>,
) -> Result<(), String> {
    walk_glyphs(glyphs, false, visit)
}

fn walk_glyphs<B: Brush>(
    glyphs: &GlyphRun<'_, B>,
    require_outline: bool,
    mut visit: impl FnMut(PositionedGlyph<'_>) -> Result<(), String>,
) -> Result<(), String> {
    let run = glyphs.run();
    let font = run.font();
    let synthesis = run.synthesis();
    let face = FontRef::from_index(font.data.as_ref(), font.index)
        .map_err(|error| format!("text font: {error}"))?;
    let outlines = face.outline_glyphs();
    let size = Size::new(run.font_size());
    let colors = face.color_glyphs();
    let bitmaps = face.bitmap_strikes();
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
        coords: run
            .normalized_coords()
            .iter()
            .map(|coord| skrifa::instance::NormalizedCoord::from_bits(coord.to_bits()))
            .collect(),
    };
    for glyph in glyphs.positioned_glyphs() {
        let id = glyph.id.into();
        let outline = outlines.get(id);
        let position = [glyph.x, glyph.y];
        if !require_outline
            && (outline.is_none()
                || colors.get(id).is_some()
                || bitmaps.glyph_for_size(size, id).is_some())
        {
            visit(PositionedGlyph::Raster(RasterGlyph {
                font,
                id: glyph.id,
                position,
                size: run.font_size(),
            }))?;
            continue;
        }
        if glyph.id == 0 && require_outline {
            return Err(
                "font has a missing glyph; choose an outline font with the necessary glyphs".into(),
            );
        }
        key.id = glyph.id;
        visit(PositionedGlyph::Outline(OutlineGlyph {
            key: key.clone(),
            position,
            glyph: outline.ok_or("color and bitmap glyphs require an outline font")?,
        }))?;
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
    let metrics = face.glyph_metrics(size, skrifa::instance::LocationRef::default());
    let mut pen = Pen {
        bounds: [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        ..Pen::default()
    };
    for character in text.chars() {
        let Some(glyph) = map.map(character) else {
            return Ok(None);
        };
        if colors.get(glyph).is_some() || bitmaps.glyph_for_size(size, glyph).is_some() {
            return Ok(None);
        }
        let Some(outline) = outlines.get(glyph) else {
            return Ok(None);
        };
        outline
            .draw(
                DrawSettings::unhinted(size, skrifa::instance::LocationRef::default()),
                &mut pen,
            )
            .map_err(|error| format!("font specimen glyph: {error}"))?;
        pen.offset[0] += f64::from(metrics.advance_width(glyph).unwrap_or_default());
    }
    if pen.outline.is_empty() {
        return Ok(None);
    }
    Ok(Some(ShapedText::from_outlines(
        pen.bounds,
        pen.outline,
        pen.offset[0],
        [0.; 2],
    )))
}

#[derive(Default)]
struct Pen {
    outline: Vec<TextSegment>,
    current: [f64; 2],
    offset: [f64; 2],
    skew: f32,
    bounds: [f64; 4],
}

impl Pen {
    fn point(&mut self, x: f32, y: f32) -> [f64; 2] {
        let point = [
            self.offset[0] + f64::from(x + self.skew * y),
            self.offset[1] - f64::from(y),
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
        let cubic = |point: [f64; 2]| {
            std::array::from_fn(|axis| point[axis] + (control[axis] - point[axis]) * (2. / 3.))
        };
        self.outline
            .push(TextSegment::Curve(cubic(self.current), cubic(end), end));
        self.current = end;
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let a = self.point(ax, ay);
        let b = self.point(bx, by);
        self.current = self.point(x, y);
        self.outline.push(TextSegment::Curve(a, b, self.current));
    }
    fn close(&mut self) {
        self.outline.push(TextSegment::Close);
    }
}
