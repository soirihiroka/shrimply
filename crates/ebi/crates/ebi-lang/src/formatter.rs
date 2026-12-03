//! Canonical source layout emitted by the existing parser, without a token stream.
use crate::parser::{Keyword, MarkupOpening};
mod indentation;
use ebi_core::Diagnostic;
pub use indentation::{NewlineEdit, newline_edit, tag_indent_edit};
use indentation::{leading_indent, line_indent_before};
use std::collections::BTreeMap;
const MAX_FORMATTED_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct FormatOptions {
    pub indent_width: usize,
    pub line_width: usize,
    pub use_tabs: bool,
}
impl Default for FormatOptions {
    fn default() -> Self {
        Self::DEFAULT
    }
}
impl FormatOptions {
    pub const EDITOR: Self = Self {
        indent_width: 2,
        line_width: 88,
        ..Self::DEFAULT
    };

    const DEFAULT: Self = Self {
        indent_width: 4,
        line_width: 100,
        use_tabs: false,
    };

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
        FormatOptions::EDITOR,
        crate::Limits::default().max_parse_steps,
    )?;
    if expression && formatted.ends_with('\n') {
        formatted.pop();
    }
    let moves = if (anchor != 0 || caret != 0)
        && !source
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .eq(formatted.chars().filter(|ch| !ch.is_whitespace()))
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
    let original = source.char_indices().filter(|(at, ch)| {
        !ch.is_whitespace() && !moves.iter().any(|change| change.source.contains(at))
    });
    let updated = formatted.char_indices().filter(|(at, ch)| {
        !ch.is_whitespace() && !moves.iter().any(|change| change.formatted.contains(at))
    });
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Word,
    Literal,
    Open(u8),
    Close(u8),
    Comma,
    Colon,
    Semicolon,
    Dot,
    Binary,
    Unary,
    UnaryWord,
    Comment,
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum Role {
    Unary,
    Binary,
}
#[derive(Clone)]
struct Arguments {
    column: usize,
    breaks: Vec<usize>,
    closing: usize,
}

#[derive(Clone)]
struct State {
    last: Option<Kind>,
    keyword: Option<Keyword>,
    delimiters: Vec<u8>,
    arguments: Vec<Arguments>,
    source_lines: usize,
    force_line: bool,
    suspended: usize,
    role: Option<Role>,
    column: usize,
    failed: bool,
}
#[derive(Clone)]
pub(crate) struct Checkpoint {
    length: usize,
    state: Box<State>,
}
pub(crate) struct Sink {
    output: String,
    state: State,
    options: FormatOptions,
}
impl Sink {
    pub fn new(options: FormatOptions) -> Self {
        Self {
            output: String::new(),
            state: State {
                last: None,
                keyword: None,
                delimiters: Vec::new(),
                arguments: Vec::new(),
                source_lines: 0,
                force_line: false,
                suspended: 0,
                role: None,
                column: 0,
                failed: false,
            },
            options,
        }
    }
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            length: self.output.len(),
            state: Box::new(self.state.clone()),
        }
    }
    pub fn restore(&mut self, checkpoint: Checkpoint) {
        self.output.truncate(checkpoint.length);
        self.state = *checkpoint.state;
    }
    pub fn role(&mut self, role: Role) {
        if self.state.suspended == 0 {
            self.state.role = Some(role);
        }
    }
    pub fn pause(&mut self) {
        self.state.suspended += 1;
    }
    pub fn literal(&mut self, text: &str) {
        self.state.suspended = self
            .state
            .suspended
            .checked_sub(1)
            .expect("active formatter literal");
        if self.state.suspended == 0 {
            self.emit(text, Kind::Literal);
        }
    }
    pub fn start_arguments(&mut self) {
        if self.state.suspended == 0 {
            self.state.arguments.push(Arguments {
                column: self.state.column,
                breaks: vec![self.output.len()],
                closing: self.output.len(),
            });
        }
    }

    pub fn next_argument(&mut self) {
        if self.state.suspended == 0 {
            self.state
                .arguments
                .last_mut()
                .expect("argument group")
                .breaks
                .push(self.output.len());
        }
    }

    pub fn end_arguments(&mut self) {
        if self.state.suspended != 0 {
            return;
        }
        let group = self.state.arguments.pop().expect("argument group");
        let start = group.breaks[0];
        if start == group.closing {
            return;
        }
        let mut lines = self.output[start..].split('\n');
        let first = lines.next().unwrap_or_default().chars().count();
        let overflow = group.column + first > self.options.line_width
            || lines.any(|line| line.chars().count() > self.options.line_width);
        if !overflow {
            return;
        }
        let depth = self.depth();
        let indent = self.options.indentation(depth + 1);
        let closing_indent = self.options.indentation(depth);
        let tail = self.output.split_off(start);
        let mut cursor = 0;
        for offset in group.breaks.into_iter().chain([group.closing]) {
            let offset = offset - start;
            self.append(&tail[cursor..offset]);
            let next = tail[offset..].trim_start_matches([' ', '\t']);
            if !next.starts_with('\n') {
                self.append("\n");
                self.append(if start + offset == group.closing {
                    &closing_indent
                } else {
                    &indent
                });
            }
            cursor = tail.len() - next.len();
        }
        self.append(&tail[cursor..]);
        self.state.column = self
            .output
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .chars()
            .count();
    }

    pub fn close_arguments(&mut self) {
        if self.state.suspended == 0 {
            self.state
                .arguments
                .last_mut()
                .expect("argument group")
                .closing = self.output.len();
        }
    }

    /// Reflow tag attributes without changing literal bodies, quoted values or child expressions.
    pub fn markup(&mut self, text: &str, start: usize, openings: &[MarkupOpening]) {
        if self.state.suspended != 1 {
            self.literal(text);
            return;
        }
        let line = self.output.rsplit('\n').next().unwrap_or_default();
        let new_line = self.state.source_lines != 0 || self.state.force_line || line.is_empty();
        let margin = if new_line {
            self.options.indentation(self.depth())
        } else {
            leading_indent(line).to_owned()
        };
        let column = if new_line {
            self.depth() * self.options.indent_width
        } else {
            self.state.column + 1
        };
        let mut breaks = BTreeMap::<usize, (usize, String)>::new();
        for tag in openings {
            let open = tag.element_span.start - start;
            let close = tag.span.end - start;
            let end = tag.element_span.end - start;
            let width = if tag.text_body.is_some() {
                text[open..end].chars().count()
            } else {
                text[open..close].chars().count() + if tag.self_closing { 2 } else { 1 }
            };
            let line_start = text[..open].rfind(['\n', '\r']).map_or(0, |end| end + 1);
            let (prefix, margin) = if let Some((_, (end, indent))) = breaks
                .range(line_start..=open)
                .next_back()
                .filter(|(_, (end, _))| *end <= open)
            {
                let indent = indent.trim_start_matches('\n');
                (
                    indent.chars().count() + text[*end..open].chars().count(),
                    indent.to_owned(),
                )
            } else if line_start == 0 {
                (column + text[..open].chars().count(), margin.clone())
            } else {
                let line = &text[line_start..open];
                (line.chars().count(), leading_indent(line).to_owned())
            };
            let multiline = text[open..close].contains(['\n', '\r']);
            let wrap = !multiline
                && (!tag.attributes.is_empty() || tag.text_body.is_some())
                && prefix + width > self.options.line_width;
            let child_indent = format!("{margin}{}", self.options.indentation(1));
            if wrap {
                let indent = format!("\n{child_indent}");
                breaks.extend(tag.attributes.iter().map(|attribute| {
                    let end = attribute.span.start - start;
                    (
                        text[..end].trim_end_matches([' ', '\t']).len(),
                        (end, indent.clone()),
                    )
                }));
                if let Some(body) = &tag.text_body {
                    let quoted = ebi_core::template::quote_string(body);
                    breaks.insert(
                        text[..close].trim_end_matches([' ', '\t']).len(),
                        (
                            end,
                            format!("\n{child_indent}text={{{quoted}}}\n{margin}/>"),
                        ),
                    );
                    continue;
                }
            } else if multiline {
                for attribute in &tag.attributes {
                    if let Some(range) = line_indent_before(text, attribute.span.start - start)
                        && text[range.clone()] != child_indent
                    {
                        breaks.insert(range.start, (range.end, child_indent.clone()));
                    }
                }
            }
            for span in &tag.child_indents {
                let range = span.start - start..span.end - start;
                if text[range.clone()] != child_indent {
                    breaks.insert(range.start, (range.end, child_indent.clone()));
                }
            }
            if multiline || wrap {
                if let Some(range) = line_indent_before(text, close) {
                    if text[range.clone()] != margin {
                        breaks.insert(range.start, (range.end, margin.clone()));
                    }
                } else {
                    breaks.insert(
                        text[..close].trim_end_matches([' ', '\t']).len(),
                        (close, format!("\n{margin}")),
                    );
                }
            }
            if tag.closing_indent_is_trivia
                && let Some(closing) = tag.closing
                && let Some(range) = line_indent_before(text, closing.start - start - 2)
                && text[range.clone()] != margin
            {
                breaks.insert(range.start, (range.end, margin));
            }
        }
        if breaks.is_empty() {
            self.literal(text);
            return;
        }
        let mut value = String::with_capacity(text.len());
        let mut cursor = 0;
        for (start, (end, indent)) in breaks {
            value.push_str(&text[cursor..start]);
            value.push_str(&indent);
            cursor = end;
        }
        value.push_str(&text[cursor..]);
        self.literal(&value);
    }

    pub fn source_line(&mut self) {
        if self.state.suspended == 0 {
            self.state.source_lines = (self.state.source_lines + 1).min(2);
        }
    }
    pub fn comment(&mut self, text: &str) {
        if self.state.suspended != 0 {
            return;
        }
        self.gap(true);
        self.append(text);
        self.state.column += text.chars().count();
        self.state.last = Some(Kind::Comment);
        self.state.force_line = true;
    }
    pub fn token(&mut self, text: &str) {
        if self.state.suspended != 0 {
            return;
        }
        let role = self.state.role.take();
        let kind = match (text, role) {
            (_, Some(Role::Binary)) => Kind::Binary,
            ("not", Some(Role::Unary)) => Kind::UnaryWord,
            (_, Some(Role::Unary)) => Kind::Unary,
            ("(", _) => Kind::Open(b'('),
            ("[", _) => Kind::Open(b'['),
            ("{", _) => Kind::Open(b'{'),
            ("<", _) => Kind::Open(b'<'),
            (")", _) => Kind::Close(b'('),
            ("]", _) => Kind::Close(b'['),
            ("}", _) => Kind::Close(b'{'),
            (">", _) => Kind::Close(b'<'),
            (",", _) => Kind::Comma,
            (":", _) => Kind::Colon,
            (".", _) => Kind::Dot,
            (
                "=" | "->" | "+" | "-" | "*" | "/" | "%" | "**" | "==" | "!=" | "<=" | ">=" | "|"
                | "&" | "and" | "or",
                _,
            ) => Kind::Binary,
            (";", _) => Kind::Semicolon,
            _ => Kind::Word,
        };
        self.emit(text, kind);
    }
    fn emit(&mut self, text: &str, kind: Kind) {
        let previous = self.state.last;
        if matches!(kind, Kind::Close(_)) {
            self.state.delimiters.pop();
        }
        if kind == Kind::Close(b'{') {
            if previous == Some(Kind::Open(b'{')) {
                self.state.force_line = false;
                self.state.source_lines = 0;
            } else {
                self.state.force_line = true;
            }
        }
        if crate::parser::Keyword::from_name(text) == Some(Keyword::Else)
            && previous == Some(Kind::Close(b'{'))
        {
            self.state.force_line = false;
            self.state.source_lines = 0;
        }
        let space = match kind {
            Kind::Close(_)
            | Kind::Comma
            | Kind::Colon
            | Kind::Semicolon
            | Kind::Dot
            | Kind::Open(b'<') => false,
            Kind::Open(b'(') => {
                matches!(
                    previous,
                    Some(Kind::Binary | Kind::Colon | Kind::Comma | Kind::UnaryWord)
                ) || self.keyword_space()
            }
            Kind::Open(b'[') => {
                matches!(
                    previous,
                    Some(Kind::Binary | Kind::Colon | Kind::Comma | Kind::UnaryWord)
                ) || self.keyword_space()
            }
            Kind::Open(b'{') => !matches!(previous, None | Some(Kind::Open(_) | Kind::Dot)),
            Kind::Binary => true,
            Kind::Unary => !matches!(
                previous,
                None | Some(
                    Kind::Open(_)
                        | Kind::Binary
                        | Kind::Unary
                        | Kind::Colon
                        | Kind::Comma
                        | Kind::Dot
                )
            ),
            _ => matches!(
                previous,
                Some(
                    Kind::Word
                        | Kind::Literal
                        | Kind::Close(_)
                        | Kind::Binary
                        | Kind::Colon
                        | Kind::Comma
                        | Kind::UnaryWord
                )
            ),
        };
        self.gap(space);
        self.append(text);
        self.state.column = if text.contains(['\n', '\r']) {
            text.rsplit(['\n', '\r'])
                .next()
                .unwrap_or("")
                .chars()
                .count()
        } else {
            self.state.column + text.chars().count()
        };
        self.state.last = Some(kind);
        self.state.keyword = if matches!(kind, Kind::Word | Kind::UnaryWord | Kind::Binary) {
            Keyword::from_name(text)
        } else {
            None
        };
        if let Kind::Open(delimiter) = kind {
            self.state.delimiters.push(delimiter);
        }
        if matches!(kind, Kind::Open(b'{') | Kind::Semicolon) {
            self.state.force_line = true;
        }
        if kind == Kind::Comma
            && (self.state.delimiters.last() == Some(&b'{')
                || self.state.column >= self.options.line_width
                    && self.state.delimiters.last() == Some(&b'['))
        {
            self.state.force_line = true;
        }
    }
    fn keyword_space(&self) -> bool {
        self.state.keyword.is_some_and(|keyword| {
            !matches!(
                keyword,
                Keyword::Reflect | Keyword::True | Keyword::False | Keyword::None
            )
        })
    }
    fn gap(&mut self, space: bool) {
        let lines = self
            .state
            .source_lines
            .max(usize::from(self.state.force_line));
        if !self.output.is_empty() && lines > 0 {
            self.append(&"\n".repeat(lines));
            self.state.column = 0;
        } else if !self.output.is_empty() && space && self.state.column > 0 {
            self.append(" ");
            self.state.column += 1;
        }
        if self.state.column == 0 {
            let depth = self.depth();
            self.append(&self.options.indentation(depth));
            self.state.column = depth * self.options.indent_width;
        }
        self.state.source_lines = 0;
        self.state.force_line = false;
    }
    fn depth(&self) -> usize {
        self.state
            .delimiters
            .iter()
            .filter(|delimiter| **delimiter != b'<')
            .count()
    }

    fn append(&mut self, text: &str) {
        if self.state.failed {
            return;
        }
        if self.output.len().saturating_add(text.len()) > MAX_FORMATTED_BYTES {
            self.state.failed = true;
            return;
        }
        self.output.push_str(text);
    }
    pub fn finish(self) -> Result<String, &'static str> {
        if self.state.failed {
            return Err(
                "formatted source exceeds the 16 MiB output budget; split this source into smaller modules",
            );
        }
        let mut output = self.output;
        if !output.is_empty() {
            output.push('\n');
        }
        Ok(output)
    }
}
