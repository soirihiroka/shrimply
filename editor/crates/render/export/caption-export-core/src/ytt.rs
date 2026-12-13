use shrimply_project_document::caption::{
    CaptionEdgeStyle, CaptionFont, CaptionItem, CaptionWritingDirection, HorizontalAlign,
    VerticalAlign, markup,
};
use shrimply_project_document::project::Color;
use std::fmt::Write;

const YOUTUBE_MAX_OPACITY: u8 = 254;
const YOUTUBE_VIEWPORT_INSET_PERCENT: f32 = 2.0;
const YOUTUBE_VIEWPORT_SCALE: f32 = 0.96;
const DEFAULT_FONT_SCALE: i32 = 100;
const FONT_SCALE_MULTIPLIER: i32 = 4;
const ZERO_WIDTH_SPACE: &str = "&#8203;";

struct Cue<'a> {
    item: &'a CaptionItem,
    wp: usize,
    ws: usize,
    parts: Vec<(usize, String, u32)>,
}

pub(super) fn document(items: &[&CaptionItem]) -> String {
    let mut pens = vec![String::from("<pen id=\"0\"/>")];
    let mut cues = Vec::with_capacity(items.len());
    for (index, item) in items.iter().copied().enumerate() {
        let mut parts = Vec::new();
        for span in markup::parse(&item.text) {
            let mut push_part = |text: String, ruby: Option<u8>| {
                let pen = pens.len();
                pens.push(pen_xml(
                    pen,
                    item,
                    span.bold,
                    span.italic,
                    span.underline,
                    ruby,
                ));
                parts.push((pen, text, span.start_millis));
            };
            if let Some(ruby) = span.ruby {
                push_part(ruby.base, Some(1));
                push_part("(".into(), Some(2));
                push_part(ruby.annotation, Some(4));
                push_part(")".into(), Some(2));
            } else {
                push_part(span.text, None);
            }
        }
        cues.push(Cue {
            item,
            wp: if item.layout_enabled { index + 1 } else { 0 },
            ws: index + 1,
            parts,
        });
    }

    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<timedtext format=\"3\">\n<head>\n<wp id=\"0\" ap=\"7\" ah=\"50\" av=\"90\"/>\n",
    );
    for cue in cues.iter().filter(|cue| cue.item.layout_enabled) {
        writeln!(
            out,
            "<wp id=\"{}\" ap=\"{}\" ah=\"{}\" av=\"{}\"/>",
            cue.wp,
            anchor(cue.item),
            youtube_coordinate(cue.item.position_x),
            youtube_coordinate(cue.item.position_y),
        )
        .unwrap();
    }
    out.push_str("<ws id=\"0\" ju=\"2\" pd=\"0\" sd=\"0\" wfo=\"0\"/>\n");
    for cue in &cues {
        writeln!(out, "{}", window_style_xml(cue.ws, cue.item)).unwrap();
    }
    for pen in pens {
        writeln!(out, "{pen}").unwrap();
    }
    out.push_str("</head>\n<body>\n");
    for cue in cues {
        let start = cue.item.start.as_nanos_i128().max(1_000_000) / 1_000_000;
        let end = cue
            .item
            .end
            .as_nanos_i128()
            .max(start * 1_000_000 + 1_000_000)
            / 1_000_000;
        write!(
            out,
            "<p t=\"{start}\" d=\"{}\" wp=\"{}\" ws=\"{}\">",
            (end - start).max(1),
            cue.wp,
            cue.ws,
        )
        .unwrap();
        for (i, (pen, text, start_millis)) in cue.parts.into_iter().enumerate() {
            write!(out, "<s p=\"{pen}\"").unwrap();
            if start_millis > 0 {
                write!(out, " t=\"{start_millis}\"").unwrap();
            }
            write!(out, ">{}</s>", quick_xml::escape::escape(text.as_str())).unwrap();
            if i == 0 {
                out.push_str(ZERO_WIDTH_SPACE);
            }
        }
        out.push_str("</p>\n");
    }
    out.push_str("</body>\n</timedtext>\n");
    out
}

fn window_style_xml(id: usize, item: &CaptionItem) -> String {
    let justify: u8 = match if item.layout_enabled {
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
    format!("<ws id=\"{id}\" ju=\"{justify}\" pd=\"{pd}\" sd=\"{sd}\" wfo=\"0\"/>")
}

fn pen_xml(
    id: usize,
    item: &CaptionItem,
    bold: bool,
    italic: bool,
    underline: bool,
    ruby: Option<u8>,
) -> String {
    let mut value = format!("<pen id=\"{id}\"");
    if item.styling_enabled {
        let scale = (DEFAULT_FONT_SCALE
            + (i32::from(item.font_scale) - DEFAULT_FONT_SCALE) * FONT_SCALE_MULTIPLIER)
            .clamp(0, u16::MAX as i32) as u16;
        let font: u8 = match item.font {
            CaptionFont::Roboto => 0,
            CaptionFont::MonospaceSerif => 1,
            CaptionFont::Serif => 2,
            CaptionFont::MonospaceSans => 3,
            CaptionFont::Casual => 5,
            CaptionFont::Cursive => 6,
            CaptionFont::SmallCapitals => 7,
        };
        write!(
            value,
            " sz=\"{scale}\" fs=\"{font}\" fc=\"{}\" fo=\"{}\" bc=\"{}\" bo=\"{}\"",
            color(item.text_color),
            item.text_color.a.min(YOUTUBE_MAX_OPACITY),
            color(item.background_color),
            item.background_color.a.min(YOUTUBE_MAX_OPACITY),
        )
        .unwrap();
    }
    for (enabled, attr) in [
        (bold, " b=\"1\""),
        (italic, " i=\"1\""),
        (underline, " u=\"1\""),
    ] {
        if enabled {
            value.push_str(attr);
        }
    }
    if item.styling_enabled && item.edge_style != CaptionEdgeStyle::None {
        write!(
            value,
            " ec=\"{}\" et=\"{}\"",
            color(item.edge_color),
            item.edge_style as u8
        )
        .unwrap();
    }
    if let Some(ruby) = ruby {
        write!(value, " rb=\"{ruby}\"").unwrap();
    }
    value.push_str("/>");
    value
}

fn anchor(item: &CaptionItem) -> u8 {
    let row = match item.v_align {
        VerticalAlign::Top => 0,
        VerticalAlign::Middle => 1,
        VerticalAlign::Bottom => 2,
    };
    let col = match item.h_align {
        HorizontalAlign::Left => 0,
        HorizontalAlign::Center => 1,
        HorizontalAlign::Right => 2,
    };
    row * 3 + col
}

fn youtube_coordinate(value: u8) -> u8 {
    (((f32::from(value) - YOUTUBE_VIEWPORT_INSET_PERCENT) / YOUTUBE_VIEWPORT_SCALE).round() as i32)
        .clamp(0, 100) as u8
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
