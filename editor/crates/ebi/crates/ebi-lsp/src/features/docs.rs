//! Markdown documentation from the parser's comment spans.
use super::*;
use crate::workspace::Analysis;
pub(super) use ebi_lang::documentation::Documentation as Docs;

pub(super) fn markdown(text: &str) -> Option<String> {
    Docs::parse(text).markdown(true)
}

pub(super) fn declaration(module: &Module, source: &str, symbol: &Symbol) -> Option<Docs> {
    if symbol.kind != SymbolKind::Function {
        return None;
    }
    let mut next = symbol.span.start;
    let end = module.comments.partition_point(|span| span.end <= next);
    let mut lines = Vec::new();
    for span in module.comments[..end].iter().rev() {
        let between = source.get(span.end..next)?;
        let line_start = source[..span.start]
            .rfind('\n')
            .map_or(0, |index| index + 1);
        if between.trim_matches([' ', '\t', '\r']) != "\n"
            || !source[line_start..span.start].trim().is_empty()
        {
            break;
        }
        let line = source.get(span.start + 1..span.end)?;
        let line = line.strip_prefix('#').unwrap_or(line);
        lines.push(line.strip_prefix(' ').unwrap_or(line));
        next = span.start;
    }
    if lines.is_empty() {
        return None;
    }
    Some(Docs::from_lines(lines.into_iter().rev()))
}

/// Return documented clauses of the resolved source callable in declaration order.
pub(super) fn callable(
    workspace: &Workspace,
    analysis: &Analysis,
    module: &AnalyzedModule,
    source: &str,
    callee: &Expr,
) -> Vec<(Signature, Docs)> {
    let offset = callee.span.start;
    match &callee.kind {
        ExprKind::Name(name) => clauses(module, source, name, offset),
        ExprKind::Member(base, name) => {
            let ExprKind::Name(alias) = &base.kind else {
                return Vec::new();
            };
            if !find_symbol(module, source.len(), alias, offset)
                .is_some_and(|symbol| symbol.kind == SymbolKind::Module)
            {
                return Vec::new();
            }
            let Some((module, uri)) =
                navigation::imported_module(workspace, analysis, module, alias)
            else {
                return Vec::new();
            };
            let Some(source) = workspace.document_text(&uri) else {
                return Vec::new();
            };
            clauses(module, &source, name, source.len())
        }
        _ => Vec::new(),
    }
}

pub(super) fn clauses(
    module: &AnalyzedModule,
    source: &str,
    name: &str,
    offset: usize,
) -> Vec<(Signature, Docs)> {
    let symbols = symbols(module, source.len());
    let Some(scope) = select_symbol(&symbols, name, offset)
        .filter(|symbol| symbol.kind == SymbolKind::Function)
        .map(|symbol| symbol.scope)
    else {
        return Vec::new();
    };
    symbols
        .into_iter()
        .filter(|symbol| {
            symbol.kind == SymbolKind::Function && symbol.name == name && symbol.scope == scope
        })
        .filter_map(|symbol| {
            Some((
                declaration_signature(module, name, symbol.span)?.clone(),
                declaration(&module.ast, source, &symbol)?,
            ))
        })
        .collect()
}
