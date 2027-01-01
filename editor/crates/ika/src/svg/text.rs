//! Convert SVG text into paths using the shared Ika font registry.

use crate::{
    draw::{self, PathMeasure},
    fonts::{
        Font, TextSegment,
        portable::shaping::{MAX_TEXT_BYTES, Options, glyph_outlines, paragraph, shape},
        typography::FontStyle,
    },
};
use panko::{DAffine2, DVec2};
use quick_xml::{
    Writer,
    events::{BytesEnd, BytesStart, Event as XmlEvent},
};
use std::sync::Arc;
use svgtypes::{Length, LengthListParser, NumberListParser};
use usvg::roxmltree::{Document, Node};

use super::{DEFAULT_VIEWPORT, MAX_DEPTH, NAMESPACE, css_length, href_attr, parse_viewbox};

pub(super) fn outline(source: &str, document: &Document<'_>) -> Result<String, String> {
    if document
        .descendants()
        .any(|n| n.has_tag_name((NAMESPACE, "style")))
    {
        return Err("Ika SVG text does not yet resolve stylesheet rules".into());
    }
    let source = source.as_bytes();
    let mut out = Writer::new(Vec::with_capacity(source.len()));
    let mut offset = 0;
    for node in document
        .descendants()
        .filter(|n| n.has_tag_name((NAMESPACE, "text")))
    {
        let range = node.range();
        out.get_mut()
            .extend_from_slice(&source[offset..range.start]);
        Layout::default().outline(node, &mut out)?;
        offset = range.end;
    }
    out.get_mut().extend_from_slice(&source[offset..]);
    String::from_utf8(out.into_inner()).map_err(|e| e.to_string())
}

struct TextPath {
    measure: PathMeasure,
    start: f64,
}

impl TextPath {
    fn new(node: Node<'_, '_>, font_size: f64) -> Result<Self, String> {
        let href = href_attr(node)
            .and_then(|v| v.strip_prefix('#'))
            .ok_or("SVG textPath requires a local path reference")?;
        let source = node
            .document()
            .descendants()
            .find(|el| el.attribute("id") == Some(href))
            .ok_or("SVG textPath references missing geometry")?;
        let name = source.tag_name().name();
        if !source.has_tag_name((NAMESPACE, name))
            || !matches!(
                name,
                "path" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "rect"
            )
        {
            return Err("SVG textPath requires a basic shape or path".into());
        }
        let mut shape =
            BytesStart::new(name).with_attributes([("id", "text-path"), ("stroke", "black")]);
        for prop in [
            "d",
            "points",
            "x",
            "y",
            "x1",
            "y1",
            "x2",
            "y2",
            "cx",
            "cy",
            "r",
            "rx",
            "ry",
            "width",
            "height",
            "transform",
        ] {
            if let Some(value) = local_property(source, prop) {
                if value.contains('%') {
                    return Err("SVG textPath source percentage geometry is unsupported".into());
                }
                shape.push_attribute((prop, value));
            }
        }
        let mut svg = Writer::new(Vec::new());
        svg.create_element("svg")
            .with_attributes([("xmlns", NAMESPACE), ("width", "1"), ("height", "1")])
            .write_inner_content(|xml| xml.write_event(XmlEvent::Empty(shape)))
            .expect("write SVG geometry to Vec");
        let tree = usvg::Tree::from_data(svg.get_ref(), &usvg::Options::default())
            .map_err(|e| format!("SVG textPath: {e}"))?;
        let Some(usvg::Node::Path(path)) = tree.node_by_id("text-path") else {
            return Err("SVG textPath has no measurable geometry".into());
        };
        let geom = draw::transform_path(
            draw::svg::path(path.data()),
            draw::svg::transform(path.abs_transform()),
        );
        let measure = PathMeasure::new(&geom, 0.05)?;
        let offset = node
            .attribute("startOffset")
            .map(|v| v.trim().parse::<Length>())
            .transpose()
            .map_err(|e| format!("SVG textPath startOffset: {e}"))?
            .unwrap_or_default();
        let start = length(offset, font_size, f64::from(measure.length()))?;
        Ok(Self { measure, start })
    }

    fn sample(&self, pos: DVec2, advance: f64) -> Option<(DVec2, f64)> {
        let center = advance * 0.5;
        let (pt, tan) = self.measure.sample((pos.x + center) as f32)?;
        let tangent = DVec2::new(f64::from(tan.x), f64::from(tan.y));
        Some((
            DVec2::new(f64::from(pt.x), f64::from(pt.y)) - tangent * center
                + tangent.perp() * pos.y,
            tangent.to_angle(),
        ))
    }
}

#[derive(Default)]
struct Layout<'a, 'input> {
    events: Vec<Event<'a, 'input>>,
    positions: Vec<PositionLists>,
    char_index: usize,
    cursor: DVec2,
    anchor_start: f64,
    anchor_index: usize,
    alignment: f64,
    text_path: Option<Arc<TextPath>>,
    have_text: bool,
    pending_space: bool,
}

enum Event<'a, 'input> {
    Open(Node<'a, 'input>),
    Path(PlacedOutline),
    Close,
}

struct PlacedOutline {
    segments: Arc<Vec<TextSegment>>,
    position: DVec2,
    angle: f64,
    advance: f64,
    text_path: Option<Arc<TextPath>>,
}

struct PositionLists {
    start: usize,
    coords: [Vec<f64>; 4],
    rotation: Vec<f64>,
}

#[derive(Default)]
struct Position {
    x: Option<f64>,
    y: Option<f64>,
    offset: DVec2,
    angle: f64,
}

impl Position {
    fn absolute(&self) -> bool {
        self.x.is_some() || self.y.is_some()
    }
}

impl PositionLists {
    fn new(node: Node<'_, '_>, font_size: f64, start: usize) -> Result<Self, String> {
        let vp = node
            .ancestors()
            .find(|a| a.has_tag_name((NAMESPACE, "svg")))
            .expect("SVG text has a containing viewport");
        let [w, h] = viewport_size(vp)?;
        let mut coords = [const { Vec::new() }; 4];
        for ((prop, ext), vals) in [("x", w), ("y", h), ("dx", w), ("dy", h)]
            .into_iter()
            .zip(&mut coords)
        {
            for entry in LengthListParser::from(local_property(node, prop).unwrap_or_default()) {
                let entry = entry.map_err(|e| format!("SVG text {prop}: {e}"))?;
                vals.push(length(entry, font_size, ext)?);
            }
        }
        let rotation = NumberListParser::from(local_property(node, "rotate").unwrap_or_default())
            .map(|v| v.map(f64::to_radians))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("SVG text rotation: {e}"))?;
        Ok(Self {
            start,
            coords,
            rotation,
        })
    }
}

impl<'a, 'input: 'a> Layout<'a, 'input> {
    fn outline(mut self, node: Node<'a, 'input>, out: &mut Writer<Vec<u8>>) -> Result<(), String> {
        self.group(node, true, node.children().any(|c| c.is_element()))?;
        self.align_chunk();
        let mut path = BytesStart::new("path");
        let mut data = String::new();
        for event in self.events {
            let event = match event {
                Event::Open(node) => {
                    let mut group = BytesStart::new("g");
                    group.push_attribute(("xmlns", NAMESPACE));
                    for attr in node.attributes().filter(|a| a.namespace().is_none()) {
                        if !matches!(
                            attr.name(),
                            "x" | "y" | "dx" | "dy" | "rotate" | "href" | "startOffset"
                        ) {
                            group.push_attribute((attr.name(), attr.value()));
                        }
                    }
                    XmlEvent::Start(group)
                }
                Event::Path(o) => {
                    data.clear();
                    o.write_geometry(&mut data);
                    if data.is_empty() {
                        continue;
                    }
                    path.clear_attributes().push_attribute(("d", data.as_str()));
                    XmlEvent::Empty(path.borrow())
                }
                Event::Close => XmlEvent::End(BytesEnd::new("g")),
            };
            out.write_event(event).expect("write SVG outlines to Vec");
        }
        Ok(())
    }

    fn group(&mut self, node: Node<'a, 'input>, root: bool, multi: bool) -> Result<(), String> {
        if self.positions.len() == MAX_DEPTH {
            return Err("SVG text nesting exceeds the image budget".into());
        }
        const UNSUPPORTED: &[&str] = &[
            "textLength",
            "lengthAdjust",
            "dominant-baseline",
            "alignment-baseline",
            "baseline-shift",
            "text-decoration",
            "font-stretch",
            "direction",
            "writing-mode",
        ];
        if let Some(name) = UNSUPPORTED.iter().find(|n| property(node, n).is_some()) {
            return Err(format!("Unsupported SVG text property: {name}"));
        }
        if multi
            && ["fill", "stroke"]
                .iter()
                .any(|n| property(node, n).is_some_and(|p| p.contains("url(")))
        {
            return Err("SVG paint servers on multiple text spans require a shared outline".into());
        }
        let alignment = match property(node, "text-anchor") {
            Some("middle") => 0.5,
            Some("end") => 1.,
            Some("start") | None => 0.,
            Some(_) => return Err("Unsupported SVG text anchor".into()),
        };
        let (font, options) = typography(node)?;
        self.positions
            .push(PositionLists::new(node, options.size, self.char_index)?);
        if root {
            self.alignment = alignment;
        }
        let is_path = node.has_tag_name((NAMESPACE, "textPath"));
        let before_path = self.cursor;
        if is_path {
            if self.text_path.is_some() {
                return Err("SVG textPath cannot contain another textPath".into());
            }
            let tp = Arc::new(TextPath::new(node, options.size)?);
            self.chunk(DVec2::new(tp.start, 0.), alignment);
            self.text_path = Some(tp);
        }
        self.events.push(Event::Open(node));
        let (preserve_spaces, preserve_breaks) = match property(node, "white-space") {
            Some("pre" | "pre-wrap" | "break-spaces") => (true, true),
            Some("pre-line") => (false, true),
            Some("normal" | "nowrap") => (false, false),
            Some(value) => return Err(format!("Unsupported SVG white-space: {value}")),
            None => {
                let space = node
                    .ancestors()
                    .find_map(|a| a.attribute(("http://www.w3.org/XML/1998/namespace", "space")));
                (space == Some("preserve"), false)
            }
        };
        for child in node.children() {
            if child.has_tag_name((NAMESPACE, "tspan"))
                || child.has_tag_name((NAMESPACE, "textPath"))
            {
                self.group(child, false, multi)?;
            } else if child.is_element() {
                return Err(format!(
                    "SVG text element {} is unsupported",
                    child.tag_name().name()
                ));
            } else if child.is_text()
                && let Some(text) = child.text()
            {
                let text = self.whitespace(text, preserve_spaces, preserve_breaks);
                if text.len() > MAX_TEXT_BYTES {
                    return Err("SVG text run exceeds its byte budget".into());
                }
                let step = if text.contains('\n') {
                    line_height(node, &font, &options)?
                } else {
                    0.
                };
                for (i, line) in text.split('\n').enumerate() {
                    if i != 0 {
                        // A preserved break can carry the initial x/y on an empty line.
                        let pos = self.position(self.char_index);
                        self.char_index += 1;
                        let start = DVec2::new(
                            pos.x.unwrap_or(self.anchor_start),
                            pos.y.unwrap_or(self.cursor.y) + step,
                        );
                        self.chunk(start + pos.offset, alignment);
                    }
                    self.run(line, &font, &options, alignment)?;
                }
            }
        }
        self.events.push(Event::Close);
        self.positions.pop();
        if is_path {
            let adv = self.cursor.x - self.text_path.take().expect("open SVG textPath").start;
            self.chunk(before_path + DVec2::new(adv, 0.), alignment);
        }
        Ok(())
    }

    fn run(
        &mut self,
        text: &str,
        font: &Font,
        options: &Options,
        alignment: f64,
    ) -> Result<(), String> {
        if text.is_empty() {
            return Ok(());
        }
        if !self.positions.iter().any(|s| {
            !s.rotation.is_empty() || s.coords.iter().any(|c| self.char_index - s.start < c.len())
        }) {
            self.char_index += text.chars().count();
            return self.segment(text, None, font, options);
        }
        let mut chars: Vec<_> = text
            .char_indices()
            .map(|(byte, _)| {
                let pos = self.position(self.char_index);
                self.char_index += 1;
                (byte, pos)
            })
            .collect();
        chars.push((text.len(), Position::default()));
        let mut start = 0;
        for (i, (end_byte, pos)) in chars.iter().enumerate().skip(1) {
            if !pos.absolute() && *end_byte != text.len() {
                continue;
            }
            let chunk = &chars[start..i];
            let first = &chunk[0].1;
            if first.absolute() {
                self.chunk(
                    DVec2::new(
                        first.x.unwrap_or(self.cursor.x),
                        first.y.unwrap_or(self.cursor.y),
                    ),
                    alignment,
                );
            }
            self.segment(&text[chunk[0].0..*end_byte], Some(chunk), font, options)?;
            start = i;
        }
        Ok(())
    }

    fn segment(
        &mut self,
        text: &str,
        chars: Option<&[(usize, Position)]>,
        font: &Font,
        options: &Options,
    ) -> Result<(), String> {
        let plain = chars.is_none_or(|cs| {
            cs.iter()
                .all(|(_, p)| p.offset == DVec2::ZERO && p.angle == 0.)
        });
        if self.text_path.is_none() && plain {
            let shaped = shape(font, text, options)?;
            if shaped.color_glyphs {
                return Err(
                    "SVG text with colored glyphs cannot be represented by outlines".into(),
                );
            }
            self.add_outline(shaped.outline.clone(), self.cursor, 0., shaped.advance);
            self.cursor.x += shaped.advance;
            return Ok(());
        }
        let (glyphs, advance) = glyph_outlines(font, text, options)?;
        let mut total_offset = DVec2::ZERO;
        let offsets = chars.filter(|_| !plain).map(|cs| {
            let start = cs[0].0;
            cs.iter()
                .map(|(byte, p)| {
                    total_offset += p.offset;
                    (*byte - start, total_offset, p.angle)
                })
                .collect::<Vec<_>>()
        });
        for glyph in glyphs {
            let (off, angle) = match &offsets {
                Some(offs) => {
                    let idx = offs
                        .partition_point(|(b, _, _)| *b <= glyph.cluster)
                        .saturating_sub(1);
                    (offs[idx].1, offs[idx].2)
                }
                None => (DVec2::ZERO, 0.),
            };
            let pos = self.cursor + DVec2::from_array(glyph.position) + off;
            self.add_outline(Arc::new(glyph.outline), pos, angle, glyph.advance);
        }
        self.cursor += total_offset + DVec2::new(advance, 0.);
        Ok(())
    }

    fn add_outline(
        &mut self,
        segments: Arc<Vec<TextSegment>>,
        position: DVec2,
        angle: f64,
        advance: f64,
    ) {
        if !segments.is_empty() {
            self.events.push(Event::Path(PlacedOutline {
                segments,
                position,
                angle,
                advance,
                text_path: self.text_path.clone(),
            }));
        }
    }

    fn position(&self, index: usize) -> Position {
        let scopes = || self.positions.iter().rev().map(|s| (s, index - s.start));
        let coord = |ax: usize| scopes().find_map(|(s, i)| s.coords[ax].get(i).copied());
        let angle = scopes()
            .find_map(|(s, i)| s.rotation.get(i))
            .or_else(|| scopes().find_map(|(s, _)| s.rotation.last()))
            .copied()
            .unwrap_or_default();
        Position {
            x: coord(0),
            y: coord(1),
            offset: DVec2::new(coord(2).unwrap_or_default(), coord(3).unwrap_or_default()),
            angle,
        }
    }

    fn chunk(&mut self, position: DVec2, alignment: f64) {
        self.align_chunk();
        self.alignment = alignment;
        self.cursor = position;
        self.anchor_index = self.events.len();
        self.anchor_start = position.x;
    }

    fn align_chunk(&mut self) {
        let shift = (self.cursor.x - self.anchor_start) * self.alignment;
        for event in &mut self.events[self.anchor_index..] {
            if let Event::Path(outline) = event {
                outline.position.x -= shift;
            }
        }
    }

    fn whitespace(&mut self, text: &str, preserve_spaces: bool, preserve_breaks: bool) -> String {
        let mut result = String::with_capacity(text.len());
        for ch in text.chars() {
            if preserve_breaks && matches!(ch, '\r' | '\n') {
                self.pending_space = false;
                self.have_text = false;
                result.push('\n');
                continue;
            }
            if ch.is_ascii_whitespace() && !preserve_spaces {
                self.pending_space = self.have_text;
                continue;
            }
            if std::mem::take(&mut self.pending_space) {
                result.push(' ');
            }
            result.push(if matches!(ch, '\r' | '\n' | '\t') {
                ' '
            } else {
                ch
            });
            self.have_text = true;
        }
        result
    }
}

impl PlacedOutline {
    fn write_geometry(self, out: &mut String) {
        let (pos, path_angle) = match self.text_path {
            Some(path) => match path.sample(self.position, self.advance) {
                Some(sample) => sample,
                None => return,
            },
            None => (self.position, 0.),
        };
        let angle = self.angle + path_angle;
        let xform =
            (angle != 0.).then(|| DAffine2::from_scale_angle_translation(DVec2::ONE, angle, pos));
        let at = |pt: [f64; 2]| match xform {
            Some(xform) => xform.transform_point2(DVec2::from_array(pt)).to_array(),
            None => [pt[0] + pos.x, pt[1] + pos.y],
        };
        crate::fonts::write_svg_path(out, &self.segments, at);
    }
}

fn inherited_font_size(node: Node<'_, '_>) -> Result<f64, String> {
    let parent = node
        .parent()
        .filter(Node::is_element)
        .map(inherited_font_size)
        .transpose()?
        .unwrap_or(16.);
    match local_property(node, "font-size").filter(|v| *v != "inherit") {
        Some(v) => length(parse_length(v)?, parent, parent),
        None => Ok(parent),
    }
}

fn line_height(node: Node<'_, '_>, font: &Font, options: &Options) -> Result<f64, String> {
    let size = options.size;
    let height = match property(node, "line-height") {
        Some("normal") | None => {
            // Keep fractional font metrics in SVG user units, before the viewport transform.
            let layout = paragraph(font, " ", options)?;
            let run = layout
                .lines()
                .flat_map(|l| l.runs())
                .next()
                .ok_or("SVG text has no font metrics")?;
            let m = run.font_metrics();
            f64::from(m.ascent + m.descent + m.leading)
        }
        Some(value) => {
            let len = parse_length(value)?;
            if len.unit == svgtypes::LengthUnit::None {
                len.number * size
            } else {
                length(len, size, size)?
            }
        }
    };
    if !height.is_finite() || height < 0. {
        return Err("Invalid SVG line height".into());
    }
    Ok(height)
}

fn typography(node: Node<'_, '_>) -> Result<(Font, Options), String> {
    let size = inherited_font_size(node)?;
    if size <= 0. {
        return Err("SVG font size must be positive".into());
    }
    let font = property(node, "font-family").map_or(Ok(Font::default()), |f| {
        Font::family(f, Font::DEFAULT_FAMILY)
    })?;
    let mut options = Options::new(size);
    let spacing = |name| match property(node, name) {
        Some("normal") | None => Ok(0.),
        Some(v) => length(parse_length(v)?, size, size),
    };
    options.tracking = spacing("letter-spacing")?;
    options.word_spacing = spacing("word-spacing")?;
    options.weight = match property(node, "font-weight") {
        Some("bold" | "bolder") => 700,
        Some("normal") | None => 400,
        Some("lighter") => 300,
        Some(v) => v.parse().map_err(|_| "Unsupported SVG font weight")?,
    };
    options.style = match property(node, "font-style") {
        Some("italic") => FontStyle::Italic,
        Some("oblique") => FontStyle::Oblique,
        Some("normal") | None => FontStyle::Normal,
        Some(_) => return Err("Unsupported SVG font style".into()),
    };
    Ok((font, options))
}

fn local_property<'a, 'input: 'a>(node: Node<'a, 'input>, name: &str) -> Option<&'a str> {
    node.attribute("style")
        .and_then(|s| {
            s.rsplit(';')
                .filter_map(|e| e.split_once(':'))
                .find(|(p, _)| p.trim() == name)
                .map(|(_, v)| v.trim())
        })
        .or_else(|| node.attribute(name))
}

fn property<'a, 'input: 'a>(node: Node<'a, 'input>, name: &str) -> Option<&'a str> {
    node.ancestors()
        .filter(|n| n.is_element())
        .find_map(|n| local_property(n, name).filter(|v| *v != "inherit"))
}

fn viewport_size(node: Node<'_, '_>) -> Result<[f64; 2], String> {
    if let Some(vb) = parse_viewbox(node, "SVG text viewBox")? {
        return Ok([vb.w, vb.h]);
    }
    let fallback = DEFAULT_VIEWPORT.to_array().map(f64::from);
    let mut size = fallback;
    for (ax, name) in ["width", "height"].into_iter().enumerate() {
        if let Some(v) = node.attribute(name) {
            size[ax] = length(parse_length(v)?, 16., fallback[ax])?;
        }
    }
    Ok(size)
}

fn parse_length(value: &str) -> Result<Length, String> {
    value
        .trim()
        .parse()
        .map_err(|e| format!("SVG text length: {e}"))
}

fn length(value: Length, font_size: f64, extent: f64) -> Result<f64, String> {
    let result = css_length(value, Some(font_size), Some(extent)).expect("SVG length unit");
    if !result.is_finite() {
        return Err("SVG text length exceeds rendering range".into());
    }
    Ok(result)
}
