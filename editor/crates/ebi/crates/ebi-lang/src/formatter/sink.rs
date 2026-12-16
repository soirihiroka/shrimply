//! Convert parser events into the shared layout document.
use super::{Doc, FormatOptions, document};
use crate::parser::Keyword;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Word,
    Literal,
    Open(u8),
    Close(u8),
    Comma,
    Colon,
    SliceColon,
    Semicolon,
    Dot,
    Binary,
    Conditional,
    Unary,
    UnaryWord,
    Comment,
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum Role {
    Unary,
    Binary,
    Continuation,
    SliceColon,
}
#[derive(Clone, Copy)]
struct Delimiter {
    token: u8,
    layout: DelimiterLayout,
}

#[derive(Clone, Copy)]
enum DelimiterLayout {
    Block,
    Group { start: usize, padding: &'static str },
    Interpolation,
    TypeArguments,
}

impl DelimiterLayout {
    fn has_body(self) -> bool {
        matches!(self, Self::Block | Self::Group { .. })
    }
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
        self.active().then_some(self.options)
    }
    fn active(&self) -> bool {
        self.state.suspended == 0
    }

    pub fn start_expression(&self) -> Option<(usize, bool)> {
        let nested = self.state.last == Some(Kind::Conditional) || self.state.continuation;
        self.active().then_some((self.docs.len(), nested))
    }

    pub fn end_expression(&mut self, start: Option<(usize, bool)>) {
        if let Some((start, nested)) = start {
            let leading = self.docs[start..]
                .iter()
                .take_while(|doc| doc.is_line())
                .count();
            self.group_from(start + leading, nested);
        }
    }

    fn group_from(&mut self, start: usize, nested: bool) {
        if self.docs.len() > start + 1 || nested && self.docs.len() > start {
            let parts = self.docs.split_off(start);
            self.docs.push(Doc::group(parts).nest(usize::from(nested)));
        }
    }

    pub fn chain_link(&mut self, continue_lookup: bool) -> Option<ChainLink> {
        self.options()?;
        let lines = std::mem::take(&mut self.state.source_lines);
        let after_comment = std::mem::take(&mut self.state.force_line);
        (!continue_lookup || lines > 1 || after_comment).then_some(ChainLink {
            start: self.docs.len(),
            lines,
            after_comment,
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
        self.docs.push(Doc::group(parts));
    }

    pub fn role(&mut self, role: Role) {
        if self.active() {
            self.state.role = Some(role);
        }
    }

    pub fn collection(&mut self) {
        if self.active() {
            self.state.brace_padding = Some(" ");
        }
    }

    pub fn trailing_comma(&mut self) {
        if self.active() && self.state.last != Some(Kind::Comment) {
            self.docs.push(Doc::if_break(Doc::text(""), Doc::text(",")));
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
        if self.active() {
            self.markup(Doc::text(text));
        }
    }

    pub fn markup(&mut self, doc: Doc) {
        let space = self.space_before(Kind::Literal);
        self.gap_with_close(space, Kind::Literal, None);
        self.docs.push(doc.nest(self.depth()));
        self.state.last = Some(Kind::Literal);
        self.state.keyword = None;
    }

    pub fn source_line(&mut self) {
        if self.active() {
            self.state.source_lines = (self.state.source_lines + 1).min(2);
        }
    }

    pub fn statement_boundary(&mut self) {
        if self.active() {
            self.state.force_line = true;
        }
    }

    pub fn comment(&mut self, text: &str) {
        if !self.active() {
            return;
        }
        self.gap_with_close(true, Kind::Comment, None);
        self.docs.push(Doc::text(text));
        self.state.last = Some(Kind::Comment);
        self.state.force_line = true;
    }

    pub fn token(&mut self, text: &str) {
        if !self.active() {
            return;
        }
        let role = self.state.role.take();
        let kind = match (text, role) {
            ("?" | ":", Some(Role::Continuation)) => Kind::Conditional,
            (_, Some(Role::Binary | Role::Continuation)) => Kind::Binary,
            ("not", Some(Role::Unary)) => Kind::UnaryWord,
            (_, Some(Role::Unary)) => Kind::Unary,
            (":", Some(Role::SliceColon)) => Kind::SliceColon,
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
        if opened.is_some_and(|frame| frame.layout.has_body())
            && self.state.last == Some(Kind::Comma)
        {
            self.docs.pop();
            self.trailing_comma();
        }
        let space = self.space_before(kind);
        self.gap_with_close(space, kind, opened);
        self.docs.push(Doc::text(text));
        if let Some(Delimiter {
            layout: DelimiterLayout::Group { start, .. },
            ..
        }) = opened
        {
            self.group_from(start, false);
        }
        if let Kind::Open(token) = kind {
            let padding = self.state.brace_padding.take();
            let layout = match (token, padding) {
                (b'<', _) => DelimiterLayout::TypeArguments,
                (b'{', None) => DelimiterLayout::Block,
                (b'{', Some("")) => DelimiterLayout::Interpolation,
                _ => DelimiterLayout::Group {
                    start: self.docs.len() - 1,
                    padding: padding.unwrap_or(""),
                },
            };
            self.state.delimiters.push(Delimiter { token, layout });
        }
        self.state.last = Some(kind);
        self.state.keyword = Keyword::from_name(text);
        self.state.force_line = kind == Kind::Semicolon;
        self.state.continuation = kind == Kind::Binary && matches!(role, Some(Role::Continuation));
    }

    fn space_before(&self, kind: Kind) -> bool {
        let previous = self.state.last;
        let follows_value = matches!(previous, Some(Kind::Word | Kind::Literal | Kind::Close(_)));
        let after_separator = matches!(
            previous,
            Some(Kind::Binary | Kind::Conditional | Kind::Colon | Kind::Comma | Kind::UnaryWord)
        );
        match kind {
            Kind::Close(_)
            | Kind::Comma
            | Kind::Colon
            | Kind::SliceColon
            | Kind::Semicolon
            | Kind::Dot
            | Kind::Open(b'<') => false,
            Kind::Open(b'(' | b'[') => after_separator || self.keyword_space(),
            Kind::Open(b'{') => !matches!(previous, None | Some(Kind::Open(_) | Kind::Dot)),
            Kind::Binary | Kind::Conditional => true,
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

    fn gap_with_close(&mut self, space: bool, kind: Kind, closing: Option<Delimiter>) {
        let lines = std::mem::take(&mut self.state.source_lines);
        let force = std::mem::take(&mut self.state.force_line);
        let continuation = std::mem::take(&mut self.state.continuation);
        let depth = self.depth();
        let previous = self.state.last;
        let lines = if previous == Some(Kind::Dot) && kind == Kind::Word
            || previous == Some(Kind::Conditional) && lines == 1 && kind != Kind::Comment
        {
            0
        } else {
            lines
        };
        let inside = self.state.delimiters.last().copied();
        let is_open = |frame: &Delimiter| previous == Some(Kind::Open(frame.token));
        let boundary = closing.or_else(|| inside.filter(is_open));
        let mut line = |flat, depth, count| self.docs.push(Doc::line(flat, depth, count));

        if closing.is_some_and(|frame| matches!(frame.layout, DelimiterLayout::Interpolation)) {
            if force {
                line(None, depth, 1);
            }
        } else if let Some(frame) = boundary.filter(|frame| frame.layout.has_body()) {
            if closing.is_none() || !is_open(&frame) {
                let preserve = lines > 0
                    && (kind == Kind::Comment || frame.token == b'{' && closing.is_none());
                let flat = match frame.layout {
                    DelimiterLayout::Group { padding, .. } if !force && !preserve => Some(padding),
                    _ => None,
                };
                line(flat, depth, 1);
            }
        } else if force || lines > 1 || lines > 0 && kind == Kind::Comment {
            line(None, depth, lines.max(1));
        } else if kind == Kind::Conditional || continuation && kind != Kind::Comment {
            line(Some(" "), depth + 1, 1);
        } else if previous == Some(Kind::Comma)
            && kind != Kind::Comment
            && let Some(frame) = inside.filter(|frame| frame.layout.has_body())
        {
            line(
                matches!(frame.layout, DelimiterLayout::Group { .. }).then_some(" "),
                depth,
                1,
            );
        } else if lines > 0
            && !inside.is_some_and(|frame| {
                matches!(
                    frame.layout,
                    DelimiterLayout::Group { .. } | DelimiterLayout::Interpolation
                )
            })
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
            .filter(|frame| frame.layout.has_body())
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
