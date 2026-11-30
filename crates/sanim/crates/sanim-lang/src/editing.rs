//! Language services shared by embedded editors and the standalone language server.
use crate::{
    AnalyzedModule, Limits,
    ast::{self, BindingKind, ExprKind, Module, Statement, StatementKind},
    core::code::{Highlight, normalize_highlights},
    core::{Signature, Span, Type},
    parser::{Recovery, parse_highlighted},
    prelude,
};
use std::{collections::BTreeSet, ops::Range};

pub fn parse_source(source: &str) -> (Recovery, Vec<Highlight>) {
    let (recovery, highlights) =
        parse_highlighted("editor", source, Limits::default().max_parse_steps);
    (recovery, normalize_highlights(&highlights, source))
}

pub fn non_code(highlights: &[Highlight], offset: usize) -> bool {
    highlights
        .partition_point(|span| span.start <= offset)
        .checked_sub(1)
        .and_then(|index| highlights.get(index))
        .is_some_and(|span| {
            offset <= span.end && matches!(span.kind.as_ref(), "string" | "comment")
        })
}

pub struct Completion {
    pub candidates: Vec<String>,
    pub replacement: Range<usize>,
}

/// Supply the host-visible names for a property slot alongside Sanim's scoped declarations.
pub fn expression_completion<'a>(
    source: &str,
    cursor: usize,
    names: impl IntoIterator<Item = &'a str>,
    automatic: bool,
    parsed: Option<(&Recovery, &[Highlight])>,
) -> Option<Completion> {
    let fallback;
    let before = source.get(..cursor)?;
    let after = source.get(cursor..)?;
    let identifier_char = |character: char| character == '_' || character.is_ascii_alphanumeric();
    let start = before
        .char_indices()
        .rev()
        .find_map(|(offset, character)| {
            (!identifier_char(character)).then_some(offset + character.len_utf8())
        })
        .unwrap_or(0);
    let prefix = &source[start..cursor];
    if automatic && prefix.len() < 2
        || prefix
            .chars()
            .next()
            .is_some_and(|first| first != '_' && !first.is_ascii_alphabetic())
    {
        return None;
    }
    let end = cursor
        + after
            .bytes()
            .take_while(|&byte| identifier_char(char::from(byte)))
            .count();
    let (recovery, highlights) = match parsed {
        Some(parsed) => parsed,
        None => {
            fallback = parse_source(source);
            (&fallback.0, fallback.1.as_slice())
        }
    };
    if non_code(highlights, cursor) {
        return None;
    }
    let candidates: BTreeSet<_> = names
        .into_iter()
        .chain(
            prelude::all_builtins()
                .filter(|entry| {
                    !entry.name.contains('.') && crate::expression::allows_builtin(entry)
                })
                .map(|entry| entry.name),
        )
        .chain([
            "let", "mut", "fn", "if", "else", "for", "in", "repeat", "return", "match", "case",
            "and", "or", "not", "true", "false",
        ])
        .chain(prelude::types().keys().copied())
        .chain(prelude::values().keys().copied())
        .filter(|candidate| candidate.starts_with(prefix))
        .map(str::to_owned)
        .chain(visible_names(&recovery.module, source.len(), cursor))
        .filter(|candidate| candidate.starts_with(prefix) && candidate != &source[start..end])
        .collect();
    (!candidates.is_empty()).then(|| Completion {
        candidates: candidates.into_iter().collect(),
        replacement: start..end,
    })
}

pub struct Symbol {
    pub name: String,
    pub ty: Option<Type>,
    pub span: Span,
    pub selection: Span,
    pub scope: Span,
    pub kind: u32,
    pub forward: bool,
    pub root: bool,
}
pub fn declaration_signature<'a>(
    module: &'a AnalyzedModule,
    name: &str,
    span: Span,
) -> Option<&'a Signature> {
    if let Some(signature) = module
        .checked
        .anonymous_functions
        .get(&(span.start, span.end))
    {
        return Some(signature);
    }
    module
        .checked
        .exports
        .get(name)?
        .signatures()
        .get(*module.checked.function_clauses.get(&span.start)?)
}
pub fn symbols(module: &AnalyzedModule, length: usize) -> Vec<Symbol> {
    collect_symbols(&module.ast, Some(module), length)
}

fn visible_names(ast: &Module, length: usize, offset: usize) -> impl Iterator<Item = String> {
    collect_symbols(ast, None, length)
        .into_iter()
        .filter(move |symbol| visible(symbol, offset))
        .map(|symbol| symbol.name)
}

fn collect_symbols(ast: &Module, module: Option<&AnalyzedModule>, length: usize) -> Vec<Symbol> {
    fn block(
        body: &[Statement],
        scope: Span,
        module: Option<&AnalyzedModule>,
        root: bool,
        out: &mut Vec<Symbol>,
    ) {
        for statement in body {
            statement.visit_own_expressions(&mut |expr| {
                if let ExprKind::Function(declaration) = &expr.kind
                    && let StatementKind::Function {
                        name,
                        parameters,
                        body,
                        ..
                    } = &declaration.kind
                {
                    function(declaration, name, parameters, body, module, out);
                }
            });
            let (name, kind, forward) = match &statement.kind {
                StatementKind::Bind { name, kind, .. } => (
                    Some(name),
                    if *kind == BindingKind::Mut { 13 } else { 14 },
                    false,
                ),
                StatementKind::Function { name, .. } => (Some(name), 12, true),
                StatementKind::Alias { name, .. } => (Some(name), 26, true),
                StatementKind::Enum { name, .. } => (Some(name), 10, true),
                StatementKind::Import { alias, .. } => (Some(alias), 2, true),
                _ => (None, 0, false),
            };
            if let Some(name) = name {
                let ty = module.and_then(|module| {
                    module
                        .checked
                        .binding_types
                        .get(&statement.span.start)
                        .or_else(|| {
                            (!matches!(statement.kind, StatementKind::Bind { .. }))
                                .then(|| module.checked.exports.get(name))
                                .flatten()
                        })
                        .or_else(|| module.checked.schemas.get(name))
                        .cloned()
                });
                out.push(Symbol {
                    name: name.clone(),
                    ty,
                    span: statement.span,
                    selection: statement.name_span.unwrap_or(statement.span),
                    scope,
                    kind,
                    forward,
                    root,
                });
            }
            match &statement.kind {
                StatementKind::Function {
                    name,
                    parameters,
                    body,
                    ..
                } => {
                    function(statement, name, parameters, body, module, out);
                }
                StatementKind::If { yes, no, .. } => {
                    branch(yes, statement.span, module, out);
                    branch(no, statement.span, module, out);
                }
                StatementKind::For { name, body, .. } => {
                    let scope = body_span(body, statement.span);
                    out.push(Symbol {
                        name: name.clone(),
                        ty: None,
                        span: statement.span,
                        selection: statement.name_span.unwrap_or(statement.span),
                        scope,
                        kind: 13,
                        forward: true,
                        root: false,
                    });
                    block(body, scope, module, false, out);
                }
                StatementKind::Repeat { body, .. } => branch(body, statement.span, module, out),
                StatementKind::Match { cases, .. } => {
                    for case in cases {
                        let scope = body_span(&case.body, statement.span);
                        for name in &case.bindings {
                            out.push(Symbol {
                                name: name.clone(),
                                ty: None,
                                span: statement.span,
                                selection: Span::default(),
                                scope,
                                kind: 13,
                                forward: true,
                                root: false,
                            });
                        }
                        block(&case.body, scope, module, false, out);
                    }
                }
                _ => {}
            }
        }
    }
    fn function(
        statement: &Statement,
        name: &str,
        parameters: &[ast::Parameter],
        body: &[Statement],
        module: Option<&AnalyzedModule>,
        out: &mut Vec<Symbol>,
    ) {
        let signature =
            module.and_then(|module| declaration_signature(module, name, statement.span));
        for (index, parameter) in parameters.iter().enumerate() {
            let name = &parameter.name;
            out.push(Symbol {
                name: name.clone(),
                ty: signature
                    .and_then(|signature| signature.parameters.get(index))
                    .map(|parameter| parameter.ty.clone()),
                span: statement.span,
                selection: parameter.name_span,
                scope: statement.span,
                kind: 13,
                forward: true,
                root: false,
            });
        }
        block(body, statement.span, module, false, out);
    }
    fn body_span(body: &[Statement], fallback: Span) -> Span {
        Span {
            start: body
                .first()
                .map_or(fallback.start, |statement| statement.span.start),
            end: body
                .last()
                .map_or(fallback.end, |statement| statement.span.end),
            ..fallback
        }
    }
    fn branch(
        body: &[Statement],
        fallback: Span,
        module: Option<&AnalyzedModule>,
        out: &mut Vec<Symbol>,
    ) {
        block(body, body_span(body, fallback), module, false, out);
    }
    let mut out = Vec::new();
    block(
        &ast.statements,
        Span {
            end: length,
            ..Default::default()
        },
        module,
        true,
        &mut out,
    );
    out
}
pub fn visible(symbol: &Symbol, offset: usize) -> bool {
    symbol.scope.start <= offset
        && offset <= symbol.scope.end
        && (symbol.forward || symbol.span.start <= offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_replaces_the_whole_identifier_and_uses_scoped_names() {
        let source = "let kelvin = 2\nkelvno";
        let cursor = source.rfind("kelv").unwrap() + 4;
        let completion =
            expression_completion(source, cursor, ["kelvin_scale"], true, None).unwrap();
        assert_eq!(&source[completion.replacement], "kelvno");
        assert_eq!(completion.candidates, ["kelvin", "kelvin_scale"]);
    }

    #[test]
    fn incomplete_strings_and_comments_keep_highlighting_and_suppress_completion() {
        for (source, kind) in [("# dur", "comment"), ("r\"🙂 dur", "string")] {
            let (recovery, highlights) = parse_source(source);
            assert_eq!(highlights.last().map(|span| span.kind.as_ref()), Some(kind));
            assert!(
                expression_completion(
                    source,
                    source.len(),
                    ["duration"],
                    true,
                    Some((&recovery, &highlights))
                )
                .is_none()
            );
        }
    }
}
