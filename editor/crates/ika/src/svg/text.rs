//! Convert SVG text into paths using the shared Ika font registry.

use crate::{
    draw::{self, PathMeasure},
    fonts::{
        Font, TextSegment,
        native::shaping::{MAX_TEXT_BYTES, Options, layout, shape},
    },
};
use panko::{DAffine2, DVec2};
use quick_xml::escape::escape;
use std::{fmt::Write, sync::Arc};
use svgtypes::{Length, LengthListParser, NumberListParser};
use usvg::roxmltree::{Document, Node};

use super::{DEFAULT_VIEWPORT, MAX_DEPTH, NAMESPACE, css_length, href_attr, parse_viewbox};

pub(super) fn outline(source: &str, document: &Document<'_>) -> Result<String, String> {
    if document
        .descendants()
        .any(|node| node.has_tag_name((NAMESPACE, "style")))
    {
        return Err("Ika SVG text does not yet resolve stylesheet rules".into());
    }
    let mut output = String::with_capacity(source.len());
    let mut offset = 0;
    for node in document
        .descendants()
        .filter(|node| node.has_tag_name((NAMESPACE, "text")))
    {
        let range = node.range();
        output.push_str(&source[offset..range.start]);
        Layout::default().outline(node, &mut output)?;
        offset = range.end;
    }
    output.push_str(&source[offset..]);
    Ok(output)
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
        let mut svg = format!(
            "<svg xmlns=\"{NAMESPACE}\" width=\"1\" height=\"1\"><{name} id=\"text-path\" stroke=\"black\""
        );
        for prop in [
            "d", "points", "x", "y", "x1", "y1", "x2", "y2", "cx", "cy", "r", "rx", "ry", "width",
            "height", "transform",
        ] {
            if let Some(value) = local_property(source, prop) {
                if value.contains('%') {
                    return Err("SVG textPath source percentage geometry is unsupported".into());
                }
                write!(svg, " {prop}=\"{}\"", escape(value)).expect("write path geometry");
            }
        }
        svg.push_str("/></svg>");
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())
            .map_err(|e| format!("SVG textPath: {e}"))?;
        let Some(usvg::Node::Path(path)) = tree.node_by_id("text-path") else {
            return Err("SVG textPath has no measurable geometry".into());
        };
        let geometry = draw::transform_path(
            draw::svg::path(path.data()),
            draw::svg::transform(path.abs_transform()),
        );
        let measure = PathMeasure::new(&geometry, 0.05)?;
        let offset = node
            .attribute("startOffset")
            .map(|v| v.trim().parse::<Length>())
            .transpose()
            .map_err(|e| format!("SVG textPath startOffset: {e}"))?
            .unwrap_or_default();
        let start = length(offset, font_size, f64::from(measure.length()))?;
        Ok(Self { measure, start })
    }

    fn sample(&self, position: DVec2, advance: f64) -> Option<(DVec2, f64)> {
        let center = advance * 0.5;
        let (pt, tan) = self.measure.sample((position.x + center) as f32)?;
        let tangent = DVec2::new(f64::from(tan.x), f64::from(tan.y));
        Some((
            DVec2::new(f64::from(pt.x), f64::from(pt.y))
                - tangent * center
                + tangent.perp() * position.y,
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
    coordinates: [Vec<f64>; 4],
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
        let viewport = node
            .ancestors()
            .find(|a| a.has_tag_name((NAMESPACE, "svg")))
            .expect("SVG text has a containing viewport");
        let [width, height] = viewport_size(viewport)?;
        let mut coordinates = [const { Vec::new() }; 4];
        for ((prop, extent), values) in [("x", width), ("y", height), ("dx", width), ("dy", height)]
            .into_iter()
            .zip(&mut coordinates)
        {
            for entry in LengthListParser::from(local_property(node, prop).unwrap_or_default()) {
                let entry = entry.map_err(|e| format!("SVG text {prop}: {e}"))?;
                values.push(length(entry, font_size, extent)?);
            }
        }
        let rotation = NumberListParser::from(local_property(node, "rotate").unwrap_or_default())
            .map(|v| v.map(f64::to_radians))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("SVG text rotation: {e}"))?;
        Ok(Self { start, coordinates, rotation })
    }
}

impl<'a, 'input: 'a> Layout<'a, 'input> {
    fn outline(mut self, node: Node<'a, 'input>, output: &mut String) -> Result<(), String> {
        self.group(node, true, node.children().any(|c| c.is_element()))?;
        self.align_chunk();
        for event in self.events {
            match event {
                Event::Open(node) => {
                    write!(output, "<g xmlns=\"{NAMESPACE}\"").expect("write SVG text group");
                    for attr in node.attributes().filter(|a| a.namespace().is_none()) {
                        if matches!(
                            attr.name(),
                            "x" | "y" | "dx" | "dy" | "rotate" | "href" | "startOffset"
                        ) {
                            continue;
                        }
                        write!(output, " {}=\"{}\"", attr.name(), escape(attr.value()))
                            .expect("write SVG attribute");
                    }
                    output.push('>');
                }
                Event::Path(outline) => outline.write(output)?,
                Event::Close => output.push_str("</g>"),
            }
        }
        Ok(())
    }

    fn group(
        &mut self,
        node: Node<'a, 'input>,
        root: bool,
        multiple_runs: bool,
    ) -> Result<(), String> {
        if self.positions.len() == MAX_DEPTH {
            return Err("SVG text nesting exceeds the image budget".into());
        }
        if [
            "textLength",
            "lengthAdjust",
            "dominant-baseline",
            "alignment-baseline",
            "baseline-shift",
            "text-decoration",
            "font-stretch",
            "direction",
            "writing-mode",
            "word-spacing",
        ]
        .iter()
        .any(|name| property(node, name).is_some())
        {
            return Err(
                "SVG text positioning or styling is outside Ika's supported text runs".into(),
            );
        }
        if multiple_runs
            && ["fill", "stroke"]
                .iter()
                .any(|name| property(node, name).is_some_and(|p| p.contains("url(")))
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
            let placement = Arc::new(TextPath::new(node, options.size)?);
            self.chunk(DVec2::new(placement.start, 0.), alignment);
            self.text_path = Some(placement);
        }
        self.events.push(Event::Open(node));
        let preserve = node.ancestors().find_map(|a| {
            a.attribute(("http://www.w3.org/XML/1998/namespace", "space"))
        }) == Some("preserve");
        for child in node.children() {
            if child.has_tag_name((NAMESPACE, "tspan"))
                || child.has_tag_name((NAMESPACE, "textPath"))
            {
                self.group(child, false, multiple_runs)?;
            } else if child.is_element() {
                return Err(format!(
                    "SVG text element {} is unsupported",
                    child.tag_name().name()
                ));
            } else if child.is_text()
                && let Some(text) = child.text()
            {
                let text = self.whitespace(text, preserve);
                self.run(&text, &font, &options, alignment)?;
            }
        }
        self.events.push(Event::Close);
        self.positions.pop();
        if is_path {
            let advanced = self.cursor.x - self.text_path.take().expect("open SVG textPath").start;
            self.chunk(before_path + DVec2::new(advanced, 0.), alignment);
        }
        Ok(())
    }

    fn has_positioning(&self) -> bool {
        self.positions.iter().any(|scope| {
            !scope.rotation.is_empty()
                || scope
                    .coordinates
                    .iter()
                    .any(|c| self.char_index - scope.start < c.len())
        })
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
        if text.len() > MAX_TEXT_BYTES {
            return Err("SVG text run exceeds its byte budget".into());
        }
        if !self.has_positioning() {
            self.char_index += text.chars().count();
            return self.segment_plain(text, font, options);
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
        for (index, (end_byte, position)) in chars.iter().enumerate().skip(1) {
            if !position.absolute() && *end_byte != text.len() {
                continue;
            }
            let chunk = &chars[start..index];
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
            self.segment(&text[chunk[0].0..*end_byte], chunk, font, options)?;
            start = index;
        }
        Ok(())
    }

    fn segment_plain(&mut self, text: &str, font: &Font, options: &Options) -> Result<(), String> {
        if self.text_path.is_none() {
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
        let shaped = layout(font, text, options)?;
        for glyph in shaped.glyph_outlines()? {
            let pos = self.cursor + DVec2::from_array(glyph.position);
            self.add_outline(Arc::new(glyph.outline), pos, 0., glyph.advance);
        }
        self.cursor.x += shaped.metrics.advance;
        Ok(())
    }

    fn segment(
        &mut self,
        text: &str,
        chars: &[(usize, Position)],
        font: &Font,
        options: &Options,
    ) -> Result<(), String> {
        if chars
            .iter()
            .all(|(_, p)| p.offset == DVec2::ZERO && p.angle == 0.)
        {
            return self.segment_plain(text, font, options);
        }
        let shaped = layout(font, text, options)?;
        let mut offset = DVec2::ZERO;
        let start = chars[0].0;
        let offsets: Vec<_> = chars
            .iter()
            .map(|(byte, p)| {
                offset += p.offset;
                (*byte - start, offset, p.angle)
            })
            .collect();
        for glyph in shaped.glyph_outlines()? {
            let idx = offsets
                .partition_point(|(byte, _, _)| *byte <= glyph.cluster)
                .saturating_sub(1);
            let (_, off, angle) = offsets[idx];
            let pos = self.cursor + DVec2::from_array(glyph.position) + off;
            self.add_outline(Arc::new(glyph.outline), pos, angle, glyph.advance);
        }
        self.cursor += offset + DVec2::new(shaped.metrics.advance, 0.);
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
        let coord = |axis: usize| scopes().find_map(|(s, i)| s.coordinates[axis].get(i).copied());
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

    fn whitespace(&mut self, text: &str, preserve: bool) -> String {
        let mut result = String::with_capacity(text.len());
        for ch in text.chars() {
            if ch.is_ascii_whitespace() && !preserve {
                self.pending_space = self.have_text;
                continue;
            }
            if std::mem::take(&mut self.pending_space) {
                result.push(' ');
            }
            result.push(if matches!(ch, '\r' | '\n' | '\t') { ' ' } else { ch });
            self.have_text = true;
        }
        result
    }
}

impl PlacedOutline {
    fn write(self, output: &mut String) -> Result<(), String> {
        let (position, path_angle) = if let Some(path) = self.text_path {
            let Some(sample) = path.sample(self.position, self.advance) else {
                return Ok(());
            };
            sample
        } else {
            (self.position, 0.)
        };
        let transform =
            DAffine2::from_scale_angle_translation(DVec2::ONE, self.angle + path_angle, position);
        let at = |pt| transform.transform_point2(DVec2::from_array(pt)).to_array();
        output.push_str("<path d=\"");
        for segment in self.segments.iter() {
            match *segment {
                TextSegment::Move(p) => {
                    let [x, y] = at(p);
                    write!(output, "M{x},{y} ")
                }
                TextSegment::Line(p) => {
                    let [x, y] = at(p);
                    write!(output, "L{x},{y} ")
                }
                TextSegment::Curve(a, b, c) => {
                    let ([ax, ay], [bx, by], [cx, cy]) = (at(a), at(b), at(c));
                    write!(output, "C{ax},{ay} {bx},{by} {cx},{cy} ")
                }
                TextSegment::Close => write!(output, "Z "),
            }
            .expect("write SVG path commands");
        }
        output.push_str("\"/>");
        Ok(())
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
        Some(value) => length(parse_length(value)?, parent, parent),
        None => Ok(parent),
    }
}

fn typography(node: Node<'_, '_>) -> Result<(Font, Options), String> {
    let size = inherited_font_size(node)?;
    if size <= 0. {
        return Err("SVG font size must be positive".into());
    }
    let font = property(node, "font-family").map_or(Ok(Font::default()), |family| {
        Font::family(family, Font::DEFAULT_FAMILY)
    })?;
    let mut options = Options::new(size);
    options.tracking = match property(node, "letter-spacing") {
        Some("normal") | None => 0.,
        Some(value) => length(parse_length(value)?, size, size)?,
    };
    options.weight = match property(node, "font-weight") {
        Some("bold" | "bolder") => 700,
        Some("normal") | None => 400,
        Some("lighter") => 300,
        Some(value) => value.parse().map_err(|_| "Unsupported SVG font weight")?,
    };
    options.style = match property(node, "font-style") {
        Some("italic") => pango::Style::Italic,
        Some("oblique") => pango::Style::Oblique,
        Some("normal") | None => pango::Style::Normal,
        Some(_) => return Err("Unsupported SVG font style".into()),
    };
    Ok((font, options))
}

fn local_property<'a, 'input: 'a>(node: Node<'a, 'input>, name: &str) -> Option<&'a str> {
    node.attribute("style")
        .and_then(|style| {
            style
                .rsplit(';')
                .filter_map(|entry| entry.split_once(':'))
                .find(|(prop, _)| prop.trim() == name)
                .map(|(_, value)| value.trim())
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
    for (axis, name) in ["width", "height"].into_iter().enumerate() {
        if let Some(value) = node.attribute(name) {
            size[axis] = length(parse_length(value)?, 16., fallback[axis])?;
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
