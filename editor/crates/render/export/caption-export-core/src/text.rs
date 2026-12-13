use crate::{MILLIS_PER_SECOND, math};
use shrimply_project_document::caption::{
    CaptionEdgeStyle, CaptionFont, CaptionItem, CaptionWritingDirection, HorizontalAlign,
    VerticalAlign, markup,
};
use std::fmt::Write;

pub fn font_name(font: CaptionFont) -> &'static str {
    match font {
        CaptionFont::Roboto => "Roboto",
        CaptionFont::MonospaceSerif => "Courier New",
        CaptionFont::Serif => "Times New Roman",
        CaptionFont::MonospaceSans => "Lucida Console",
        CaptionFont::Casual => "Comic Sans MS",
        CaptionFont::Cursive => "Monotype Corsiva",
        CaptionFont::SmallCapitals => "Arial",
    }
}

pub fn document(items: &[&CaptionItem], webvtt: bool) -> Result<String, String> {
    let mut output = String::new();
    if webvtt {
        output.push_str("WEBVTT\n\nSTYLE\n::cue(.timed:future) { visibility: hidden; }\n");
        for (index, item) in items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.styling_enabled)
        {
            writeln!(
                output,
                "::cue(.cue{index}) {{ color: {}; background-color: {}; font-family: \"{}\"; font-size: {}%;{}{} }}",
                css_rgba(item.text_color),
                css_rgba(item.background_color),
                font_name(item.font),
                item.font_scale.max(1),
                if item.font == CaptionFont::SmallCapitals { " font-variant: small-caps;" } else { "" },
                edge_css(item),
            )
            .unwrap();
        }
        output.push('\n');
    }
    let separator = if webvtt { '.' } else { ',' };
    for (index, item) in items.iter().enumerate() {
        let (start, end) = math::cue_ticks(item, MILLIS_PER_SECOND)?;
        writeln!(
            output,
            "{}\n{} --> {}{}",
            index + 1,
            math::timestamp(start, MILLIS_PER_SECOND, separator),
            math::timestamp(end, MILLIS_PER_SECOND, separator),
            if webvtt {
                settings(item)
            } else {
                String::new()
            },
        )
        .unwrap();
        let mut payload = String::new();
        let mut previous_offset = 0;
        for span in markup::parse(&item.text) {
            if webvtt {
                if span.start_millis < previous_offset {
                    return Err(format!("Caption {} has out-of-order timed spans.", item.id));
                }
                if span.start_millis > previous_offset {
                    previous_offset = span.start_millis;
                    let ts = start
                        .checked_add(u64::from(span.start_millis))
                        .ok_or("Timed span exceeds the timestamp range.")?;
                    if ts >= end {
                        break;
                    }
                    write!(payload, "<{}>", math::timestamp(ts, MILLIS_PER_SECOND, '.')).unwrap();
                }
                if item.styling_enabled {
                    write!(payload, "<c.cue{index}.timed>").unwrap();
                } else {
                    payload.push_str("<c.timed>");
                }
            }
            for (on, tag) in [(span.bold, "b"), (span.italic, "i"), (span.underline, "u")] {
                if on {
                    write!(payload, "<{tag}>").unwrap();
                }
            }
            if let Some(ruby) = span.ruby {
                let (base, ann) = (escape(&ruby.base), escape(&ruby.annotation));
                if webvtt {
                    write!(payload, "<ruby>{base}<rt>{ann}</rt></ruby>").unwrap();
                } else {
                    write!(payload, "{base} ({ann})").unwrap();
                }
            } else {
                payload.push_str(&escape(&span.text));
            }
            for (on, tag) in [(span.underline, "u"), (span.italic, "i"), (span.bold, "b")] {
                if on {
                    write!(payload, "</{tag}>").unwrap();
                }
            }
            if webvtt {
                payload.push_str("</c>");
            }
        }
        // Empty physical lines terminate cues in both formats. A zero-width space
        // preserves an intentional blank display line without ending the cue.
        for line in payload.split('\n') {
            writeln!(
                output,
                "{}",
                if line.trim().is_empty() {
                    "\u{200b}"
                } else {
                    line
                }
            )
            .unwrap();
        }
        output.push('\n');
    }
    Ok(output)
}

pub fn escape(text: &str) -> String {
    quick_xml::escape::partial_escape(crate::normalize_newlines(text)).into_owned()
}

fn css_rgba(c: shrimply_project_document::project::Color<u8>) -> String {
    format!("rgba({}, {}, {}, {})", c.r, c.g, c.b, math::opacity(c.a))
}

fn settings(item: &CaptionItem) -> String {
    if !item.layout_enabled {
        return String::new();
    }
    let vertical = matches!(
        item.writing_direction,
        CaptionWritingDirection::VerticalRightToLeft | CaptionWritingDirection::VerticalLeftToRight
    );
    let (align, anchor, line_anchor) = if vertical {
        // Percentage line settings use the left edge for both vertical
        // directions in WebVTT's rendering algorithm (snap-to-lines is false).
        let (a, anc) = match item.v_align {
            VerticalAlign::Top => ("start", "line-left"),
            VerticalAlign::Middle => ("center", "center"),
            VerticalAlign::Bottom => ("end", "line-right"),
        };
        let la = match item.h_align {
            HorizontalAlign::Left => "start",
            HorizontalAlign::Center => "center",
            HorizontalAlign::Right => "end",
        };
        (a, anc, la)
    } else {
        let (a, anc) = match item.h_align {
            HorizontalAlign::Left => ("left", "line-left"),
            HorizontalAlign::Center => ("center", "center"),
            HorizontalAlign::Right => ("right", "line-right"),
        };
        let la = match item.v_align {
            VerticalAlign::Top => "start",
            VerticalAlign::Middle => "center",
            VerticalAlign::Bottom => "end",
        };
        (a, anc, la)
    };
    let (direction, line, position) = match item.writing_direction {
        CaptionWritingDirection::VerticalRightToLeft => {
            (" vertical:rl", item.position_x, item.position_y)
        }
        CaptionWritingDirection::VerticalLeftToRight => {
            (" vertical:lr", item.position_x, item.position_y)
        }
        _ => ("", item.position_y, item.position_x),
    };
    format!(
        " align:{align} position:{}%,{anchor} line:{}%,{line_anchor}{direction}",
        position.min(100),
        line.min(100),
    )
}

fn edge_css(item: &CaptionItem) -> String {
    let offset = match item.edge_style {
        CaptionEdgeStyle::None => return String::new(),
        CaptionEdgeStyle::HardShadow => "1px 1px 0",
        CaptionEdgeStyle::Bevel => "-1px -1px 0",
        CaptionEdgeStyle::Glow => "0 0 2px",
        CaptionEdgeStyle::SoftShadow => "1px 1px 2px",
    };
    format!(" text-shadow: {offset} {};", css_rgba(item.edge_color))
}
