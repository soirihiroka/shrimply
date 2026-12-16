//! Canonical source layout emitted by the existing parser, without a token stream.
mod document;
mod indentation;
mod markup;
mod sink;
pub(crate) use document::Doc;
use ebi_core::Diagnostic;
pub use indentation::{NewlineEdit, newline_edit, tag_indent_edit};
pub(crate) use markup::{Body, HTML_ENTITIES, Tag, simple_text};
pub(crate) use sink::{Checkpoint, Role, Sink};
const MAX_FORMATTED_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct FormatOptions {
    pub indent_width: usize,
    pub line_width: usize,
    pub use_tabs: bool,
}
impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            indent_width: 2,
            line_width: 80,
            use_tabs: false,
        }
    }
}
impl FormatOptions {
    pub fn indentation(self, depth: usize) -> String {
        if self.use_tabs {
            "\t".repeat(depth)
        } else {
            " ".repeat(depth * self.indent_width)
        }
    }

    pub fn validate(self) -> Result<(), String> {
        if !(1..=16).contains(&self.indent_width) || !(20..=1000).contains(&self.line_width) {
            return Err("formatter indent width must be 1..=16 and line width 20..=1000".into());
        }
        Ok(())
    }
}

/// Parse and format source without evaluating it or loading imported/data files.
/// Comments and complete raw/formatted string literals retain their source text.
pub fn format_source(
    source: &str,
    text: &str,
    options: FormatOptions,
    max_steps: usize,
) -> Result<String, Diagnostic> {
    options
        .validate()
        .map_err(|message| Diagnostic::new("F001", message, source, Default::default()))?;
    crate::parser::format(source, text, options, max_steps)
}

/// Format the editor buffer and translate its selection endpoints to the new source.
pub fn format_editor_source(
    source: &str,
    [anchor, caret]: [usize; 2],
    expression: bool,
) -> Result<(String, [usize; 2]), Diagnostic> {
    let mut formatted = format_source(
        "editor",
        source,
        Default::default(),
        crate::Limits::default().max_parse_steps,
    )?;
    if expression && formatted.ends_with('\n') {
        formatted.pop();
    }
    let moves = if (anchor != 0 || caret != 0)
        && !content(source)
            .map(|(_, ch)| ch)
            .eq(content(&formatted).map(|(_, ch)| ch))
    {
        text_moves(source, &formatted)
    } else {
        Vec::new()
    };
    let selection = [
        formatted_offset(source, &formatted, anchor, anchor > caret, &moves),
        formatted_offset(source, &formatted, caret, caret > anchor, &moves),
    ];
    Ok((formatted, selection))
}

// Optional trailing commas, like whitespace, may disappear or move when a group wraps.
fn content(text: &str) -> impl Iterator<Item = (usize, char)> {
    text.char_indices().filter(|&(at, ch)| {
        !(ch.is_whitespace()
            || ch == ','
                && crate::parser::skip_trivia(&text[at + 1..]).starts_with([')', ']', '}']))
    })
}

struct TextMove {
    source: std::ops::Range<usize>,
    formatted: std::ops::Range<usize>,
    body: std::ops::Range<usize>,
    quoted: usize,
}

fn text_moves(source: &str, formatted: &str) -> Vec<TextMove> {
    let limit = crate::Limits::default().max_parse_steps;
    let source = crate::parser::parse_recovering("editor", source, limit);
    let formatted = crate::parser::parse_recovering("editor", formatted, limit);
    source
        .markup
        .iter()
        .zip(&formatted.markup)
        .filter_map(|(before, after)| {
            if !after.self_closing || before.text_body.is_none() {
                return None;
            }
            let attribute = after
                .attributes
                .last()
                .filter(|attribute| attribute.name == "text")?;
            Some(TextMove {
                source: before.span.end..before.element_span.end,
                formatted: attribute.span.start..after.element_span.end,
                body: before.opening_end?..before.closing?.start.checked_sub(2)?,
                quoted: attribute.value?.start,
            })
        })
        .collect()
}

fn formatted_offset(
    source: &str,
    formatted: &str,
    offset: usize,
    prefer_left: bool,
    moves: &[TextMove],
) -> usize {
    if let Some(change) = moves
        .iter()
        .find(|change| change.source.start <= offset && offset <= change.source.end)
    {
        if offset == change.source.end {
            return change.formatted.end;
        }
        let end = source.floor_char_boundary(offset.clamp(change.body.start, change.body.end));
        let prefix = &source[change.body.start..end];
        return change.quoted + ebi_core::template::quote_string(prefix).len() - 1;
    }
    let original =
        content(source).filter(|(at, _)| !moves.iter().any(|change| change.source.contains(at)));
    let updated = content(formatted)
        .filter(|(at, _)| !moves.iter().any(|change| change.formatted.contains(at)));
    let (mut previous, mut next) = (0, 0);
    for ((before, ch), (after, new_ch)) in original.zip(updated) {
        if offset <= before {
            if prefer_left && offset == previous {
                return next;
            }
            return formatted.floor_char_boundary(after.saturating_sub(before - offset).max(next));
        }
        previous = before + ch.len_utf8();
        next = after + new_ch.len_utf8();
    }
    if let Some(change) = moves.last().filter(|change| change.source.end > previous) {
        previous = change.source.end;
        next = change.formatted.end;
    }
    formatted.floor_char_boundary((next + offset.saturating_sub(previous)).min(formatted.len()))
}
