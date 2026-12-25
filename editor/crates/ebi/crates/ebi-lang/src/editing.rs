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
pub mod type_display;
pub use contextual::{
    is_literal_markup, markup_attribute_span, markup_attribute_value, markup_opening_at,
    markup_parameters, markup_tags, static_values, utility_completions,
};

pub fn parse_source(source: &str) -> (Recovery, Vec<Highlight>) {
    let (recovery, highlights) =
        parse_highlighted("editor", source, Limits::default().max_parse_steps);
    (recovery, normalize_highlights(&highlights, source))
}

/// Collect inferred, unannotated declaration names from the compiler's checked bindings.
pub fn inferred_bindings<'a>(
    module: &Module,
    checked: &'a crate::CheckedModule,
) -> Vec<(Span, &'a Type)> {
    let mut bindings = Vec::new();
    for statement in &module.statements {
        statement.visit(&mut |statement| {
            if let StatementKind::Bind {
                annotation: None, ..
            } = statement.kind
                && let Some(span) = statement.name_span
                && let Some(ty) = checked.binding_types.get(&statement.span.start)
            {
                bindings.push((span, ty));
            }
        });
    }
    bindings.sort_unstable_by_key(|(span, _)| span.end);
    bindings
}

/// The completed source prefix usable by either editor when full analysis fails.
pub fn recovery_prefix(
    recovery: &Recovery,
    diagnostic: &crate::core::Diagnostic,
    entry: &str,
) -> usize {
    if recovery.diagnostic.is_some() {
        recovery.prefix_end
    } else if diagnostic.source == entry {
        recovery
            .module
            .statements
            .iter()
            .take_while(|statement| statement.span.end <= diagnostic.span.start)
            .last()
            .map_or(0, |statement| statement.span.end)
    } else {
        0
    }
}

/// Lightweight editor advice for buffers that have not been checked as a whole module.
pub fn source_diagnostics(source: &str, recovery: &Recovery) -> Vec<crate::LintDiagnostic> {
    use crate::{LintDiagnostic, LintSeverity, lint::style};
    let mut diagnostics = Vec::new();
    style::naming_and_dead_code(&recovery.module, None, "editor", &mut diagnostics);
    if let Some(error) = &recovery.diagnostic {
        diagnostics.push(LintDiagnostic::new(
            LintSeverity::Error,
            &error.code,
            error.message.clone(),
            &error.source,
            error.span,
        ));
    } else {
        style::unused_bindings(&recovery.module, None, true, "editor", &mut diagnostics);
        for statement in &recovery.module.statements {
            statement.visit_all_expressions(&mut |expr| {
                if let ExprKind::Call { callee, args, .. } = &expr.kind
                    && args
                        .iter()
                        .any(|(_, argument)| matches!(argument.kind, ExprKind::String(_)))
                    && let Some((builtin, receiver)) =
                        contextual::native_callee(source, recovery, callee, None)
                {
                    let parameters = &builtin.parameters[usize::from(receiver)..];
                    for (index, (name, argument)) in args.iter().enumerate() {
                        let parameter = match name {
                            Some(name) => parameters.iter().find(|p| p.name == name),
                            None => parameters.get(index),
                        };
                        if let Some(parameter) = parameter
                            && let ExprKind::String(value) = &argument.kind
                            && let Some(choices) = parameter.ty.string_literals()
                            && !choices.contains(&value.as_str())
                        {
                            diagnostics.push(LintDiagnostic::new(
                                LintSeverity::Error,
                                "S124",
                                format!("{} expects {}", parameter.name, parameter.ty),
                                "editor",
                                argument.span,
                            ));
                        }
                    }
                }
            });
        }
    }
    diagnostics
}

pub fn highlight_at(
    highlights: &[Highlight],
    offset: usize,
    inclusive: bool,
) -> Option<&Highlight> {
    let span = highlights.get(
        highlights
            .partition_point(|s| s.start <= offset)
            .checked_sub(1)?,
    )?;
    (if inclusive {
        offset <= span.end
    } else {
        offset < span.end
    })
    .then_some(span)
}

pub fn is_ident_char(c: char) -> bool {
    c == '_' || c.is_ascii_alphanumeric()
}

pub fn identifier_range(source: &str, offset: usize) -> Option<Range<usize>> {
    let before = source.get(..offset)?;
    let start = before.trim_end_matches(is_ident_char).len();
    let end = offset
        + source[offset..]
            .bytes()
            .take_while(|&b| is_ident_char(char::from(b)))
            .count();
    Some(start..end)
}

pub fn builtin_short_name(builtin: &prelude::Builtin) -> &'static str {
    builtin.name.rsplit('.').next().unwrap_or(builtin.name)
}

pub fn binding_prefix(kind: BindingKind) -> &'static str {
    match kind {
        BindingKind::Let => "",
        BindingKind::Mut => "mut ",
        BindingKind::Sig => "sig ",
    }
}

pub fn symbol_precedence(symbol: &Symbol) -> (usize, usize) {
    (symbol.scope.len(), usize::MAX - symbol.span.start)
}

pub fn select_symbol<T: std::borrow::Borrow<Symbol>>(
    symbols: impl IntoIterator<Item = T>,
    name: &str,
    offset: usize,
) -> Option<T> {
    symbols
        .into_iter()
        .filter(|symbol| symbol.borrow().name == name && visible(symbol.borrow(), offset))
        .min_by_key(|symbol| symbol_precedence(symbol.borrow()))
}

pub(super) fn builtin_in<'a>(
    name: &str,
    interface: Option<&'a crate::expression::Interface>,
) -> Option<&'a prelude::Builtin> {
    match interface {
        Some(interface) => interface
            .builtin(name)
            .filter(|b| crate::expression::allows_builtin(b)),
        None => prelude::builtin(name),
    }
}

fn record_field_names<'a>(ty: &'a Type, names: &mut Vec<&'a str>) {
    match ty {
        Type::List(item, _) | Type::Option(item) => record_field_names(item, names),
        Type::Record(record) => {
            for (name, ty) in record {
                names.push(name.as_str());
                record_field_names(ty, names);
            }
        }
        _ => {}
    }
}

fn builtin_summary(builtin: &prelude::Builtin) -> &'static str {
    builtin
        .documentation
        .split("\n@param")
        .next()
        .unwrap_or_default()
}

pub(super) fn find_statement<'a>(
    recovery: &'a Recovery,
    mut predicate: impl FnMut(&'a Statement) -> bool,
) -> Option<&'a Statement> {
    let mut found = None;
    for statement in &recovery.module.statements {
        statement.visit(&mut |s| {
            if predicate(s) {
                found = Some(s);
            }
        });
    }
    found
}

pub fn non_code(highlights: &[Highlight], offset: usize) -> bool {
    highlight_at(highlights, offset, true)
        .is_some_and(|span| matches!(span.kind.as_ref(), "string" | "comment"))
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
    interface: Option<&'a crate::expression::Interface>,
) -> Option<Completion> {
    let fallback;
    let range = identifier_range(source, cursor)?;
    let (start, end) = (range.start, range.end);
    let prefix = &source[start..cursor];
    let (recovery, highlights) = match parsed {
        Some(parsed) => parsed,
        None => {
            fallback = parse_source(source);
            (&fallback.0, fallback.1.as_slice())
        }
    };
    if highlight_at(highlights, cursor, true).is_some_and(|s| s.kind.as_ref() == "comment") {
        return None;
    }
    let in_literal = non_code(highlights, cursor);
    let argument_names = match contextual::completion(
        source,
        cursor,
        start..end,
        recovery,
        automatic,
        in_literal,
        interface,
    ) {
        Some(contextual::ContextualCompletion::Exclusive(completion)) => return completion,
        Some(contextual::ContextualCompletion::ArgumentNames(completion)) => Some(completion),
        None => None,
    };
    if automatic && prefix.len() < 2
        || prefix
            .chars()
            .next()
            .is_some_and(|first| first != '_' && !first.is_ascii_alphabetic())
    {
        return argument_names;
    }
    if in_literal {
        return None;
    }
    use CompletionKind::*;
    let mut result_fields = Vec::new();
    if let Some(interface) = interface {
        record_field_names(interface.result(), &mut result_fields);
    }
    let expressions: BTreeMap<_, _> = names
        .into_iter()
        .map(|name| (Cow::Borrowed(name), Variable))
        .chain(
            result_fields
                .into_iter()
                .map(|name| (Cow::Borrowed(name), Variable)),
        )
        .chain(interface.into_iter().flat_map(|interface| {
            interface
                .inputs()
                .map(|(name, _)| (Cow::Borrowed(name), Variable))
                .chain(
                    interface
                        .functions()
                        .map(|entry| (Cow::Borrowed(entry.name), Function)),
                )
                .chain(
                    interface
                        .ports
                        .then_some((Cow::Borrowed("reflect"), Keyword)),
                )
        }))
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
                    let kind = if matches!(entry.result, crate::core::Type::Element)
                        || entry.name == "Animation"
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
            crate::parser::Keyword::ALL
                .iter()
                .copied()
                .filter(|kw| {
                    !matches!(
                        kw,
                        crate::parser::Keyword::Reflect
                            | crate::parser::Keyword::Ref
                            | crate::parser::Keyword::None
                    )
                })
                .map(|kw| (Cow::Borrowed(kw.text()), Keyword)),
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
    let mut candidates = argument_names.map_or_else(Vec::new, |completion| completion.candidates);
    candidates.extend(
        expressions
            .into_iter()
            .map(|(name, kind)| CompletionCandidate {
                name: name.into_owned(),
                kind,
            }),
    );
    (!candidates.is_empty()).then_some(Completion {
        candidates,
        replacement: start..end,
    })
}

pub fn native_signature(
    builtin: &prelude::Builtin,
    receiver: bool,
) -> (String, Vec<(String, String)>) {
    format_native_signature(builtin, receiver, false)
}

fn format_native_signature(
    builtin: &prelude::Builtin,
    receiver: bool,
    hover: bool,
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
        builtin_short_name(builtin)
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
    let args = parameters
        .iter()
        .map(|(_, label)| label.as_str())
        .collect::<Vec<_>>();
    let inline = format!("{prefix} {name}({}){result}", args.join(", "));
    let label = if hover && args.len() > 1 && inline.chars().count() > 72 {
        format!("{prefix} {name}(\n  {}\n){result}", args.join(",\n  "))
    } else {
        inline
    };
    (label, parameters)
}

fn parameter_hint(name: &str, ty: impl std::fmt::Display, optional: bool) -> String {
    let optional = if optional { " (optional)" } else { "" };
    format!("{name}: {ty}{optional}")
}

fn native_parameter_hover(
    builtin: &prelude::Builtin,
    parameter: &prelude::Parameter,
) -> (String, &'static str) {
    let doc = builtin
        .documentation
        .lines()
        .find_map(|line| {
            let (name, help) = line
                .trim()
                .strip_prefix("@param ")?
                .split_once(char::is_whitespace)?;
            (name == parameter.name).then(|| help.trim())
        })
        .unwrap_or_else(|| builtin_summary(builtin));
    (
        parameter_hint(parameter.name, &parameter.ty, !parameter.required),
        doc,
    )
}

fn local_parameter_hover(
    source: &str,
    recovery: &Recovery,
    declaration: &Statement,
    name: Option<&str>,
    index: usize,
) -> Option<(String, &'static str)> {
    let StatementKind::Function { parameters, .. } = &declaration.kind else {
        return None;
    };
    let parameter = match name {
        Some(name) => parameters.iter().find(|parameter| parameter.name == name),
        None => parameters.get(index),
    }?;
    let start = parameter.type_span.start;
    let mut end = parameter.type_span.end;
    for comment in recovery.module.comments.iter().rev() {
        if comment.end > end {
            continue;
        }
        if comment.start < start || !source[comment.end..end].trim().is_empty() {
            break;
        }
        end = comment.start;
    }
    let ty = source.get(start..end)?.trim();
    Some((
        parameter_hint(&parameter.name, ty, parameter.default.is_some()),
        "",
    ))
}

pub fn function_hover(
    source: &str,
    recovery: &Recovery,
    highlights: &[Highlight],
    offset: usize,
    interface: Option<&crate::expression::Interface>,
) -> Option<(String, &'static str)> {
    if let Some(opening) = markup_opening_at(&recovery.markup, offset)
        && let Some(span) = markup_attribute_span(opening, offset)
        && let Some(attribute) = opening
            .attributes
            .iter()
            .find(|attribute| attribute.span == span && !attribute.utility)
    {
        if let Some(builtin) = prelude::builtin(&opening.name) {
            let parameter = builtin
                .parameters
                .iter()
                .find(|parameter| parameter.name == attribute.name)?;
            return Some(native_parameter_hover(builtin, parameter));
        }
        let symbol = visible_symbol(source, recovery, &opening.name, opening.name_span.start)?;
        let declaration = function_declaration(recovery, &symbol)?;
        return local_parameter_hover(source, recovery, declaration, Some(&attribute.name), 0);
    }
    let label = highlight_at(highlights, offset, false)
        .filter(|span| span.kind.as_ref() == "property.argument");
    if label.is_none() {
        if let Some(hover) = symbol_hover(source, recovery, highlights, offset, interface) {
            return Some(hover);
        }
        if recovery
            .module
            .comments
            .iter()
            .any(|span| span.start <= offset && offset < span.end)
        {
            return None;
        }
        if recovery
            .diagnostic
            .as_ref()
            .is_some_and(|error| offset > error.span.end)
        {
            return None;
        }
    }
    let argument = contextual::call_argument_at(source, recovery, offset, label)?;
    if let Some((builtin, receiver)) =
        contextual::native_callee(source, recovery, argument.callee, interface)
    {
        return Some(native_parameter_hover(
            builtin,
            argument.native_parameter(builtin, receiver)?,
        ));
    }
    let declaration = local_callee(source, recovery, argument.callee)?;
    local_parameter_hover(source, recovery, declaration, argument.name, argument.index)
}

fn local_callee<'a>(
    source: &str,
    recovery: &'a Recovery,
    callee: &'a ast::Expr,
) -> Option<&'a Statement> {
    match &callee.kind {
        ExprKind::Function(declaration) => Some(declaration),
        ExprKind::Name(name) => {
            let symbol = visible_symbol(source, recovery, name, callee.span.start)?;
            function_declaration(recovery, &symbol)
        }
        _ => None,
    }
}

fn visible_symbol(source: &str, recovery: &Recovery, name: &str, offset: usize) -> Option<Symbol> {
    collect_symbols(&recovery.module, None, source.len())
        .into_iter()
        .rfind(|symbol| symbol.name == name && visible(symbol, offset))
}

fn function_declaration<'a>(recovery: &'a Recovery, symbol: &Symbol) -> Option<&'a Statement> {
    let statement = find_statement(recovery, |s| {
        s.span == symbol.span && s.name_span == Some(symbol.selection)
    })?;
    match &statement.kind {
        StatementKind::Function { .. } => Some(statement),
        StatementKind::Bind { value, .. } => match &value.kind {
            ExprKind::Function(declaration) => Some(declaration.as_ref()),
            _ => None,
        },
        _ => None,
    }
}

fn symbol_hover(
    source: &str,
    recovery: &Recovery,
    highlights: &[Highlight],
    offset: usize,
    interface: Option<&crate::expression::Interface>,
) -> Option<(String, &'static str)> {
    if non_code(highlights, offset) {
        return None;
    }
    let range = identifier_range(source, offset)?;
    let (start, end) = (range.start, range.end);
    let name = source.get(start..end).filter(|word| !word.is_empty())?;
    let member = recovery
        .member_references
        .iter()
        .find(|member| member.start == start);
    if let Some(member) = member
        && let Some(builtin) = prelude::qualified_builtin_member(&member.qualifier, name)
            .filter(|b| interface.is_none() || crate::expression::allows_builtin(b))
    {
        return Some((
            format_native_signature(builtin, false, true).0,
            builtin.documentation,
        ));
    }
    if let Some(member) = member
        && let Some((_, description)) = prelude::types()
            .get(member.qualifier.as_str())
            .and_then(|entry| entry.variant(name))
    {
        return Some((format!("{}.{name}", member.qualifier), description));
    }
    if member.is_some() || source[..start].trim_end().ends_with('.') {
        let mut entries = prelude::all_builtins().filter(|entry| {
            (interface.is_none() || crate::expression::allows_builtin(entry))
                && entry
                    .name
                    .rsplit_once('.')
                    .is_some_and(|(_, member)| member == name)
        });
        let first = entries.next()?;
        let mut signature = format_native_signature(first, true, true).0;
        for entry in entries {
            let overload = format_native_signature(entry, true, true).0;
            if overload != signature {
                signature.push('\n');
                signature.push_str(&overload);
            }
        }
        return Some((signature, first.documentation));
    }
    if let Some(symbol) = visible_symbol(source, recovery, name, offset) {
        if symbol.kind != SymbolKind::Function {
            return None;
        }
        let statement = function_declaration(recovery, &symbol)?;
        let StatementKind::Function { body, .. } = &statement.kind else {
            return None;
        };
        let end = body
            .first()
            .map_or(statement.span.end, |line| line.span.start);
        let header = &source[statement.span.start..end];
        let open = header.rmatch_indices('{').find_map(|(open, _)| {
            (!non_code(highlights, statement.span.start + open)).then_some(open)
        })?;
        return Some((header[..open].trim_end().to_owned(), ""));
    }
    if let Some(builtin) = builtin_in(name, interface) {
        Some((
            format_native_signature(builtin, false, true).0,
            builtin_summary(builtin),
        ))
    } else if let Some(entry) = prelude::types().get(name) {
        let kind = if entry.variants.is_empty() {
            "type"
        } else {
            "enum"
        };
        Some((format!("{kind} {name}"), entry.documentation))
    } else {
        None
    }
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
impl Symbol {
    fn local(
        name: String,
        ty: Option<Type>,
        span: Span,
        selection: Span,
        scope: Span,
        kind: SymbolKind,
    ) -> Self {
        Self {
            name,
            ty,
            span,
            selection,
            scope,
            kind,
            forward: true,
            root: false,
        }
    }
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
                    out.push(Symbol::local(
                        name.clone(),
                        None,
                        statement.span,
                        statement.name_span.unwrap_or(statement.span),
                        scope,
                        SymbolKind::Variable,
                    ));
                    block(body, scope, module, false, out);
                }
                StatementKind::Repeat { body, .. } => branch(body, statement.span, module, out),
                StatementKind::Match { cases, .. } => {
                    for case in cases {
                        let scope = body_span(&case.body, statement.span);
                        for name in &case.bindings {
                            out.push(Symbol::local(
                                name.clone(),
                                None,
                                statement.span,
                                Span::default(),
                                scope,
                                SymbolKind::Variable,
                            ));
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
            out.push(Symbol::local(
                parameter.name.clone(),
                signature
                    .and_then(|s| s.parameters.get(index))
                    .map(|p| p.ty.clone()),
                statement.span,
                parameter.name_span,
                statement.span,
                SymbolKind::Variable,
            ));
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

/// Source ranges that share a symbol, with a definition when it lives in this buffer.
#[derive(Default)]
pub struct SymbolOccurrences {
    pub definition: Option<Range<usize>>,
    pub ranges: Vec<Range<usize>>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum ExtraSymbol<'a> {
    External(&'a str),
    Variant(usize, &'a str),
    NativeVariant(&'a str, &'a str),
}

fn extra_group<'a>(
    extras: &mut BTreeMap<ExtraSymbol<'a>, usize>,
    groups: &mut Vec<SymbolOccurrences>,
    key: ExtraSymbol<'a>,
) -> usize {
    *extras.entry(key).or_insert_with(|| {
        groups.push(SymbolOccurrences::default());
        groups.len() - 1
    })
}

pub fn symbol_occurrences(
    source: &str,
    recovery: &Recovery,
    inputs: &[String],
    interface: Option<&crate::expression::Interface>,
) -> Vec<SymbolOccurrences> {
    use crate::parser::DeclarationKind;
    let module = &recovery.module;
    let mut symbols = collect_symbols(module, None, source.len());
    symbols.extend(
        recovery
            .declarations
            .iter()
            .filter(|declaration| declaration.kind == DeclarationKind::TypeParameter)
            .map(|d| {
                Symbol::local(
                    d.name.clone(),
                    None,
                    d.span,
                    d.span,
                    d.scope,
                    SymbolKind::TypeParameter,
                )
            }),
    );
    let mut bindings = BTreeMap::<&str, Vec<usize>>::new();
    let mut groups: Vec<_> = symbols
        .iter()
        .enumerate()
        .map(|(index, symbol)| {
            bindings.entry(&symbol.name).or_default().push(index);
            let range = symbol.selection.start..symbol.selection.end;
            let definition =
                (source.get(range.clone()) == Some(symbol.name.as_str())).then_some(range);
            SymbolOccurrences {
                ranges: definition.iter().cloned().collect(),
                definition,
            }
        })
        .collect();
    let resolve = |name: &str, offset: usize, type_only: bool| {
        bindings
            .get(name)?
            .iter()
            .copied()
            .filter(|&index| {
                let symbol = &symbols[index];
                let is_type = matches!(
                    symbol.kind,
                    SymbolKind::Enum | SymbolKind::TypeAlias | SymbolKind::TypeParameter
                );
                (!type_only || is_type)
                    && visible(symbol, offset)
                    && (symbol.forward || symbol.span.end <= offset)
            })
            .max_by_key(|&index| {
                let symbol = &symbols[index];
                (symbol.scope.start, symbol.selection.start)
            })
    };
    let mut extras = BTreeMap::new();
    for declaration in &recovery.declarations {
        if let DeclarationKind::EnumVariant(qualifier) = &declaration.kind
            && let Some(owner) = resolve(qualifier, declaration.span.start, true)
        {
            let index = extra_group(
                &mut extras,
                &mut groups,
                ExtraSymbol::Variant(owner, &declaration.name),
            );
            let range = declaration.span.start..declaration.span.end;
            groups[index].definition = Some(range.clone());
            groups[index].ranges.push(range);
        }
    }

    #[derive(Clone, Copy)]
    enum Use<'a> {
        Name(&'a str, bool),
        Member(&'a str, &'a str),
    }
    let mut record = |reference: Use<'_>, start: usize| {
        let name = match reference {
            Use::Name(name, _) | Use::Member(_, name) => name,
        };
        let range = start..start + name.len();
        let Some(token) = source.get(range.clone()).filter(|token| *token == name) else {
            return;
        };
        let group = match reference {
            Use::Name(name, type_only) => resolve(name, start, type_only).or_else(|| {
                let known = prelude::types().contains_key(name)
                    || !type_only
                        && (builtin_in(name, interface).is_some()
                            || prelude::values().contains_key(name)
                            || interface.is_some_and(|i| i.inputs.contains_key(name))
                            || inputs.iter().any(|input| input == name));
                known.then(|| extra_group(&mut extras, &mut groups, ExtraSymbol::External(token)))
            }),
            Use::Member(qualifier, name) => {
                if let Some(owner) = resolve(qualifier, start, false) {
                    extras.get(&ExtraSymbol::Variant(owner, name)).copied()
                } else if let Some((enum_name, enumeration)) =
                    prelude::types().get_key_value(qualifier)
                {
                    enumeration.variant(name).map(|(variant, _)| {
                        extra_group(
                            &mut extras,
                            &mut groups,
                            ExtraSymbol::NativeVariant(enum_name, variant),
                        )
                    })
                } else {
                    None
                }
            }
        };
        if let Some(group) = group {
            groups[group].ranges.push(range);
        }
    };
    let assignment = |statement: &Statement, record: &mut dyn FnMut(Use<'_>, usize)| {
        if let StatementKind::Assign { name, .. } = &statement.kind
            && let Some(span) = statement.name_span
        {
            record(Use::Name(name, false), span.start);
        }
    };
    for reference in &recovery.type_references {
        record(Use::Name(&reference.name, true), reference.span.start);
    }
    for reference in &recovery.member_references {
        record(
            Use::Member(&reference.qualifier, &reference.name),
            reference.start,
        );
    }
    for statement in &module.statements {
        statement.visit(&mut |statement| assignment(statement, &mut record));
        statement.visit_all_expressions(&mut |expression| match &expression.kind {
            ExprKind::Name(name) => record(Use::Name(name, false), expression.span.start),
            ExprKind::Function(declaration) => {
                declaration.visit(&mut |statement| assignment(statement, &mut record));
            }
            _ => {}
        });
    }
    for group in &mut groups {
        group.ranges.sort_unstable_by_key(|range| range.start);
        group.ranges.dedup();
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
                    Some((&recovery, &highlights)),
                    None,
                )
                .is_none()
            );
        }
    }
}
