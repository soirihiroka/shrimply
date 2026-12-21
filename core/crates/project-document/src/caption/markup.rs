use pest::Parser as _;
use pest::iterators::Pair;
use pest_derive::Parser;

#[derive(Clone, Debug)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub start_millis: u32,
    pub ruby: Option<Ruby>,
}

#[derive(Clone, Debug)]
pub struct Ruby {
    pub base: String,
    pub annotation: String,
}

impl Span {
    fn plain_str(&self) -> &str {
        self.ruby
            .as_ref()
            .map_or(self.text.as_str(), |ruby| ruby.base.as_str())
    }
}

#[derive(Parser)]
#[grammar = "caption/markup.pest"]
struct CaptionParser;

pub fn parse(source: &str) -> Vec<Span> {
    let caption = CaptionParser::parse(Rule::caption, source)
        .expect("the caption grammar must accept all input")
        .next()
        .expect("a successful caption parse must have a root node");
    let mut spans = Vec::new();
    flatten(caption, &mut spans, Style::default(), &mut 0);
    spans
}

#[derive(Clone, Copy, Default)]
struct Style {
    bold: bool,
    italic: bool,
    underline: bool,
}

fn flatten(pair: Pair<'_, Rule>, spans: &mut Vec<Span>, style: Style, start_millis: &mut u32) {
    for child in pair.into_inner() {
        match child.as_rule() {
            Rule::bold | Rule::underline | Rule::italic => {
                let mut nested = style;
                match child.as_rule() {
                    Rule::bold => nested.bold = true,
                    Rule::underline => nested.underline = true,
                    _ => nested.italic = true,
                }
                flatten(child, spans, nested, start_millis);
            }
            Rule::karaoke => {
                let s = child.as_str();
                match s[1..s.len() - 1].parse() {
                    Ok(millis) => *start_millis = millis,
                    Err(_) => push(spans, s, style, *start_millis, None),
                }
            }
            Rule::ruby => {
                let mut parts = child.into_inner();
                let ruby = Ruby {
                    base: parts.next().expect("ruby base").as_str().to_string(),
                    annotation: parts.next().expect("ruby annotation").as_str().to_string(),
                };
                push(spans, "", style, *start_millis, Some(ruby));
            }
            Rule::escaped => push(spans, &child.as_str()[1..], style, *start_millis, None),
            Rule::text | Rule::character => push(spans, child.as_str(), style, *start_millis, None),
            Rule::EOI => {}
            _ => unreachable!("silent grammar rules cannot produce syntax-tree pairs"),
        }
    }
}

pub fn plain_text(source: &str) -> String {
    plain_text_from_spans(&parse(source))
}

pub fn plain_text_from_spans(spans: &[Span]) -> String {
    spans.iter().map(Span::plain_str).collect()
}

/// Emit plain text and style ranges together so ruby expansion and Unicode
/// use exactly the same byte offsets for overlays and editable text.
pub fn styled_text(spans: &[Span]) -> (String, Vec<shrimply_property_model::InlineStyle>) {
    let mut text = String::new();
    let mut styles = Vec::new();
    for span in spans {
        let start = text.len();
        if let Some(ruby) = &span.ruby {
            use std::fmt::Write;
            write!(text, "{}({})", ruby.base, ruby.annotation).unwrap();
        } else {
            text.push_str(&span.text);
        }
        if span.bold || span.italic || span.underline {
            styles.push(shrimply_property_model::InlineStyle {
                range: start..text.len(),
                bold: span.bold,
                italic: span.italic,
                underline: span.underline,
            });
        }
    }
    (text, styles)
}

pub fn plain_text_byte_at_visible_byte(
    source: &str,
    millis: u32,
    visible_byte: usize,
) -> Option<usize> {
    let mut source_byte = 0;
    let mut rendered_byte = 0;
    for span in parse(source) {
        let source_len = span.plain_str().len();
        if span.start_millis <= millis {
            let rendered_len = span.ruby.as_ref().map_or(span.text.len(), |ruby| {
                ruby.base.len() + ruby.annotation.len() + 2
            });
            if visible_byte <= rendered_byte + rendered_len {
                let local = visible_byte.saturating_sub(rendered_byte).min(source_len);
                return Some(source_byte + local);
            }
            rendered_byte += rendered_len;
        }
        source_byte += source_len;
    }
    None
}

pub fn split_at_plain_text_byte(source: &str, byte: usize) -> Option<(String, String)> {
    let spans = parse(source);
    let plain_len: usize = spans.iter().map(|s| s.plain_str().len()).sum();
    if byte == 0 || byte >= plain_len {
        return None;
    }

    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut offset = 0;
    for span in spans {
        let text = span.plain_str();
        let end = offset + text.len();
        if byte <= offset {
            right.push(span);
        } else if byte >= end {
            left.push(span);
        } else {
            let split = byte - offset;
            if !text.is_char_boundary(split) {
                return None;
            }
            let (l_text, r_text) = (text[..split].to_string(), text[split..].to_string());
            let mut l = span.clone();
            (l.text, l.ruby) = (l_text, None);
            let mut r = span;
            (r.text, r.ruby) = (r_text, None);
            left.push(l);
            right.push(r);
        }
        offset = end;
    }

    if plain_text_from_spans(&left).trim().is_empty()
        || plain_text_from_spans(&right).trim().is_empty()
    {
        return None;
    }
    let encode = |spans: Vec<Span>| {
        use std::fmt::Write;
        let mut out = String::new();
        for span in spans {
            let markers = [
                (span.bold, "**"),
                (span.italic, "*"),
                (span.underline, "__"),
            ];
            if span.start_millis > 0 {
                let _ = write!(out, "{{{}}}", span.start_millis);
            }
            for (enabled, marker) in markers {
                if enabled {
                    out.push_str(marker);
                }
            }
            if let Some(ruby) = span.ruby {
                let _ = write!(out, "[{}/{}]", ruby.base, ruby.annotation);
            } else {
                for ch in span.text.chars() {
                    if matches!(ch, '\\' | '*' | '_' | '{' | '[') {
                        out.push('\\');
                    }
                    out.push(ch);
                }
            }
            for (enabled, marker) in markers.into_iter().rev() {
                if enabled {
                    out.push_str(marker);
                }
            }
        }
        out
    };
    Some((encode(left), encode(right)))
}

fn push(spans: &mut Vec<Span>, text: &str, style: Style, start_millis: u32, ruby: Option<Ruby>) {
    if text.is_empty() && ruby.is_none() {
        return;
    }
    if ruby.is_none()
        && let Some(prev) = spans.last_mut()
        && prev.ruby.is_none()
        && prev.bold == style.bold
        && prev.italic == style.italic
        && prev.underline == style.underline
        && prev.start_millis == start_millis
    {
        prev.text.push_str(text);
        return;
    }
    spans.push(Span {
        text: text.to_string(),
        bold: style.bold,
        italic: style.italic,
        underline: style.underline,
        start_millis,
        ruby,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_caption_markup() {
        let spans = parse("**Bold** *italic* __under__ {1200}[漢/かん]字");
        assert!(spans.iter().any(|span| span.bold && span.text == "Bold"));
        assert!(
            spans
                .iter()
                .any(|span| span.italic && span.text == "italic")
        );
        assert!(
            spans
                .iter()
                .any(|span| span.underline && span.text == "under")
        );
        let ruby = spans.iter().find_map(|span| span.ruby.as_ref()).unwrap();
        assert_eq!(ruby.base, "漢");
        assert_eq!(ruby.annotation, "かん");
        assert_eq!(spans.last().unwrap().start_millis, 1200);
        assert_eq!(plain_text("[漢/かん]字"), "漢字");
        assert_eq!(
            crate::caption::clean_text_for_speech("**Hello** {500}*world*\n[漢/かん]字"),
            "Hello world かん字"
        );
    }
}
