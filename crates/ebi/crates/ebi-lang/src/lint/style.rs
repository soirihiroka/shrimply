use super::{LintDiagnostic, LintSeverity};
use crate::{
    CheckedModule,
    ast::{BindingKind, ExprKind, Module, StatementKind, TypeExpr},
    editing::{SymbolKind, collect_symbols, visible},
};
use ebi_core::{Span, Type};
use std::collections::{BTreeMap, BTreeSet};

fn issue(
    severity: LintSeverity,
    code: &str,
    message: String,
    source: &str,
    span: Span,
) -> LintDiagnostic {
    LintDiagnostic {
        severity,
        code: code.into(),
        message,
        source: source.into(),
        span,
    }
}

fn snake_case(name: &str, constant: bool) -> bool {
    let name = name.trim_start_matches('_');
    name.is_empty()
        || name.split('_').all(|word| {
            !word.is_empty()
                && word.bytes().all(|c| {
                    c.is_ascii_digit()
                        || if constant {
                            c.is_ascii_uppercase()
                        } else {
                            c.is_ascii_lowercase()
                        }
                })
        })
}

pub fn naming_and_dead_code(
    module: &Module,
    checked: Option<&CheckedModule>,
    source: &str,
    diagnostics: &mut Vec<LintDiagnostic>,
) {
    for statement in &module.statements {
        statement.visit(&mut |statement| {
            let warning = match &statement.kind {
                StatementKind::Bind { name, kind, .. }
                    if !snake_case(name, false)
                        && !(*kind == BindingKind::Let && snake_case(name, true)) =>
                {
                    Some(if *kind == BindingKind::Let {
                        format!("Use snake_case or SCREAMING_SNAKE_CASE for '{name}'.")
                    } else {
                        format!("Use snake_case for '{name}'.")
                    })
                }
                StatementKind::Function { name, result, .. } if !snake_case(name, false) => {
                    let returns_element = checked
                        .and_then(|typed| {
                            typed.exports.get(name)?.signatures()
                                .get(*typed.function_clauses.get(&statement.span.start)?)
                        })
                        .map(|signature| *signature.result == Type::Element)
                        .unwrap_or_else(|| matches!(result, TypeExpr::Named(name, _) if name == "Element"));
                    (!returns_element).then(|| format!("Use snake_case for '{name}'. Capitalized function names are reserved for Element constructors."))
                }
                _ => None,
            };
            if let Some(message) = warning
                && let Some(span) = statement.name_span
            {
                diagnostics.push(issue(LintSeverity::Warning, "L002", message, source, span));
            }
            if let StatementKind::If { condition, yes, no } = &statement.kind
                && let ExprKind::Bool(value) = condition.kind
            {
                let dead = if value { no } else { yes };
                if let (Some(first), Some(last)) = (dead.first(), dead.last()) {
                    diagnostics.push(issue(
                        LintSeverity::Unused,
                        "L004",
                        "This branch is unreachable.".into(),
                        source,
                        Span { end: last.span.end, ..first.span },
                    ));
                }
            }
        });
    }
}

pub fn unused_bindings(
    module: &Module,
    checked: Option<&CheckedModule>,
    inspect_root: bool,
    source: &str,
    diagnostics: &mut Vec<LintDiagnostic>,
) {
    let symbols = collect_symbols(module, None, usize::MAX);
    let mut names: BTreeMap<&str, Vec<_>> = BTreeMap::new();
    for symbol in &symbols {
        names.entry(&symbol.name).or_default().push(symbol);
    }
    let mut used = BTreeSet::new();
    for statement in &module.statements {
        statement.visit_all_expressions(&mut |expr| {
            if let ExprKind::Name(name) = &expr.kind
                && let Some(candidates) = names.get(name.as_str())
                && let Some(symbol) = candidates
                    .iter()
                    .filter(|symbol| visible(symbol, expr.span.start))
                    .max_by_key(|symbol| (symbol.scope.start, symbol.selection.start))
            {
                if symbol.kind != SymbolKind::Function {
                    used.insert((symbol.selection.start, symbol.selection.end));
                } else if !candidates.iter().any(|clause| {
                    clause.kind == SymbolKind::Function
                        && clause.scope == symbol.scope
                        && clause.span.start <= expr.span.start
                        && expr.span.start < clause.span.end
                }) {
                    used.extend(
                        candidates
                            .iter()
                            .filter(|clause| {
                                clause.kind == SymbolKind::Function && clause.scope == symbol.scope
                            })
                            .map(|clause| (clause.selection.start, clause.selection.end)),
                    );
                }
            }
        });
    }
    let mut reflected = BTreeSet::new();
    let mut costly = BTreeSet::new();
    for statement in &module.statements {
        statement.visit(&mut |binding| {
            if let StatementKind::Bind { kind, value, .. } = &binding.kind {
                let checked = checked.filter(|_| inspect_root && binding.span == statement.span);
                if checked.is_some() && *kind == BindingKind::Sig {
                    costly.insert(binding.span.start);
                }
                value.visit(&mut |expr| {
                    if matches!(expr.kind, ExprKind::Reflect { .. }) {
                        reflected.insert(binding.span.start);
                    }
                    if checked.is_some_and(|checked| super::expensive(expr, checked).is_some()) {
                        costly.insert(binding.span.start);
                    }
                });
            }
        });
    }
    for symbol in symbols {
        let span = symbol.selection;
        if matches!(
            symbol.kind,
            SymbolKind::Function | SymbolKind::Variable | SymbolKind::Constant
        ) && (inspect_root || !symbol.root)
            && span.end > span.start
            && !symbol.name.starts_with('_')
            && !used.contains(&(span.start, span.end))
            && !reflected.contains(&symbol.span.start)
        {
            let (severity, message) = if costly.contains(&symbol.span.start) {
                (
                    LintSeverity::Warning,
                    format!(
                        "'{}' is never referenced in this script. Demand preparation can leave eligible pure work unevaluated. Full check and inspection still evaluate it. Remove unused work or prefix an intentional inspection binding with '_'",
                        symbol.name
                    ),
                )
            } else {
                (
                    LintSeverity::Unused,
                    format!("'{}' is never used.", symbol.name),
                )
            };
            diagnostics.push(issue(severity, "L001", message, source, span));
        }
    }
}
