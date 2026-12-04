//! Convert SVG text into paths using the shared Ika font registry.

use crate::fonts::{
    Font, TextSegment,
    native::shaping::{MAX_TEXT_BYTES, Options, layout, shape},
};
use panko::{DAffine2, DVec2};
use quick_xml::escape::escape;
use std::{fmt::Write, sync::Arc};
use svgtypes::{Length, LengthListParser, LengthUnit, NumberListParser};
use usvg::roxmltree::{Document, Node};

use super::NAMESPACE;
use path::TextPath;

mod path;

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
            .find(|ancestor| ancestor.has_tag_name((NAMESPACE, "svg")))
            .expect("SVG text has a containing viewport");
        let [width, height] = viewport_size(viewport)?;
        let mut coordinates = [const { Vec::new() }; 4];
        for ((property, extent), values) in
            [("x", width), ("y", height), ("dx", width), ("dy", height)]
                .into_iter()
                .zip(&mut coordinates)
        {
            for entry in LengthListParser::from(local_property(node, property).unwrap_or_default())
            {
                let entry = entry.map_err(|error| format!("SVG text {property}: {error}"))?;
                values.push(length(entry, font_size, extent)?);
            }
        }
        let rotation = NumberListParser::from(local_property(node, "rotate").unwrap_or_default())
            .map(|value| value.map(f64::to_radians))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("SVG text rotation: {error}"))?;
        Ok(Self {
            start,
            coordinates,
            rotation,
        })
    }
}

impl<'a, 'input: 'a> Layout<'a, 'input> {
    fn outline(mut self, node: Node<'a, 'input>, output: &mut String) -> Result<(), String> {
        self.group(node, true, node.children().any(|child| child.is_element()))?;
        self.align_chunk();
        for event in self.events {
            match event {
                Event::Open(node) => {
                    write!(output, "<g xmlns=\"{NAMESPACE}\"").expect("write SVG text group");
                    for attr in node.attributes().filter(|attr| attr.namespace().is_none()) {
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
        if self.positions.len() == super::MAX_DEPTH {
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
                .any(|name| property(node, name).is_some_and(|paint| paint.contains("url(")))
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
        let path = node.has_tag_name((NAMESPACE, "textPath"));
        let before_path = self.cursor;
        if path {
            if self.text_path.is_some() {
                return Err("SVG textPath cannot contain another textPath".into());
            }
            let placement = Arc::new(TextPath::new(node, options.size)?);
            self.chunk(DVec2::new(placement.start, 0.), alignment);
            self.text_path = Some(placement);
        }
        self.events.push(Event::Open(node));
        let preserve = node.ancestors().find_map(|ancestor| {
            ancestor.attribute(("http://www.w3.org/XML/1998/namespace", "space"))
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
        if path {
            let advanced = self.cursor.x - self.text_path.take().expect("open SVG textPath").start;
            self.chunk(before_path + DVec2::new(advanced, 0.), alignment);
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
        if text.len() > MAX_TEXT_BYTES {
            return Err("SVG text run exceeds its byte budget".into());
        }
        let mut chars = text
            .char_indices()
            .map(|(byte, _)| {
                let position = self.position(self.char_index);
                self.char_index += 1;
                (byte, position)
            })
            .collect::<Vec<_>>();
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

    fn segment(
        &mut self,
        text: &str,
        chars: &[(usize, Position)],
        font: &Font,
        options: &Options,
    ) -> Result<(), String> {
        if self.text_path.is_none()
            && chars
                .iter()
                .all(|(_, position)| position.offset == DVec2::ZERO && position.angle == 0.)
        {
            let shape = shape(font, text, options)?;
            if shape.color_glyphs {
                return Err(
                    "SVG text with colored glyphs cannot be represented by outlines".into(),
                );
            }
            self.add_outline(shape.outline.clone(), self.cursor, 0., shape.advance);
            self.cursor.x += shape.advance;
            return Ok(());
        }
        let shaped = layout(font, text, options)?;
        let mut offset = DVec2::ZERO;
        let start = chars[0].0;
        let offsets = chars
            .iter()
            .map(|(byte, position)| {
                offset += position.offset;
                (*byte - start, offset, position.angle)
            })
            .collect::<Vec<_>>();
        for glyph in shaped.glyph_outlines()? {
            let index = offsets
                .partition_point(|(byte, _, _)| *byte <= glyph.cluster)
                .saturating_sub(1);
            let (_, offset, angle) = offsets[index];
            let position = self.cursor + DVec2::from_array(glyph.position) + offset;
            self.add_outline(Arc::new(glyph.outline), position, angle, glyph.advance);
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
        let scopes = || {
            self.positions
                .iter()
                .rev()
                .map(|scope| (scope, index - scope.start))
        };
        let coordinate = |axis: usize| {
            scopes().find_map(|(scope, local)| scope.coordinates[axis].get(local).copied())
        };
        let angle = scopes()
            .find_map(|(scope, local)| scope.rotation.get(local))
            .or_else(|| scopes().find_map(|(scope, _)| scope.rotation.last()))
            .copied()
            .unwrap_or_default();
        Position {
            x: coordinate(0),
            y: coordinate(1),
            offset: DVec2::new(
                coordinate(2).unwrap_or_default(),
                coordinate(3).unwrap_or_default(),
            ),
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
        for character in text.chars() {
            if character.is_ascii_whitespace() && !preserve {
                self.pending_space = self.have_text;
                continue;
            }
            if std::mem::take(&mut self.pending_space) {
                result.push(' ');
            }
            result.push(if matches!(character, '\r' | '\n' | '\t') {
                ' '
            } else {
                character
            });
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
        let at = |point| {
            transform
                .transform_point2(DVec2::from_array(point))
                .to_array()
        };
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

fn typography(node: Node<'_, '_>) -> Result<(Font, Options), String> {
    let mut size = 16.;
    for ancestor in node
        .ancestors()
        .filter(|node| node.is_element())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        if let Some(value) =
            local_property(ancestor, "font-size").filter(|value| *value != "inherit")
        {
            size = length(parse_length(value)?, size, size)?;
        }
    }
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
                .find(|(property, _)| property.trim() == name)
                .map(|(_, value)| value.trim())
        })
        .or_else(|| node.attribute(name))
}

fn property<'a, 'input: 'a>(node: Node<'a, 'input>, name: &str) -> Option<&'a str> {
    node.ancestors()
        .filter(|node| node.is_element())
        .find_map(|node| local_property(node, name).filter(|value| *value != "inherit"))
}

fn viewport_size(node: Node<'_, '_>) -> Result<[f64; 2], String> {
    if let Some(view_box) = node.attribute("viewBox") {
        let view_box: svgtypes::ViewBox = view_box
            .parse()
            .map_err(|error| format!("SVG text viewBox: {error}"))?;
        return Ok([view_box.w, view_box.h]);
    }
    let fallback = [300., 150.];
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
        .map_err(|error| format!("SVG text length: {error}"))
}

fn length(value: Length, font_size: f64, extent: f64) -> Result<f64, String> {
    let scale = match value.unit {
        LengthUnit::None | LengthUnit::Px => 1.,
        LengthUnit::Pt => 96. / 72.,
        LengthUnit::Pc => 16.,
        LengthUnit::In => 96.,
        LengthUnit::Mm => 96. / 25.4,
        LengthUnit::Cm => 96. / 2.54,
        LengthUnit::Em => font_size,
        LengthUnit::Ex => font_size * 0.5,
        LengthUnit::Percent => extent / 100.,
    };
    let result = value.number * scale;
    if !result.is_finite() {
        return Err("SVG text length exceeds rendering range".into());
    }
    Ok(result)
}
