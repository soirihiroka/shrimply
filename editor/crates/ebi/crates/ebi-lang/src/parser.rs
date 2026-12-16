use crate::ast::*;
use ebi_core::{Diagnostic, GenericParameter, Span};
use std::ops::RangeInclusive;
mod markup;

const REFINEMENT_OPS: [&str; 5] = ["<=", ">=", "==", "<", ">"];

macro_rules! keywords {
    ($($variant:ident => $text:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Keyword { $($variant),* }
        impl Keyword {
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];
            pub fn text(self) -> &'static str { match self { $(Self::$variant => $text),* } }
            pub fn from_name(name: &str) -> Option<Self> { match name { $($text => Some(Self::$variant)),*, _ => None } }
        }
    };
}
keywords! { Export=>"export",Let=>"let",Mut=>"mut",Sig=>"sig",Reflect=>"reflect",Ref=>"ref",Fn=>"fn",Type=>"type",Enum=>"enum",Import=>"import",As=>"as",If=>"if",Else=>"else",For=>"for",In=>"in",Return=>"return",Match=>"match",Case=>"case",And=>"and",Or=>"or",Not=>"not",Repeat=>"repeat",True=>"true",False=>"false",None=>"None" }

fn parse_module<'a>(
    source: &'a str,
    text: &'a str,
    max_steps: usize,
    formatting: Option<crate::formatter::Sink>,
) -> Result<(Vec<Statement>, Parser<'a>), Diagnostic> {
    let mut parser = Parser::new(source, text, max_steps, false);
    parser.formatting = formatting;
    parser.trivia();
    let statements = parser.statements(false)?;
    parser.check_failure()?;
    Ok((statements, parser))
}

/// Parse source directly into the AST. No token list or intermediate syntax tree.
pub fn parse(source: &str, text: &str, max_steps: usize) -> Result<Module, Diagnostic> {
    let (statements, parser) = parse_module(source, text, max_steps, None)?;
    Ok(Module {
        statements,
        comments: parser.meta.comments,
    })
}

/// The ordinary grammar emits layout directly only when source formatting is requested.
const REFLECTION_REMOVED: &str = "reflection declarations have been removed; write let name = reflect(default_value, label=\"Display Name\") instead";

pub(crate) fn format(
    source: &str,
    text: &str,
    options: crate::formatter::FormatOptions,
    max_steps: usize,
) -> Result<String, Diagnostic> {
    let (_, mut parser) = parse_module(
        source,
        text,
        max_steps,
        Some(crate::formatter::Sink::new(options)),
    )?;
    parser
        .formatting
        .take()
        .expect("active source formatter")
        .finish()
        .map_err(|message| Diagnostic::new("F002", message, source, Span::default()))
}

/// A complete call prefix retained by the canonical parser during an edit.
#[derive(Clone, Debug)]
pub struct PendingCall {
    pub callee: Expr,
    pub span: Span,
    pub arguments: Vec<(Option<String>, Expr)>,
    pub argument: usize,
    pub argument_name: Option<String>,
    pub argument_span: Option<Span>,
}

/// Opening-tag source metadata retained by the ordinary grammar for editor tools.
#[derive(Clone, Debug)]
pub struct MarkupOpening {
    pub name: String,
    pub name_span: Span,
    pub parent: Option<usize>,
    pub span: Span,
    pub element_span: Span,
    pub opening_end: Option<usize>,
    pub closing: Option<Span>,
    pub text_body: Option<std::sync::Arc<str>>,
    pub self_closing: bool,
    pub attributes: Vec<MarkupAttribute>,
}
#[derive(Clone, Debug)]
pub struct MarkupAttribute {
    pub name: String,
    pub span: Span,
    pub value: Option<Span>,
    pub utility: bool,
}

/// Exact type-use locations emitted by the grammar only for editor analysis.
#[derive(Clone, Debug)]
pub struct TypeReference {
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct MemberReference {
    pub qualifier: String,
    pub name: String,
    pub start: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeclarationKind {
    TypeParameter,
    EnumVariant(std::sync::Arc<str>),
}

/// Declarations without a standalone AST node, emitted only for editor analysis.
#[derive(Clone, Debug)]
pub struct Declaration {
    pub name: String,
    pub span: Span,
    pub scope: Span,
    pub kind: DeclarationKind,
}

/// Completed declarations and the unfinished call context, without executing or
/// fabricating values. Editors can keep useful help while a call is incomplete.
#[derive(Clone, Debug)]
pub struct Recovery {
    pub module: Module,
    pub diagnostic: Option<Diagnostic>,
    pub pending_calls: Vec<PendingCall>,
    /// A receiver kept when typing after a dot would otherwise lose its expression.
    pub(crate) pending_member: Option<(RangeInclusive<usize>, Expr)>,
    /// Start offsets of unparenthesized name expressions in positional argument slots.
    pub bare_call_arguments: Vec<usize>,
    pub markup: Vec<MarkupOpening>,
    pub type_references: Vec<TypeReference>,
    pub member_references: Vec<MemberReference>,
    pub declarations: Vec<Declaration>,
    pub prefix_end: usize,
}

pub fn parse_recovering(source: &str, text: &str, max_steps: usize) -> Recovery {
    parse_recovering_highlighted(source, text, max_steps, false).0
}
/// Optional source classifications are emitted by the same parser operations.
/// They are editor metadata, never a second token stream used for parsing.
pub fn parse_highlighted(
    source: &str,
    text: &str,
    max_steps: usize,
) -> (Recovery, Vec<ebi_core::code::Highlight>) {
    parse_recovering_highlighted(source, text, max_steps, true)
}

/// Token colors for displayed signatures, including optional parameters in native signatures.
pub fn signature_highlights(text: &str) -> Vec<ebi_core::code::Highlight> {
    let mut parser = Parser::new(
        "signature",
        text,
        crate::Limits::default().max_parse_steps,
        false,
    );
    parser.meta.highlights = Some(Vec::new());
    let mut after_fn = false;
    while !parser.eof() && parser.failure.is_none() {
        parser.trivia();
        let start = parser.offset;
        let Some(character) = parser.rest().chars().next() else {
            break;
        };
        if parser.quoted() {
            let _ = parser.string_expression();
        } else if parser.name_start() {
            let name = parser.name().expect("signature identifier");
            if after_fn {
                parser.highlight(start, start + name.len(), "function");
            } else if character.is_ascii_uppercase() {
                parser.highlight(start, start + name.len(), "type");
            }
            after_fn = name == "fn";
            continue;
        } else if character.is_ascii_digit() {
            let _ = parser.atom();
        }
        after_fn = false;
        if parser.offset == start {
            let end = start + character.len_utf8();
            if "?|&=+-*".contains(character) {
                parser.highlight(start, end, "operator");
            }
            parser.advance(character.len_utf8());
        }
    }
    ebi_core::code::normalize_highlights(&parser.meta.highlights.unwrap_or_default(), text)
}
fn parse_recovering_highlighted(
    source: &str,
    text: &str,
    max_steps: usize,
    highlighted: bool,
) -> (Recovery, Vec<ebi_core::code::Highlight>) {
    let mut parser = Parser::new(source, text, max_steps, true);
    if highlighted {
        parser.meta.enable_highlights();
    }
    parser.trivia();
    let result = parser.statements(false);
    let (mut module, error) = match result {
        Ok(statements) => (
            Module {
                statements,
                comments: vec![],
            },
            None,
        ),
        Err(error) => (
            parser.recovered.take().unwrap_or(Module {
                statements: vec![],
                comments: vec![],
            }),
            Some(error),
        ),
    };
    let mut pending_calls = parser.pending_calls.take().unwrap_or_default();
    for call in &mut pending_calls {
        call.span.end = parser.offset;
        if let Some(span) = &mut call.argument_span {
            span.end = parser.offset;
        }
    }
    let mut markup = parser.meta.markup.take().unwrap_or_default();
    for opening in &mut markup {
        if opening.element_span.end == usize::MAX {
            opening.element_span.end = text.len();
        }
        if opening.span.end == usize::MAX {
            opening.span.end = parser.offset;
        }
        for attribute in &mut opening.attributes {
            if let Some(value) = &mut attribute.value
                && value.end == usize::MAX
            {
                value.end = parser.offset;
            }
        }
    }
    let prefix_end = module
        .statements
        .last()
        .map_or(0, |statement| statement.span.end);
    module.comments = parser.meta.comments;
    let highlights = parser.meta.highlights.take().unwrap_or_default();
    (
        Recovery {
            module,
            diagnostic: parser
                .failure
                .or_else(|| error.into_iter().min_by_key(|error| error.span.start)),
            pending_calls,
            pending_member: parser.pending_member,
            bare_call_arguments: parser.meta.bare_call_arguments.take().unwrap_or_default(),
            markup,
            type_references: parser.meta.type_references.take().unwrap_or_default(),
            member_references: parser.meta.member_references.take().unwrap_or_default(),
            declarations: parser.meta.declarations.take().unwrap_or_default(),
            prefix_end,
        },
        highlights,
    )
}

macro_rules! editor_metadata {
    ($($field:ident : $ty:ty),* $(,)?) => {
        #[derive(Default)]
        struct EditorMetadata {
            comments: Vec<Span>,
            $($field: Option<Vec<$ty>>,)*
        }
        #[derive(Clone, Copy)]
        struct EditorCheckpoint {
            comments: usize,
            $($field: usize,)*
        }
        impl EditorMetadata {
            fn checkpoint(&self) -> EditorCheckpoint {
                EditorCheckpoint {
                    comments: self.comments.len(),
                    $($field: self.$field.as_ref().map_or(0, Vec::len),)*
                }
            }
            fn restore(&mut self, cp: EditorCheckpoint) {
                self.comments.truncate(cp.comments);
                $(if let Some(v) = &mut self.$field {
                    v.truncate(cp.$field);
                })*
            }
        }
    };
}
editor_metadata! {
    highlights: ebi_core::code::Highlight,
    markup: MarkupOpening,
    type_references: TypeReference,
    member_references: MemberReference,
    declarations: Declaration,
    bare_call_arguments: usize,
}
impl EditorMetadata {
    fn new(recovery: bool) -> Self {
        Self {
            bare_call_arguments: recovery.then(Vec::new),
            markup: recovery.then(Vec::new),
            ..Default::default()
        }
    }
    fn enable_highlights(&mut self) {
        self.highlights = Some(Vec::new());
        self.type_references = Some(Vec::new());
        self.member_references = Some(Vec::new());
        self.declarations = Some(Vec::new());
    }
}

#[derive(Clone)]
struct Mark {
    offset: usize,
    line: usize,
    column: usize,
    delimiters: Vec<u8>,
    formatting: Option<crate::formatter::Checkpoint>,
    meta: EditorCheckpoint,
}
struct Parser<'a> {
    source: &'a str,
    text: &'a str,
    offset: usize,
    line: usize,
    column: usize,
    depth: usize,
    delimiters: Vec<u8>,
    remaining: usize,
    failure: Option<Diagnostic>,
    recovered: Option<Module>,
    pending_calls: Option<Vec<PendingCall>>,
    pending_member: Option<(RangeInclusive<usize>, Expr)>,
    markup_stack: Vec<usize>,
    formatting: Option<crate::formatter::Sink>,
    meta: EditorMetadata,
}
impl<'a> Parser<'a> {
    fn new(source: &'a str, text: &'a str, max_steps: usize, recovery: bool) -> Self {
        Self {
            source,
            text,
            offset: 0,
            line: 1,
            column: 1,
            depth: 0,
            delimiters: vec![],
            remaining: max_steps,
            failure: None,
            recovered: None,
            pending_calls: recovery.then(Vec::new),
            pending_member: None,
            markup_stack: Vec::new(),
            formatting: None,
            meta: EditorMetadata::new(recovery),
        }
    }
}
pub(crate) fn skip_trivia(mut rest: &str) -> &str {
    loop {
        rest = rest.trim_start();
        if !rest.starts_with('#') {
            return rest;
        }
        rest = rest.find(['\n', '\r']).map_or("", |end| &rest[end..]);
    }
}

impl Parser<'_> {
    fn span(&self) -> Span {
        Span {
            start: self.offset,
            end: self.offset + self.rest().chars().next().map_or(0, char::len_utf8),
            line: self.line,
            column: self.column,
        }
    }
    fn span_to(&self, span: Span, end: usize) -> Span {
        Span { end, ..span }
    }
    fn span_now(&self, span: Span) -> Span {
        Span {
            end: self.offset,
            ..span
        }
    }
    fn spanned_expr(&self, kind: ExprKind, span: Span) -> Expr {
        Expr::new(kind, self.span_now(span))
    }
    fn fmt(&mut self, f: impl FnOnce(&mut crate::formatter::Sink)) {
        if let Some(sink) = &mut self.formatting {
            f(sink);
        }
    }
    fn fmt_role(&mut self, role: crate::formatter::Role) {
        self.fmt(|sink| sink.role(role));
    }
    fn check_failure(&self) -> Result<(), Diagnostic> {
        if self.failure.is_some() {
            return Err(self.error("parser work limit exceeded"));
        }
        Ok(())
    }
    fn consume_punct(&mut self, len: usize) {
        self.highlight(self.offset, self.offset + len, "punctuation");
        self.advance(len);
    }
    fn push_decl(&mut self, name: String, span: Span, scope: Span, kind: DeclarationKind) {
        if let Some(declarations) = &mut self.meta.declarations {
            declarations.push(Declaration {
                name,
                span,
                scope,
                kind,
            });
        }
    }
    fn eol_len(text: &str) -> usize {
        if text.starts_with("\r\n") { 2 } else { 1 }
    }
    fn rest(&self) -> &str {
        &self.text[self.offset..]
    }
    fn mark(&self) -> Mark {
        Mark {
            offset: self.offset,
            line: self.line,
            column: self.column,
            delimiters: self.delimiters.clone(),
            meta: self.meta.checkpoint(),
            formatting: self
                .formatting
                .as_ref()
                .map(crate::formatter::Sink::checkpoint),
        }
    }
    fn restore(&mut self, mark: Mark) {
        self.offset = mark.offset;
        self.line = mark.line;
        self.column = mark.column;
        self.delimiters = mark.delimiters;
        self.meta.restore(mark.meta);
        if let Some(checkpoint) = mark.formatting
            && let Some(sink) = &mut self.formatting
        {
            sink.restore(checkpoint);
        }
    }
    fn error_at(&self, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic::new("S002", message, self.source, span)
    }
    fn error(&self, message: impl Into<String>) -> Diagnostic {
        self.failure
            .clone()
            .unwrap_or_else(|| self.error_at(message, self.span()))
    }
    fn highlight(&mut self, start: usize, end: usize, kind: &str) {
        if let Some(highlights) = &mut self.meta.highlights
            && start < end
        {
            highlights.push(ebi_core::code::Highlight {
                start,
                end,
                kind: kind.into(),
            });
        }
    }
    fn advance(&mut self, bytes: usize) {
        let mut chars = self.text[self.offset..self.offset + bytes]
            .chars()
            .peekable();
        while let Some(ch) = chars.next() {
            if ch == '\r' {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                self.line += 1;
                self.column = 1;
            } else if ch == '\n' {
                self.line += 1;
                self.column = 1;
            } else {
                self.column += 1;
            }
        }
        self.offset += bytes;
    }
    fn charge(&mut self) {
        if self.remaining == 0 {
            if self.failure.is_none() {
                self.failure = Some(self.error("parser work limit exceeded"));
            }
        } else {
            self.remaining -= 1;
        }
    }
    fn trivia(&mut self) {
        loop {
            let horizontal = self
                .rest()
                .bytes()
                .take_while(|c| matches!(c, b' ' | b'\t'))
                .count();
            self.advance(horizontal);
            if self.rest().starts_with('#') {
                let count = self
                    .rest()
                    .bytes()
                    .take_while(|c| !matches!(c, b'\n' | b'\r'))
                    .count();
                self.meta.comments.push(Span {
                    end: self.offset + count,
                    ..self.span()
                });
                self.highlight(self.offset, self.offset + count, "comment");
                let comment = &self.text[self.offset..self.offset + count];
                self.fmt(|sink| sink.comment(comment));
                self.advance(count);
                continue;
            }
            if self.line_break() && matches!(self.delimiters.last(), Some(b'(' | b'[')) {
                self.consume_line();
                continue;
            }
            break;
        }
    }
    fn line_break(&self) -> bool {
        self.rest().starts_with(['\r', '\n'])
    }
    fn eof(&self) -> bool {
        self.offset == self.text.len()
    }
    fn consume_line(&mut self) {
        self.fmt(crate::formatter::Sink::source_line);
        self.advance(Self::eol_len(self.rest()));
    }
    fn skip_lines(&mut self) {
        while self.line_break() {
            self.consume_line();
            self.trivia();
        }
    }
    fn is_kw(&self, kw: Keyword) -> bool {
        self.is(kw.text())
    }
    fn eat_kw(&mut self, kw: Keyword) -> bool {
        self.eat(kw.text())
    }
    fn expect_kw(&mut self, kw: Keyword) -> Result<(), Diagnostic> {
        self.expect(kw.text())
    }
    fn is(&self, text: &str) -> bool {
        if !self.rest().starts_with(text) {
            return false;
        }
        if text.as_bytes()[0].is_ascii_alphabetic() || text.starts_with('_') {
            return !self
                .rest()
                .as_bytes()
                .get(text.len())
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
        }
        !matches!(
            (text, self.rest().as_bytes().get(text.len())),
            ("<" | ">" | "=" | "!", Some(b'='))
                | ("*", Some(b'*'))
                | (".", Some(b'.'))
                | ("-", Some(b'>'))
        )
    }
    fn eat(&mut self, text: &str) -> bool {
        if !self.eat_token(text) {
            return false;
        }
        self.trivia();
        true
    }
    fn eat_token(&mut self, text: &str) -> bool {
        if !self.is(text) {
            return false;
        }
        self.charge();
        if self.failure.is_some() {
            return false;
        }
        if text.len() == 1 {
            let c = text.as_bytes()[0];
            if matches!(c, b'(' | b'[' | b'{') {
                self.delimiters.push(c);
                if self.delimiters.len() > 128 && self.failure.is_none() {
                    self.failure = Some(self.error("delimiter nesting limit exceeded"));
                }
            } else if matches!(c, b')' | b']' | b'}') {
                self.delimiters.pop();
            }
        }
        self.fmt(|sink| sink.token(text));
        let kind = if Keyword::from_name(text).is_some() {
            "keyword"
        } else if text
            .chars()
            .any(|character| "=+-*/%!&|?".contains(character))
        {
            "operator"
        } else {
            "punctuation"
        };
        self.highlight(self.offset, self.offset + text.len(), kind);
        self.advance(text.len());
        true
    }
    fn expect(&mut self, text: &str) -> Result<(), Diagnostic> {
        self.skip_lines();
        if text == ">" && self.rest().starts_with('>') {
            self.charge();
            self.fmt(|sink| sink.token(">"));
            self.consume_punct(1);
            self.trivia();
            return self.check_failure();
        }
        if self.eat(text) {
            Ok(())
        } else {
            Err(self.error(format!("expected '{text}'")))
        }
    }
    fn name_start(&self) -> bool {
        self.rest()
            .as_bytes()
            .first()
            .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
    }
    fn eat_collection(&mut self) -> bool {
        if self.is("{") {
            self.fmt(crate::formatter::Sink::collection);
        }
        self.eat("{")
    }
    fn quoted(&self) -> bool {
        self.rest().starts_with(['\'', '"'])
            || self
                .rest()
                .strip_prefix('r')
                .is_some_and(|rest| rest.starts_with(['\'', '"']))
    }
    fn name(&mut self) -> Result<String, Diagnostic> {
        if !self.name_start() {
            return Err(self.error("expected a name"));
        }
        let count = self
            .rest()
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == b'_')
            .count();
        let name = self.rest()[..count].to_owned();
        if self.meta.highlights.is_some() {
            let kind = if Keyword::from_name(&name).is_some() {
                "keyword"
            } else if crate::prelude::types().contains_key(name.as_str()) {
                "type"
            } else if crate::prelude::builtin(&name).is_some() {
                "function"
            } else {
                "variable"
            };
            self.highlight(self.offset, self.offset + count, kind);
        }
        self.fmt(|sink| sink.token(&name));
        self.charge();
        self.advance(count);
        self.trivia();
        Ok(name)
    }
    fn with_depth<T>(
        &mut self,
        limit: usize,
        message: &str,
        f: impl FnOnce(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<T, Diagnostic> {
        if self.depth >= limit {
            return Err(self.error(message));
        }
        self.depth += 1;
        let result = f(self);
        self.depth -= 1;
        result
    }
    fn digit_start(&self) -> bool {
        self.rest()
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_digit)
    }
    fn eat_binding_kind(&mut self, allow_let: bool) -> Option<BindingKind> {
        if allow_let && self.eat_kw(Keyword::Let) {
            Some(BindingKind::Let)
        } else if self.eat_kw(Keyword::Mut) {
            Some(BindingKind::Mut)
        } else if self.eat_kw(Keyword::Sig) {
            Some(BindingKind::Sig)
        } else {
            None
        }
    }
    fn literal_string(&mut self, message: &str) -> Result<String, Diagnostic> {
        let expression = self.string_expression()?;
        match expression.kind {
            ExprKind::String(value) => Ok(value),
            _ => Err(self.error_at(message, expression.span)),
        }
    }
    fn string_expression(&mut self) -> Result<Expr, Diagnostic> {
        if !self.quoted() {
            return Err(self.error("expected a quoted string"));
        }
        self.charge();
        let mut span = self.span();
        self.fmt(crate::formatter::Sink::pause);
        let raw = self.rest().starts_with('r');
        if raw {
            self.advance(1);
        }
        let quote = if self.rest().starts_with("\"\"\"") {
            "\"\"\""
        } else if self.rest().starts_with("'''") {
            "'''"
        } else if self.rest().starts_with('"') {
            "\""
        } else {
            "'"
        };
        self.advance(quote.len());
        let mut expression = self
            .string_template(Some(quote), raw, span)
            .inspect_err(|_| {
                self.highlight(span.start, self.offset, "string");
            })?;
        if self.eof() {
            self.highlight(span.start, self.offset, "string");
            return Err(self.error_at(
                format!("unterminated string; expected closing {quote}"),
                span,
            ));
        }
        self.advance(quote.len());
        span.end = self.offset;
        expression.span = span;
        self.highlight(span.start, span.end, "string");
        let literal = &self.text[span.start..span.end];
        self.fmt(|sink| sink.literal(literal));
        self.trivia();
        Ok(expression)
    }
    /// Quoted strings and nested format specifications share one expression
    /// parser and escape implementation. None terminates at an interpolation's }.
    fn string_template(
        &mut self,
        quote: Option<&str>,
        raw: bool,
        span: Span,
    ) -> Result<Expr, Diagnostic> {
        self.with_depth(96, "string interpolation nesting limit exceeded", |p| {
            let mut value = String::new();
            let mut parts = Vec::new();
            let mut literal_span = p.span();
            while !p.eof()
                && !quote.map_or_else(
                    || p.rest().starts_with('}'),
                    |quote| p.rest().starts_with(quote),
                )
            {
                p.charge();
                p.check_failure()?;
                if p.line_break() {
                    if quote.is_none_or(|quote| quote.len() == 1) {
                        return Err(p.error_at(
                            "newline in string literal; use triple quotes (\"\"\"…\"\"\") for multiline text or \\n for a line break",
                            span,
                        ));
                    }
                    let count = Self::eol_len(p.rest());
                    value.push_str(&p.rest()[..count]);
                    p.advance(count);
                    continue;
                }
                let character_span = p.span();
                let ch = p.rest().chars().next().expect("nonempty source");
                p.advance(ch.len_utf8());
                if !raw && matches!(ch, '{' | '}') {
                    if p.rest().starts_with(ch) {
                        p.advance(1);
                        value.push(ch);
                        continue;
                    }
                    if ch == '}' {
                        return Err(p.error("unmatched '}' in formatted string; use '}}' for a literal brace, or prefix the string with r"));
                    }
                    if !value.is_empty() {
                        parts.push(ebi_core::TemplatePart::Text(std::mem::take(&mut value).into()));
                    }
                    parts.push(p.string_interpolation(character_span)?);
                    literal_span = p.span();
                } else if ch == '\\' {
                    let Some(escape) = p.rest().chars().next() else {
                        return Err(p.error("unterminated string escape"));
                    };
                    p.advance(escape.len_utf8());
                    value.push(match escape {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        '\\' => '\\',
                        '\'' => '\'',
                        '"' => '"',
                        _ => return Err(p.error("unsupported string escape")),
                    });
                } else {
                    value.push(ch);
                }
            }
            literal_span.end = p.offset;
            if parts.is_empty() {
                return Ok(Expr::string(value, literal_span));
            }
            if !value.is_empty() {
                parts.push(ebi_core::TemplatePart::Text(value.into()));
            }
            Ok(p.spanned_expr(ExprKind::Template(parts), span))
        })
    }
    fn string_interpolation(
        &mut self,
        _span: Span,
    ) -> Result<ebi_core::TemplatePart<Expr>, Diagnostic> {
        // Synthetic parentheses permit multiline expression trivia. Closing an
        // interpolation must not consume trivia: following spaces are text.
        self.delimiters.push(b'(');
        self.trivia();
        if self.rest().starts_with('}') {
            return Err(self.error("empty string interpolation; put an expression between '{' and '}', or use '{{}}' for literal braces"));
        }
        let expression = self.expr(0)?;
        let mut conversion = None;
        if self.rest().starts_with('!') {
            self.advance(1);
            let Some(label @ ('s' | 'r' | 'a')) = self.rest().chars().next() else {
                return Err(self
                    .error("unknown string conversion; supported conversions are !s, !r and !a"));
            };
            self.advance(1);
            self.trivia();
            conversion = Some(label);
        }
        let format = if self.rest().starts_with(':') {
            self.advance(1);
            Some(self.string_template(None, false, self.span())?)
        } else {
            None
        };
        if !self.rest().starts_with('}') {
            return Err(self.error("expected '}' to close string interpolation; use '{{' for a literal opening brace, or prefix the string with r"));
        }
        self.advance(1);
        self.delimiters.pop();
        Ok(ebi_core::TemplatePart::Hole {
            value: expression,
            format,
            conversion,
        })
    }
    fn end_statement(&mut self) -> Result<(), Diagnostic> {
        if self.eat(";") || self.is("}") || self.eof() {
            return Ok(());
        }
        if self.line_break() {
            self.consume_line();
            self.trivia();
            Ok(())
        } else {
            Err(self.error("expected end of statement (assignment is not allowed)"))
        }
    }
    fn statements(&mut self, block: bool) -> Result<Vec<Statement>, Diagnostic> {
        let mut out = vec![];
        loop {
            while self.line_break() || self.is(";") {
                if self.eat(";") {
                    continue;
                }
                self.consume_line();
                self.trivia();
            }
            if self.eof() {
                if block {
                    return Err(self.error("unclosed block; expected closing brace"));
                }
                break;
            }
            if self.is("}") {
                if block {
                    self.expect("}")?;
                    break;
                }
                return Err(self.error("unexpected closing block"));
            }
            match self.statement(block) {
                Ok(statement) => {
                    out.push(statement);
                    self.fmt(crate::formatter::Sink::statement_boundary);
                }
                Err(error) => {
                    if !block {
                        self.recovered = Some(Module {
                            statements: out,
                            comments: vec![],
                        });
                    }
                    return Err(error);
                }
            }
        }
        if block && out.is_empty() {
            return Err(self.error("empty blocks are forbidden"));
        }
        Ok(out)
    }
    fn block(&mut self) -> Result<Vec<Statement>, Diagnostic> {
        self.expect("{")?;
        self.with_depth(64, "block nesting limit exceeded", |p| p.statements(true))
    }
    fn delimited<T>(
        &mut self,
        close: &str,
        multiline: bool,
        item: impl FnMut(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<Vec<T>, Diagnostic> {
        let mut items = Vec::new();
        self.delimited_into(&mut items, close, multiline, item)?;
        Ok(items)
    }
    fn delimited_into<T>(
        &mut self,
        items: &mut Vec<T>,
        close: &str,
        multiline: bool,
        mut item: impl FnMut(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<(), Diagnostic> {
        while !self.eat(close) {
            if multiline {
                self.skip_lines();
                if self.eat(close) {
                    break;
                }
            }
            items.push(item(self)?);
            if !self.eat(",") {
                self.fmt(crate::formatter::Sink::trailing_comma);
                if multiline {
                    self.skip_lines();
                }
                self.expect(close)?;
                break;
            }
        }
        Ok(())
    }
    fn delimited_angles<T>(
        &mut self,
        trailing: bool,
        mut item: impl FnMut(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<(Vec<T>, usize), Diagnostic> {
        let mut items = Vec::new();
        loop {
            items.push(item(self)?);
            if !self.eat(",") {
                break;
            }
            if trailing {
                self.skip_lines();
                if self.rest().starts_with('>') {
                    break;
                }
            }
        }
        let end = self.offset + 1;
        self.expect(">")?;
        Ok((items, end))
    }
    fn generics(&mut self, scope: Span) -> Result<Vec<GenericParameter<TypeExpr>>, Diagnostic> {
        if !self.eat("<") {
            return Ok(vec![]);
        }
        let full_scope = self.span_to(scope, self.text.len());
        Ok(self
            .delimited_angles(false, |p| {
                let (name, location) = p.declared_name()?;
                p.push_decl(
                    name.clone(),
                    location,
                    full_scope,
                    DeclarationKind::TypeParameter,
                );
                let constraint = p.eat(":").then(|| p.ty()).transpose()?;
                let default = p.eat("=").then(|| p.ty()).transpose()?;
                Ok(GenericParameter {
                    name,
                    constraint,
                    default,
                })
            })?
            .0)
    }
    fn arguments(
        &mut self,
        callee: Option<&Expr>,
    ) -> Result<Vec<(Option<String>, Expr)>, Diagnostic> {
        let frame = if let (Some(callee), Some(calls)) = (callee, &mut self.pending_calls) {
            calls.push(PendingCall {
                callee: callee.clone(),
                span: callee.span,
                arguments: Vec::new(),
                argument: 0,
                argument_name: None,
                argument_span: None,
            });
            Some(calls.len() - 1)
        } else {
            None
        };
        let mut args = vec![];
        if let Err(error) = self.argument_list(frame, &mut args) {
            if let (Some(frame), Some(calls)) = (frame, &mut self.pending_calls) {
                calls[frame].arguments = args;
            }
            return Err(error);
        }
        if let (Some(_), Some(calls)) = (frame, &mut self.pending_calls) {
            calls.pop();
        }
        Ok(args)
    }

    fn set_pending_argument(
        &mut self,
        frame: Option<usize>,
        index: Option<usize>,
        name: Option<String>,
    ) {
        let span = self.span();
        if let (Some(frame), Some(calls)) = (frame, &mut self.pending_calls) {
            if let Some(index) = index {
                calls[frame].argument = index;
            }
            calls[frame].argument_name = name;
            calls[frame].argument_span = Some(Span {
                end: span.start,
                ..span
            });
        }
    }

    fn argument_list(
        &mut self,
        frame: Option<usize>,
        args: &mut Vec<(Option<String>, Expr)>,
    ) -> Result<(), Diagnostic> {
        let mut index = 0;
        self.delimited_into(args, ")", false, |p| {
            let argument_span = p.span();
            p.set_pending_argument(frame, Some(index), None);
            let candidate = p.expr(0)?;
            if p.is(":") {
                return Err(p.error("named arguments use '='; write name=value. ':' is reserved for type annotations and dictionary entries"));
            }
            let pair = if p.eat("=") {
                let ExprKind::Name(name) = candidate.kind else {
                    return Err(p.error("named argument label must be a name"));
                };
                p.highlight(
                    candidate.span.start,
                    candidate.span.start + name.len(),
                    "property.argument",
                );
                p.set_pending_argument(frame, None, Some(name.clone()));
                (Some(name), p.expr(0)?)
            } else {
                if frame.is_some()
                    && candidate.span.start == argument_span.start
                    && matches!(candidate.kind, ExprKind::Name(_))
                    && let Some(arguments) = &mut p.meta.bare_call_arguments
                {
                    arguments.push(argument_span.start);
                }
                (None, candidate)
            };
            index += 1;
            Ok(pair)
        })
    }
    fn reflected_value(
        &self,
        args: Vec<(Option<String>, Expr)>,
        span: Span,
    ) -> Result<Expr, Diagnostic> {
        let mut args = args.into_iter();
        let Some((None, value)) = args.next() else {
            return Err(self.error_at(
                "reflect requires a positional default value, for example reflect(Color(), label=\"Display Color\"); its type is inferred from that value or the surrounding annotation",
                span,
            ));
        };
        let mut options = ebi_core::reflection::Options::default();
        for (name, arg) in args {
            let (field, slot) = match name.as_deref() {
                None => {
                    return Err(self.error_at(
                        "reflect takes one positional default value; metadata must use label=\"Display Color\" and key=\"palette.accent\"",
                        arg.span,
                    ));
                }
                Some("key") => ("key", &mut options.key),
                Some("label") => ("label", &mut options.label),
                Some(other) => {
                    return Err(self.error_at(
                        format!(
                            "unknown reflection option '{other}'; supported options are key and label"
                        ),
                        arg.span,
                    ));
                }
            };
            let ExprKind::String(text) = arg.kind else {
                return Err(self.error_at(
                    format!(
                        "reflection {field} must be a string literal, for example reflect(Color(), label=\"Display Color\", key=\"palette.accent\")"
                    ),
                    arg.span,
                ));
            };
            if slot.replace(text).is_some() {
                return Err(self.error_at(
                    format!("reflection {field} was supplied more than once; provide it only once"),
                    arg.span,
                ));
            }
        }
        Ok(Expr::new(
            ExprKind::Reflect {
                value: Box::new(value),
                options,
            },
            span,
        ))
    }
    fn declared_name(&mut self) -> Result<(String, Span), Diagnostic> {
        let start = self.span();
        let name = self.name()?;
        let span = self.span_to(start, start.start + name.len());
        Ok((name, span))
    }
    fn dotted_name(&mut self, highlight: Option<&str>) -> Result<(String, Span), Diagnostic> {
        let mut span = self.span();
        let mut name = self.name()?;
        span.end = span.start + name.len();
        if let Some(kind) = highlight {
            self.highlight(span.start, span.end, kind);
        }
        while self.eat(".") {
            name.push('.');
            let start = self.offset;
            let part = self.name()?;
            span.end = start + part.len();
            if let Some(kind) = highlight {
                self.highlight(start, span.end, kind);
            }
            name.push_str(&part);
        }
        Ok((name, span))
    }
    // Keep else-if chains out of the much larger general statement frame.
    // Each branch still consumes the same block nesting budget.
    fn conditional(&mut self) -> Result<Statement, Diagnostic> {
        let span = self.span();
        self.expect_kw(Keyword::If)?;
        let condition = self.expr(0)?;
        let yes = self.block()?;
        self.skip_lines();
        let no = if self.eat_kw(Keyword::Else) {
            self.skip_lines();
            if self.is_kw(Keyword::If) {
                vec![self.with_depth(64, "block nesting limit exceeded", Self::conditional)?]
            } else {
                self.block()?
            }
        } else {
            vec![]
        };
        Ok(Statement {
            exported: false,
            kind: StatementKind::If { condition, yes, no },
            span: self.span_now(span),
            name_span: None,
        })
    }
    fn statement(&mut self, block: bool) -> Result<Statement, Diagnostic> {
        self.check_failure()?;
        if self.is_kw(Keyword::If) {
            return self.conditional();
        }
        let span = self.span();
        let declaration_start = self.meta.declarations.as_ref().map_or(0, Vec::len);
        let mut name_span = None;
        let exported = self.eat_kw(Keyword::Export);
        if exported && (block || !(self.is_kw(Keyword::Sig) || self.is_kw(Keyword::Let))) {
            return Err(self.error_at("export requires a top-level let or sig declaration", span));
        }
        let kind = if let Some(kind) = self.eat_binding_kind(true) {
            let (name, loc) = self.declared_name()?;
            name_span = Some(loc);
            self.skip_lines();
            let annotation = self.eat(":").then(|| self.ty()).transpose()?;
            self.expect("=")?;
            let value = self.expr(0)?;
            self.end_statement()?;
            StatementKind::Bind {
                kind,
                name,
                annotation,
                value,
            }
        } else if self.eat_kw(Keyword::Type) {
            let (name, loc) = self.declared_name()?;
            name_span = Some(loc);
            let generics = self.generics(span)?;
            self.expect("=")?;
            let ty = self.ty()?;
            self.end_statement()?;
            StatementKind::Alias { name, generics, ty }
        } else if self.eat_kw(Keyword::Enum) {
            let (name, loc) = self.declared_name()?;
            name_span = Some(loc);
            let qualifier = self
                .meta
                .declarations
                .as_ref()
                .map(|_| std::sync::Arc::<str>::from(name.as_str()));
            self.expect("{")?;
            let variants = self.delimited("}", true, |p| {
                let (variant, location) = p.declared_name()?;
                if let Some(qualifier) = &qualifier {
                    let scope = p.span_to(Span::default(), p.text.len());
                    p.push_decl(
                        variant.clone(),
                        location,
                        scope,
                        DeclarationKind::EnumVariant(qualifier.clone()),
                    );
                }
                let fields = if p.eat("(") {
                    p.delimited(")", false, Self::ty)?
                } else {
                    vec![]
                };
                Ok((variant, fields))
            })?;
            self.end_statement()?;
            StatementKind::Enum { name, variants }
        } else if self.is_kw(Keyword::Fn) && {
            let mark = self.mark();
            self.eat_kw(Keyword::Fn);
            self.function_capabilities()?;
            let named = self.name_start();
            self.restore(mark);
            named
        } {
            self.expect_kw(Keyword::Fn)?;
            let capabilities = self.function_capabilities()?;
            let (name, loc) = self.declared_name()?;
            name_span = Some(loc);
            self.function_kind(name, capabilities, span)?
        } else if self.eat_kw(Keyword::Import) {
            let path = self.literal_string(
                "an import path must be a literal string; interpolation is not allowed in module paths",
            )?;
            self.expect_kw(Keyword::As)?;
            let (alias, loc) = self.declared_name()?;
            name_span = Some(loc);
            self.end_statement()?;
            StatementKind::Import { path, alias }
        } else if self.eat_kw(Keyword::Return) {
            let value = if self.line_break() || self.eof() || self.is(";") || self.is("}") {
                None
            } else {
                Some(self.expr(0)?)
            };
            self.end_statement()?;
            StatementKind::Return(value)
        } else if self.eat_kw(Keyword::For) {
            let (name, loc) = self.declared_name()?;
            name_span = Some(loc);
            self.expect_kw(Keyword::In)?;
            let iterable = self.expr(0)?;
            let body = self.block()?;
            StatementKind::For {
                name,
                iterable,
                body,
            }
        } else if self.eat_kw(Keyword::Repeat) {
            let count = self.expr(0)?;
            let body = self.block()?;
            StatementKind::Repeat { count, body }
        } else if self.eat_kw(Keyword::Match) {
            let value = self.expr(0)?;
            self.expect("{")?;
            let mut cases = vec![];
            loop {
                self.skip_lines();
                if self.eat("}") {
                    break;
                }
                let case_span = self.span();
                self.expect_kw(Keyword::Case)?;
                let mut bindings = vec![];
                let pattern = if self.eat("_") {
                    Pattern::Wildcard
                } else if self.quoted() {
                    Pattern::String(self.literal_string("a case pattern must be a literal string")?)
                } else {
                    let (path, _) = self.dotted_name(None)?;
                    let (qualifier, tag) = match path.rsplit_once('.') {
                        Some((prefix, tag)) => (Some(prefix.to_owned()), tag.to_owned()),
                        None => (None, path),
                    };
                    if self.eat("(") {
                        bindings = self.delimited(")", false, Self::name)?;
                    }
                    Pattern::Variant { qualifier, tag }
                };
                cases.push(Case {
                    pattern,
                    bindings,
                    body: self.block()?,
                    span: case_span,
                });
                self.fmt(crate::formatter::Sink::statement_boundary);
            }
            StatementKind::Match { value, cases }
        } else {
            let value = self.expr(0)?;
            if matches!(value.kind, ExprKind::Reflect { .. }) && self.name_start() {
                return Err(self.error_at(REFLECTION_REMOVED, span));
            }
            if self.line_break() {
                let saved = self.mark();
                self.skip_lines();
                if !self.is("=") {
                    self.restore(saved);
                }
            }
            let kind = if self.eat("=") {
                let ExprKind::Name(name) = value.kind else {
                    return Err(self.error_at(
                        "assignment requires a mutable binding name; replace the whole value with name = value instead of assigning a field or index",
                        value.span,
                    ));
                };
                name_span = Some(self.span_to(value.span, value.span.start + name.len()));
                StatementKind::Assign {
                    name,
                    value: self.expr(0)?,
                }
            } else {
                StatementKind::Expr(value)
            };
            self.end_statement()?;
            kind
        };
        let span = self.span_now(span);
        if let Some(declarations) = &mut self.meta.declarations {
            for declaration in &mut declarations[declaration_start..] {
                if declaration.kind == DeclarationKind::TypeParameter
                    && declaration.scope.start == span.start
                {
                    declaration.scope.end = span.end;
                }
            }
        }
        Ok(Statement {
            exported,
            kind,
            span,
            name_span,
        })
    }
    fn ty(&mut self) -> Result<TypeExpr, Diagnostic> {
        self.skip_lines();
        self.type_expression(0)
    }
    fn type_expression(&mut self, minimum: u8) -> Result<TypeExpr, Diagnostic> {
        self.with_depth(64, "type nesting limit exceeded", |p| {
            let mut out = if p.eat_kw(Keyword::Fn) {
                let capabilities = p.function_capabilities()?;
                let (parameters, result) = p.function_signature()?;
                if parameters.iter().any(|parameter| parameter.default.is_some()) {
                    return Err(p.error("function type parameters do not define default values; put defaults on the function value"));
                }
                TypeExpr::Function(
                    capabilities,
                    parameters
                        .into_iter()
                        .map(|parameter| (parameter.kind, parameter.name, parameter.ty))
                        .collect(),
                    Box::new(result),
                )
            } else if p.eat_kw(Keyword::Sig) {
                TypeExpr::Signal(Box::new(p.type_expression(3)?))
            } else if Self::after_numeric_literal(p.rest()).is_some() {
                TypeExpr::NumericArgument(p.numeric_type_literal()?)
            } else if p.quoted() {
                TypeExpr::StringLiteral(p.literal_string(
                    "a string literal type must contain a fixed string; interpolation is not allowed in types",
                )?)
            } else if p.eat("(") {
                let value = p.ty()?;
                p.expect(")")?;
                value
            } else if p.eat_collection() {
                TypeExpr::Record(p.delimited("}", true, |p| {
                    let name = p.name()?;
                    p.expect(":")?;
                    Ok((name, p.ty()?))
                })?)
            } else {
                let (name, type_span) = p.dotted_name(Some("type"))?;
                if let Some(references) = &mut p.meta.type_references {
                    references.push(TypeReference {
                        name: name.clone(),
                        span: type_span,
                    });
                }
                let args = if p.is("<")
                    && (p.numeric_range_ahead() || !p.numeric_refinement_ahead())
                {
                    p.call_type_arguments()?.0
                } else {
                    vec![]
                };
                TypeExpr::Named(name, args)
            };
            while p.numeric_refinement_ahead() {
                let operator = REFINEMENT_OPS
                    .into_iter()
                    .find(|operator| p.is(operator))
                    .expect("numeric comparison");
                p.fmt_role(crate::formatter::Role::Binary);
                p.expect(operator)?;
                out = TypeExpr::Refined(Box::new(out), operator.into(), p.numeric_type_literal()?);
            }
            while let Some((operator, precedence)) = [("|", 1), ("&", 2), ("-", 2)]
                .into_iter()
                .find(|(op, prec)| *prec >= minimum && p.is(op))
            {
                p.expect(operator)?;
                let right = p.type_expression(precedence + 1)?;
                out = match (operator, out) {
                    ("|", TypeExpr::Union(mut v)) => {
                        v.push(right);
                        TypeExpr::Union(v)
                    }
                    ("|", left) => TypeExpr::Union(vec![left, right]),
                    ("&", TypeExpr::Intersection(mut v)) => {
                        v.push(right);
                        TypeExpr::Intersection(v)
                    }
                    ("&", left) => TypeExpr::Intersection(vec![left, right]),
                    (_, left) => TypeExpr::Difference(Box::new(left), Box::new(right)),
                };
            }
            Ok(out)
        })
    }
    fn numeric_type_literal(&mut self) -> Result<ebi_core::Number, Diagnostic> {
        self.skip_lines();
        if self.is("-") || self.is("+") {
            self.fmt_role(crate::formatter::Role::Unary);
        }
        let negative = self.eat("-");
        if !negative {
            self.eat("+");
        }
        if !self.digit_start() {
            return Err(self.error("numeric types require a fixed numeric literal"));
        }
        let ExprKind::Number(text) = self.atom()?.kind else {
            unreachable!("numeric literal")
        };
        let mut number = ebi_core::Number::parse(&text).map_err(|reason| self.error(&reason))?;
        if negative {
            number.value = -number.value;
        }
        Ok(number)
    }

    fn numeric_refinement_ahead(&self) -> bool {
        REFINEMENT_OPS.into_iter().any(|operator| {
            self.rest()
                .strip_prefix(operator)
                .and_then(Self::after_numeric_literal)
                .is_some()
        })
    }
    fn numeric_range_ahead(&self) -> bool {
        self.rest()
            .strip_prefix('<')
            .and_then(Self::after_numeric_literal)
            .and_then(|rest| rest.strip_prefix(','))
            .is_some_and(|rest| {
                let rest = skip_trivia(rest);
                Self::after_numeric_literal(rest).is_some_and(|rest| rest.starts_with(','))
                    || ["min", "max", "step"].iter().any(|name| {
                        rest.strip_prefix(name)
                            .and_then(|rest| skip_trivia(rest).strip_prefix('='))
                            .and_then(Self::after_numeric_literal)
                            .is_some()
                    })
            })
    }
    fn after_numeric_literal(rest: &str) -> Option<&str> {
        let rest = skip_trivia(rest);
        let rest = rest.strip_prefix(['-', '+']).unwrap_or(rest).trim_start();
        if !rest.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            return None;
        }
        let length = ebi_core::math::number_literal_len(rest);
        Some(skip_trivia(&rest[length..]))
    }
    fn expr(&mut self, min: u8) -> Result<Expr, Diagnostic> {
        self.check_failure()?;
        self.with_depth(96, "expression nesting limit exceeded", |p| {
            p.skip_lines();
            let start = p
                .formatting
                .as_ref()
                .and_then(crate::formatter::Sink::start_expression);
            let span = p.span();
            let left = if let Some(op) = ["-", "+", Keyword::Not.text(), "!"]
                .into_iter()
                .find(|op| p.is(op))
            {
                p.fmt_role(crate::formatter::Role::Unary);
                p.expect(op)?;
                let operand = p.expr(7)?;
                p.spanned_expr(ExprKind::Unary(op.into(), Box::new(operand)), span)
            } else {
                p.atom()?
            };
            let result = p.expr_tail(left, min, span);
            p.fmt(|sink| sink.end_expression(start));
            result
        })
    }
    fn binary_operator(&self) -> (&'static str, u8) {
        const OPS: &[(&str, u8)] = &[
            ("or", 1),
            ("and", 2),
            ("==", 3),
            ("!=", 3),
            ("<=", 4),
            (">=", 4),
            ("<", 4),
            (">", 4),
            ("+", 5),
            ("-", 5),
            ("**", 7),
            ("*", 6),
            ("/", 6),
            ("%", 6),
        ];
        OPS.iter()
            .copied()
            .find(|(op, _)| self.is(op))
            .unwrap_or(("", 0))
    }
    fn starts_markup(&self) -> bool {
        let Some(after_open) = self.rest().strip_prefix('<') else {
            return false;
        };
        if !after_open
            .as_bytes()
            .first()
            .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
        {
            return false;
        }
        let suffix = after_open
            .trim_start_matches(|c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'));
        let mut rest = suffix.trim_start();
        while rest.starts_with('#') {
            let Some((_, after_comment)) = rest.split_once('\n') else {
                return self.meta.markup.is_some();
            };
            rest = after_comment.trim_start();
        }
        if rest.starts_with(['<', '>']) || rest.starts_with("/>") {
            return true;
        }
        let (attribute, after_attribute) = rest.split_at(markup::attribute_len(rest));
        if attribute.is_empty() {
            return rest.is_empty() && self.meta.markup.is_some();
        }
        let next = after_attribute.trim_start();
        attribute.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && Keyword::from_name(attribute).is_none()
            && (next.starts_with(['=', '>'])
                || next.starts_with("/>")
                || (next.len() < after_attribute.len()
                    && next.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')))
    }
    fn call_type_arguments(&mut self) -> Result<(Vec<TypeExpr>, usize), Diagnostic> {
        self.expect("<")?;
        let parse_argument = |parser: &mut Self| {
            parser.skip_lines();
            if Self::after_numeric_literal(parser.rest()).is_some() {
                Ok(TypeExpr::NumericArgument(parser.numeric_type_literal()?))
            } else {
                parser.ty()
            }
        };
        self.delimited_angles(true, |p| {
            let candidate = parse_argument(p)?;
            if p.eat("=") {
                let TypeExpr::Named(name, args) = candidate else {
                    return Err(p.error("named type argument requires a parameter name"));
                };
                if !args.is_empty() || name.contains('.') {
                    return Err(p.error("named type argument requires a parameter name"));
                }
                Ok(TypeExpr::NamedArgument(name, Box::new(parse_argument(p)?)))
            } else {
                Ok(candidate)
            }
        })
    }

    fn subscript(&mut self, left: Expr, span: Span) -> Result<Expr, Diagnostic> {
        let bracket = self.span();
        self.expect("[")?;
        let start = if self.is(":") {
            None
        } else {
            Some(self.expr(0)?)
        };
        let kind = if self.is(":") {
            // A slice uses the same checked operation as an explicit List.slice call.
            let callee = Expr::new(
                ExprKind::Name(crate::list_functions::SLICE_NAME.into()),
                bracket,
            );
            let mut args = vec![(None, left)];
            if let Some(start) = start {
                args.push((Some("start".into()), start));
            }
            for name in ["end", "step"] {
                if !self.is(":") {
                    break;
                }
                self.fmt_role(crate::formatter::Role::SliceColon);
                self.expect(":")?;
                if !self.is(":") && !self.is("]") {
                    args.push((Some(name.into()), self.expr(0)?));
                }
            }
            ExprKind::Call {
                callee: Box::new(callee),
                types: vec![],
                args: args.into(),
                markup: None,
            }
        } else {
            ExprKind::Index(Box::new(left), Box::new(start.expect("parsed index")))
        };
        self.expect("]")?;
        Ok(self.spanned_expr(kind, span))
    }

    fn expr_tail(&mut self, mut left: Expr, min: u8, span: Span) -> Result<Expr, Diagnostic> {
        let mut steps = 0usize;
        let mut links = Vec::new();
        let mut continue_lookup = false;
        loop {
            steps += 1;
            if steps > 128 {
                return Err(self.error(
                    "expression has too many chained operations; split it into let bindings",
                ));
            }
            if self.line_break() {
                let saved = self.mark();
                self.skip_lines();
                if self.starts_markup()
                    || !(self.is(".")
                        || self.is("[")
                        || self.is("(")
                        || self.is("?")
                        || self.binary_operator().1 > 0)
                {
                    self.restore(saved);
                    break;
                }
            }
            if self.is(".") {
                if let Some(link) = self
                    .formatting
                    .as_mut()
                    .and_then(|sink| sink.chain_link(continue_lookup))
                {
                    links.push(link);
                }
                continue_lookup = true;
                let after_dot = self.offset + 1;
                self.expect(".")?;
                self.skip_lines();
                let start = self.offset;
                let member = match self.name() {
                    Ok(member) => member,
                    Err(error) => {
                        if self.meta.member_references.is_some() {
                            self.pending_member = Some((after_dot..=start, left));
                        }
                        return Err(error);
                    }
                };
                // The next line may be a statement the editor hasn't touched.
                if self.meta.member_references.is_some()
                    && self.text[after_dot..start].contains(['\r', '\n'])
                {
                    self.pending_member = Some((after_dot..=start, left.clone()));
                }
                if let Some(references) = &mut self.meta.member_references
                    && let ExprKind::Name(qualifier) = &left.kind
                {
                    references.push(MemberReference {
                        qualifier: qualifier.clone(),
                        name: member.clone(),
                        start,
                    });
                }
                left = self.spanned_expr(ExprKind::Member(Box::new(left), member), span);
                continue;
            }
            if self.is("[") {
                left = self.subscript(left, span)?;
                continue;
            }
            let types =
                if self.is("<") && matches!(left.kind, ExprKind::Name(_) | ExprKind::Member(..)) {
                    let saved = self.mark();
                    let attempt = self.call_type_arguments().and_then(|(out, _)| {
                        self.is("(")
                            .then_some(out)
                            .ok_or_else(|| self.error("expected call after type arguments"))
                    });
                    attempt.unwrap_or_else(|_| {
                        self.restore(saved);
                        vec![]
                    })
                } else {
                    vec![]
                };
            if self.eat("(") {
                continue_lookup = false;
                let args = self.arguments(Some(&left))?;
                left = self.spanned_expr(
                    ExprKind::Call {
                        callee: Box::new(left),
                        types,
                        args: args.into(),
                        markup: None,
                    },
                    span,
                );
                continue;
            }
            self.fmt(|sink| sink.end_chain(&mut links));
            continue_lookup = false;
            if min == 0 && self.is("?") {
                self.fmt_role(crate::formatter::Role::Continuation);
                self.expect("?")?;
                let yes = self.expr(0)?;
                self.fmt_role(crate::formatter::Role::Continuation);
                self.expect(":")?;
                let no = self.expr(0)?;
                left = Expr::new(
                    ExprKind::Conditional {
                        condition: Box::new(left),
                        yes: Box::new(yes),
                        no: Box::new(no),
                    },
                    span,
                );
                break;
            }
            let (op, precedence) = self.binary_operator();
            if precedence == 0 || precedence < min {
                break;
            }
            let op = op.to_string();
            self.fmt_role(crate::formatter::Role::Continuation);
            self.expect(&op)?;
            let right = self.expr(if op == "**" {
                precedence
            } else {
                precedence + 1
            })?;
            left = self.spanned_expr(ExprKind::Binary(op, Box::new(left), Box::new(right)), span);
        }
        self.fmt(|sink| sink.end_chain(&mut links));
        // A plain string already records its closing quote. Consuming trivia
        // must not make semantic highlighting include a following comment.
        if !matches!(left.kind, ExprKind::String(_)) {
            left.span.end = self.offset;
        }
        Ok(left)
    }
    fn function_signature(&mut self) -> Result<(Vec<Parameter>, TypeExpr), Diagnostic> {
        self.expect("(")?;
        let parameters = self.delimited(")", false, |p| {
            let kind = p.eat_binding_kind(false).unwrap_or(BindingKind::Let);
            let (name, name_span) = p.declared_name()?;
            p.expect(":")?;
            let type_span = p.span();
            let ty = p.ty()?;
            let type_span = Span {
                end: p.offset,
                ..type_span
            };
            let default = p.eat("=").then(|| p.expr(0)).transpose()?;
            Ok(Parameter {
                kind,
                name,
                name_span,
                ty,
                type_span,
                default,
            })
        })?;
        self.expect(":")?;
        Ok((parameters, self.ty()?))
    }
    fn function_capabilities(&mut self) -> Result<ebi_core::FnCapabilities, Diagnostic> {
        let mark = self.mark();
        let mut capabilities = ebi_core::FnCapabilities::default();
        if !self.eat("<") {
            return Ok(capabilities);
        }
        if !ebi_core::FnCapability::ALL
            .into_iter()
            .any(|capability| self.is(capability.name()))
        {
            self.restore(mark);
            return Ok(capabilities);
        }
        self.delimited_angles(false, |p| {
            let capability = ebi_core::FnCapability::ALL.into_iter().find(|c| p.is(c.name()))
                .ok_or_else(|| p.error("expected function capability mut, sig or ref; put generic type arguments in a separate <T> group"))?;
            p.expect(capability.name())?;
            if !capabilities.insert(capability) {
                return Err(p.error("duplicate function capability"));
            }
            Ok(())
        })?;
        Ok(capabilities)
    }
    fn function_kind(
        &mut self,
        name: String,
        capabilities: ebi_core::FnCapabilities,
        span: Span,
    ) -> Result<StatementKind, Diagnostic> {
        let generics = self.generics(span)?;
        let (parameters, result) = self.function_signature()?;
        let body = self.block()?;
        Ok(StatementKind::Function {
            capabilities,
            name,
            generics,
            parameters,
            result,
            body,
        })
    }
    fn atom(&mut self) -> Result<Expr, Diagnostic> {
        let span = self.span();
        let kind = if self.digit_start() {
            let count = ebi_core::math::number_literal_len(self.rest());
            let value = self.rest()[..count].to_owned();
            self.highlight(self.offset, self.offset + count, "number");
            self.fmt(|sink| sink.token(&value));
            self.charge();
            self.advance(count);
            self.trivia();
            ExprKind::Number(value)
        } else if self.is("<") {
            let expression = self.markup_expression()?;
            self.trivia();
            return Ok(expression);
        } else if self.quoted() {
            return self.string_expression();
        } else if self.eat_kw(Keyword::Fn) {
            let capabilities = self.function_capabilities()?;
            let kind = self.function_kind(format!("$fn{}", span.start), capabilities, span)?;
            ExprKind::Function(Box::new(Statement {
                exported: false,
                kind,
                span: self.span_now(span),
                name_span: None,
            }))
        } else if self.eat_kw(Keyword::Reflect) {
            if !self.eat("(") {
                return Err(self.error_at(REFLECTION_REMOVED, span));
            }
            let args = self.arguments(None)?;
            let full_span = self.span_now(span);
            return self.reflected_value(args, full_span);
        } else if self.name_start() {
            let name = self.name()?;
            match Keyword::from_name(&name) {
                Some(Keyword::True) => ExprKind::Bool(true),
                Some(Keyword::False) => ExprKind::Bool(false),
                Some(Keyword::None) => ExprKind::None,
                _ => ExprKind::Name(name),
            }
        } else if self.eat("(") {
            let value = self.expr(0)?;
            self.expect(")")?;
            return Ok(value);
        } else if self.eat("[") {
            ExprKind::List(self.delimited("]", false, |p| p.expr(0))?)
        } else if self.eat_collection() {
            self.skip_lines();
            if self.quoted() || self.is("}") {
                let entries = self.delimited("}", true, |p| {
                    let key = p.expr(0)?;
                    p.expect(":")?;
                    Ok((key, p.expr(0)?))
                })?;
                return Ok(self.spanned_expr(ExprKind::Dict(entries), span));
            }
            ExprKind::Record(self.delimited("}", true, |p| {
                let name = p.name()?;
                if !p.eat("=") && !p.eat(":") {
                    return Err(p.error("expected '=' between a record field name and its value; type annotations use ':'"));
                }
                Ok((name, p.expr(0)?))
            })?)
        } else {
            return Err(self.error("expected an expression"));
        };
        Ok(self.spanned_expr(kind, span))
    }
}
