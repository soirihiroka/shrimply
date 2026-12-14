use super::math;
use shrimply_project_document::caption::{
    CaptionEdgeStyle, CaptionFont, CaptionItem, CaptionWritingDirection, HorizontalAlign, markup,
};
use shrimply_project_document::project::Color;
use std::fmt::Write;

const MAX_OPACITY: u8 = 254;

pub(super) fn document(items: &[&CaptionItem]) -> String {
    let mut wps = String::from("<wp id=\"0\" ap=\"7\" ah=\"50\" av=\"90\"/>\n");
    let mut wss = String::from("<ws id=\"0\" ju=\"2\" pd=\"0\" sd=\"0\" wfo=\"0\"/>\n");
    let mut pens = String::from("<pen id=\"0\"/>\n");
    let mut body = String::new();
    let mut next_pen = 1usize;

    for (index, &item) in items.iter().enumerate() {
        let wp = if item.layout_enabled {
            let id = index + 1;
            let _ = writeln!(
                wps,
                "<wp id=\"{id}\" ap=\"{}\" ah=\"{}\" av=\"{}\"/>",
                math::ytt_anchor(item),
                math::youtube_coordinate(item.position_x),
                math::youtube_coordinate(item.position_y),
            );
            id
        } else {
            0
        };
        let ws = index + 1;
        let ju: u8 = match if item.layout_enabled {
            item.h_align
        } else {
            HorizontalAlign::Center
        } {
            HorizontalAlign::Left => 0,
            HorizontalAlign::Right => 1,
            HorizontalAlign::Center => 2,
        };
        let (pd, sd): (u8, u8) = match item.writing_direction {
            CaptionWritingDirection::Horizontal => (0, 0),
            CaptionWritingDirection::VerticalRightToLeft => (2, 0),
            CaptionWritingDirection::VerticalLeftToRight => (2, 1),
            CaptionWritingDirection::RotatedLeftToRight => (3, 0),
            CaptionWritingDirection::RotatedRightToLeft => (3, 1),
        };
        let _ = writeln!(
            wss,
            "<ws id=\"{ws}\" ju=\"{ju}\" pd=\"{pd}\" sd=\"{sd}\" wfo=\"0\"/>"
        );

        let (start, dur) = math::ytt_span_ms(item);
        let _ = write!(
            body,
            "<p t=\"{start}\" d=\"{dur}\" wp=\"{wp}\" ws=\"{ws}\">"
        );
        let mut first = true;
        for span in markup::parse(&item.text) {
            let mut emit = |text: &str, ruby: Option<u8>| {
                let id = next_pen;
                next_pen += 1;
                write_pen(
                    &mut pens,
                    id,
                    item,
                    (span.bold, span.italic, span.underline),
                    ruby,
                );
                let _ = write!(body, "<s p=\"{id}\"");
                if span.start_millis > 0 {
                    let _ = write!(body, " t=\"{}\"", span.start_millis);
                }
                let _ = write!(body, ">{}</s>", quick_xml::escape::escape(text));
                if std::mem::take(&mut first) {
                    body.push_str("&#8203;");
                }
            };
            if let Some(r) = span.ruby {
                for (text, rb) in [(&r.base[..], 1), ("(", 2), (&r.annotation[..], 4), (")", 2)] {
                    emit(text, Some(rb));
                }
            } else {
                emit(&span.text, None);
            }
        }
        body.push_str("</p>\n");
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<timedtext format=\"3\">\n<head>\n{wps}{wss}{pens}</head>\n<body>\n{body}</body>\n</timedtext>\n"
    )
}

fn write_pen(
    out: &mut String,
    id: usize,
    item: &CaptionItem,
    style: (bool, bool, bool),
    ruby: Option<u8>,
) {
    let _ = write!(out, "<pen id=\"{id}\"");
    if item.styling_enabled {
        let sz = (100 + (i32::from(item.font_scale) - 100) * 4).clamp(0, u16::MAX as i32) as u16;
        let fs: u8 = match item.font {
            CaptionFont::Roboto => 0,
            CaptionFont::MonospaceSerif => 1,
            CaptionFont::Serif => 2,
            CaptionFont::MonospaceSans => 3,
            CaptionFont::Casual => 5,
            CaptionFont::Cursive => 6,
            CaptionFont::SmallCapitals => 7,
        };
        let _ = write!(
            out,
            " sz=\"{sz}\" fs=\"{fs}\" fc=\"{}\" fo=\"{}\" bc=\"{}\" bo=\"{}\"",
            color(item.text_color),
            item.text_color.a.min(MAX_OPACITY),
            color(item.background_color),
            item.background_color.a.min(MAX_OPACITY),
        );
    }
    for (on, attr) in [
        (style.0, " b=\"1\""),
        (style.1, " i=\"1\""),
        (style.2, " u=\"1\""),
    ] {
        if on {
            out.push_str(attr);
        }
    }
    if item.styling_enabled && item.edge_style != CaptionEdgeStyle::None {
        let _ = write!(
            out,
            " ec=\"{}\" et=\"{}\"",
            color(item.edge_color),
            item.edge_style as u8
        );
    }
    if let Some(rb) = ruby {
        let _ = write!(out, " rb=\"{rb}\"");
    }
    out.push_str("/>\n");
}

fn color(c: Color<u8>) -> String {
    let (r, g, b) = if (c.r, c.g, c.b) == (255, 255, 255) {
        (254, 254, 254)
    } else {
        (c.r, c.g, c.b)
    };
    format!("#{r:02X}{g:02X}{b:02X}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use shrimply_project_document::project::Time;

    #[test]
    fn writes_youtube_styles_and_spans() {
        let mut item = CaptionItem::new(
            Time::from_nanos(0),
            Time::from_nanos(4_000_000_000),
            "**Bold** *italic* __under__ {1200}[漢/かん]字".into(),
        );
        item.styling_enabled = true;
        item.text_color = Color::<u8>::from_rgb(255, 120, 40);
        item.edge_style = CaptionEdgeStyle::Glow;
        let xml = document(&[&item]);
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"utf-8\"?>"));
        assert!(xml.contains("fc=\"#FF7828\" fo=\"254\""));
        assert!(xml.contains("et=\"3\""));
        assert!(xml.contains(" b=\"1\""));
        assert!(xml.contains(" i=\"1\""));
        assert!(xml.contains(" u=\"1\""));
        assert!(xml.contains(" t=\"1200\""));
        assert!(xml.contains(" rb=\"1\""));
        assert!(xml.contains(" rb=\"4\""));
        assert!(xml.ends_with("</timedtext>\n"));
    }
}
