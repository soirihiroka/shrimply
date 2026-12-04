//! Portable font registration, layout, and glyph outlines.

mod layout;
#[cfg(target_arch = "wasm32")]
pub use layout::configure_web_fonts;
#[cfg(all(feature = "system", not(target_arch = "wasm32")))]
pub use layout::system_outlines;
pub use layout::{
    LayoutOptions, epoch, family_available, layout, layout_with, register_font_faces,
};

use crate::{ShapedText, TextSegment};
use parley::{Brush, GlyphRun, Layout, PositionedLayoutItem};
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
        outline: Vec::new(),
        offset: [0.; 2],
        skew: 0.,
        current: [0.; 2],
        bounds: [
            0.,
            f64::from(-baseline),
            advance,
            f64::from(layout.height() - baseline),
        ],
    };
    for line in layout.lines() {
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyphs) = item else {
                continue;
            };
            append_run(&mut pen, &glyphs, baseline, max_bytes)?;
        }
    }
    Ok(Arc::new(ShapedText::from_outlines(
        pen.bounds,
        pen.outline,
        advance,
        [0., f64::from(-baseline)],
    )))
}

/// Visit styled outlines in top-left layout coordinates.
pub fn visit_runs<B: Brush>(
    layout: &Layout<B>,
    visible_y: Option<[f32; 2]>,
    max_bytes: usize,
    mut visit: impl FnMut(&B, &[TextSegment]),
) -> Result<(), String> {
    let mut pen = Pen {
        outline: Vec::new(),
        offset: [0.; 2],
        skew: 0.,
        current: [0.; 2],
        bounds: [0.; 4],
    };
    let mut remaining = max_bytes;
    for line in layout.lines() {
        let metrics = line.metrics();
        if visible_y.is_some_and(|[top, bottom]| {
            metrics.block_max_coord < top || metrics.block_min_coord > bottom
        }) {
            continue;
        }
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(glyphs) = item else {
                continue;
            };
            pen.outline.clear();
            append_run(&mut pen, &glyphs, 0., remaining)?;
            remaining -= pen.outline.len() * std::mem::size_of::<TextSegment>();
            visit(&glyphs.style().brush, &pen.outline);
        }
    }
    Ok(())
}

fn append_run<B: Brush>(
    pen: &mut Pen,
    glyphs: &GlyphRun<'_, B>,
    baseline: f32,
    max_bytes: usize,
) -> Result<(), String> {
    let run = glyphs.run();
    let font = run.font();
    let synthesis = run.synthesis();
    pen.skew = synthesis
        .skew()
        .map_or(0., |angle| angle.to_radians().tan());
    let face = FontRef::from_index(font.data.as_ref(), font.index)
        .map_err(|error| format!("text font: {error}"))?;
    let outlines = face.outline_glyphs();
    let coords: Vec<_> = run
        .normalized_coords()
        .iter()
        .map(|coord| skrifa::instance::NormalizedCoord::from_bits(coord.to_bits()))
        .collect();
    let settings = || DrawSettings::unhinted(Size::new(run.font_size()), coords.as_slice());
    for glyph in glyphs.positioned_glyphs() {
        if glyph.id == 0 {
            return Err(
                "font has a missing glyph; choose an outline font with the necessary glyphs".into(),
            );
        }
        let outline = outlines
            .get(glyph.id.into())
            .ok_or("color and bitmap glyphs require an outline font")?;
        pen.offset = [f64::from(glyph.x), f64::from(glyph.y - baseline)];
        outline
            .draw(settings(), pen)
            .map_err(|error| format!("glyph outline: {error}"))?;
        if synthesis.embolden() {
            pen.offset[0] += f64::from(run.font_size()) / 24.;
            outline
                .draw(settings(), pen)
                .map_err(|error| format!("bold glyph outline: {error}"))?;
        }
        if pen.outline.len() > max_bytes / std::mem::size_of::<TextSegment>() {
            return Err("text exceeds its glyph outline byte budget".into());
        }
    }
    Ok(())
}

#[cfg(feature = "catalog")]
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
        outline: Vec::new(),
        offset: [0.; 2],
        skew: 0.,
        current: [0.; 2],
        bounds: [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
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
