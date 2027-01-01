//! Manim consumes an SVG path per glyph so it can animate and recolor individual letters.
use ika_fonts::{
    Font,
    TextSegment::{self, Close, Line, Move},
    portable::{self, LayoutOptions, PositionedGlyph, shaping::MAX_TEXT_BYTES},
};
use parley::{
    Alignment, FontFamily, FontFeatures, FontStyle, FontWeight, LayoutContext, LineHeight,
    StyleProperty as Style, style::VerticalAlign,
};
use quick_xml::{
    Writer,
    events::{BytesStart, Event},
};
use serde::Deserialize;
use std::io::{self, Write};

#[derive(Deserialize)]
struct Request {
    spans: Vec<Span>,
    fonts: Vec<String>,
    width: Option<f32>,
    indent: f32,
    alignment: u8,
    justify: bool,
}

#[derive(Deserialize)]
struct Span {
    text: String,
    family: String,
    size: f32,
    weight: f32,
    style: String,
    color: String,
    features: String,
    spacing: f32,
    line_height: Option<f32>,
    shift: Option<String>,
    underline: bool,
    strike: bool,
}

pub(super) fn render() -> Result<(), String> {
    let request: Request = serde_json::from_reader(io::stdin().lock()).map_err(super::err_str)?;
    ika_fonts::register_application_fonts(request.fonts)?;
    let text: String = request
        .spans
        .iter()
        .map(|span| span.text.as_str())
        .collect();
    let mut layout = portable::layout_with(
        &mut LayoutContext::<usize>::new(),
        &Font::default(),
        &text,
        LayoutOptions {
            size: 48.,
            width: request.width,
            overflow_wrap: None,
            max_bytes: MAX_TEXT_BYTES,
        },
        |builder| {
            let mut start = 0;
            for (index, span) in request.spans.iter().enumerate() {
                let range = start..start + span.text.len();
                start = range.end;
                let mut push = |prop| builder.push(prop, range.clone());
                push(Style::Brush(index));
                if !span.family.is_empty() {
                    push(Style::FontFamily(FontFamily::Source(
                        span.family.as_str().into(),
                    )));
                }
                push(Style::FontSize(span.size));
                push(Style::FontWeight(FontWeight::new(span.weight)));
                push(Style::FontStyle(match span.style.as_str() {
                    "italic" => FontStyle::Italic,
                    "oblique" => FontStyle::Oblique(None),
                    _ => FontStyle::Normal,
                }));
                push(Style::LetterSpacing(span.spacing));
                if let Some(shift) = &span.shift {
                    push(Style::VerticalAlign(if shift == "subscript" {
                        VerticalAlign::SUB
                    } else {
                        VerticalAlign::SUPER
                    }));
                }
                if let Some(height) = span.line_height {
                    push(Style::LineHeight(LineHeight::FontSizeRelative(height)));
                }
                if !span.features.is_empty() {
                    push(Style::FontFeatures(FontFeatures::Source(
                        span.features.as_str().into(),
                    )));
                }
            }
        },
    )?;
    layout.set_text_indent(request.indent, Default::default());
    layout.set_alignment(
        match (request.justify, request.alignment) {
            (true, _) => Alignment::Justify,
            (_, 0) => Alignment::Left,
            (_, 1) => Alignment::Center,
            (_, 2) => Alignment::Right,
            _ => return Err("invalid Manim text alignment".into()),
        },
        Default::default(),
    );
    layout.break_all_lines(Some(
        request
            .width
            .unwrap_or_else(|| layout.full_width() + request.indent.abs()),
    ));
    let mut svg = Writer::new(Vec::new());
    let root = BytesStart::new("svg").with_attributes([("xmlns", "http://www.w3.org/2000/svg")]);
    svg.write_event(Event::Start(root.borrow()))
        .map_err(super::err_str)?;
    let mut data = String::new();
    let mut path = |segments: &[TextSegment], [x, y]: [f32; 2], [r, g, b, a]: [u8; 4]| {
        if segments.is_empty() {
            return;
        }
        data.clear();
        ika_fonts::write_svg_path(&mut data, segments, |p| {
            [p[0] + f64::from(x), p[1] + f64::from(y)]
        });
        svg.create_element("path")
            .with_attribute(("fill", format!("#{r:02x}{g:02x}{b:02x}").as_str()))
            .with_attribute(("fill-opacity", (f32::from(a) / 255.).to_string().as_str()))
            .with_attribute(("d", data.as_str()))
            .write_empty()
            .expect("write SVG path to Vec");
    };
    for run in portable::glyph_runs(&layout, None) {
        let span = &request.spans[run.style().brush];
        let panko::Color { r, g, b, a } = panko::parse_css_color(&span.color)
            .ok_or_else(|| format!("invalid text color {}", span.color))?;
        let ink = [r, g, b, a];
        portable::visit_glyphs(&run, |glyph| {
            match glyph {
                PositionedGlyph::Outline(g) => path(&g.outline()?, g.position, ink),
                PositionedGlyph::Raster(g) => {
                    let layers = g.colr_layers(ink.map(|v| f32::from(v) / 255.))
                        .ok_or("Manim requires vector glyphs. Choose an outline font for bitmap-only characters.")??;
                    for layer in layers {
                        path(
                            &layer.outline,
                            [0.; 2],
                            layer.color.map(|v| (v * 255.).round() as u8),
                        );
                    }
                }
            }
            Ok(())
        })?;
        let metrics = run.run().font_metrics();
        for (enabled, offset, thickness) in [
            (
                span.underline,
                metrics.underline_offset,
                metrics.underline_size,
            ),
            (
                span.strike,
                metrics.strikethrough_offset,
                metrics.strikethrough_size,
            ),
        ] {
            if enabled {
                let (w, h) = (f64::from(run.advance()), f64::from(thickness));
                let rect = [
                    Move([0., 0.]),
                    Line([w, 0.]),
                    Line([w, h]),
                    Line([0., h]),
                    Close,
                ];
                path(
                    &rect,
                    [run.offset(), run.baseline() - offset],
                    [r, g, b, u8::MAX],
                );
            }
        }
    }
    svg.write_event(Event::End(root.to_end()))
        .map_err(super::err_str)?;
    svg.get_mut().push(b'\n');
    io::stdout()
        .write_all(svg.get_ref())
        .map_err(super::err_str)
}
