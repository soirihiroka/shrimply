//! Portable formula typesetting and interpolation of matching outlines.
use crate::{Color, Element, Fraction, Geometry, Number, TextSegment, Unit, Vec2, verify::Bounds};
use imbl::Vector;
use ratex_layout::{LayoutOptions, layout, to_display_list, validate_layout};
use ratex_parser::{Mode, ParseNode};
use ratex_svg::{SvgColorSyntax, SvgOptions, render_to_svg_with_color_syntax};
use ratex_types::{
    color::Color as Ink,
    display_item::{DisplayItem, DisplayList},
    math_style::MathStyle,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, ops::Range, sync::Arc};
use usvg::tiny_skia_path::{Path, PathSegment};

pub const MAX_SOURCE_BYTES: usize = 32 * 1024;
pub const MAX_DRAW_ITEMS: usize = 4096;
const SVG_PADDING: f64 = 1.;
const SVG_STROKE_WIDTH_EM: f64 = 1.5 / 40.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MathFont {
    #[default]
    Math,
    Serif,
    SansSerif,
    Monospace,
}

impl MathFont {
    pub const OPTIONS: [(&'static str, Self); 4] = [
        ("math", Self::Math),
        ("serif", Self::Serif),
        ("sans-serif", Self::SansSerif),
        ("monospace", Self::Monospace),
    ];

    pub fn parse(name: &str) -> Result<Self, String> {
        Self::OPTIONS
            .iter()
            .find(|(option, _)| *option == name)
            .map(|(_, font)| *font)
            .ok_or_else(|| format!("unknown Latex math font {name:?}"))
    }

    fn command(self, bold: bool) -> Option<&'static str> {
        match (self, bold) {
            (Self::Math, false) => None,
            (Self::Math | Self::SansSerif, true) => Some("boldsymbol"),
            (Self::Serif, true) => Some("mathbf"),
            (Self::Serif, false) => Some("mathrm"),
            (Self::SansSerif, false) => Some("mathsf"),
            (Self::Monospace, _) => Some("mathtt"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Formula {
    pub source: Arc<str>,
    pub size: Fraction,
    #[serde(default)]
    pub font: MathFont,
    #[serde(default)]
    pub bold: bool,
    pub display: bool,
    pub color: Color,
}

pub fn content(element: &Element) -> Result<&Element, String> {
    element
        .geometry
        .children()
        .and_then(|children| children.front())
        .filter(|child| child.layout.latex.is_some())
        .ok_or_else(|| format!("'{}' is not a Latex Box", element.id))
}

pub fn expression(source: &str) -> (&str, bool) {
    let source = source.trim();
    for (left, right, display) in [
        ("$$", "$$", true),
        (r"\[", r"\]", true),
        ("$", "$", false),
        (r"\(", r"\)", false),
    ] {
        if let Some(inner) = source
            .strip_prefix(left)
            .and_then(|s| s.strip_suffix(right))
        {
            return (inner.trim(), display);
        }
    }
    (source, true)
}

pub fn part(source: &str, text: &str, occurrence: usize) -> Result<Range<usize>, String> {
    if text.is_empty() || occurrence == 0 {
        return Err("Latex part requires nonempty source and a one-based occurrence".into());
    }
    let mut matches = source.match_indices(text).filter(|(start, matched)| {
        // A plain letter inside a command name is not a formula term. Likewise,
        // stop \alpha matching the prefix of a longer command such as \alphaup.
        let prefix = &source[..*start];
        let command = prefix.trim_end_matches(|ch: char| ch.is_ascii_alphabetic());
        let after = &source[*start + matched.len()..];
        (matched.starts_with('\\') || !command.ends_with('\\'))
            && !(matched.starts_with('\\')
                && matched[1..].chars().all(|ch| ch.is_ascii_alphabetic())
                && after.starts_with(|ch: char| ch.is_ascii_alphabetic()))
    });
    matches
        .nth(occurrence - 1)
        .map(|(start, text)| start..start + text.len())
        .ok_or_else(|| format!("Latex could not find occurrence {occurrence} of {text:?}"))
}

pub struct Typeset {
    pub size: [Fraction; 2],
    pub ink: Vec<Shape>,
}

pub struct Shape {
    pub key: String,
    pub position: Vec2,
    pub geometry: Geometry,
    pub color: Color,
}

fn display(
    source: &str,
    formula: &Formula,
    options: &LayoutOptions,
    max_items: usize,
) -> Result<DisplayList, String> {
    if source.is_empty() || source.len() > MAX_SOURCE_BYTES {
        return Err(format!(
            "Latex requires between 1 and {MAX_SOURCE_BYTES} source bytes"
        ));
    }
    let mut ast = ratex_parser::parse(source).map_err(|error| error.to_string())?;
    if let Some(command) = formula.font.command(formula.bold) {
        for node in &mut ast {
            style_math(
                node,
                command,
                formula.font == MathFont::SansSerif && formula.bold,
            );
        }
    }
    let boxes = layout(&ast, options);
    validate_layout(&boxes)?;
    let display = to_display_list(&boxes);
    if display.items.len() > max_items {
        return Err(format!("Latex exceeds its {max_items}-item drawing budget"));
    }
    Ok(display)
}

fn style_math(node: &mut ParseNode, command: &str, sans_bold: bool) {
    let style = |node: &mut ParseNode| style_math(node, command, sans_bold);
    match node {
        ParseNode::MathOrd {
            mode: Mode::Math,
            text,
            ..
        }
        | ParseNode::TextOrd {
            mode: Mode::Math,
            text,
            ..
        } => {
            // Preserve authors' Unicode math alphabets as well as explicit TeX font groups.
            if text
                .chars()
                .next()
                .is_some_and(|ch| matches!(ch, '\u{2100}'..='\u{214f}' | '\u{1d400}'..='\u{1d7ff}'))
            {
                return;
            }
            if sans_bold && let [letter] = text.as_bytes() {
                // Mathematical Sans-Serif Bold alphanumerics select the bundled
                // face and its metrics in RaTeX, including in scripts and arrays.
                let symbol = match letter {
                    b'A'..=b'Z' => char::from_u32(0x1d5d4 + u32::from(letter - b'A')),
                    b'a'..=b'z' => char::from_u32(0x1d5ee + u32::from(letter - b'a')),
                    b'0'..=b'9' => char::from_u32(0x1d7ec + u32::from(letter - b'0')),
                    _ => None,
                };
                if let Some(symbol) = symbol {
                    text.clear();
                    text.push(symbol);
                    return;
                }
            }
            *node = ParseNode::Font {
                mode: Mode::Math,
                font: command.into(),
                body: Box::new(node.clone()),
                loc: None,
            };
        }
        ParseNode::OrdGroup { body, .. }
        | ParseNode::LeftRight { body, .. }
        | ParseNode::Color { body, .. }
        | ParseNode::Styling { body, .. }
        | ParseNode::Sizing { body, .. }
        | ParseNode::Phantom { body, .. }
        | ParseNode::HBox { body, .. }
        | ParseNode::Href { body, .. }
        | ParseNode::MClass { body, .. }
        | ParseNode::Pmb { body, .. } => body.iter_mut().for_each(style),
        ParseNode::Array { body, .. } => body.iter_mut().flatten().for_each(style),
        ParseNode::Tag { body, tag, .. } => body.iter_mut().chain(tag).for_each(style),
        ParseNode::MathChoice {
            display,
            text,
            script,
            scriptscript,
            ..
        } => {
            display
                .iter_mut()
                .chain(text)
                .chain(script)
                .chain(scriptscript)
                .for_each(style);
        }
        ParseNode::SupSub { base, sup, sub, .. } => {
            for child in [base, sup, sub]
                .into_iter()
                .filter_map(|node| node.as_deref_mut())
            {
                style(child);
            }
        }
        ParseNode::GenFrac { numer, denom, .. } => {
            style(numer);
            style(denom);
        }
        ParseNode::Sqrt { body, index, .. }
        | ParseNode::XArrow {
            body, below: index, ..
        } => {
            style(body);
            if let Some(index) = index {
                style(index);
            }
        }
        ParseNode::Accent { base: body, .. }
        | ParseNode::AccentUnder { base: body, .. }
        | ParseNode::HorizBrace { base: body, .. }
        | ParseNode::Overline { body, .. }
        | ParseNode::Underline { body, .. }
        | ParseNode::VPhantom { body, .. }
        | ParseNode::Smash { body, .. }
        | ParseNode::Enclose { body, .. }
        | ParseNode::RaiseBox { body, .. }
        | ParseNode::VCenter { body, .. }
        | ParseNode::Lap { body, .. } => style(body),
        _ => {}
    }
}

fn ink(item: &mut DisplayItem) -> &mut Ink {
    match item {
        DisplayItem::GlyphPath { color, .. }
        | DisplayItem::Line { color, .. }
        | DisplayItem::Rect { color, .. }
        | DisplayItem::Path { color, .. } => color,
    }
}

fn shape_key(item: &DisplayItem) -> Result<String, String> {
    match item {
        DisplayItem::GlyphPath {
            font,
            char_code,
            scale,
            ..
        } => Ok(format!("{font}-{char_code}-{:x}", scale.to_bits())),
        DisplayItem::Line {
            width,
            thickness,
            dashed,
            ..
        } => Ok(format!(
            "line-{:x}-{:x}-{dashed}",
            width.to_bits(),
            thickness.to_bits()
        )),
        DisplayItem::Rect { width, height, .. } => {
            Ok(format!("rect-{:x}-{:x}", width.to_bits(), height.to_bits()))
        }
        DisplayItem::Path { commands, fill, .. } => {
            let bytes = serde_json::to_vec(&(commands, fill)).map_err(|error| error.to_string())?;
            Ok(crate::digest(&bytes))
        }
    }
}

// Paint the same display items from the unmodified expression. The temporary
// color tells us which outlines the math parser assigned to the selected group,
// even when wrapping a binary operator in a color command changes its spacing.
fn highlight(
    formula: &Formula,
    list: &mut DisplayList,
    options: &LayoutOptions,
    range: Range<usize>,
    color: &Color,
    max_items: usize,
) -> Result<(), String> {
    let mut marker = 1..=MAX_DRAW_ITEMS + 1;
    let (marker, marker_ink) = marker
        .find_map(|index| {
            let [_, _, green, blue] = (index as u32).to_be_bytes();
            let candidate = Ink::rgb(0., f32::from(green) / 255., f32::from(blue) / 255.);
            list.items
                .iter_mut()
                .all(|item| *ink(item) != candidate)
                .then_some((index, candidate))
        })
        .ok_or("Latex selection color table exhausted")?;
    let source = &formula.source;
    let marked = format!(
        "{}\\textcolor{{#{marker:06x}}}{{{}}}{}",
        &source[..range.start],
        &source[range.clone()],
        &source[range.end..],
    );
    let mut marked = display(&marked, formula, options, max_items)
        .map_err(|error| format!("Latex selection must form a complete math fragment: {error}"))?;
    if list.items.len() != marked.items.len() {
        return Err(
            "Latex selection changed the formula structure; select a complete math fragment".into(),
        );
    }
    let [r, g, b, a] = color.srgba()?;
    let mut selected = false;
    for (original, marked) in list.items.iter_mut().zip(&mut marked.items) {
        let matching = match (&*original, &*marked) {
            (
                DisplayItem::GlyphPath { char_code: a, .. },
                DisplayItem::GlyphPath { char_code: b, .. },
            ) => a == b,
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
        };
        if !matching {
            return Err(
                "Latex selection changed the formula structure; select a complete math fragment"
                    .into(),
            );
        }
        if *ink(marked) == marker_ink {
            *ink(original) = Ink::new(r, g, b, a);
            selected = true;
        }
    }
    if !selected {
        return Err("Latex part does not contain visible math".into());
    }
    Ok(())
}

pub fn typeset(
    formula: &Formula,
    selection: Option<(Range<usize>, &Color)>,
    max_bytes: usize,
    max_items: usize,
) -> Result<Typeset, String> {
    let max_items = max_items.min(MAX_DRAW_ITEMS);
    let font_size = super::to_f64(formula.size)?;
    if font_size <= 0. || !font_size.is_finite() {
        return Err("Latex font_size must be a finite positive Length".into());
    }
    let [r, g, b, a] = formula.color.srgba()?;
    let options = LayoutOptions {
        style: if formula.display {
            MathStyle::Display
        } else {
            MathStyle::Text
        },
        color: Ink::new(r, g, b, a),
        ..Default::default()
    };
    let mut list = display(&formula.source, formula, &options, max_items)?;
    if let Some((range, color)) = selection {
        highlight(formula, &mut list, &options, range, color, max_items)?;
    }
    let size = [list.width, list.total_height()].map(|size| (size * font_size).max(0.));
    // A positive SVG viewport also accommodates zero-width constructs such as \llap.
    list.width = list.width.max(0.);
    list.depth = list.total_height().max(0.) - list.height;
    list.items.retain(|item| {
        !matches!(
            *item,
            DisplayItem::GlyphPath { char_code, .. }
                if char::from_u32(char_code).is_some_and(char::is_whitespace)
        )
    });
    let mut table = Vec::with_capacity(list.items.len());
    let mut occurrences = BTreeMap::<String, usize>::new();
    for (index, item) in list.items.iter_mut().enumerate() {
        let key = shape_key(item)?;
        let occurrence = occurrences.entry(key.clone()).or_default();
        *occurrence += 1;
        let ink = ink(item);
        let color = super::color::from_rgba([ink.r, ink.g, ink.b, ink.a])?;
        table.push((format!("{key}/{occurrence}"), color));

        // RaTeX produces one or more SVG outlines per drawing item. Carry the
        // item identity through that conversion using its temporary SVG paint.
        let [_, _, g, b] = (index as u32).to_be_bytes();
        *ink = Ink::rgb(0., f32::from(g) / 255., f32::from(b) / 255.);
    }
    let svg = render_to_svg_with_color_syntax(
        &list,
        &SvgOptions {
            font_size,
            padding: SVG_PADDING,
            stroke_width: font_size * SVG_STROKE_WIDTH_EM,
            embed_glyphs: true,
            ..Default::default()
        },
        SvgColorSyntax::Rgb,
    );
    if svg.len() > max_bytes {
        return Err("Latex exceeds its outline byte budget".into());
    }
    let xml = usvg::roxmltree::Document::parse(&svg).map_err(|error| error.to_string())?;
    if xml
        .descendants()
        .any(|node| node.has_tag_name("text") || node.has_tag_name("image"))
    {
        return Err("Latex contains a glyph with no available vector outline".into());
    }
    let options = usvg::Options {
        dpi: 72.,
        ..Default::default()
    };
    let tree = usvg::Tree::from_xmltree(&xml, &options).map_err(|error| error.to_string())?;
    let mut shapes = Vec::new();
    let mut subpaths = BTreeMap::<usize, usize>::new();
    let mut nodes: Vec<_> = tree.root().children().iter().rev().collect();
    while let Some(node) = nodes.pop() {
        let path = match node {
            usvg::Node::Path(path) => path,
            usvg::Node::Group(group) => {
                nodes.extend(group.children().iter().rev());
                continue;
            }
            _ => return Err("Latex produced an unsupported SVG primitive".into()),
        };
        let (paint, data) = if let Some(fill) = path.fill() {
            (fill.paint(), path.data().clone())
        } else if let Some(stroke) = path.stroke() {
            let Some(data) = path.data().stroke(&stroke.to_tiny_skia(), 1.) else {
                continue;
            };
            (stroke.paint(), data)
        } else {
            continue;
        };
        let usvg::Paint::Color(color) = paint else {
            return Err("Latex produced a non-solid outline".into());
        };
        let index = usize::from(u16::from_be_bytes([color.green, color.blue]));
        let (key, color) = table
            .get(index)
            .ok_or("Latex outline lost its drawing item")?;
        let subpath = subpaths.entry(index).or_default();
        let data = data
            .transform(path.abs_transform())
            .ok_or("Invalid Latex outline")?;
        shapes.push(shape(format!("{key}/{subpath}"), color.clone(), &data));
        *subpath += 1;
    }
    if shapes.len() > max_items {
        return Err(format!(
            "Latex exceeds its {max_items}-outline drawing budget"
        ));
    }
    // Include overhanging glyphs so normal Box layout can contain the formula.
    let mut min = [0.0_f64; 2];
    let mut max = size;
    for shape in &shapes {
        let Geometry::Outline { bounds, .. } = &shape.geometry else {
            unreachable!()
        };
        for axis in 0..2 {
            min[axis] = min[axis].min(shape.position.values[axis]);
            max[axis] = max[axis].max(shape.position.values[axis] + bounds.max.values[axis]);
        }
    }
    for shape in &mut shapes {
        for (value, origin) in shape.position.values.iter_mut().zip(min) {
            *value -= origin;
        }
    }
    Ok(Typeset {
        size: [
            super::from_f64(max[0] - min[0])?,
            super::from_f64(max[1] - min[1])?,
        ],
        ink: shapes,
    })
}

fn shape(key: String, color: Color, path: &Path) -> Shape {
    let bounds = path.compute_tight_bounds().unwrap_or_else(|| path.bounds());
    let point = |p: usvg::tiny_skia_path::Point| {
        [
            f64::from(p.x - bounds.left()),
            f64::from(p.y - bounds.top()),
        ]
    };
    let mut outline = Vec::new();
    let mut current = [0.; 2];
    for segment in path.segments() {
        let (segment, end) = match segment {
            PathSegment::MoveTo(to) => (TextSegment::Move(point(to)), point(to)),
            PathSegment::LineTo(to) => (TextSegment::Line(point(to)), point(to)),
            PathSegment::QuadTo(via, to) => {
                let to = point(to);
                let via = point(via);
                let cubic =
                    |p: [f64; 2]| std::array::from_fn(|axis| (p[axis] + 2. * via[axis]) / 3.);
                (TextSegment::Curve(cubic(current), cubic(to), to), to)
            }
            PathSegment::CubicTo(a, b, to) => {
                (TextSegment::Curve(point(a), point(b), point(to)), point(to))
            }
            PathSegment::Close => (TextSegment::Close, current),
        };
        current = end;
        outline.push(segment);
    }
    Shape {
        key,
        color,
        // Remove the SVG viewport padding. Ebi Box padding is applied separately.
        position: length([
            f64::from(bounds.left()) - SVG_PADDING,
            f64::from(bounds.top()) - SVG_PADDING,
        ]),
        geometry: Geometry::Outline {
            outline: Arc::new(outline),
            bounds: Bounds {
                min: Vec2::zero(Unit::Length),
                max: length([f64::from(bounds.width()), f64::from(bounds.height())]),
            },
        },
    }
}

fn length(values: [f64; 2]) -> Vec2 {
    Vec2 {
        values,
        unit: Unit::Length,
    }
}

pub(crate) fn transition(
    from: &Element,
    to: &Element,
    progress: Fraction,
) -> Result<Arc<Element>, String> {
    if progress == 0.into() {
        return Ok(Arc::new(from.clone()));
    }
    if progress == 1.into() {
        return Ok(Arc::new(to.clone()));
    }
    let old = from
        .geometry
        .children()
        .ok_or("invalid Latex transition source")?;
    let new = to
        .geometry
        .children()
        .ok_or("invalid Latex transition destination")?;
    let mut previous: BTreeMap<_, _> = old.iter().map(|shape| (&shape.id, shape)).collect();
    let mut children = Vector::new();
    let progress_f64 = super::to_f64(progress)?;
    for next in new {
        let mut shape = next.clone();
        if let Some(before) = previous.remove(&next.id) {
            for (axis, position) in shape.position.values.iter_mut().enumerate() {
                let old = before.position.values[axis];
                *position = old + (next.position.values[axis] - old) * progress_f64;
            }
            if let (crate::Paint::Solid(old), crate::Paint::Solid(new)) = (&before.fill, &next.fill)
                && old != new
            {
                shape.fill = super::paint::color_lerp(old, new, progress)?.into();
            }
        } else {
            shape.opacity = progress;
        }
        children.push_back(shape);
    }
    for shape in old.iter().filter(|shape| previous.contains_key(&shape.id)) {
        let mut outgoing = shape.clone();
        outgoing.opacity = Fraction::from(1) - progress;
        children.push_back(outgoing);
    }
    let mut frame = to.clone();
    for (dimension, old) in [
        (&mut frame.layout.width, from.layout.width),
        (&mut frame.layout.height, from.layout.height),
    ] {
        let (Some(old), Some(new)) = (old, *dimension) else {
            return Err("Latex content has no intrinsic size".into());
        };
        *dimension = Some(Number {
            value: super::visual_lerp(old.value, new.value, progress)?,
            unit: Unit::Length,
        });
    }
    *Arc::make_mut(&mut frame.geometry)
        .children_mut()
        .expect("Latex content Box") = children;
    Ok(Arc::new(frame))
}
