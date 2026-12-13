use crate::{CENTIS_PER_SECOND, math, text::font_name};
use shrimply_project_document::{
    caption::{CaptionEdgeStyle, CaptionItem, CaptionWritingDirection, markup},
    project::{CanvasSize, Color},
};
use std::fmt::Write;

const HEADER: &str = "[Script Info]\nScriptType: v4.00+\nPlayResX: ";
const STYLES_HDR: &str = "\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n";
const EVENTS_HDR: &str =
    "\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n";

pub fn document(items: &[&CaptionItem], canvas: CanvasSize) -> Result<String, String> {
    if canvas.width == 0 || canvas.height == 0 {
        return Err("ASS export requires a nonzero project canvas size.".into());
    }
    let mut out = format!(
        "{HEADER}{}\nPlayResY: {}{STYLES_HDR}",
        canvas.width, canvas.height
    );
    for (i, item) in items.iter().enumerate() {
        let (font, size, fg, bg, edge, effect) = if item.styling_enabled {
            (
                font_name(item.font),
                math::font_size(item.font_scale),
                item.text_color,
                item.background_color,
                item.edge_color,
                item.edge_style,
            )
        } else {
            (
                "Roboto",
                math::DEFAULT_FONT_SIZE,
                Color::<u8>::WHITE,
                Color::<u8>::TRANSPARENT,
                Color::<u8>::BLACK,
                CaptionEdgeStyle::None,
            )
        };
        let align = if item.layout_enabled {
            math::ass_alignment(item)
        } else {
            2
        };
        let outline = u8::from(matches!(
            effect,
            CaptionEdgeStyle::Glow | CaptionEdgeStyle::Bevel
        ));
        let shadow = u8::from(matches!(
            effect,
            CaptionEdgeStyle::HardShadow | CaptionEdgeStyle::SoftShadow
        ));
        let (border, outline, outline_color) = if bg.a > 0 {
            (3, 2, bg)
        } else {
            (1, outline, edge)
        };
        let _ = writeln!(
            out,
            "Style: Cue{i},{font},{size},{},{},{},{},0,0,0,0,100,100,0,0,{border},{outline},{shadow},{align},10,10,10,1",
            color(fg),
            color(fg),
            color(outline_color),
            color(edge),
        );
    }
    out.push_str(EVENTS_HDR);
    for (i, item) in items.iter().enumerate() {
        let (start, end) = math::cue_ticks(item, CENTIS_PER_SECOND)?;
        let spans = markup::parse(&item.text);
        let intervals = math::reveal_intervals(spans.iter().map(|s| s.start_millis), end - start);
        if intervals.is_empty() {
            return Err(format!(
                "Caption {} has no timed text within its time range.",
                item.id
            ));
        }
        for (vis_at, vis_until) in intervals {
            let _ = write!(
                out,
                "Dialogue: 0,{},{},Cue{i},,0,0,0,,",
                math::timestamp(start + vis_at, CENTIS_PER_SECOND, '.'),
                math::timestamp(start + vis_until, CENTIS_PER_SECOND, '.'),
            );
            if item.layout_enabled {
                let _ = write!(
                    out,
                    "{{\\an{}\\pos({},{})}}",
                    math::ass_alignment(item),
                    math::coordinate(item.position_x, canvas.width),
                    math::coordinate(item.position_y, canvas.height),
                );
                match item.writing_direction {
                    CaptionWritingDirection::RotatedLeftToRight => out.push_str("{\\frz270}"),
                    CaptionWritingDirection::RotatedRightToLeft => out.push_str("{\\frz90}"),
                    _ => {}
                }
            }
            if item.styling_enabled && item.edge_style == CaptionEdgeStyle::SoftShadow {
                out.push_str("{\\blur1}");
            }
            for span in spans
                .iter()
                .filter(|s| u64::from(s.start_millis) / math::MILLIS_PER_CENTISECOND <= vis_at)
            {
                let _ = write!(
                    out,
                    "{{\\b{}\\i{}\\u{}}}",
                    u8::from(span.bold),
                    u8::from(span.italic),
                    u8::from(span.underline),
                );
                let text = span.ruby.as_ref().map_or_else(
                    || span.text.clone(),
                    |r| format!("{} ({})", r.base, r.annotation),
                );
                for c in crate::normalize_newlines(&text).chars() {
                    match c {
                        '\n' => out.push_str("\\N"),
                        '\\' => out.push_str("\\\u{200b}"),
                        '{' => out.push_str("\\{"),
                        '}' => out.push_str("\\}"),
                        _ => out.push(c),
                    }
                }
            }
            out.push('\n');
        }
    }
    Ok(out)
}

fn color(c: Color<u8>) -> String {
    format!("&H{:02X}{:02X}{:02X}{:02X}", u8::MAX - c.a, c.b, c.g, c.r)
}
