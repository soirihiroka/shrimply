use super::{MILLIS_PER_SECOND, math};
use shrimply_project_document::caption::{
    CaptionEdgeStyle, CaptionFont, CaptionItem, CaptionWritingDirection, markup,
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
    let mut out = String::new();
    if webvtt {
        out.push_str("WEBVTT\n\nSTYLE\n::cue(.timed:future) { visibility: hidden; }\n");
        for (i, item) in items
            .iter()
            .enumerate()
            .filter(|(_, it)| it.styling_enabled)
        {
            let sc = if item.font == CaptionFont::SmallCapitals {
                " font-variant: small-caps;"
            } else {
                ""
            };
            let shadow = match item.edge_style {
                CaptionEdgeStyle::None => None,
                CaptionEdgeStyle::HardShadow => Some("1px 1px 0"),
                CaptionEdgeStyle::Bevel => Some("-1px -1px 0"),
                CaptionEdgeStyle::Glow => Some("0 0 2px"),
                CaptionEdgeStyle::SoftShadow => Some("1px 1px 2px"),
            }
            .map_or_else(String::new, |o| {
                format!(" text-shadow: {o} {};", rgba(item.edge_color))
            });
            let _ = writeln!(
                out,
                "::cue(.cue{i}) {{ color: {}; background-color: {}; font-family: \"{}\"; font-size: {}%;{sc}{shadow} }}",
                rgba(item.text_color),
                rgba(item.background_color),
                font_name(item.font),
                item.font_scale.max(1),
            );
        }
        out.push('\n');
    }
    let sep = if webvtt { '.' } else { ',' };
    for (i, item) in items.iter().enumerate() {
        let (start, end) = math::cue_ticks(item, MILLIS_PER_SECOND)?;
        let cue_cfg = if webvtt {
            settings(item)
        } else {
            String::new()
        };
        let _ = writeln!(
            out,
            "{}\n{} --> {}{cue_cfg}",
            i + 1,
            math::timestamp(start, MILLIS_PER_SECOND, sep),
            math::timestamp(end, MILLIS_PER_SECOND, sep),
        );
        let (mut payload, mut prev) = (String::new(), 0);
        for span in markup::parse(&item.text) {
            if webvtt {
                if span.start_millis < prev {
                    return Err(format!("Caption {} has out-of-order timed spans.", item.id));
                }
                if span.start_millis > prev {
                    prev = span.start_millis;
                    let ts = start
                        .checked_add(u64::from(span.start_millis))
                        .ok_or("Timed span exceeds the timestamp range.")?;
                    if ts >= end {
                        break;
                    }
                    let _ = write!(payload, "<{}>", math::timestamp(ts, MILLIS_PER_SECOND, '.'));
                }
                if item.styling_enabled {
                    let _ = write!(payload, "<c.cue{i}.timed>");
                } else {
                    payload.push_str("<c.timed>");
                }
            }
            let tags = [(span.bold, "b"), (span.italic, "i"), (span.underline, "u")];
            for &(on, t) in &tags {
                if on {
                    let _ = write!(payload, "<{t}>");
                }
            }
            match span.ruby {
                Some(r) if webvtt => {
                    let _ = write!(
                        payload,
                        "<ruby>{}<rt>{}</rt></ruby>",
                        escape(&r.base),
                        escape(&r.annotation)
                    );
                }
                Some(r) => {
                    let _ = write!(payload, "{} ({})", escape(&r.base), escape(&r.annotation));
                }
                None => payload.push_str(&escape(&span.text)),
            }
            for &(on, t) in tags.iter().rev() {
                if on {
                    let _ = write!(payload, "</{t}>");
                }
            }
            if webvtt {
                payload.push_str("</c>");
            }
        }
        for line in payload.split('\n') {
            let _ = writeln!(
                out,
                "{}",
                if line.trim().is_empty() {
                    "\u{200b}"
                } else {
                    line
                }
            );
        }
        out.push('\n');
    }
    Ok(out)
}

pub fn escape(text: &str) -> String {
    quick_xml::escape::partial_escape(super::normalize_newlines(text)).into_owned()
}

fn rgba(c: shrimply_project_document::project::Color<u8>) -> String {
    format!("rgba({}, {}, {}, {})", c.r, c.g, c.b, math::opacity(c.a))
}

fn settings(item: &CaptionItem) -> String {
    if !item.layout_enabled {
        return String::new();
    }
    let (dir, vert, line, pos) = match item.writing_direction {
        CaptionWritingDirection::VerticalRightToLeft => {
            (" vertical:rl", true, item.position_x, item.position_y)
        }
        CaptionWritingDirection::VerticalLeftToRight => {
            (" vertical:lr", true, item.position_x, item.position_y)
        }
        _ => ("", false, item.position_y, item.position_x),
    };
    let (v, h) = math::align_grid(item);
    let (v, h) = (usize::from(v), usize::from(h));
    const EDGE: [&str; 3] = ["start", "center", "end"];
    const ANC: [&str; 3] = ["line-left", "center", "line-right"];
    const HALIGN: [&str; 3] = ["left", "center", "right"];
    let (align, anchor, line_anchor) = if vert {
        (EDGE[v], ANC[v], EDGE[h])
    } else {
        (HALIGN[h], ANC[h], EDGE[v])
    };
    format!(
        " align:{align} position:{}%,{anchor} line:{}%,{line_anchor}{dir}",
        pos.min(100),
        line.min(100)
    )
}
