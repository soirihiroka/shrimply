//! Canonical source layout emitted by the existing parser, without a token stream.
use crate::parser::Keyword;
mod document;
mod indentation;
mod markup;
pub(crate) use document::Doc;
use ebi_core::Diagnostic;
pub use indentation::{NewlineEdit, newline_edit, tag_indent_edit};
pub(crate) use markup::{Body, Tag, simple_text};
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
        line_width: 80,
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
    Continuation,
}
#[derive(Clone, Copy)]
struct Delimiter {
    token: u8,
    group: Option<usize>,
    block: bool,
    interpolation: bool,
    padding: &'static str,
}

#[derive(Clone, Default)]
struct State {
    last: Option<Kind>,
    keyword: Option<Keyword>,
    delimiters: Vec<Delimiter>,
    source_lines: usize,
    force_line: bool,
    suspended: usize,
    role: Option<Role>,
    brace_padding: Option<&'static str>,
    continuation: bool,
}

#[derive(Clone)]
pub(crate) struct Checkpoint {
    length: usize,
    state: Box<State>,
}

pub(crate) struct ChainLink {
    start: usize,
    lines: usize,
    after_comment: bool,
}

pub(crate) struct Sink {
    docs: Vec<Doc>,
    state: State,
    options: FormatOptions,
}

impl Sink {
    pub fn new(options: FormatOptions) -> Self {
        Self {
            docs: Vec::new(),
            state: State::default(),
            options,
        }
    }

    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            length: self.docs.len(),
            state: Box::new(self.state.clone()),
        }
    }

    pub fn restore(&mut self, checkpoint: Checkpoint) {
        self.docs.truncate(checkpoint.length);
        self.state = *checkpoint.state;
    }

    pub fn options(&self) -> Option<FormatOptions> {
        (self.state.suspended == 0).then_some(self.options)
    }

    pub fn start_expression(&self) -> Option<usize> {
        self.options().map(|_| self.docs.len())
    }

    pub fn end_expression(&mut self, start: Option<usize>) {
        if let Some(start) = start {
            let leading = self.docs[start..]
                .iter()
                .take_while(|doc| doc.is_line())
                .count();
            self.group_from(start + leading);
        }
    }

    fn group_from(&mut self, start: usize) {
        if self.docs.len() > start + 1 {
            let parts = self.docs.split_off(start);
            self.docs.push(Doc::group(parts));
        }
    }

    pub fn chain_link(&mut self) -> Option<ChainLink> {
        self.options()?;
        Some(ChainLink {
            start: self.docs.len(),
            lines: std::mem::take(&mut self.state.source_lines),
            after_comment: std::mem::take(&mut self.state.force_line),
        })
    }

    pub fn end_chain(&mut self, links: &mut Vec<ChainLink>) {
        let links = std::mem::take(links);
        let Some(first) = links.first() else {
            return;
        };
        if links.len() == 1 && first.lines == 0 && !first.after_comment {
            return;
        }
        let depth = self.depth() + 1;
        let start = first.start;
        let end = self.docs.len();
        let mut tail = self.docs.split_off(start).into_iter();
        let mut parts = Vec::with_capacity(2 * links.len());
        for (index, link) in links.iter().enumerate() {
            let next = links.get(index + 1).map_or(end, |next| next.start);
            let flat = (!link.after_comment && link.lines < 2).then_some("");
            parts.push(Doc::line(flat, depth, link.lines.max(1)));
            parts.push(Doc::group(tail.by_ref().take(next - link.start).collect()).nest(1));
        }
        self.docs.push(Doc::chain(parts));
    }

    pub fn role(&mut self, role: Role) {
        if self.state.suspended == 0 {
            self.state.role = Some(role);
        }
    }

    pub fn collection(&mut self) {
        if self.state.suspended == 0 {
            self.state.brace_padding = Some(" ");
        }
    }

    pub fn interpolation(&mut self) {
        self.state.brace_padding = Some("");
    }

    pub fn pause(&mut self) {
        self.state.suspended += 1;
    }

    pub fn literal(&mut self, text: &str) {
        self.state.suspended -= 1;
        if self.state.suspended == 0 {
            self.markup(Doc::text(text));
        }
    }

    pub fn markup(&mut self, doc: Doc) {
        let space = self.space_before(Kind::Literal);
        self.gap(space, Kind::Literal);
        self.docs.push(doc.nest(self.depth()));
        self.state.last = Some(Kind::Literal);
        self.state.keyword = None;
    }

    pub fn source_line(&mut self) {
        if self.state.suspended == 0 {
            self.state.source_lines = (self.state.source_lines + 1).min(2);
        }
    }

    pub fn statement_boundary(&mut self) {
        if self.state.suspended == 0 {
            self.state.force_line = true;
        }
    }

    pub fn comment(&mut self, text: &str) {
        if self.state.suspended != 0 {
            return;
        }
        self.gap(true, Kind::Comment);
        self.docs.push(Doc::text(text));
        self.state.last = Some(Kind::Comment);
        self.state.force_line = true;
    }

    pub fn token(&mut self, text: &str) {
        if self.state.suspended != 0 {
            return;
        }
        let role = self.state.role.take();
        let kind = match (text, role) {
            (_, Some(Role::Binary | Role::Continuation)) => Kind::Binary,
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
        if (matches!(role, Some(Role::Continuation))
            || crate::parser::Keyword::from_name(text) == Some(Keyword::Else)
                && self.state.last == Some(Kind::Close(b'{')))
            && self.state.last != Some(Kind::Comment)
            && self.state.source_lines <= 1
        {
            self.state.source_lines = 0;
            self.state.force_line = false;
        }
        let opened = if let Kind::Close(token) = kind {
            self.state
                .delimiters
                .pop()
                .filter(|frame| frame.token == token)
        } else {
            None
        };
        let space = self.space_before(kind);
        self.gap_with_close(space, kind, opened);
        self.docs.push(Doc::text(text));
        if let Some(start) = opened.and_then(|frame| frame.group) {
            self.group_from(start);
        }
        if let Kind::Open(token) = kind {
            let padding = self.state.brace_padding.take();
            let block = token == b'{' && padding.is_none();
            let interpolation = token == b'{' && padding == Some("");
            self.state.delimiters.push(Delimiter {
                token,
                group: (token != b'<' && !block && !interpolation).then_some(self.docs.len()),
                block,
                interpolation,
                padding: padding.unwrap_or(""),
            });
        }
        self.state.last = Some(kind);
        self.state.keyword = Keyword::from_name(text);
        self.state.force_line = kind == Kind::Semicolon;
        self.state.continuation = matches!(role, Some(Role::Continuation));
    }

    fn space_before(&self, kind: Kind) -> bool {
        let previous = self.state.last;
        let follows_value = matches!(previous, Some(Kind::Word | Kind::Literal | Kind::Close(_)));
        let after_separator = matches!(
            previous,
            Some(Kind::Binary | Kind::Colon | Kind::Comma | Kind::UnaryWord)
        );
        match kind {
            Kind::Close(_)
            | Kind::Comma
            | Kind::Colon
            | Kind::Semicolon
            | Kind::Dot
            | Kind::Open(b'<') => false,
            Kind::Open(b'(' | b'[') => after_separator || self.keyword_space(),
            Kind::Open(b'{') => !matches!(previous, None | Some(Kind::Open(_) | Kind::Dot)),
            Kind::Binary => true,
            _ => follows_value || after_separator,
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

    fn gap(&mut self, space: bool, kind: Kind) {
        self.gap_with_close(space, kind, None);
    }

    fn gap_with_close(&mut self, space: bool, kind: Kind, closing: Option<Delimiter>) {
        let lines = std::mem::take(&mut self.state.source_lines);
        let force = std::mem::take(&mut self.state.force_line);
        let continuation = std::mem::take(&mut self.state.continuation);
        let depth = self.depth();
        let previous = self.state.last;
        let inside = self.state.delimiters.last().copied();
        let mut line = |flat, depth, count| self.docs.push(Doc::line(flat, depth, count));
        if closing.is_some_and(|frame| frame.interpolation) {
            if force {
                line(None, depth, 1);
            }
        } else if let Some(closing) = closing
            && (closing.block || closing.group.is_some())
        {
            if previous != Some(Kind::Open(closing.token)) {
                line(
                    (!closing.block && !force).then_some(closing.padding),
                    depth,
                    1,
                );
            }
        } else if force {
            line(None, depth, lines.max(1));
        } else if let Some(inside) = inside
            && previous == Some(Kind::Open(inside.token))
            && (inside.block || inside.group.is_some())
        {
            line(
                (!inside.block && (kind != Kind::Comment || lines == 0)).then_some(inside.padding),
                depth,
                1,
            );
        } else if lines > 1
            || lines > 0 && (kind == Kind::Comment || previous == Some(Kind::Comment))
        {
            line(None, depth, lines);
        } else if continuation && kind != Kind::Comment {
            line(Some(" "), depth + 1, 1);
        } else if previous == Some(Kind::Comma)
            && kind != Kind::Comment
            && let Some(frame) = inside
            && (frame.group.is_some() || frame.block)
        {
            line((!frame.block).then_some(" "), depth, 1);
        } else if lines > 0
            && !inside.is_some_and(|frame| frame.group.is_some() || frame.interpolation)
        {
            line(None, depth, lines);
        } else if space && previous.is_some() {
            self.docs.push(Doc::text(" "));
        }
    }

    fn depth(&self) -> usize {
        self.state
            .delimiters
            .iter()
            .filter(|frame| frame.token != b'<' && !frame.interpolation)
            .count()
    }

    pub fn fragment(mut self) -> Doc {
        if self.state.last == Some(Kind::Comment) {
            self.docs.push(Doc::line(None, 0, 1));
        }
        Doc::group(self.docs)
    }

    pub fn finish(self) -> Result<String, &'static str> {
        document::print(&self.docs, self.options)
    }
}
