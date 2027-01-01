use crate::artwork::coord;
use ika::{
    draw::{self, Corners},
    fonts::{
        Font,
        portable::{self, shaping},
        typography::FontStyle,
    },
    gpu::canvas::Canvas,
    portable_text::{GLYPH_BUDGET, PreparedParagraph, TextPaint},
};
use libsai::{TextLayerData, TextStyle};
use panko::{Color, Mat3, Vec2};
use parley::{FontWeight, LayoutContext, LineHeight, StyleProperty as Style};

// SAI stores Windows face names (including the vertical @ prefix).
// Keep the requested face first and resolve the family if a weight was appended.
fn font(text: &TextLayerData, style: TextStyle) -> Font {
    let requested = style
        .font_index
        .and_then(|i| text.fonts.get(i as usize))
        .map(|n| n.trim().trim_start_matches('@'))
        .filter(|n| !n.is_empty());
    let base = requested
        .and_then(|n| n.rsplit_once(' '))
        .and_then(|(name, suffix)| {
            matches!(
                suffix,
                "Light" | "Medium" | "Regular" | "Bold" | "Black" | "Italic"
            )
            .then_some(name)
        });
    Font::from(
        requested
            .into_iter()
            .chain(base)
            .chain([
                Font::DEFAULT_FAMILY,
                "Noto Sans CJK JP",
                "Noto Sans CJK SC",
                "Noto Sans JP",
                "Yu Gothic",
                "Hiragino Sans",
                "Microsoft YaHei",
                "Malgun Gothic",
            ])
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    )
}

fn color(style: TextStyle) -> Color {
    Color::<u8>::from_rgb_u32(style.color).into()
}

pub fn draw(canvas: &Canvas, text: &TextLayerData) -> Result<(), String> {
    if text.plain_text.len() > shaping::MAX_TEXT_BYTES {
        return Err("SAI text exceeds the text layout budget".into());
    }
    let [a, b, c, d] = text.transform.unwrap_or([1., 0., 0., 1.]);
    let transform = Mat3::from_cols(
        coord([a, c])?.extend(0.),
        coord([b, d])?.extend(0.),
        coord(text.position)?.extend(1.),
    );
    let Some(first) = text.runs.first() else {
        return Ok(());
    };
    if text
        .runs
        .iter()
        .any(|r| r.style.font_size <= 0. || !(r.style.font_size as f32).is_finite())
    {
        return Err("invalid SAI font size".into());
    }
    canvas.save();
    canvas.concat(transform);
    let result = if text.vertical {
        vertical(canvas, text)
    } else {
        horizontal(canvas, text, first.style)
    };
    canvas.restore();
    result
}

fn font_metrics(
    text: &TextLayerData,
    run: &libsai::TextRun,
    font: &Font,
) -> Result<(shaping::Options, Option<f32>), String> {
    let style = run.style;
    let mut options = shaping::Options::new(style.font_size);
    if style.bold() {
        options.weight = 700;
    }
    if style.italic() {
        options.style = FontStyle::Italic;
    }
    // Cell sizes in SAI refer to Windows font metrics, not the print DPI.
    let mut baseline = None;
    if !text.pixel_sized {
        let ch = run.text.chars().find(|c| !c.is_whitespace()).unwrap_or(' ');
        let probe = shaping::paragraph(font, ch.encode_utf8(&mut [0; 4]), &options)?;
        if let Some(first) = portable::glyph_runs(&probe, None).next()
            && let Some((em, top)) =
                portable::windows_cell(first.run().font(), style.font_size as f32)
        {
            options.size = f64::from(em);
            baseline = Some(top);
        }
    }
    Ok((options, baseline))
}

fn horizontal(canvas: &Canvas, text: &TextLayerData, first: TextStyle) -> Result<(), String> {
    // Parley includes the root face in line metrics, even for fully styled runs.
    let mut faces = std::collections::HashMap::new();
    let mut metrics = Vec::with_capacity(text.runs.len());
    for run in &text.runs {
        let face = faces
            .entry(run.style.font_index)
            .or_insert_with(|| font(text, run.style));
        let (options, baseline) = font_metrics(text, run, face)?;
        metrics.push((options.size as f32, baseline));
    }
    let layout = portable::layout_with(
        &mut LayoutContext::new(),
        &faces[&first.font_index],
        &text.plain_text,
        portable::LayoutOptions {
            size: metrics[0].0,
            width: None,
            overflow_wrap: None,
            max_bytes: shaping::MAX_TEXT_BYTES,
        },
        |builder| {
            builder.push_default(Style::LineHeight(LineHeight::Absolute(
                first.font_size as f32,
            )));
            let mut start = 0;
            for (run, &(em, _)) in text.runs.iter().zip(&metrics) {
                let style = run.style;
                let end = start + run.text.len();
                let mut set = |prop| builder.push(prop, start..end);
                if style.font_index != first.font_index
                    && let Font::Family(names) = &faces[&style.font_index]
                {
                    set(Style::FontFamily(portable::family_list(names)));
                }
                set(Style::FontSize(em));
                set(Style::LineHeight(LineHeight::Absolute(
                    style.font_size as f32,
                )));
                set(Style::Brush(color(style)));
                if style.bold() {
                    set(Style::FontWeight(FontWeight::BOLD));
                }
                if style.italic() {
                    set(Style::FontStyle(parley::FontStyle::Italic));
                }
                if style.underline() {
                    set(Style::Underline(true));
                }
                if style.strikeout() {
                    set(Style::Strikethrough(true));
                }
                start = end;
            }
        },
    )?;
    if let Some(baseline) = metrics[0].1 {
        canvas.translate(Vec2::new(0., baseline - portable::first_baseline(&layout)));
    }
    PreparedParagraph::draw_styled(canvas, &layout, &mut Default::default(), None, GLYPH_BUDGET)?;
    for run in portable::glyph_runs(&layout, None) {
        let metrics = run.run().font_metrics();
        let style = run.style();
        for (decoration, offset, width) in [
            (
                &style.underline,
                metrics.underline_offset,
                metrics.underline_size,
            ),
            (
                &style.strikethrough,
                metrics.strikethrough_offset,
                metrics.strikethrough_size,
            ),
        ] {
            if decoration.is_some() {
                let y = run.baseline() - offset;
                canvas.rect(
                    draw::rect([
                        run.offset(),
                        y,
                        run.offset() + run.advance(),
                        y + width.max(1.),
                    ]),
                    Corners::SQUARE,
                    style.brush,
                );
            }
        }
    }
    Ok(())
}

fn vertical(canvas: &Canvas, text: &TextLayerData) -> Result<(), String> {
    let mut remaining = GLYPH_BUDGET;
    // The anchor is the top-right edge. Newlines advance columns to the left.
    let (mut x, mut y, mut column) = (0., 0., 0.0_f32);
    for run in &text.runs {
        let style = run.style;
        let font = font(text, style);
        let (mut options, _) = font_metrics(text, run, &font)?;
        options.vertical = true;
        let ink = color(style);
        for (i, part) in run.text.split('\n').enumerate() {
            if i > 0 {
                x -= column;
                column = 0.;
                y = 0.;
            }
            column = column.max(style.font_size as f32);
            let part = part.trim_end_matches('\r');
            if part.is_empty() {
                continue;
            }
            let shaped = shaping::shaped_paragraph(&font, part, &options)?;
            let width = shaped.width();
            let height = shaped.height();
            canvas.save();
            canvas.translate(Vec2::new(x - width, y));
            let result = PreparedParagraph::draw_shaped(
                &shaped,
                &Default::default(),
                canvas,
                ink,
                TextPaint::All,
                &mut remaining,
            );
            canvas.restore();
            result?;
            for (enabled, at) in [(style.underline(), x), (style.strikeout(), x - width * 0.5)] {
                if enabled {
                    canvas.rect(
                        draw::rect([at, y, at + (width / 16.).max(1.), y + height]),
                        Corners::SQUARE,
                        ink,
                    );
                }
            }
            y += height;
        }
    }
    Ok(())
}
