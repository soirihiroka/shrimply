//! Navigation and completion consume the compiler AST and checked type metadata.
use crate::{text::Document, workspace::Workspace};
use ebi_lang::{
    AnalyzedModule,
    ast::{BindingKind, Expr, ExprKind, Module, StatementKind},
    core::{Signature, Span, Type},
    editing::{Symbol, declaration_signature, symbols, visible},
    prelude,
};
use serde_json::{Value, json};
use std::{borrow::Borrow, collections::BTreeMap};

pub(crate) fn formatting(
    workspace: &Workspace,
    uri: &str,
    options: &Value,
) -> Result<Value, String> {
    let document = &workspace
        .documents
        .get(uri)
        .ok_or("document is not open")?
        .document;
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
        &document.text,
        options,
        ebi_lang::Limits::default().max_parse_steps,
    )
    .map_err(|error| format!("{}: {}", error.code, error.message))?;
    if formatted == document.text {
        return Ok(json!([]));
    }
    Ok(
        json!([{"range":document.range(Span {start:0,end:document.text.len(),..Default::default()}),"newText":formatted}]),
    )
}

fn find_symbol(
    module: &AnalyzedModule,
    length: usize,
    name: &str,
    offset: usize,
) -> Option<Symbol> {
    select_symbol(symbols(module, length), name, offset)
}
fn select_symbol<T: Borrow<Symbol>>(
    symbols: impl IntoIterator<Item = T>,
    name: &str,
    offset: usize,
) -> Option<T> {
    symbols
        .into_iter()
        .filter(|symbol| symbol.borrow().name == name && visible(symbol.borrow(), offset))
        .min_by_key(|symbol| symbol_precedence(symbol.borrow()))
}

fn symbol_precedence(symbol: &Symbol) -> (usize, usize) {
    (
        symbol.scope.end - symbol.scope.start,
        usize::MAX - symbol.span.start,
    )
}
fn expressions(module: &Module, visitor: &mut impl FnMut(&Expr)) {
    for statement in &module.statements {
        statement.visit_all_expressions(visitor);
    }
}

fn expression_at(module: &Module, offset: usize) -> Option<Expr> {
    let mut best: Option<Expr> = None;
    expressions(module, &mut |expression| {
        if expression.span.end > expression.span.start
            && expression.span.start <= offset
            && offset <= expression.span.end
            && matches!(expression.kind, ExprKind::Name(_) | ExprKind::Member(_, _))
            && !matches!(&expression.kind, ExprKind::Member(base, _) if offset < base.span.end)
            && best.as_ref().is_none_or(|best| {
                expression.span.end - expression.span.start < best.span.end - best.span.start
            })
        {
            best = Some(expression.clone());
        }
    });
    best
}
pub(crate) fn native_signature(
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
fn builtin_signature(name: &str) -> Option<(String, Vec<(String, String)>)> {
    prelude::builtin(name).map(|builtin| native_signature(builtin, false))
}
fn native_method(
    module: &AnalyzedModule,
    length: usize,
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
    // Incomplete calls have not been checked yet; their receiver is still known
    // from the completed declarations retained by the canonical parser.
    if let ExprKind::Member(base, name) = &callee.kind
        && let Some(receiver) = argument_type(module, length, base, offset)
    {
        return ebi_lang::prelude::methods_for(&receiver)
            .find(|builtin| builtin.name.rsplit('.').next() == Some(name.as_str()));
    }
    None
}

fn ty(module: &AnalyzedModule, length: usize, name: &str, offset: usize) -> Option<Type> {
    find_symbol(module, length, name, offset)
        .and_then(|symbol| symbol.ty)
        .or_else(|| prelude::values().get(name).map(|value| value.value.ty()))
}

fn callable_type(
    module: &AnalyzedModule,
    length: usize,
    callee: &Expr,
    offset: usize,
) -> Option<(String, Type)> {
    match &callee.kind {
        ExprKind::Name(name) => Some((name.clone(), ty(module, length, name, offset)?)),
        ExprKind::Member(base, name) => {
            let ExprKind::Name(base) = &base.kind else {
                return None;
            };
            let Type::Record(mut fields) = ty(module, length, base, offset)? else {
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
        ExprKind::String(value) => Some(Value::String(value.clone().into())),
        ExprKind::Number(value) => Some(Value::Number(Number::parse(value).ok()?)),
        ExprKind::Bool(value) => Some(Value::Bool(*value)),
        ExprKind::Template(parts) => {
            let mut text = String::new();
            for part in parts {
                if let TemplatePart::Text(value) = part {
                    text.push_str(value);
                } else {
                    return None;
                }
            }
            Some(Value::String(text.into()))
        }
        _ => None,
    }
}
fn argument_type(
    module: &AnalyzedModule,
    length: usize,
    expr: &Expr,
    offset: usize,
) -> Option<Type> {
    module
        .checked
        .result_types
        .get(&(expr.span.start, expr.span.end))
        .cloned()
        .or_else(|| callable_type(module, length, expr, offset).map(|(_, ty)| ty))
        .or_else(|| argument_value(expr).map(|value| value.ty()))
}
fn signature_cost(
    module: &AnalyzedModule,
    length: usize,
    call: &CallPosition,
    signature: &Signature,
    offset: usize,
    skip_active: bool,
) -> Option<(usize, usize)> {
    use ebi_lang::core::math::cast::Cast;
    let mut positional = 0;
    let mut cost = (0, 0);
    for (index, (label, value)) in call.arguments.iter().enumerate() {
        let parameter = if let Some(label) = label {
            signature
                .parameters
                .iter()
                .find(|parameter| parameter.name == *label)
        } else {
            let parameter = signature.parameters.get(positional);
            positional += 1;
            parameter
        };
        if skip_active && index == call.index {
            continue;
        }
        let expected = &parameter?.ty;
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
                let Some(actual) = argument_type(module, length, value, offset) else {
                    continue;
                };
                if expected.overlaps(&actual) {
                    continue;
                }
                actual
            }
        };
        let (casts, text) = Cast::cheapest(expected, &actual)?.cost();
        cost.0 += casts;
        cost.1 += text;
    }
    Some(cost)
}

mod markup;
use markup::attribute_position as markup_position;

fn literal_completion(
    workspace: &Workspace,
    uri: &str,
    offset: usize,
    syntax: &crate::workspace::Syntax,
) -> Option<Value> {
    if syntax
        .highlights
        .iter()
        .any(|span| span.kind.as_ref() == "comment" && span.start <= offset && offset < span.end)
    {
        return None;
    }
    let document = &workspace.documents.get(uri)?.document;
    let expected = syntax
        .markup
        .iter()
        .rev()
        .find_map(|opening| {
            let attribute = opening.attributes.iter().find(|attribute| {
                attribute
                    .value
                    .is_some_and(|span| span.start <= offset && offset <= span.end)
            })?;
            let parameter = prelude::builtin(&opening.name)?
                .parameters
                .iter()
                .find(|parameter| parameter.name == attribute.name)?;
            Some((parameter.ty.clone(), attribute.value?))
        })
        .or_else(|| {
            let (analysis, module) = workspace.module(uri)?;
            let call = call_position(analysis, module, offset)?;
            let native = match &call.callee.kind {
                ExprKind::Name(name) => prelude::builtin(name).map(|native| (native, false)),
                _ => native_method(module, document.text.len(), &call.callee, offset)
                    .map(|native| (native, true)),
            };
            let expected = if let Some((native, receiver)) = native {
                let mut parameters = native.parameters.iter().skip(usize::from(receiver));
                match call.named {
                    Some(name) => parameters.find(|parameter| parameter.name == name),
                    None => parameters.nth(call.index),
                }?
                .ty
                .clone()
            } else {
                let (_, callable) =
                    callable_type(module, document.text.len(), &call.callee, offset)?;
                Type::union(
                    callable
                        .signatures()
                        .iter()
                        .filter(|signature| {
                            signature_cost(
                                module,
                                document.text.len(),
                                &call,
                                signature,
                                offset,
                                true,
                            )
                            .is_some()
                        })
                        .filter_map(|signature| {
                            match &call.named {
                                Some(name) => signature
                                    .parameters
                                    .iter()
                                    .find(|parameter| parameter.name == *name),
                                None => signature.parameters.get(call.index),
                            }
                            .map(|parameter| parameter.ty.clone())
                        }),
                )
                .ok()?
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
    let (expected, span) = expected;
    if offset < span.start || offset > span.end {
        return None;
    }
    let values = expected.string_literal_choices();
    if values.is_empty() {
        return None;
    }
    Some(
        json!({"isIncomplete":false,"items":values.into_iter().map(|value| {
        let quoted=ebi_lang::core::template::quote_string(value);
        json!({"label":quoted,"kind":20,"detail":expected.to_string(),"textEdit":{"range":document.range(span),"newText":quoted}})
    }).collect::<Vec<_>>()}),
    )
}

pub(crate) fn completion(
    workspace: &Workspace,
    uri: &str,
    position: &Value,
    trigger: Option<&str>,
) -> Result<Value, String> {
    let document = &workspace
        .documents
        .get(uri)
        .ok_or("document is not open")?
        .document;
    let offset = document.offset(position)?;
    let syntax = workspace.documents[uri].syntax();
    if let Some(items) = markup::completion(document, &syntax, offset, workspace.snippet_support) {
        return Ok(items);
    }
    if let Some(items) = literal_completion(workspace, uri, offset, &syntax) {
        return Ok(items);
    }
    if markup::non_code(&syntax, offset) {
        return Ok(json!({"isIncomplete":false,"items":[]}));
    }
    if trigger.is_some_and(|character| character != ".") {
        return Ok(json!({"isIncomplete":false,"items":[]}));
    }
    let mut items = BTreeMap::new();
    if let Some((analysis, module)) = workspace.module(uri) {
        let mut locals = BTreeMap::<_, Vec<_>>::new();
        for symbol in symbols(module, document.text.len())
            .into_iter()
            .filter(|symbol| visible(symbol, offset))
        {
            locals.entry(symbol.name.clone()).or_default().push(symbol);
        }
        for (name, declarations) in locals {
            let symbol = declarations
                .iter()
                .min_by_key(|symbol| symbol_precedence(symbol))
                .expect("nonempty declarations");
            let documentation = join_docs(
                declarations
                    .iter()
                    .filter(|declaration| {
                        declaration.kind == symbol.kind && declaration.scope == symbol.scope
                    })
                    .filter_map(|declaration| {
                        docs::declaration(&module.ast, &document.text, declaration)?.markdown(true)
                    }),
            );
            items.insert(name.clone(), with_docs(json!({"label":name,"kind":if symbol.kind==12 {3} else {6},"detail":symbol.ty.as_ref().map(ToString::to_string).unwrap_or_else(||"declared in this scope".into())}), documentation));
        }
        // Identifier-prefix inspection chooses a namespace; all fields and types
        // still come from compiler metadata rather than a second source parser.
        let prefix = &document.text[..offset];
        let start = prefix
            .rfind(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
            .map_or(0, |index| index + 1);
        if prefix[..start].ends_with('.') {
            let end = start - 1;
            let begin = prefix[..end]
                .rfind(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
                .map_or(0, |index| index + 1);
            let base = &prefix[begin..end];
            if let Some(receiver) = ty(module, document.text.len(), base, offset) {
                let mut members = prelude::methods_for(&receiver)
                    .map(|builtin| with_docs(json!({"label":builtin.name.rsplit('.').next().unwrap_or(builtin.name),"kind":2,"detail":native_signature(builtin,true).0}), docs::markdown(builtin.documentation)))
                    .collect::<Vec<_>>();
                if let Type::Record(fields) = &receiver {
                    let imported = find_symbol(module, document.text.len(), base, offset)
                        .filter(|symbol| symbol.kind == 2)
                        .and_then(|_| {
                            navigation::imported_module(workspace, analysis, module, base)
                        })
                        .and_then(|(module, uri)| Some((module, workspace.document_text(&uri)?)));
                    members.extend(fields.iter().map(|(name, ty)| {
                        let documentation = if let Some((module, source)) = &imported {
                            candidate_docs(&docs::clauses(module, source, name, source.len()))
                        } else {
                            prelude::documentation(&format!("{base}.{name}")).and_then(docs::markdown)
                        };
                        with_docs(json!({"label":name,"kind":if ty.signatures().is_empty() {5} else {3},"detail":ty.to_string()}), documentation)
                    }));
                }
                if matches!(receiver, Type::DataFrame { .. }) {
                    members.push(json!({"label":"columns","kind":5,"detail":"List<String>"}));
                }
                return Ok(json!({"isIncomplete":false,"items":members}));
            }
        }
    }
    for builtin in prelude::builtins() {
        items.entry(builtin.name.into()).or_insert_with(|| {
            with_docs(
                json!({"label":builtin.name,"kind":3,"detail":native_signature(builtin,false).0}),
                docs::markdown(builtin.documentation),
            )
        });
    }
    for (name, definition) in prelude::types() {
        items.entry((*name).into()).or_insert_with(||with_docs(json!({"label":name,"kind":7,"detail":definition.definition.instantiate(vec![]).map(|ty|ty.to_string()).unwrap_or_else(|_|format!("type {name}"))}), docs::markdown(definition.documentation)));
    }
    for (name, value) in prelude::values() {
        items.entry((*name).into()).or_insert_with(|| {
            with_docs(
                json!({"label":name,"kind":21,"detail":value.value.ty().to_string()}),
                docs::markdown(value.documentation),
            )
        });
    }
    Ok(json!({"isIncomplete":false,"items":items.into_values().collect::<Vec<_>>()}))
}

pub(crate) fn reflected_at(
    workspace: &Workspace,
    uri: &str,
    position: &Value,
) -> Option<std::sync::Arc<ebi_lang::core::reflection::Declaration>> {
    let document = &workspace.documents.get(uri)?.document;
    let offset = document.offset(position).ok()?;
    let (_, module) = workspace.module(uri)?;
    let symbol = symbols(module, document.text.len())
        .into_iter()
        .find(|symbol| symbol.selection.start <= offset && offset < symbol.selection.end)
        .or_else(|| {
            let expression = expression_at(&module.ast, offset)?;
            let ExprKind::Name(name) = expression.kind else {
                return None;
            };
            find_symbol(module, document.text.len(), &name, offset)
        });
    module
        .checked
        .reflected
        .values()
        .find(|input| {
            input.span.start <= offset && offset < input.span.end
                || symbol.as_ref().is_some_and(|symbol| {
                    symbol.name == input.name
                        && symbol.span.start <= input.span.start
                        && input.span.end <= symbol.span.end
                })
        })
        .cloned()
}

#[derive(Clone)]
pub(crate) struct AnimationLocation {
    pub span: Span,
    pub binding: Option<String>,
}
pub(crate) fn animation_at(
    workspace: &Workspace,
    uri: &str,
    position: &Value,
) -> Option<AnimationLocation> {
    let document = &workspace.documents.get(uri)?.document;
    let offset = document.offset(position).ok()?;
    let (_, module) = workspace.module(uri)?;
    if let Some(symbol) = symbols(module, document.text.len())
        .into_iter()
        .find(|symbol| {
            symbol.selection.start <= offset
                && offset < symbol.selection.end
                && symbol.ty == Some(Type::Animation)
        })
    {
        return Some(AnimationLocation {
            span: symbol.span,
            binding: Some(symbol.name),
        });
    }
    let mut result: Option<AnimationLocation> = None;
    expressions(&module.ast, &mut |expression| {
        let selected = match &expression.kind {
            ExprKind::Call { callee, .. } => {
                callee.span.start <= offset && offset < callee.span.end
            }
            ExprKind::Name(_) => expression.span.start <= offset && offset < expression.span.end,
            _ => false,
        };
        if selected
            && module
                .checked
                .result_types
                .get(&(expression.span.start, expression.span.end))
                == Some(&Type::Animation)
            && result.as_ref().is_none_or(|found| {
                expression.span.end - expression.span.start < found.span.end - found.span.start
            })
        {
            if let ExprKind::Name(name) = &expression.kind
                && let Some(symbol) = find_symbol(module, document.text.len(), name, offset)
            {
                result = Some(AnimationLocation {
                    span: symbol.span,
                    binding: Some(name.clone()),
                });
            } else {
                result = Some(AnimationLocation {
                    span: expression.span,
                    binding: None,
                });
            }
        }
    });
    result
}

impl AnimationLocation {
    pub(crate) fn matches(&self, origin: &ebi_lang::core::plan::Origin) -> bool {
        origin.location.span == self.span
            || self.binding.as_ref().is_some_and(|name| {
                origin.binding.as_deref() == Some(name.as_str())
                    && self.span.start <= origin.location.span.start
                    && origin.location.span.end <= self.span.end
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
    let mut descriptions = sizes
        .into_iter()
        .take(MAX_CONTEXTS)
        .map(|(summary, placements)| {
            if placements > 1 {
                format!("{summary} ({placements} placements)")
            } else {
                summary
            }
        })
        .collect::<Vec<_>>();
    if count > MAX_CONTEXTS {
        descriptions.push(format!(
            "{} additional sizing contexts",
            count - MAX_CONTEXTS
        ));
    }
    descriptions
}
pub(crate) fn animation_hover(
    workspace: &mut Workspace,
    uri: &str,
    position: &Value,
    hover: &mut Value,
) {
    let Some(location) = animation_at(workspace, uri, position) else {
        return;
    };
    let source = workspace
        .module(uri)
        .map(|(analysis, _)| analysis.entry.clone());
    let Some(layout) = workspace.animation_layout(uri) else {
        return;
    };
    let descriptions = animation_sizes(layout.receipts.iter().filter(|receipt| {
        receipt.origin.as_ref().is_some_and(|origin| {
            source.as_deref() == Some(origin.location.source.as_ref()) && location.matches(origin)
        })
    }));
    let detail = if descriptions.is_empty() {
        layout.constraint.unwrap_or_default().to_owned()
    } else {
        descriptions.join("\n\n")
    };
    if detail.is_empty() {
        return;
    }
    let document = &workspace.documents[uri].document;
    if hover.is_null() {
        *hover = json!({"contents":{"kind":"markdown","value":detail},"range":document.range(location.span)});
    } else if let Some(value) = hover["contents"]["value"].as_str() {
        hover["contents"]["value"] = format!("{value}\n\n{detail}").into();
    }
}

pub(crate) fn hover(workspace: &Workspace, uri: &str, position: &Value) -> Result<Value, String> {
    let document = &workspace
        .documents
        .get(uri)
        .ok_or("document is not open")?
        .document;
    let offset = document.offset(position)?;
    let syntax = workspace.documents[uri].syntax();
    if let Some((builtin, span)) = markup::native_tag_at(&syntax, offset)
        && let Some(documentation) = docs::markdown(builtin.documentation)
    {
        let label = native_signature(builtin, false).0;
        let value = markdown(format!("```ebi\n{label}\n```\n\n{documentation}"));
        return Ok(json!({"contents":value,"range":document.range(span)}));
    }
    if let Some((opening, span)) = markup_position(&syntax, offset)
        && let Some(attribute) = opening
            .attributes
            .iter()
            .find(|attribute| attribute.utility && attribute.span == span)
    {
        let value = ebi_lang::utilities::describe(&opening.name, &attribute.name)
            .map(|utility| utility.markdown())
            .unwrap_or_else(std::convert::identity);
        return Ok(
            json!({"contents":{"kind":"markdown","value":value},"range":document.range(span)}),
        );
    }
    let Some((analysis, module)) = workspace.module(uri) else {
        return Ok(Value::Null);
    };
    let declaration = symbols(module, document.text.len())
        .into_iter()
        .find(|symbol| {
            symbol.selection.end > symbol.selection.start
                && symbol.selection.start <= offset
                && offset < symbol.selection.end
                && document
                    .text
                    .get(symbol.selection.start..symbol.selection.end)
                    == Some(symbol.name.as_str())
        });
    let (label, documentation, range) = if let Some(symbol) = declaration {
        let documentation = docs::declaration(&module.ast, &document.text, &symbol)
            .and_then(|docs| docs.markdown(true));
        let clause = (symbol.kind == 12)
            .then(|| declaration_signature(module, &symbol.name, symbol.span))
            .flatten();
        let display_type = clause
            .map(|signature| Type::Function(signature.clone()))
            .or(symbol.ty);
        let label = display_type
            .map(|ty| format!("{}: {ty}", symbol.name))
            .unwrap_or(symbol.name);
        (Some(label), documentation, symbol.selection)
    } else if let Some(expression) = expression_at(&module.ast, offset) {
        let (label, documentation) = if let Some(builtin) =
            native_method(module, document.text.len(), &expression, offset)
        {
            (
                Some(native_signature(builtin, true).0),
                docs::markdown(builtin.documentation),
            )
        } else {
            let documentation = candidate_docs(&docs::callable(
                workspace,
                analysis,
                module,
                &document.text,
                &expression,
            ));
            let callable = callable_type(module, document.text.len(), &expression, offset);
            let (native_label, native_docs) = match &expression.kind {
                ExprKind::Name(name)
                    if find_symbol(module, document.text.len(), name, offset).is_none() =>
                {
                    (
                        builtin_signature(name).map(|(label, _)| label),
                        prelude::documentation(name),
                    )
                }
                ExprKind::Member(base, name) => {
                    let docs = match &base.kind {
                        ExprKind::Name(base)
                            if find_symbol(module, document.text.len(), base, offset).is_none() =>
                        {
                            prelude::documentation(&format!("{base}.{name}"))
                        }
                        _ => None,
                    };
                    (None, docs)
                }
                _ => (None, None),
            };
            (
                native_label.or_else(|| callable.map(|(name, ty)| format!("{name}: {ty}"))),
                documentation.or_else(|| native_docs.and_then(docs::markdown)),
            )
        };
        (label, documentation, expression.span)
    } else if let Some(reference) = syntax
        .type_references
        .iter()
        .find(|reference| reference.span.start <= offset && offset < reference.span.end)
        && find_symbol(module, document.text.len(), &reference.name, offset).is_none()
    {
        (
            Some(reference.name.clone()),
            prelude::documentation(&reference.name).and_then(docs::markdown),
            reference.span,
        )
    } else {
        return Ok(Value::Null);
    };
    let mut contents = label
        .map(|label| format!("```ebi\n{label}\n```"))
        .unwrap_or_default();
    if let Some(documentation) = documentation {
        if !contents.is_empty() {
            contents.push_str("\n\n");
        }
        contents.push_str(&documentation);
    }
    Ok(if contents.is_empty() {
        Value::Null
    } else {
        json!({"contents":markdown(contents),"range":document.range(range)})
    })
}

mod docs;
mod navigation;

fn markdown(value: impl AsRef<str>) -> Value {
    json!({"kind":"markdown","value":value.as_ref()})
}

fn with_docs(mut item: Value, documentation: Option<impl AsRef<str>>) -> Value {
    if let Some(documentation) = documentation {
        item["documentation"] = markdown(documentation);
    }
    item
}

fn candidate_docs(candidates: &[(Signature, docs::Docs)]) -> Option<String> {
    join_docs(
        candidates
            .iter()
            .filter_map(|(_, docs)| docs.markdown(true)),
    )
}

fn join_docs(sections: impl Iterator<Item = String>) -> Option<String> {
    let docs = sections.collect::<Vec<_>>();
    (!docs.is_empty()).then(|| docs.join("\n\n---\n\n"))
}

pub(crate) use navigation::definition;

pub(crate) fn document_symbols(workspace: &Workspace, uri: &str) -> Result<Value, String> {
    let document = &workspace
        .documents
        .get(uri)
        .ok_or("document is not open")?
        .document;
    let Some((_, module)) = workspace.module(uri) else {
        return Ok(json!([]));
    };
    Ok(json!(symbols(module,document.text.len()).into_iter().filter(|symbol|symbol.root).map(|symbol| {
        let clause=(symbol.kind==12).then(||declaration_signature(module,&symbol.name,symbol.span)).flatten();
        let detail=clause.map(|signature|Type::Function(signature.clone()).to_string()).or_else(||symbol.ty.map(|ty|ty.to_string())).unwrap_or_default();
        json!({"name":symbol.name,"kind":symbol.kind,"detail":detail,"range":document.range(symbol.span),"selectionRange":document.range(symbol.selection)})
    }).collect::<Vec<_>>()))
}

struct CallPosition {
    span: Span,
    arguments: Vec<(Option<String>, Expr)>,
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
    let mut call: Option<Expr> = None;
    expressions(&module.ast, &mut |expression| {
        if matches!(&expression.kind,ExprKind::Call {callee,..} if callee.span.end>callee.span.start)
            && expression.span.start <= offset
            && offset <= expression.span.end
            && call.as_ref().is_none_or(|best| {
                expression.span.end - expression.span.start < best.span.end - best.span.start
            })
        {
            call = Some(expression.clone());
        }
    });
    if let Some(Expr {
        kind: ExprKind::Call { callee, args, .. },
        span,
        ..
    }) = call
    {
        let index = args
            .iter()
            .position(|(_, value)| offset <= value.span.end)
            .unwrap_or(args.len());
        Some(CallPosition {
            callee: *callee,
            index,
            named: args.get(index).and_then(|(name, _)| name.clone()),
            value: args.get(index).map(|(_, value)| value.span),
            span,
            arguments: args,
        })
    } else {
        analysis
            .pending_calls
            .iter()
            .filter(|pending| pending.span.start <= offset && offset <= pending.span.end)
            .min_by_key(|pending| pending.span.end - pending.span.start)
            .map(|pending| CallPosition {
                callee: pending.callee.clone(),
                span: pending.span,
                arguments: Vec::new(),
                index: pending.argument,
                named: pending.argument_name.clone(),
                value: pending.argument_span,
            })
    }
}

pub(crate) fn signature(
    workspace: &Workspace,
    uri: &str,
    position: &Value,
) -> Result<Value, String> {
    let document = &workspace
        .documents
        .get(uri)
        .ok_or("document is not open")?
        .document;
    let offset = document.offset(position)?;
    let Some((analysis, module)) = workspace.module(uri) else {
        return Ok(Value::Null);
    };
    let Some(call) = call_position(analysis, module, offset) else {
        return Ok(Value::Null);
    };
    let native = match &call.callee.kind {
        ExprKind::Name(name) => prelude::builtin(name).map(|builtin| (builtin, false)),
        _ => native_method(module, document.text.len(), &call.callee, offset)
            .map(|builtin| (builtin, true)),
    };
    let mut active_signature = 0;
    let entries = if let Some((builtin, receiver)) = native {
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
            let argument = call
                .arguments
                .iter()
                .find(|(key, _)| key.as_ref() == Some(name))
                .or_else(|| {
                    call.arguments
                        .iter()
                        .filter(|(key, _)| key.is_none())
                        .nth(index)
                });
            if let Some((_, argument)) = argument
                && let Some(mut actual) =
                    argument_type(module, document.text.len(), argument, offset)
            {
                if let Some(bindings) = bindings {
                    for signature in actual.signatures_mut() {
                        for parameter in &mut signature.parameters {
                            parameter.ty = parameter.ty.substitute(bindings);
                        }
                        *signature.result = signature.result.substitute(bindings);
                        signature
                            .generics
                            .retain(|generic| !bindings.contains_key(&generic.name));
                    }
                }
                *label = format!("{name}: {actual}");
            }
        }
        let name = if receiver {
            builtin.name.rsplit('.').next().unwrap_or(builtin.name)
        } else {
            builtin.name
        };
        let result = module
            .checked
            .result_types
            .get(&(call.span.start, call.span.end))
            .or_else(|| (builtin.result != Type::Unknown).then_some(&builtin.result));
        let label = format!(
            "{name}({}){}",
            parameters
                .iter()
                .map(|(_, label)| label.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            result.map(|ty| format!(" -> {ty}")).unwrap_or_default()
        );
        vec![signature_information(
            label,
            &parameters,
            call.index,
            call.named.as_deref(),
            Some(&documentation),
        )]
    } else {
        let Some((name, callable)) =
            callable_type(module, document.text.len(), &call.callee, offset)
        else {
            return Ok(Value::Null);
        };
        let documented = docs::callable(workspace, analysis, module, &document.text, &call.callee);
        let native_docs = prelude::documentation(&name).map(docs::Docs::parse);
        active_signature = callable
            .signatures()
            .iter()
            .enumerate()
            .filter_map(|(index, signature)| {
                Some((
                    index,
                    signature_cost(module, document.text.len(), &call, signature, offset, false)?,
                ))
            })
            .min_by_key(|(_, cost)| *cost)
            .map_or(0, |(index, _)| index);
        callable
            .signatures()
            .iter()
            .map(|signature| {
                let parameters = signature
                    .parameters
                    .iter()
                    .map(|parameter| {
                        (
                            parameter.name.clone(),
                            format!(
                                "{}{}: {}",
                                match parameter.kind {
                                    BindingKind::Let => "",
                                    BindingKind::Mut => "mut ",
                                    BindingKind::Sig => "sig ",
                                },
                                parameter.name,
                                parameter.ty
                            ),
                        )
                    })
                    .collect::<Vec<_>>();
                let docs = documented
                    .iter()
                    .find(|(declared, _)| declared == signature)
                    .map(|(_, docs)| docs);
                signature_information(
                    format!("{name}: {}", Type::Function(signature.clone())),
                    &parameters,
                    call.index,
                    call.named.as_deref(),
                    docs.or(native_docs.as_ref()),
                )
            })
            .collect::<Vec<_>>()
    };
    if entries.is_empty() {
        return Ok(Value::Null);
    }
    let active = entries[active_signature]["activeParameter"].clone();
    Ok(json!({"signatures":entries,"activeSignature":active_signature,"activeParameter":active}))
}
fn signature_information(
    label: String,
    parameters: &[(String, String)],
    index: usize,
    named: Option<&str>,
    docs: Option<&docs::Docs>,
) -> Value {
    let active = named
        .and_then(|name| {
            parameters
                .iter()
                .position(|(parameter, _)| parameter == name)
        })
        .unwrap_or(index)
        .min(parameters.len().saturating_sub(1));
    let parameters = parameters
        .iter()
        .map(|(name, label)| {
            with_docs(
                json!({"label":label}),
                docs.and_then(|docs| docs.parameter(name)),
            )
        })
        .collect::<Vec<_>>();
    with_docs(
        json!({"label":label,"parameters":parameters,"activeParameter":active}),
        docs.and_then(|docs| docs.markdown(false)),
    )
}

pub(crate) fn inlay_hints(
    workspace: &mut Workspace,
    uri: &str,
    range: &Value,
) -> Result<Value, String> {
    let document = &workspace
        .documents
        .get(uri)
        .ok_or("document is not open")?
        .document;
    let start = document.offset(&range["start"])?;
    let end = document.offset(&range["end"])?;
    if end < start {
        return Err("inlay hint range ends before it starts".into());
    }
    let Some((_, module)) = workspace.module(uri) else {
        return Ok(json!([]));
    };
    let mut hints = BTreeMap::new();
    for statement in &module.ast.statements {
        statement.visit(&mut |statement| {
            if let StatementKind::Bind {annotation:None,..}=&statement.kind
                && let Some(span)=statement.name_span
                && let Some(ty)=module.checked.binding_types.get(&statement.span.start)
                && span.end>=start&&span.end<=end {
                let position = document.position(span.end);
                let mut hint = json!({"position":position,"label":format!(": {}",crate::type_display::compact(module,ty)),"kind":1,"paddingRight":false,
                    "tooltip":{"kind":"markdown","value":crate::type_display::tooltip(module,ty)}});
                if let Some(annotation) = crate::type_display::annotation(module,ty) {
                    hint["textEdits"] = json!([{"range":{"start":position,"end":position},"newText":format!(": {annotation}")}]);
                }
                hints.insert((span.end,0),hint);
            }
        });
    }
    let program_end = document.text.trim_end().len();
    let program_position = document.position(program_end);
    let entry = module.checked.output_type == Some(Type::Animation);
    if entry
        && start <= program_end
        && program_end <= end
        && let Some(layout) = workspace.animation_layout(uri)
    {
        let size = layout
            .duration
            .map(|duration| duration.to_string())
            .unwrap_or_else(|| {
                if layout
                    .constraint
                    .is_some_and(|constraint| constraint.contains("match_parent"))
                {
                    "match_parent".into()
                } else {
                    "unresolved".into()
                }
            });
        hints.insert((program_end,1),json!({"position":program_position,"label":format!("duration: {size}"),"paddingLeft":true,"tooltip":"Total duration of the script's unassigned top-level animations."}));
    }
    Ok(json!(hints.into_values().collect::<Vec<_>>()))
}

/// Standard LSP token names; Zed and VS Code map these to their native themes.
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

pub(crate) fn semantic_tokens(workspace: &Workspace, uri: &str) -> Result<Value, String> {
    let document = &workspace
        .documents
        .get(uri)
        .ok_or("document is not open")?
        .document;
    let Some((_, module)) = workspace.module(uri) else {
        return Ok(json!({"data":[]}));
    };
    let mut tokens = BTreeMap::<(usize, usize), (usize, u32)>::new();
    let opened = &workspace.documents[uri];
    let syntax = opened.syntax();
    for span in &syntax.highlights {
        let kind = match span.kind.as_ref() {
            "type" => 1,
            "function" | "tag" => 2,
            "property" => 5,
            "string" => 6,
            "number" => 7,
            "keyword" => 8,
            "comment" => 9,
            "operator" | "punctuation" => 10,
            _ => 3,
        };
        tokens.insert((span.start, span.end), (kind, 0));
    }
    let declarations = symbols(module, document.text.len());
    for symbol in &declarations {
        if symbol.selection.end > symbol.selection.start
            && symbol.selection.end - symbol.selection.start == symbol.name.len()
        {
            let kind = match symbol.kind {
                2 => 0,
                26 | 10 => 1,
                12 => 2,
                _ => 3,
            };
            tokens.insert((symbol.selection.start, symbol.selection.end), (kind, 1));
        }
    }
    let mut absolute = Vec::new();
    let mut covered_until = 0;
    for ((start, end), (kind, modifiers)) in tokens {
        if start < covered_until
            || end <= start
            || !document.text.is_char_boundary(start)
            || !document.text.is_char_boundary(end)
        {
            continue;
        }
        for (offset, text) in document.span_lines(start, end) {
            let position = document.position(offset);
            absolute.push((
                position["line"].as_u64().unwrap(),
                position["character"].as_u64().unwrap(),
                text.encode_utf16().count(),
                kind,
                modifiers,
            ));
        }
        covered_until = end;
    }
    let mut data = Vec::new();
    let (mut line, mut character) = (0, 0);
    for (next_line, next_character, length, kind, modifiers) in absolute {
        data.extend([
            next_line - line,
            if next_line == line {
                next_character - character
            } else {
                next_character
            },
            length as u64,
            kind as u64,
            u64::from(modifiers),
        ]);
        (line, character) = (next_line, next_character);
    }
    Ok(json!({"data":data}))
}
