//! Indentation edits against the parser's recovered source positions.
use super::FormatOptions;
use crate::{
    core::code::Highlight,
    editing::{closing_delimiter, markup_opening_at, non_code},
    parser::MarkupOpening,
};
use std::ops::Range;

pub(super) fn leading_indent(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

pub(super) fn line_indent_before(source: &str, offset: usize) -> Option<Range<usize>> {
    let start = source[..offset]
        .rfind(['\n', '\r'])
        .map_or(0, |end| end + 1);
    let prefix = &source[start..offset];
    (prefix == leading_indent(prefix)).then_some(start..offset)
}

fn markup_indent(source: &str, opening: usize) -> &str {
    leading_indent(
        source[..opening]
            .rsplit(['\n', '\r'])
            .next()
            .unwrap_or_default(),
    )
}

pub struct NewlineEdit {
    pub range: Range<usize>,
    pub text: String,
    pub caret: usize,
}

pub fn newline_edit(
    source: &str,
    selection: Range<usize>,
    openings: &[MarkupOpening],
    highlights: &[Highlight],
    options: FormatOptions,
) -> NewlineEdit {
    let head = source[..selection.start]
        .rsplit(['\n', '\r'])
        .next()
        .unwrap_or_default();
    let tail = source[selection.end..].trim_start_matches([' ', '\t']);
    let indent = leading_indent(head);
    let end = selection.start - (head.len() - head.trim_end_matches([' ', '\t']).len());
    let opening = end
        .checked_sub(1)
        .and_then(|offset| markup_opening_at(openings, offset));
    let after_tag = opening.filter(|tag| !tag.self_closing && tag.opening_end == Some(end));
    let in_first_tag_line = opening.is_some_and(|tag| {
        tag.span.end >= end && !source[tag.element_span.start..end].contains(['\n', '\r'])
    });
    let delimiter = head.trim_end().chars().next_back().filter(|character| {
        "([{".contains(*character)
            && end
                .checked_sub(1)
                .is_some_and(|offset| !non_code(highlights, offset))
    });
    let closing_start = source.len() - tail.len();
    let closing = openings.iter().rev().find(|tag| {
        tag.closing
            .is_some_and(|close| close.start == closing_start + 2)
            && tail.starts_with("</")
    });
    let base_indent = after_tag
        .or(closing)
        .map_or(indent, |tag| markup_indent(source, tag.element_span.start));
    let mut value = format!("\n{base_indent}");
    if after_tag.is_some() || in_first_tag_line || delimiter.is_some() {
        value.push_str(&options.indentation(1));
    }
    let caret = selection.start + value.len();
    let split_pair = selection.is_empty()
        && (delimiter
            .and_then(closing_delimiter)
            .is_some_and(|close| tail.starts_with(close))
            || after_tag.is_some_and(|tag| {
                tail.strip_prefix("</")
                    .and_then(|tail| tail.strip_prefix(&tag.name))
                    .is_some_and(|tail| tail.starts_with('>'))
            }));
    let mut range = selection;
    if split_pair {
        value.push('\n');
        value.push_str(base_indent);
    }
    if split_pair || closing.is_some() {
        range.end = closing_start;
    }
    NewlineEdit {
        range,
        text: value,
        caret,
    }
}

pub fn tag_indent_edit<'a>(
    source: &'a str,
    cursor: usize,
    opening: Option<&MarkupOpening>,
    openings: &[MarkupOpening],
) -> Option<(Range<usize>, &'a str)> {
    let delimiter = opening.map(|tag| (tag, tag.span.end)).or_else(|| {
        openings.iter().rev().find_map(|tag| {
            let close = tag.closing?;
            (close.end + 1 == cursor
                && tag.element_span.end == cursor
                && source[close.start..close.end] == tag.name)
                .then_some((tag, close.start - 2))
        })
    });
    delimiter.and_then(|(tag, offset)| {
        let range = line_indent_before(source, offset)?;
        if range.start <= tag.element_span.start {
            return None;
        }
        let indent = markup_indent(source, tag.element_span.start);
        (indent != &source[range.clone()]).then_some((range, indent))
    })
}
