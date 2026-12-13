//! Definition lookup shares parser locations, lexical symbols and checked method dispatch.
use super::*;
use crate::stdlib;

pub(crate) fn definition(
    workspace: &Workspace,
    uri: &str,
    position: &Value,
) -> Result<Value, String> {
    let (opened, offset) = workspace.doc_at(uri, position)?;
    let document = &opened.document;
    let Some((analysis, module)) = workspace.module(uri) else {
        return Ok(Value::Null);
    };
    let (len, syntax) = (document.text.len(), opened.syntax());
    let reference = syntax
        .type_references
        .iter()
        .find(|r| contains(r.span, offset));
    let named = |name: &str| {
        let targets: Vec<_> = definition_symbols(
            module,
            len,
            name,
            offset,
            &syntax.declarations,
            reference.is_some(),
        )
        .into_iter()
        .map(|s| location_json(uri, document, s.selection))
        .collect();
        if !targets.is_empty() {
            return targets;
        }
        if let Some((alias, member)) = name.split_once('.') {
            let targets = imported(workspace, analysis, module, alias, Some(member));
            if !targets.is_empty() {
                return targets;
            }
        }
        stdlib::location(name).into_iter().collect()
    };
    let expr = reference
        .is_none()
        .then(|| expression_at(&module.ast, offset))
        .flatten();
    let argument = (reference.is_none() && expr.is_none())
        .then(|| call_position(analysis, module, offset))
        .flatten()
        .and_then(|call| {
            let name = call.named.as_ref()?;
            let on_label = call.value.is_some_and(|s| offset < s.start)
                && syntax.highlights.iter().any(|h| {
                    h.start <= offset && offset < h.end && &document.text[h.start..h.end] == name
                });
            on_label
                .then(|| {
                    stdlib::location(resolve_native(module, len, &call.callee, offset)?.0.name)
                })
                .flatten()
        });
    let mut targets = if let Some(target) = argument {
        vec![target]
    } else if let Some(reference) = reference {
        named(&reference.name)
    } else if let Some(expr) = expr {
        if let Some(builtin) = native_method(module, len, &expr, offset) {
            stdlib::location(builtin.name).into_iter().collect()
        } else {
            match expr.kind {
                ExprKind::Name(name) => named(&name),
                ExprKind::Member(base, name) => match base.kind {
                    ExprKind::Name(alias) => named(&format!("{alias}.{name}")),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            }
        }
    } else if let Some(h) = syntax.highlights.iter().find(|h| {
        h.start <= offset
            && offset < h.end
            && matches!(h.kind.as_ref(), "tag" | "type" | "variable" | "function")
    }) {
        named(&document.text[h.start..h.end])
    } else {
        Vec::new()
    };
    if targets.is_empty()
        && syntax
            .highlights
            .iter()
            .any(|h| h.start <= offset && offset < h.end && h.kind.as_ref() == "string")
        && let Some(alias) = module.ast.statements.iter().find_map(|s| match &s.kind {
            StatementKind::Import { alias, .. } if contains(s.span, offset) => Some(alias),
            _ => None,
        })
    {
        targets = imported(workspace, analysis, module, alias, None);
    }
    Ok(match targets.len() {
        0 => Value::Null,
        1 => targets.pop().expect("one definition"),
        _ => json!(targets),
    })
}

fn imported(
    workspace: &Workspace,
    analysis: &crate::workspace::Analysis,
    module: &AnalyzedModule,
    alias: &str,
    member: Option<&str>,
) -> Vec<Value> {
    let Some((imported, uri, source)) = imported_source(workspace, analysis, module, alias) else {
        return Vec::new();
    };
    let doc = Document::new(source, 0);
    if let Some(name) = member {
        definition_symbols(imported, doc.text.len(), name, doc.text.len(), &[], false)
            .into_iter()
            .filter(|s| s.root)
            .map(|s| location_json(&uri, &doc, s.selection))
            .collect()
    } else {
        vec![location_json(&uri, &doc, Span::default())]
    }
}

pub(super) fn imported_source<'a>(
    workspace: &Workspace,
    analysis: &'a crate::workspace::Analysis,
    module: &AnalyzedModule,
    alias: &str,
) -> Option<(&'a AnalyzedModule, String, String)> {
    let path = module.ast.statements.iter().find_map(|s| match &s.kind {
        StatementKind::Import { path, alias: a } if a == alias => Some(path),
        _ => None,
    })?;
    let source = ebi_lang::source::resolve(&analysis.entry, path).ok()?;
    let imported = analysis.modules.get(&source)?;
    let uri = workspace.uri_for_path(&analysis.root.join(&source)).ok()?;
    Some((imported, uri.clone(), workspace.document_text(&uri)?))
}

fn definition_symbols(
    module: &AnalyzedModule,
    length: usize,
    name: &str,
    offset: usize,
    declarations: &[ebi_lang::parser::Declaration],
    type_context: bool,
) -> Vec<Symbol> {
    use ebi_lang::parser::DeclarationKind;
    let qualified = name.rsplit_once('.');
    let extra = declarations.iter().filter_map(|d| {
        let is_variant = match &d.kind {
            DeclarationKind::TypeParameter if d.name == name => false,
            DeclarationKind::EnumVariant(q)
                if qualified.is_some_and(|(p, m)| d.name == m && q.as_ref() == p) =>
            {
                true
            }
            _ => return None,
        };
        Some(Symbol {
            name: name.into(),
            ty: None,
            span: d.span,
            selection: d.span,
            scope: d.scope,
            kind: if is_variant {
                SymbolKind::EnumVariant
            } else {
                SymbolKind::TypeParameter
            },
            forward: true,
            root: is_variant,
        })
    });
    let is_type = |k| {
        matches!(
            k,
            SymbolKind::Module
                | SymbolKind::Enum
                | SymbolKind::TypeAlias
                | SymbolKind::TypeParameter
        )
    };
    let Some(symbol) = select_symbol(
        symbols(module, length)
            .into_iter()
            .chain(extra)
            .filter(|s| !type_context || is_type(s.kind)),
        name,
        offset,
    )
    .filter(|s| s.selection.end > s.selection.start) else {
        return Vec::new();
    };
    if symbol
        .ty
        .as_ref()
        .is_some_and(|ty| ty.signatures().len() > 1)
    {
        symbols(module, length)
            .into_iter()
            .filter(|c| c.kind == SymbolKind::Function && c.name == name && c.scope == symbol.scope)
            .collect()
    } else {
        vec![symbol]
    }
}
