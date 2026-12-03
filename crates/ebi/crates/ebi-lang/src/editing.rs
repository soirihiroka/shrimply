//! Language services shared by embedded editors and the standalone language server.
use crate::{
    AnalyzedModule, Limits,
    ast::{self, BindingKind, ExprKind, Module, Statement, StatementKind},
    core::code::{Highlight, normalize_highlights},
    core::{Signature, Span, Type},
    parser::{Recovery, parse_highlighted},
    prelude,
};
use std::{borrow::Cow, collections::BTreeMap, ops::Range};

mod contextual;
pub(crate) use contextual::easing_literal_error;
pub use contextual::{
    markup_attribute_span, markup_opening_at, static_values, utility_completions,
};

pub fn parse_source(source: &str) -> (Recovery, Vec<Highlight>) {
    let (recovery, highlights) =
        parse_highlighted("editor", source, Limits::default().max_parse_steps);
    (recovery, normalize_highlights(&highlights, source))
}

/// Lightweight editor advice for buffers that have not been checked as a whole module.
pub fn source_diagnostics(source: &str, recovery: &Recovery) -> Vec<crate::LintDiagnostic> {
    use crate::{LintDiagnostic, LintSeverity, lint::style};
    let mut diagnostics = Vec::new();
    style::naming_and_dead_code(&recovery.module, None, "editor", &mut diagnostics);
    if let Some(error) = &recovery.diagnostic {
        diagnostics.push(LintDiagnostic {
            severity: LintSeverity::Error,
            code: error.code.clone(),
            message: error.message.clone(),
            source: error.source.clone(),
            span: error.span,
        });
    } else {
        style::unused_bindings(&recovery.module, None, true, "editor", &mut diagnostics);
        for statement in &recovery.module.statements {
            statement.visit_all_expressions(&mut |expr| {
                if let ExprKind::Call { callee, args, .. } = &expr.kind
                    && args.iter().any(|(name, argument)| {
                        name.as_deref().is_none_or(|name| name == "ease")
                            && matches!(argument.kind, ExprKind::String(_))
                    })
                    && let Some((builtin, receiver)) =
                        contextual::native_callee(source, recovery, callee)
                {
                    let parameters = &builtin.parameters[usize::from(receiver)..];
                    for (index, (name, argument)) in args.iter().enumerate() {
                        let parameter = match name {
                            Some(name) => {
                                parameters.iter().find(|parameter| parameter.name == name)
                            }
                            None => parameters.get(index),
                        };
                        if let Some(parameter) = parameter
                            && let Some(message) = easing_literal_error(parameter.name, argument)
                        {
                            diagnostics.push(LintDiagnostic {
                                severity: LintSeverity::Error,
                                code: "S304".into(),
                                message,
                                source: "editor".into(),
                                span: argument.span,
                            });
                        }
                    }
                }
            });
        }
    }
    diagnostics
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
    pub candidates: Vec<CompletionCandidate>,
    pub replacement: Range<usize>,
}

pub struct CompletionCandidate {
    pub name: String,
    pub kind: CompletionKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionKind {
    Element,
    Function,
    Type,
    Variable,
    Constant,
    Keyword,
    Module,
}

impl CompletionKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Element => "Element",
            Self::Function => "Function",
            Self::Type => "Type",
            Self::Variable => "Variable",
            Self::Constant => "Constant",
            Self::Keyword => "Keyword",
            Self::Module => "Module",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CompletionScope {
    Expression,
    Script,
}

/// Complete a script or a property expression using Ebi's scoped declarations.
pub fn expression_completion<'a>(
    source: &str,
    cursor: usize,
    names: impl IntoIterator<Item = &'a str>,
    automatic: bool,
    scope: CompletionScope,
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
    if highlights
        .iter()
        .any(|span| span.kind.as_ref() == "comment" && span.start <= cursor && cursor <= span.end)
    {
        return None;
    }
    let in_literal = non_code(highlights, cursor);
    if let Some(context) =
        contextual::completion(source, cursor, start..end, recovery, automatic, in_literal)
    {
        return context;
    }
    if automatic && prefix.len() < 2
        || prefix
            .chars()
            .next()
            .is_some_and(|first| first != '_' && !first.is_ascii_alphabetic())
    {
        return None;
    }
    if in_literal {
        return None;
    }
    use CompletionKind::*;
    let candidates: BTreeMap<_, _> = names
        .into_iter()
        .map(|name| (Cow::Borrowed(name), Variable))
        .chain(
            prelude::types()
                .keys()
                .map(|&name| (Cow::Borrowed(name), Type)),
        )
        .chain(
            prelude::all_builtins()
                .filter(|entry| {
                    !entry.name.contains('.')
                        && (scope == CompletionScope::Script
                            || crate::expression::allows_builtin(entry))
                })
                .map(|entry| {
                    let kind = if matches!(
                        entry.result,
                        crate::core::Type::Element | crate::core::Type::VoxelLayout
                    ) || entry.name == "Animation"
                    {
                        Element
                    } else if prelude::types().contains_key(entry.name) {
                        Type
                    } else {
                        Function
                    };
                    (Cow::Borrowed(entry.name), kind)
                }),
        )
        .chain(
            prelude::values()
                .keys()
                .map(|&name| (Cow::Borrowed(name), Constant)),
        )
        .chain(
            [
                "let", "mut", "sig", "fn", "type", "enum", "import", "as", "if", "else", "for",
                "in", "repeat", "return", "match", "case", "and", "or", "not", "true", "false",
            ]
            .into_iter()
            .map(|name| (Cow::Borrowed(name), Keyword)),
        )
        .chain(
            collect_symbols(&recovery.module, None, source.len())
                .into_iter()
                .filter(|symbol| visible(symbol, cursor))
                .map(|symbol| {
                    let kind = match symbol.kind {
                        SymbolKind::Module => Module,
                        SymbolKind::Enum | SymbolKind::TypeAlias | SymbolKind::TypeParameter => {
                            Type
                        }
                        SymbolKind::Function => Function,
                        SymbolKind::Constant | SymbolKind::EnumVariant => Constant,
                        SymbolKind::Variable => Variable,
                    };
                    (Cow::Owned(symbol.name), kind)
                }),
        )
        .filter(|(name, _)| name.starts_with(prefix) && name.as_ref() != &source[start..end])
        .collect();
    (!candidates.is_empty()).then(|| Completion {
        candidates: candidates
            .into_iter()
            .map(|(name, kind)| CompletionCandidate {
                name: name.into_owned(),
                kind,
            })
            .collect(),
        replacement: start..end,
    })
}

pub fn native_signature(
    builtin: &prelude::Builtin,
    receiver: bool,
) -> (String, Vec<(String, String)>) {
    let parameters = builtin
        .parameters
        .iter()
        .skip(usize::from(receiver))
        .map(|parameter| {
            let annotation = if parameter.ty == Type::Unknown {
                String::new()
            } else {
                format!(": {}", parameter.ty)
            };
            (
                parameter.name.to_owned(),
                format!(
                    "{}{}{annotation}",
                    parameter.name,
                    if parameter.required { "" } else { "?" },
                ),
            )
        })
        .collect::<Vec<_>>();
    let name = if receiver {
        builtin.name.rsplit('.').next().unwrap_or(builtin.name)
    } else {
        builtin.name
    };
    let result = if builtin.result == Type::Unknown {
        String::new()
    } else {
        format!(": {}", builtin.result)
    };
    let capabilities = builtin.capabilities();
    let prefix = if capabilities.is_pure() {
        "fn".to_owned()
    } else {
        format!("fn<{capabilities}>")
    };
    let label = format!(
        "{prefix} {name}({}){result}",
        parameters
            .iter()
            .map(|(_, label)| label.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    );
    (label, parameters)
}

pub fn function_hover(
    source: &str,
    module: &Module,
    highlights: &[Highlight],
    offset: usize,
) -> Option<(String, &'static str)> {
    if non_code(highlights, offset) {
        return None;
    }
    let before = source.get(..offset)?;
    let identifier = |c: char| c == '_' || c.is_alphanumeric();
    let start = before.trim_end_matches(identifier).len();
    let end = source.len() - source[offset..].trim_start_matches(identifier).len();
    let name = source.get(start..end).filter(|word| !word.is_empty())?;
    if before[..start].trim_end().ends_with('.') {
        let mut entries = prelude::all_builtins().filter(|entry| {
            entry
                .name
                .rsplit_once('.')
                .is_some_and(|(_, member)| member == name)
        });
        let first = entries.next()?;
        let mut signature = native_signature(first, true).0;
        for entry in entries {
            let overload = native_signature(entry, true).0;
            if overload != signature {
                signature.push('\n');
                signature.push_str(&overload);
            }
        }
        return Some((signature, first.documentation));
    }
    let local = collect_symbols(module, None, source.len())
        .into_iter()
        .rfind(|symbol| symbol.name == name && visible(symbol, offset));
    if let Some(symbol) = local {
        let mut signature = None;
        for statement in &module.statements {
            statement.visit(&mut |statement| {
                if statement.span == symbol.span
                    && let StatementKind::Function { body, .. } = &statement.kind
                {
                    let end = body
                        .first()
                        .map_or(statement.span.end, |line| line.span.start);
                    let header = &source[statement.span.start..end];
                    if let Some(open) = header.rmatch_indices('{').find_map(|(open, _)| {
                        (!non_code(highlights, statement.span.start + open)).then_some(open)
                    }) {
                        signature = Some(header[..open].trim_end().to_owned());
                    }
                }
            });
        }
        return signature.map(|signature| (signature, ""));
    }
    let builtin = prelude::builtin(name)?;
    Some((native_signature(builtin, false).0, builtin.documentation))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    Module,
    Enum,
    Function,
    Variable,
    Constant,
    EnumVariant,
    TypeAlias,
    TypeParameter,
}

pub struct Symbol {
    pub name: String,
    pub ty: Option<Type>,
    pub span: Span,
    pub selection: Span,
    pub scope: Span,
    pub kind: SymbolKind,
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

pub(crate) fn collect_symbols(
    ast: &Module,
    module: Option<&AnalyzedModule>,
    length: usize,
) -> Vec<Symbol> {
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
            let declaration = match &statement.kind {
                StatementKind::Bind { name, kind, .. } => {
                    let kind = if *kind == BindingKind::Let {
                        SymbolKind::Constant
                    } else {
                        SymbolKind::Variable
                    };
                    Some((name, kind, false))
                }
                StatementKind::Function { name, .. } => Some((name, SymbolKind::Function, true)),
                StatementKind::Alias { name, .. } => Some((name, SymbolKind::TypeAlias, true)),
                StatementKind::Enum { name, .. } => Some((name, SymbolKind::Enum, true)),
                StatementKind::Import { alias, .. } => Some((alias, SymbolKind::Module, true)),
                _ => None,
            };
            if let Some((name, kind, forward)) = declaration {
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
                        kind: SymbolKind::Variable,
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
                                kind: SymbolKind::Variable,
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
                kind: SymbolKind::Variable,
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

/// Group declaration and reference ranges by lexical binding in a recovered source buffer.
pub fn binding_occurrences(
    source: &str,
    module: &Module,
    inputs: &[String],
) -> Vec<Vec<Range<usize>>> {
    let symbols = collect_symbols(module, None, source.len());
    let mut groups = Vec::new();
    let mut bindings = BTreeMap::<&str, Vec<(&Symbol, usize)>>::new();
    for symbol in &symbols {
        if !matches!(symbol.kind, SymbolKind::Variable | SymbolKind::Constant) {
            continue;
        }
        bindings
            .entry(&symbol.name)
            .or_default()
            .push((symbol, groups.len()));
        let range = symbol.selection.start..symbol.selection.end;
        groups.push(
            (source.get(range.clone()) == Some(symbol.name.as_str()))
                .then_some(range)
                .into_iter()
                .collect::<Vec<_>>(),
        );
    }
    let mut external = BTreeMap::<&str, usize>::new();
    let mut reference = |name: &str, span: Span| {
        let range = span.start..span.start + name.len();
        if source.get(range.clone()) != Some(name) {
            return;
        }
        let group = bindings.get(name).and_then(|candidates| {
            candidates
                .iter()
                .filter(|(symbol, _)| {
                    visible(symbol, span.start) && (symbol.forward || symbol.span.end <= span.start)
                })
                .max_by_key(|(symbol, _)| (symbol.scope.start, symbol.selection.start))
                .map(|(_, group)| *group)
        });
        if let Some(group) = group {
            groups[group].push(range);
        } else if let Some(input) = inputs.iter().find(|input| input.as_str() == name) {
            let group = *external.entry(input).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[group].push(range);
        }
    };
    let assignment = |statement: &Statement, reference: &mut dyn FnMut(&str, Span)| {
        if let StatementKind::Assign { name, .. } = &statement.kind
            && let Some(span) = statement.name_span
        {
            reference(name, span);
        }
    };
    for statement in &module.statements {
        statement.visit(&mut |statement| assignment(statement, &mut reference));
        statement.visit_all_expressions(&mut |expression| match &expression.kind {
            ExprKind::Name(name) => reference(name, expression.span),
            ExprKind::Function(declaration) => {
                declaration.visit(&mut |statement| assignment(statement, &mut reference));
            }
            _ => {}
        });
    }
    for group in &mut groups {
        group.sort_unstable_by_key(|range| range.start);
        group.dedup();
    }
    groups
}

pub fn closing_delimiter(open: char) -> Option<char> {
    match open {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '\'' | '"' => Some(open),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_replaces_the_whole_identifier_and_uses_scoped_names() {
        let source = "let kelvin = 2\nkelvno";
        let cursor = source.rfind("kelv").unwrap() + 4;
        let completion = expression_completion(
            source,
            cursor,
            ["kelvin_scale"],
            true,
            CompletionScope::Expression,
            None,
        )
        .unwrap();
        assert_eq!(&source[completion.replacement], "kelvno");
        assert_eq!(
            completion
                .candidates
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            ["kelvin", "kelvin_scale"]
        );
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
                    CompletionScope::Expression,
                    Some((&recovery, &highlights))
                )
                .is_none()
            );
        }
    }
}
