//! Manim consumes an SVG path per glyph so it can animate and recolor individual letters.
use ika_fonts::{
    Font,
    portable::{self, LayoutOptions, PositionedGlyph, shaping::MAX_TEXT_BYTES},
};
use parley::{
    Alignment, FontFamily, FontFeatures, FontStyle, FontWeight, LayoutContext, LineHeight,
    StyleProperty as Style,
};
use serde::Deserialize;
use std::{fmt::Write, io};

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
    let mut svg = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg">"#);
    for run in portable::glyph_runs(&layout, None) {
        let color = &request.spans[run.style().brush].color;
        let panko::Color { r, g, b, a } =
            panko::parse_css_color(color).ok_or_else(|| format!("invalid text color {color}"))?;
        portable::visit_glyphs(&run, |glyph| {
            let (segments, [x, y]) = match glyph {
                PositionedGlyph::Outline(g) => (g.outline()?, g.position),
                PositionedGlyph::Raster(g) => (g.fallback_outline()?, [0.; 2]),
            };
            if !segments.is_empty() {
                write!(
                    svg,
                    r##"<path fill="#{r:02x}{g:02x}{b:02x}" fill-opacity="{}" d=""##,
                    f32::from(a) / 255.
                )
                .unwrap();
                ika_fonts::write_svg_path(&mut svg, &segments, |p| {
                    [p[0] + f64::from(x), p[1] + f64::from(y)]
                });
                svg.push_str("\"/>");
            }
            Ok(())
        })?;
    }
    println!("{svg}</svg>");
    Ok(())
}
