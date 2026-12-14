//! Navigation and completion consume the compiler AST and checked type metadata.
use crate::{text::Document, workspace::Workspace};
use ebi_lang::{
    AnalyzedModule,
    ast::{Expr, ExprKind, Module, StatementKind},
    core::{Signature, Span, Type},
    editing::{
        Symbol, SymbolKind, binding_prefix, builtin_short_name, declaration_signature,
        highlight_at, is_ident_char, markup_attribute_value, non_code, select_symbol,
        symbol_precedence, symbols, visible,
    },
    prelude,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

mod docs;
mod markup;
mod navigation;

pub(crate) use ebi_lang::editing::native_signature;
pub(crate) use navigation::definition;

#[repr(u8)]
#[derive(Clone, Copy)]
pub(super) enum Kind {
    Method = 2,
    Fn = 3,
    Field = 5,
    Var = 6,
    Class = 7,
    Prop = 10,
    Val = 12,
    Enum = 20,
    Const = 21,
}

fn completion_list(items: Vec<Value>) -> Value {
    json!({"isIncomplete":false,"items":items})
}
fn location_json(uri: &str, doc: &Document, span: Span) -> Value {
    json!({"uri":uri,"range":doc.range(span)})
}
fn markdown(value: impl AsRef<str>) -> Value {
    json!({"kind":"markdown","value":value.as_ref()})
}
fn text_edit(doc: &Document, span: Span, text: impl Into<String>) -> Value {
    json!({"range":doc.range(span),"newText":text.into()})
}
fn hover_json(doc: &Document, span: Span, contents: impl AsRef<str>) -> Value {
    json!({"contents":markdown(contents),"range":doc.range(span)})
}
pub(super) fn item(
    label: impl Into<String>,
    kind: Kind,
    detail: impl AsRef<str>,
    docs: Option<String>,
) -> Value {
    let mut item = json!({"label":label.into(),"kind":kind as u8});
    let detail = detail.as_ref();
    if !detail.is_empty() {
        item["detail"] = detail.into();
    }
    with_docs(item, docs)
}
const SNIPPET_FORMAT: u8 = 2;
const INLAY_TYPE: u8 = 1;

pub(super) fn edit_item(
    mut item: Value,
    range: &Value,
    text: impl Into<String>,
    snippet: bool,
) -> Value {
    item["textEdit"] = json!({"range": range, "newText": text.into()});
    if snippet {
        item["insertTextFormat"] = json!(SNIPPET_FORMAT);
    }
    item
}
fn span_within(outer: Span, inner: Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

pub(crate) fn append_hover(hover: &mut Value, document: &Document, span: Span, detail: String) {
    if detail.is_empty() {
        return;
    }
    if hover.is_null() {
        *hover = hover_json(document, span, detail);
    } else if let Some(value) = hover["contents"]["value"].as_str() {
        hover["contents"]["value"] = format!("{value}\n\n{detail}").into();
    }
}

fn with_docs(mut item: Value, documentation: Option<impl AsRef<str>>) -> Value {
    if let Some(documentation) = documentation {
        item["documentation"] = markdown(documentation);
    }
    item
}

fn join_docs(sections: impl Iterator<Item = String>) -> Option<String> {
    let docs: Vec<_> = sections.collect();
    (!docs.is_empty()).then(|| docs.join("\n\n---\n\n"))
}

fn candidate_docs(candidates: &[(Signature, docs::Docs)]) -> Option<String> {
    join_docs(
        candidates
            .iter()
            .filter_map(|(_, docs)| docs.markdown(true)),
    )
}

fn param_at<'a, T>(
    items: &'a [T],
    name: Option<&str>,
    idx: usize,
    key: impl Fn(&T) -> &str,
) -> Option<&'a T> {
    match name {
        Some(name) => items.iter().find(|p| key(p) == name),
        None => items.get(idx),
    }
}

fn static_value_items(doc: &Document, span: Span, expected: &Type, color: bool) -> Option<Value> {
    let values = ebi_lang::editing::static_values(expected, color);
    (!values.is_empty()).then(|| {
        let (detail, range) = (expected.to_string(), doc.range(span));
        completion_list(
            values
                .into_iter()
                .map(|v| {
                    let q = ebi_lang::core::template::quote_string(&v);
                    edit_item(item(&q, Kind::Enum, &detail, None), &range, q, false)
                })
                .collect(),
        )
    })
}

pub(crate) fn formatting(
    workspace: &Workspace,
    uri: &str,
    options: &Value,
) -> Result<Value, String> {
    let doc = &workspace.open_doc(uri)?.document;
    let defaults = ebi_lang::formatter::FormatOptions::default();
    let tab_size = options["tabSize"]
        .as_u64()
        .unwrap_or(defaults.indent_width as u64);
    let options = ebi_lang::formatter::FormatOptions {
        indent_width: usize::try_from(tab_size).map_err(|_| "tabSize exceeds platform limits")?,
        use_tabs: options["insertSpaces"].as_bool() == Some(false),
        ..defaults
    };
    let formatted = ebi_lang::formatter::format_source(
        uri,
        &doc.text,
        options,
        ebi_lang::Limits::default().max_parse_steps,
    )
    .map_err(|e| format!("{}: {}", e.code, e.message))?;
    if formatted == doc.text {
        return Ok(json!([]));
    }
    let full = Span {
        start: 0,
        end: doc.text.len(),
        ..Default::default()
    };
    Ok(json!([text_edit(doc, full, formatted)]))
}

fn find_symbol(module: &AnalyzedModule, len: usize, name: &str, offset: usize) -> Option<Symbol> {
    select_symbol(symbols(module, len), name, offset)
}

fn symbol_display_type(module: &AnalyzedModule, sym: &Symbol) -> Option<Type> {
    (sym.kind == SymbolKind::Function)
        .then(|| declaration_signature(module, &sym.name, sym.span))
        .flatten()
        .map(|sig| Type::Function(sig.clone()))
        .or_else(|| sym.ty.clone())
}

fn module_at<'a>(
    ws: &'a Workspace,
    uri: &str,
    pos: &Value,
) -> Option<(&'a AnalyzedModule, usize, usize)> {
    let (opened, offset) = ws.doc_at(uri, pos).ok()?;
    Some((ws.module(uri)?.1, opened.document.text.len(), offset))
}

fn smallest_expr(
    module: &Module,
    offset: usize,
    mut predicate: impl FnMut(&Expr) -> bool,
) -> Option<Expr> {
    let mut best: Option<Expr> = None;
    for statement in &module.statements {
        statement.visit_all_expressions(&mut |expr| {
            if !expr.span.is_empty()
                && expr.span.contains_end(offset)
                && predicate(expr)
                && best.as_ref().is_none_or(|b| expr.span.len() < b.span.len())
            {
                best = Some(expr.clone());
            }
        });
    }
    best
}

fn expression_at(module: &Module, offset: usize) -> Option<Expr> {
    smallest_expr(module, offset, |expr| {
        matches!(expr.kind, ExprKind::Name(_) | ExprKind::Member(_, _))
            && !matches!(&expr.kind, ExprKind::Member(base, _) if offset < base.span.end)
    })
}

fn native_method(
    module: &AnalyzedModule,
    len: usize,
    callee: &Expr,
    offset: usize,
) -> Option<&'static prelude::Builtin> {
    if let Some(canonical) = module
        .checked
        .native_methods
        .get(&(callee.span.start, callee.span.end))
    {
        return prelude::builtin(&canonical.name);
    }
    if let ExprKind::Member(base, name) = &callee.kind
        && let Some(receiver) = argument_type(module, len, base, offset)
    {
        return prelude::methods_for(&receiver).find(|b| builtin_short_name(b) == name);
    }
    None
}

fn resolve_native(
    module: &AnalyzedModule,
    len: usize,
    callee: &Expr,
    offset: usize,
) -> Option<(&'static prelude::Builtin, bool)> {
    match &callee.kind {
        ExprKind::Name(name) => prelude::builtin(name).map(|b| (b, false)),
        _ => native_method(module, len, callee, offset).map(|b| (b, true)),
    }
}

fn ty(module: &AnalyzedModule, len: usize, name: &str, offset: usize) -> Option<Type> {
    find_symbol(module, len, name, offset)
        .and_then(|s| s.ty)
        .or_else(|| prelude::values().get(name).map(|v| v.value.ty()))
}

fn callable_type(
    module: &AnalyzedModule,
    len: usize,
    callee: &Expr,
    offset: usize,
) -> Option<(String, Type)> {
    match &callee.kind {
        ExprKind::Name(name) => Some((name.clone(), ty(module, len, name, offset)?)),
        ExprKind::Member(base, name) => {
            let ExprKind::Name(base) = &base.kind else {
                return None;
            };
            let Type::Record(mut fields) = ty(module, len, base, offset)? else {
                return None;
            };
            Some((format!("{base}.{name}"), fields.remove(name)?))
        }
        _ => None,
    }
}

fn argument_value(expr: &Expr) -> Option<ebi_lang::core::Value> {
    use ebi_lang::core::{Number, TemplatePart, Value};
    match &expr.kind {
        ExprKind::String(v) => Some(Value::String(v.clone().into())),
        ExprKind::Number(v) => Some(Value::Number(Number::parse(v).ok()?)),
        ExprKind::Bool(v) => Some(Value::Bool(*v)),
        ExprKind::Template(parts) => {
            let mut text = String::new();
            for part in parts {
                let TemplatePart::Text(v) = part else {
                    return None;
                };
                text.push_str(v);
            }
            Some(Value::String(text.into()))
        }
        _ => None,
    }
}

fn argument_type(module: &AnalyzedModule, len: usize, expr: &Expr, offset: usize) -> Option<Type> {
    module
        .checked
        .result_types
        .get(&(expr.span.start, expr.span.end))
        .cloned()
        .or_else(|| callable_type(module, len, expr, offset).map(|(_, ty)| ty))
        .or_else(|| argument_value(expr).map(|v| v.ty()))
}

fn signature_cost(
    module: &AnalyzedModule,
    len: usize,
    call: &CallPosition,
    signature: &Signature,
    offset: usize,
    skip_active: bool,
) -> Option<(usize, usize)> {
    use ebi_lang::core::math::cast::Cast;
    let (mut positional, mut cost) = (0, (0, 0));
    for (index, (label, value)) in call.arguments.iter().enumerate() {
        let param = param_at(&signature.parameters, label.as_deref(), positional, |p| {
            &p.name
        });
        positional += usize::from(label.is_none());
        if skip_active && index == call.index {
            continue;
        }
        let expected = &param?.ty;
        if expected.unresolved() {
            continue;
        }
        let actual = match argument_value(value) {
            Some(value) => {
                if ebi_lang::core::validate_value(expected, &value).is_ok() {
                    continue;
                }
                match value {
                    ebi_lang::core::Value::String(text) => Type::StringLiteral(text),
                    value => value.ty(),
                }
            }
            None => {
                let Some(actual) = argument_type(module, len, value, offset) else {
                    continue;
                };
                if expected.overlaps(&actual) {
                    continue;
                }
                actual
            }
        };
        let (casts, text) = Cast::cheapest(expected, &actual)?.cost();
        cost = (cost.0 + casts, cost.1 + text);
    }
    Some(cost)
}

fn literal_completion(
    ws: &Workspace,
    uri: &str,
    offset: usize,
    syntax: &crate::workspace::Syntax,
) -> Option<Value> {
    if highlight_at(&syntax.highlights, offset, false).is_some_and(|s| s.kind.as_ref() == "comment")
    {
        return None;
    }
    let doc = &ws.documents.get(uri)?.document;
    let ((expected, color), span) = syntax
        .markup
        .iter()
        .rev()
        .find_map(|o| markup_attribute_value(o, offset).map(|(p, s)| ((p.ty.clone(), false), s)))
        .or_else(|| {
            let (analysis, module) = ws.module(uri)?;
            let call = call_position(analysis, module, offset)?;
            let len = doc.text.len();
            let expected = if let Some((native, recv)) =
                resolve_native(module, len, &call.callee, offset)
            {
                let p = param_at(
                    native
                        .parameters
                        .get(usize::from(recv)..)
                        .unwrap_or_default(),
                    call.named.as_deref(),
                    call.index,
                    |p| p.name,
                )?;
                (p.ty.clone(), native.name == "Color")
            } else {
                let (_, callable) = callable_type(module, len, &call.callee, offset)?;
                let ty = Type::union(
                    callable
                        .signatures()
                        .iter()
                        .filter(|s| signature_cost(module, len, &call, s, offset, true).is_some())
                        .filter_map(|s| {
                            param_at(&s.parameters, call.named.as_deref(), call.index, |p| {
                                &p.name
                            })
                            .map(|p| p.ty.clone())
                        }),
                )
                .ok()?;
                (ty, false)
            };
            Some((
                expected,
                call.value.unwrap_or(Span {
                    start: offset,
                    end: offset,
                    ..Default::default()
                }),
            ))
        })?;
    span.contains_end(offset)
        .then(|| static_value_items(doc, span, &expected, color))
        .flatten()
}

pub(crate) fn completion(
    ws: &Workspace,
    uri: &str,
    pos: &Value,
    trigger: Option<&str>,
) -> Result<Value, String> {
    let (opened, offset) = ws.doc_at(uri, pos)?;
    let (doc, syntax) = (&opened.document, opened.syntax());
    if let Some(items) = markup::completion(doc, &syntax, offset, ws.snippet_support)
        .or_else(|| literal_completion(ws, uri, offset, &syntax))
    {
        return Ok(items);
    }
    if non_code(&syntax.highlights, offset) || trigger.is_some_and(|c| c != ".") {
        return Ok(completion_list(vec![]));
    }
    let mut items = BTreeMap::new();
    if let Some((analysis, module)) = ws.module(uri) {
        let len = doc.text.len();
        let mut locals = BTreeMap::<_, Vec<_>>::new();
        for symbol in symbols(module, len)
            .into_iter()
            .filter(|s| visible(s, offset))
        {
            locals.entry(symbol.name.clone()).or_default().push(symbol);
        }
        for (name, decls) in locals {
            let sym = decls
                .iter()
                .min_by_key(|s| symbol_precedence(s))
                .expect("nonempty declarations");
            let docs = join_docs(
                decls
                    .iter()
                    .filter(|d| d.kind == sym.kind && d.scope == sym.scope)
                    .filter_map(|d| docs::declaration(&module.ast, &doc.text, d)?.markdown(true)),
            );
            let detail = sym
                .ty
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_else(|| "declared in this scope".into());
            let kind = if sym.kind == SymbolKind::Function {
                Kind::Fn
            } else {
                Kind::Var
            };
            items.insert(name.clone(), item(name, kind, detail, docs));
        }
        if let Some(before_dot) = doc.text[..offset]
            .trim_end_matches(is_ident_char)
            .strip_suffix('.')
        {
            let base = &before_dot[before_dot.trim_end_matches(is_ident_char).len()..];
            if let Some(receiver) = ty(module, len, base, offset) {
                let mut members: Vec<_> = prelude::methods_for(&receiver)
                    .map(|b| {
                        item(
                            builtin_short_name(b),
                            Kind::Method,
                            native_signature(b, true).0,
                            docs::markdown(b.documentation),
                        )
                    })
                    .collect();
                if let Type::Record(fields) = &receiver {
                    let imported = find_symbol(module, len, base, offset)
                        .filter(|s| s.kind == SymbolKind::Module)
                        .and_then(|_| navigation::imported_source(ws, analysis, module, base));
                    members.extend(fields.iter().map(|(name, ty)| {
                        let docs = match &imported {
                            Some((m, _, src)) => {
                                candidate_docs(&docs::clauses(m, src, name, src.len()))
                            }
                            None => prelude::documentation(&format!("{base}.{name}"))
                                .and_then(docs::markdown),
                        };
                        let kind = if ty.signatures().is_empty() {
                            Kind::Field
                        } else {
                            Kind::Fn
                        };
                        item(name, kind, ty.to_string(), docs)
                    }));
                }
                if matches!(receiver, Type::DataFrame { .. }) {
                    members.push(item("columns", Kind::Field, "List<String>", None));
                }
                return Ok(completion_list(members));
            }
        }
    }
    let prelude_items = prelude::builtins()
        .iter()
        .map(|b| {
            (
                b.name,
                Kind::Fn,
                native_signature(b, false).0,
                b.documentation,
            )
        })
        .chain(prelude::types().iter().map(|(&name, def)| {
            let detail = def
                .definition
                .instantiate(vec![])
                .map(|t| t.to_string())
                .unwrap_or_else(|_| format!("type {name}"));
            (name, Kind::Class, detail, def.documentation)
        }))
        .chain(
            prelude::values()
                .iter()
                .map(|(&name, v)| (name, Kind::Const, v.value.ty().to_string(), v.documentation)),
        );
    for (name, kind, detail, doc) in prelude_items {
        items
            .entry(name.into())
            .or_insert_with(|| item(name, kind, detail, docs::markdown(doc)));
    }
    Ok(completion_list(items.into_values().collect()))
}

pub(crate) fn reflected_at(
    ws: &Workspace,
    uri: &str,
    pos: &Value,
) -> Option<std::sync::Arc<ebi_lang::core::reflection::Declaration>> {
    let (module, len, offset) = module_at(ws, uri, pos)?;
    let symbol = symbols(module, len)
        .into_iter()
        .find(|s| s.selection.contains(offset))
        .or_else(|| match expression_at(&module.ast, offset)?.kind {
            ExprKind::Name(name) => find_symbol(module, len, &name, offset),
            _ => None,
        });
    module
        .checked
        .reflected
        .values()
        .find(|i| {
            i.span.contains(offset)
                || symbol
                    .as_ref()
                    .is_some_and(|s| s.name == i.name && span_within(s.span, i.span))
        })
        .cloned()
}

#[derive(Clone)]
pub(crate) struct AnimationLocation {
    pub span: Span,
    pub binding: Option<String>,
}

impl AnimationLocation {
    pub(crate) fn matches(&self, origin: &ebi_lang::core::plan::Origin) -> bool {
        origin.location.span == self.span
            || self.binding.as_ref().is_some_and(|name| {
                origin.binding.as_deref() == Some(name.as_str())
                    && span_within(self.span, origin.location.span)
            })
    }
}

pub(crate) fn animation_at(ws: &Workspace, uri: &str, pos: &Value) -> Option<AnimationLocation> {
    let (module, len, offset) = module_at(ws, uri, pos)?;
    if let Some(s) = symbols(module, len)
        .into_iter()
        .find(|s| s.selection.contains(offset) && s.ty == Some(Type::Animation))
    {
        return Some(AnimationLocation {
            span: s.span,
            binding: Some(s.name),
        });
    }
    let expr = smallest_expr(&module.ast, offset, |e| {
        let selected = match &e.kind {
            ExprKind::Call { callee, .. } => callee.span.contains(offset),
            ExprKind::Name(_) => e.span.contains(offset),
            _ => false,
        };
        selected
            && module.checked.result_types.get(&(e.span.start, e.span.end))
                == Some(&Type::Animation)
    })?;
    if let ExprKind::Name(name) = &expr.kind
        && let Some(sym) = find_symbol(module, len, name, offset)
    {
        Some(AnimationLocation {
            span: sym.span,
            binding: Some(name.clone()),
        })
    } else {
        Some(AnimationLocation {
            span: expr.span,
            binding: None,
        })
    }
}

pub(crate) fn animation_sizes<'a>(
    receipts: impl Iterator<Item = &'a ebi_lang::core::plan::Receipt>,
) -> Vec<String> {
    const MAX_CONTEXTS: usize = 16;
    let mut sizes = BTreeMap::<String, usize>::new();
    for receipt in receipts {
        let mut summary = format!(
            "Duration: **{}**; sizing: `{}`",
            receipt.resolved, receipt.requested
        );
        if let Some(parent) = receipt.parent {
            summary.push_str(&format!(
                "; parent: **{}**",
                ebi_lang::core::plan::Extent::Finite(parent)
            ));
        }
        *sizes.entry(summary).or_default() += 1;
    }
    let count = sizes.len();
    let mut descriptions: Vec<_> = sizes
        .into_iter()
        .take(MAX_CONTEXTS)
        .map(|(s, n)| {
            if n > 1 {
                format!("{s} ({n} placements)")
            } else {
                s
            }
        })
        .collect();
    if count > MAX_CONTEXTS {
        descriptions.push(format!(
            "{} additional sizing contexts",
            count - MAX_CONTEXTS
        ));
    }
    descriptions
}

pub(crate) fn animation_hover(ws: &mut Workspace, uri: &str, pos: &Value, hover: &mut Value) {
    let Some(location) = animation_at(ws, uri, pos) else {
        return;
    };
    let source = ws.module(uri).map(|(a, _)| a.entry.clone());
    let Some(layout) = ws.animation_layout(uri) else {
        return;
    };
    let descriptions = animation_sizes(layout.receipts.iter().filter(|r| {
        r.origin.as_ref().is_some_and(|o| {
            source.as_deref() == Some(o.location.source.as_ref()) && location.matches(o)
        })
    }));
    let detail = if descriptions.is_empty() {
        layout.constraint.unwrap_or_default().to_owned()
    } else {
        descriptions.join("\n\n")
    };
    append_hover(hover, &ws.documents[uri].document, location.span, detail);
}

pub(crate) fn hover(ws: &Workspace, uri: &str, pos: &Value) -> Result<Value, String> {
    let (opened, offset) = ws.doc_at(uri, pos)?;
    let (doc, syntax) = (&opened.document, opened.syntax());
    if let Some((b, span)) = markup::native_tag_at(&syntax, offset)
        && let Some(docs) = docs::markdown(b.documentation)
    {
        return Ok(hover_json(
            doc,
            span,
            format!("```ebi\n{}\n```\n\n{docs}", native_signature(b, false).0),
        ));
    }
    if let Some((opening, span)) = markup::attribute_position(&syntax, offset)
        && let Some(attr) = opening
            .attributes
            .iter()
            .find(|a| a.utility && a.span == span)
    {
        let value = ebi_lang::utilities::describe(&opening.name, &attr.name)
            .map(|u| u.markdown())
            .unwrap_or_else(std::convert::identity);
        return Ok(hover_json(doc, span, value));
    }
    let Some((analysis, module)) = ws.module(uri) else {
        return Ok(Value::Null);
    };
    let len = doc.text.len();
    let decl = symbols(module, len).into_iter().find(|s| {
        s.selection.contains(offset)
            && doc.text.get(s.selection.start..s.selection.end) == Some(s.name.as_str())
    });
    let (label, documentation, range) = if let Some(sym) = decl {
        let docs = docs::declaration(&module.ast, &doc.text, &sym).and_then(|d| d.markdown(true));
        let label = symbol_display_type(module, &sym)
            .map(|ty| format!("{}: {ty}", sym.name))
            .unwrap_or(sym.name);
        (Some(label), docs, sym.selection)
    } else if let Some(expr) = expression_at(&module.ast, offset) {
        let (label, docs) = if let Some(b) = native_method(module, len, &expr, offset) {
            (
                Some(native_signature(b, true).0),
                docs::markdown(b.documentation),
            )
        } else {
            let docs = candidate_docs(&docs::callable(ws, analysis, module, &doc.text, &expr));
            let callable = callable_type(module, len, &expr, offset);
            let (nlabel, ndocs) = match &expr.kind {
                ExprKind::Name(n) if find_symbol(module, len, n, offset).is_none() => (
                    prelude::builtin(n).map(|b| native_signature(b, false).0),
                    prelude::documentation(n),
                ),
                ExprKind::Member(base, name) => match &base.kind {
                    ExprKind::Name(b) if find_symbol(module, len, b, offset).is_none() => {
                        (None, prelude::documentation(&format!("{b}.{name}")))
                    }
                    _ => (None, None),
                },
                _ => (None, None),
            };
            (
                nlabel.or_else(|| callable.map(|(n, ty)| format!("{n}: {ty}"))),
                docs.or_else(|| ndocs.and_then(docs::markdown)),
            )
        };
        (label, docs, expr.span)
    } else if let Some(r) = syntax
        .type_references
        .iter()
        .find(|r| r.span.contains(offset))
        && find_symbol(module, len, &r.name, offset).is_none()
    {
        (
            Some(r.name.clone()),
            prelude::documentation(&r.name).and_then(docs::markdown),
            r.span,
        )
    } else {
        return Ok(Value::Null);
    };
    let mut contents = label
        .map(|l| format!("```ebi\n{l}\n```"))
        .unwrap_or_default();
    if let Some(docs) = documentation {
        if !contents.is_empty() {
            contents.push_str("\n\n");
        }
        contents.push_str(&docs);
    }
    Ok(if contents.is_empty() {
        Value::Null
    } else {
        hover_json(doc, range, contents)
    })
}

pub(crate) fn document_symbols(ws: &Workspace, uri: &str) -> Result<Value, String> {
    let doc = &ws.open_doc(uri)?.document;
    let Some((_, module)) = ws.module(uri) else {
        return Ok(json!([]));
    };
    Ok(json!(
        symbols(module, doc.text.len())
            .into_iter()
            .filter(|s| s.root)
            .map(|s| {
                let detail = symbol_display_type(module, &s).map(|t| t.to_string()).unwrap_or_default();
                let kind: u8 = match s.kind {
                    SymbolKind::Module => 2,
                    SymbolKind::Enum => 10,
                    SymbolKind::Function => 12,
                    SymbolKind::Variable => 13,
                    SymbolKind::Constant => 14,
                    SymbolKind::EnumVariant => 22,
                    SymbolKind::TypeAlias | SymbolKind::TypeParameter => 26,
                };
                json!({"name":s.name,"kind":kind,"detail":detail,"range":doc.range(s.span),"selectionRange":doc.range(s.selection)})
            })
            .collect::<Vec<_>>()
    ))
}

struct CallPosition {
    span: Span,
    arguments: ebi_lang::ast::CallArguments,
    callee: Expr,
    index: usize,
    named: Option<String>,
    value: Option<Span>,
}

fn call_position(
    analysis: &crate::workspace::Analysis,
    module: &AnalyzedModule,
    offset: usize,
) -> Option<CallPosition> {
    if let Some(Expr {
        kind: ExprKind::Call { callee, args, .. },
        span,
        ..
    }) = smallest_expr(
        &module.ast,
        offset,
        |e| matches!(&e.kind, ExprKind::Call { callee, .. } if callee.span.end > callee.span.start),
    ) {
        let index = args
            .iter()
            .position(|(_, v)| offset <= v.span.end)
            .unwrap_or(args.len());
        Some(CallPosition {
            callee: *callee,
            index,
            named: args.get(index).and_then(|(n, _)| n.clone()),
            value: args.get(index).map(|(_, v)| v.span),
            span,
            arguments: args,
        })
    } else {
        analysis
            .pending_calls
            .iter()
            .filter(|p| p.span.contains_end(offset))
            .min_by_key(|p| p.span.len())
            .map(|p| CallPosition {
                callee: p.callee.clone(),
                span: p.span,
                arguments: Default::default(),
                index: p.argument,
                named: p.argument_name.clone(),
                value: p.argument_span,
            })
    }
}

pub(crate) fn signature(ws: &Workspace, uri: &str, pos: &Value) -> Result<Value, String> {
    let (opened, offset) = ws.doc_at(uri, pos)?;
    let doc = &opened.document;
    let Some((analysis, module)) = ws.module(uri) else {
        return Ok(Value::Null);
    };
    let Some(call) = call_position(analysis, module, offset) else {
        return Ok(Value::Null);
    };
    let len = doc.text.len();
    let mut active_sig = 0;
    let entries = if let Some((builtin, receiver)) =
        resolve_native(module, len, &call.callee, offset)
    {
        let documentation = docs::Docs::parse(builtin.documentation);
        let (_, mut parameters) = native_signature(builtin, receiver);
        let bindings = module
            .checked
            .call_types
            .get(&(call.span.start, call.span.end));
        for (index, (name, label)) in parameters.iter_mut().enumerate() {
            if builtin.parameters[index + usize::from(receiver)].ty != Type::Unknown {
                continue;
            }
            let arg = call
                .arguments
                .iter()
                .find(|(k, _)| k.as_ref() == Some(name))
                .or_else(|| {
                    call.arguments
                        .iter()
                        .filter(|(k, _)| k.is_none())
                        .nth(index)
                });
            if let Some((_, arg)) = arg
                && let Some(mut actual) = argument_type(module, len, arg, offset)
            {
                if let Some(bindings) = bindings {
                    for sig in actual.signatures_mut() {
                        for p in &mut sig.parameters {
                            p.ty = p.ty.substitute(bindings);
                        }
                        *sig.result = sig.result.substitute(bindings);
                        sig.generics.retain(|g| !bindings.contains_key(&g.name));
                    }
                }
                *label = format!("{name}: {actual}");
            }
        }
        let name = if receiver {
            builtin_short_name(builtin)
        } else {
            builtin.name
        };
        let result = module
            .checked
            .result_types
            .get(&(call.span.start, call.span.end))
            .or_else(|| (builtin.result != Type::Unknown).then_some(&builtin.result));
        let args = parameters
            .iter()
            .map(|(_, l)| l.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let label = format!(
            "{name}({args}){}",
            result.map(|ty| format!(" -> {ty}")).unwrap_or_default()
        );
        vec![signature_information(
            label,
            &parameters,
            &call,
            Some(&documentation),
        )]
    } else {
        let Some((name, callable)) = callable_type(module, len, &call.callee, offset) else {
            return Ok(Value::Null);
        };
        let documented = docs::callable(ws, analysis, module, &doc.text, &call.callee);
        let native_docs = prelude::documentation(&name).map(docs::Docs::parse);
        active_sig = callable
            .signatures()
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((i, signature_cost(module, len, &call, s, offset, false)?)))
            .min_by_key(|(_, c)| *c)
            .map_or(0, |(i, _)| i);
        callable
            .signatures()
            .iter()
            .map(|sig| {
                let params: Vec<_> = sig
                    .parameters
                    .iter()
                    .map(|p| {
                        (
                            p.name.clone(),
                            format!("{}{}: {}", binding_prefix(p.kind), p.name, p.ty),
                        )
                    })
                    .collect();
                let docs = documented.iter().find(|(d, _)| d == sig).map(|(_, d)| d);
                signature_information(
                    format!("{name}: {}", Type::Function(sig.clone())),
                    &params,
                    &call,
                    docs.or(native_docs.as_ref()),
                )
            })
            .collect()
    };
    if entries.is_empty() {
        return Ok(Value::Null);
    }
    let active = entries[active_sig]["activeParameter"].clone();
    Ok(json!({"signatures":entries,"activeSignature":active_sig,"activeParameter":active}))
}

fn signature_information(
    label: String,
    parameters: &[(String, String)],
    call: &CallPosition,
    docs: Option<&docs::Docs>,
) -> Value {
    let active = call
        .named
        .as_deref()
        .and_then(|n| parameters.iter().position(|(p, _)| p == n))
        .unwrap_or(call.index)
        .min(parameters.len().saturating_sub(1));
    let params: Vec<_> = parameters
        .iter()
        .map(|(n, l)| with_docs(json!({"label":l}), docs.and_then(|d| d.parameter(n))))
        .collect();
    with_docs(
        json!({"label":label,"parameters":params,"activeParameter":active}),
        docs.and_then(|d| d.markdown(false)),
    )
}

pub(crate) fn inlay_hints(ws: &mut Workspace, uri: &str, range: &Value) -> Result<Value, String> {
    let doc = &ws.open_doc(uri)?.document;
    let (start, end) = doc.range_offsets(range, "inlay hint")?;
    let Some((_, module)) = ws.module(uri) else {
        return Ok(json!([]));
    };
    let mut hints = BTreeMap::new();
    for (span, ty) in ebi_lang::editing::inferred_bindings(&module.ast, &module.checked) {
        if span.end < start || span.end > end {
            continue;
        }
        let pos = doc.position(span.end);
        let label = format!(
            ": {}",
            ebi_lang::editing::type_display::compact(&module.checked, ty)
        );
        let mut hint = json!({"position":pos,"label":label,"kind":INLAY_TYPE,"paddingRight":false,"tooltip":markdown(crate::type_display::tooltip(module, ty))});
        if let Some(annotation) = crate::type_display::annotation(module, ty) {
            hint["textEdits"] =
                json!([{"range":{"start":pos,"end":pos},"newText":format!(": {annotation}")}]);
        }
        hints.insert((span.end, 0), hint);
    }
    let program_end = doc.text.trim_end().len();
    let program_pos = doc.position(program_end);
    if module.checked.output_type == Some(Type::Animation)
        && start <= program_end
        && program_end <= end
        && let Some(layout) = ws.animation_layout(uri)
    {
        let size = layout.duration.map(|d| d.to_string()).unwrap_or_else(|| {
            if layout
                .constraint
                .is_some_and(|c| c.contains("match_parent"))
            {
                "match_parent"
            } else {
                "unresolved"
            }
            .into()
        });
        hints.insert(
            (program_end, 1),
            json!({"position":program_pos,"label":format!("duration: {size}"),"paddingLeft":true,"tooltip":"Total duration of the script's unassigned top-level animations."}),
        );
    }
    Ok(json!(hints.into_values().collect::<Vec<_>>()))
}

pub(crate) const TOKEN_TYPES: &[&str] = &[
    "namespace",
    "type",
    "function",
    "variable",
    "parameter",
    "property",
    "string",
    "number",
    "keyword",
    "comment",
    "operator",
];

pub(crate) fn semantic_tokens(ws: &Workspace, uri: &str) -> Result<Value, String> {
    let opened = ws.open_doc(uri)?;
    let doc = &opened.document;
    let Some((_, module)) = ws.module(uri) else {
        return Ok(json!({"data":[]}));
    };
    let mut tokens = BTreeMap::<(usize, usize), (usize, u32)>::new();
    for span in &opened.syntax().highlights {
        let kind = match span.kind.as_ref() {
            "type" => 1,
            "function" | "tag" => 2,
            "property" | "property.argument" => 5,
            "string" => 6,
            "number" => 7,
            "keyword" => 8,
            "comment" => 9,
            "operator" | "punctuation" => 10,
            _ => 3,
        };
        tokens.insert((span.start, span.end), (kind, 0));
    }
    for s in symbols(module, doc.text.len()) {
        if !s.selection.is_empty() && s.selection.len() == s.name.len() {
            let kind = match s.kind {
                SymbolKind::Module => 0,
                SymbolKind::TypeAlias | SymbolKind::TypeParameter | SymbolKind::Enum => 1,
                SymbolKind::Function => 2,
                _ => 3,
            };
            tokens.insert((s.selection.start, s.selection.end), (kind, 1));
        }
    }
    let (mut data, mut covered, mut line, mut character) = (Vec::new(), 0, 0u64, 0u64);
    for ((start, end), (kind, modifiers)) in tokens {
        if start < covered
            || end <= start
            || !doc.text.is_char_boundary(start)
            || !doc.text.is_char_boundary(end)
        {
            continue;
        }
        for (offset, text) in doc.span_lines(start, end) {
            let (nl, nc) = doc.position_coords(offset);
            data.extend([
                nl - line,
                if nl == line { nc - character } else { nc },
                text.encode_utf16().count() as u64,
                kind as u64,
                u64::from(modifiers),
            ]);
            (line, character) = (nl, nc);
        }
        covered = end;
    }
    Ok(json!({"data":data}))
}
