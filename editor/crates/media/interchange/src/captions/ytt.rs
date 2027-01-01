use super::math;
use crate::xml::Xml;
use quick_xml::events::BytesStart;
use shrimply_project_document::caption::{
    CaptionEdgeStyle, CaptionFont, CaptionItem, CaptionWritingDirection, HorizontalAlign, markup,
};
use shrimply_project_document::project::Color;

const MAX_OPACITY: u8 = 254;

pub(super) fn document(items: &[&CaptionItem]) -> Result<String, String> {
    let mut xml = Xml::document(None);
    xml.start("timedtext", &[("format", "3")]);
    xml.start("head", &[]);
    xml.empty(
        "wp",
        &[("id", "0"), ("ap", "7"), ("ah", "50"), ("av", "90")],
    );
    let mut styles = Xml::default();
    let mut window_style = |id: &str, ju: &str, pd: &str, sd: &str| {
        styles.empty(
            "ws",
            &[("id", id), ("ju", ju), ("pd", pd), ("sd", sd), ("wfo", "0")],
        );
    };
    window_style("0", "2", "0", "0");
    let mut pens = Xml::default();
    pens.empty("pen", &[("id", "0")]);
    let mut body = Xml::default();
    let mut next_pen = 1usize;

    for (index, &item) in items.iter().enumerate() {
        let id = (index + 1).to_string();
        let wp = if item.layout_enabled {
            xml.empty(
                "wp",
                &[
                    ("id", &id),
                    ("ap", &math::ytt_anchor(item).to_string()),
                    ("ah", &math::youtube_coordinate(item.position_x).to_string()),
                    ("av", &math::youtube_coordinate(item.position_y).to_string()),
                ],
            );
            id.as_str()
        } else {
            "0"
        };
        let ju = match (item.layout_enabled, item.h_align) {
            (true, HorizontalAlign::Left) => "0",
            (true, HorizontalAlign::Right) => "1",
            _ => "2",
        };
        let (pd, sd) = match item.writing_direction {
            CaptionWritingDirection::Horizontal => ("0", "0"),
            CaptionWritingDirection::VerticalRightToLeft => ("2", "0"),
            CaptionWritingDirection::VerticalLeftToRight => ("2", "1"),
            CaptionWritingDirection::RotatedLeftToRight => ("3", "0"),
            CaptionWritingDirection::RotatedRightToLeft => ("3", "1"),
        };
        window_style(&id, ju, pd, sd);

        let (start, dur) = math::ytt_span_ms(item);
        body.start(
            "p",
            &[
                ("t", &start.to_string()),
                ("d", &dur.to_string()),
                ("wp", wp),
                ("ws", &id),
            ],
        );
        let mut first = true;
        for span in markup::parse(&item.text) {
            let mut emit = |text: &str, ruby: Option<&str>| {
                let pen = next_pen.to_string();
                next_pen += 1;
                write_pen(&mut pens, &pen, item, &span, ruby);
                if span.start_millis > 0 {
                    body.start("s", &[("p", &pen), ("t", &span.start_millis.to_string())]);
                } else {
                    body.start("s", &[("p", &pen)]);
                }
                body.text(text);
                body.end();
                if std::mem::take(&mut first) {
                    body.text("\u{200b}");
                }
            };
            if let Some(r) = &span.ruby {
                emit(&r.base, Some("1"));
                emit("(", Some("2"));
                emit(&r.annotation, Some("4"));
                emit(")", Some("2"));
            } else {
                emit(&span.text, None);
            }
        }
        body.end();
    }
    xml.append(styles);
    xml.append(pens);
    xml.end();
    xml.start("body", &[]);
    xml.append(body);
    xml.end();
    xml.end();
    xml.finish()
}

fn write_pen(out: &mut Xml, id: &str, item: &CaptionItem, span: &markup::Span, ruby: Option<&str>) {
    let mut pen = BytesStart::new("pen");
    pen.push_attribute(("id", id));
    if item.styling_enabled {
        let sz = (100 + (i32::from(item.font_scale) - 100) * 4).clamp(0, u16::MAX as i32) as u16;
        let fs = match item.font {
            CaptionFont::Roboto => "0",
            CaptionFont::MonospaceSerif => "1",
            CaptionFont::Serif => "2",
            CaptionFont::MonospaceSans => "3",
            CaptionFont::Casual => "5",
            CaptionFont::Cursive => "6",
            CaptionFont::SmallCapitals => "7",
        };
        pen.push_attribute(("sz", sz.to_string().as_str()));
        pen.push_attribute(("fs", fs));
        for (rgb, alpha, c) in [
            ("fc", "fo", item.text_color),
            ("bc", "bo", item.background_color),
        ] {
            pen.push_attribute((rgb, color(c).as_str()));
            pen.push_attribute((alpha, c.a.min(MAX_OPACITY).to_string().as_str()));
        }
    }
    for (on, attr) in [(span.bold, "b"), (span.italic, "i"), (span.underline, "u")] {
        if on {
            pen.push_attribute((attr, "1"));
        }
    }
    if item.styling_enabled && item.edge_style != CaptionEdgeStyle::None {
        pen.push_attribute(("ec", color(item.edge_color).as_str()));
        pen.push_attribute(("et", (item.edge_style as u8).to_string().as_str()));
    }
    if let Some(rb) = ruby {
        pen.push_attribute(("rb", rb));
    }
    out.empty_element(pen);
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
        let xml = document(&[&item]).unwrap();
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
