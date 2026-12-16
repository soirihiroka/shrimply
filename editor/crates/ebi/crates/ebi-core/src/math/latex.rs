//! Portable formula typesetting and interpolation of matching outlines.
use crate::{Color, Element, Fraction, Geometry, TextSegment, Unit, Vec2, verify::Bounds};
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

mod transition;
pub use transition::Matches;
pub(crate) use transition::sample as transition;

pub const MAX_SOURCE_BYTES: usize = 32 * 1024;
pub const MAX_DRAW_ITEMS: usize = 4096;
const SVG_PADDING: f64 = 1.;
const SVG_STROKE_WIDTH_EM: f64 = 1.5 / 40.;

define_string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    pub enum MathFont ("Tex math font", OPTIONS) {
        #[default]
        Math => "math",
        Serif => "serif",
        SansSerif => "sans-serif",
        Monospace => "monospace",
    }
}

impl MathFont {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matches: Option<Arc<Matches>>,
}

pub fn content(element: &Element) -> Result<&Element, String> {
    element
        .geometry
        .children()
        .and_then(|c| c.front())
        .filter(|c| c.layout.latex.is_some())
        .ok_or_else(|| format!("'{}' is not a Tex Box", element.id))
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
        return Err("Tex part requires nonempty source and a one-based occurrence".into());
    }
    let mut previous = 0;
    let mut in_command = false;
    source
        .match_indices(text)
        .filter(|(start, matched)| {
            if let Some(byte) = source.as_bytes()[previous..*start]
                .iter()
                .rfind(|byte| !byte.is_ascii_alphabetic())
            {
                in_command = *byte == b'\\';
            }
            previous = *start;
            let after = &source[*start + matched.len()..];
            (matched.starts_with('\\') || !in_command)
                && !(matched.starts_with('\\')
                    && matched[1..].chars().all(|c| c.is_ascii_alphabetic())
                    && after.starts_with(|c: char| c.is_ascii_alphabetic()))
        })
        .nth(occurrence - 1)
        .map(|(start, t)| start..start + t.len())
        .ok_or_else(|| format!("Tex could not find occurrence {occurrence} of {text:?}"))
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
            "Tex requires between 1 and {MAX_SOURCE_BYTES} source bytes"
        ));
    }
    let mut ast = ratex_parser::parse(source).map_err(|e| e.to_string())?;
    if let Some(command) = formula.font.command(formula.bold) {
        let sans_bold = formula.font == MathFont::SansSerif && formula.bold;
        ast.iter_mut()
            .for_each(|n| style_math(n, command, sans_bold));
    }
    let boxes = layout(&ast, options);
    validate_layout(&boxes)?;
    let display = to_display_list(&boxes);
    if display.items.len() > max_items {
        return Err(format!("Tex exceeds its {max_items}-item drawing budget"));
    }
    Ok(display)
}

fn style_math(node: &mut ParseNode, command: &str, sans_bold: bool) {
    let style = |n: &mut ParseNode| style_math(n, command, sans_bold);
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
            if text
                .chars()
                .next()
                .is_some_and(|c| matches!(c, '\u{2100}'..='\u{214f}' | '\u{1d400}'..='\u{1d7ff}'))
            {
                return;
            }
            if sans_bold && let [letter] = text.as_bytes() {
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
            [base, sup, sub]
                .into_iter()
                .filter_map(|n| n.as_deref_mut())
                .for_each(style);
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
            if let Some(i) = index {
                style(i);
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

fn tag_ink(index: usize) -> Ink {
    let [_, _, g, b] = (index as u32).to_be_bytes();
    Ink::rgb(0., f32::from(g) / 255., f32::from(b) / 255.)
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
        DisplayItem::Path { commands, fill, .. } => crate::digest_json(&(commands, fill)),
    }
}

fn item_key(
    item: &DisplayItem,
    occurrences: &mut BTreeMap<String, usize>,
) -> Result<String, String> {
    let key = shape_key(item)?;
    let occ = occurrences.entry(key.clone()).or_default();
    *occ += 1;
    Ok(format!("{key}/{occ}"))
}

// Resolve every selection in one marked layout, leaving the real layout untouched.
fn mark(
    formula: &Formula,
    list: &mut DisplayList,
    options: &LayoutOptions,
    ranges: Vec<Range<usize>>,
    max_items: usize,
) -> Result<Vec<usize>, String> {
    let color_key = |c: Ink| [c.r, c.g, c.b, c.a].map(f32::to_bits);
    let mut colors: BTreeMap<_, _> = list
        .items
        .iter_mut()
        .map(|item| (color_key(*ink(item)), 0))
        .collect();
    let mut sorted = ranges.into_iter().enumerate().collect::<Vec<_>>();
    sorted.sort_unstable_by_key(|(_, range)| range.start);
    let mut seen = vec![false; sorted.len() + 1];
    let mut marked_src = String::new();
    let mut end = 0;
    let mut marker = 0;
    for (index, range) in sorted {
        if range.start < end {
            return Err("Tex matches cannot overlap or reuse a fragment".into());
        }
        let fragment = formula
            .source
            .get(range.clone())
            .ok_or("invalid Tex selection")?;
        loop {
            marker += 1;
            if marker > 2 * MAX_DRAW_ITEMS {
                return Err("Tex selection color table exhausted".into());
            }
            if let std::collections::btree_map::Entry::Vacant(entry) =
                colors.entry(color_key(tag_ink(marker)))
            {
                entry.insert(index + 1);
                break;
            }
        }
        marked_src.push_str(&formula.source[end..range.start]);
        marked_src.push_str(&format!("\\textcolor{{#{marker:06x}}}{{{fragment}}}"));
        end = range.end;
    }
    marked_src.push_str(&formula.source[end..]);
    let mut marked = display(&marked_src, formula, options, max_items)
        .map_err(|e| format!("Tex selection must form a complete math fragment: {e}"))?;
    let mismatch = "Tex selection changed the formula structure; select a complete math fragment";
    if list.items.len() != marked.items.len() {
        return Err(mismatch.into());
    }
    let mut groups = Vec::with_capacity(list.items.len());
    for (orig, mark) in list.items.iter_mut().zip(&mut marked.items) {
        let same = match (&*orig, &*mark) {
            (
                DisplayItem::GlyphPath { char_code: a, .. },
                DisplayItem::GlyphPath { char_code: b, .. },
            ) => a == b,
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
        };
        if !same {
            return Err(mismatch.into());
        }
        let group = colors.get(&color_key(*ink(mark))).copied().unwrap_or(0);
        seen[group] = true;
        groups.push(group);
    }
    if seen[1..].contains(&false) {
        return Err("Tex part does not contain visible math".into());
    }
    Ok(groups)
}

fn layout_options(formula: &Formula) -> Result<LayoutOptions, String> {
    let [r, g, b, a] = formula.color.srgba()?;
    Ok(LayoutOptions {
        style: if formula.display {
            MathStyle::Display
        } else {
            MathStyle::Text
        },
        color: Ink::new(r, g, b, a),
        ..Default::default()
    })
}

fn fragment_groups(frame: &Element, ranges: Vec<Range<usize>>) -> Result<Box<[usize]>, String> {
    let formula = frame.layout.latex.as_deref().ok_or("expected Tex frame")?;
    let options = layout_options(formula)?;
    let mut list = display(&formula.source, formula, &options, MAX_DRAW_ITEMS)?;
    let marked = mark(formula, &mut list, &options, ranges, MAX_DRAW_ITEMS)?;
    let mut occurrences = BTreeMap::new();
    let mut indexed = BTreeMap::new();
    for (item, group) in list.items.iter().zip(marked) {
        if !whitespace(item) {
            indexed.insert(item_key(item, &mut occurrences)?, group);
        }
    }
    // SVG can split a single drawing item into multiple outlines.
    frame
        .geometry
        .children()
        .ok_or("expected Tex outlines")?
        .iter()
        .map(|shape| {
            shape
                .id
                .strip_prefix(&frame.id)
                .and_then(|id| id.strip_prefix('/'))
                .and_then(|id| id.rsplit_once('/'))
                .and_then(|(key, _)| indexed.get(key).copied())
                .ok_or_else(|| "Tex outline lost its source item".into())
        })
        .collect()
}

fn whitespace(item: &DisplayItem) -> bool {
    matches!(*item, DisplayItem::GlyphPath { char_code, .. } if char::from_u32(char_code).is_some_and(char::is_whitespace))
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
        return Err("Tex font_size must be a finite positive Length".into());
    }
    let options = layout_options(formula)?;
    let mut list = display(&formula.source, formula, &options, max_items)?;
    if let Some((range, color)) = selection {
        let groups = mark(formula, &mut list, &options, vec![range], max_items)?;
        let [r, g, b, a] = color.srgba()?;
        for (item, group) in list.items.iter_mut().zip(groups) {
            if group != 0 {
                *ink(item) = Ink::new(r, g, b, a);
            }
        }
    }
    let size = [list.width, list.total_height()].map(|s| (s * font_size).max(0.));
    list.width = list.width.max(0.);
    list.depth = list.total_height().max(0.) - list.height;
    list.items.retain(|item| !whitespace(item));
    let mut table = Vec::with_capacity(list.items.len());
    let mut occurrences = BTreeMap::<String, usize>::new();
    for (index, item) in list.items.iter_mut().enumerate() {
        let key = item_key(item, &mut occurrences)?;
        let item_ink = ink(item);
        let color = super::color::from_rgba([item_ink.r, item_ink.g, item_ink.b, item_ink.a])?;
        table.push((key, color));
        *item_ink = tag_ink(index);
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
        return Err("Tex exceeds its outline byte budget".into());
    }
    let xml = usvg::roxmltree::Document::parse(&svg).map_err(|e| e.to_string())?;
    if xml
        .descendants()
        .any(|n| n.has_tag_name("text") || n.has_tag_name("image"))
    {
        return Err("Tex contains a glyph with no available vector outline".into());
    }
    let tree = usvg::Tree::from_xmltree(
        &xml,
        &usvg::Options {
            dpi: 72.,
            ..Default::default()
        },
    )
    .map_err(|e| e.to_string())?;
    let mut shapes = Vec::new();
    let mut subpaths = BTreeMap::<usize, usize>::new();
    let mut nodes: Vec<_> = tree.root().children().iter().rev().collect();
    while let Some(node) = nodes.pop() {
        let path = match node {
            usvg::Node::Path(p) => p,
            usvg::Node::Group(g) => {
                nodes.extend(g.children().iter().rev());
                continue;
            }
            _ => return Err("Tex produced an unsupported SVG primitive".into()),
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
        let usvg::Paint::Color(c) = paint else {
            return Err("Tex produced a non-solid outline".into());
        };
        let index = usize::from(u16::from_be_bytes([c.green, c.blue]));
        let (key, color) = table
            .get(index)
            .ok_or("Tex outline lost its drawing item")?;
        let subpath = subpaths.entry(index).or_default();
        let data = data
            .transform(path.abs_transform())
            .ok_or("Invalid Tex outline")?;
        shapes.push(shape(format!("{key}/{subpath}"), color.clone(), &data));
        *subpath += 1;
    }
    if shapes.len() > max_items {
        return Err(format!(
            "Tex exceeds its {max_items}-outline drawing budget"
        ));
    }
    let (mut min, mut max) = ([0.0_f64; 2], size);
    for s in &shapes {
        let Geometry::Outline { bounds, .. } = &s.geometry else {
            unreachable!()
        };
        for ax in 0..2 {
            min[ax] = min[ax].min(s.position.values[ax]);
            max[ax] = max[ax].max(s.position.values[ax] + bounds.max.values[ax]);
        }
    }
    for s in &mut shapes {
        for (v, o) in s.position.values.iter_mut().zip(min) {
            *v -= o;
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
    let pt = |p: usvg::tiny_skia_path::Point| {
        [
            f64::from(p.x - bounds.left()),
            f64::from(p.y - bounds.top()),
        ]
    };
    let mut outline = Vec::new();
    let mut current = [0.; 2];
    for seg in path.segments() {
        let (seg, end) = match seg {
            PathSegment::MoveTo(to) => (TextSegment::Move(pt(to)), pt(to)),
            PathSegment::LineTo(to) => (TextSegment::Line(pt(to)), pt(to)),
            PathSegment::QuadTo(via, to) => {
                let (to, via) = (pt(to), pt(via));
                let cubic = |p: [f64; 2]| std::array::from_fn(|ax| (p[ax] + 2. * via[ax]) / 3.);
                (TextSegment::Curve(cubic(current), cubic(to), to), to)
            }
            PathSegment::CubicTo(a, b, to) => (TextSegment::Curve(pt(a), pt(b), pt(to)), pt(to)),
            PathSegment::Close => (TextSegment::Close, current),
        };
        current = end;
        outline.push(seg);
    }
    Shape {
        key,
        color,
        position: Vec2::length(
            f64::from(bounds.left()) - SVG_PADDING,
            f64::from(bounds.top()) - SVG_PADDING,
        ),
        geometry: Geometry::Outline {
            outline: Arc::new(outline),
            bounds: Bounds {
                min: Vec2::zero(Unit::Length),
                max: Vec2::length(f64::from(bounds.width()), f64::from(bounds.height())),
            },
        },
    }
}
