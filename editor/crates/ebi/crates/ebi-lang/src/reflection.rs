//! Static identities for expression inputs, independent of their runtime values.
use crate::ast::*;
use ebi_core::{Diagnostic, Span, Type};
use std::collections::BTreeMap;

pub(crate) fn identities(
    source: &str,
    module: &Module,
) -> Result<BTreeMap<usize, String>, Diagnostic> {
    let mut identities = BTreeMap::new();
    for statement in &module.statements {
        match &statement.kind {
            StatementKind::Bind {
                kind: BindingKind::Sig,
                value,
                ..
            } => reject(
                source,
                value,
                "reflect(...) cannot be declared inside a lazy sig; bind the editable input with let/mut first, then derive the sig from it",
            )?,
            StatementKind::Bind { name, value, .. } => {
                collect(source, value, name, &mut identities, false)?
            }
            StatementKind::Assign { value, .. } => reject(
                source,
                value,
                "reflection inputs are declared once with let/mut; assignments cannot create reflect(...) inputs",
            )?,
            StatementKind::Expr(value) => {
                let name = semantic_name(value).unwrap_or_else(|| "input".into());
                collect(source, value, &name, &mut identities, true)?;
            }
            StatementKind::If {
                condition: value, ..
            }
            | StatementKind::For {
                iterable: value, ..
            }
            | StatementKind::Repeat { count: value, .. }
            | StatementKind::Match { value, .. } => {
                let label = match &statement.kind {
                    StatementKind::If { .. } => "condition",
                    StatementKind::For { .. } => "iterable",
                    StatementKind::Repeat { .. } => "repeat.count",
                    StatementKind::Match { .. } => "match",
                    _ => unreachable!(),
                };
                collect(source, value, label, &mut identities, false)?;
                let mut err = None;
                statement.visit_child_blocks(|body| {
                    if err.is_none()
                        && let Err(e) = reject_block(source, body)
                    {
                        err = Some(e);
                    }
                });
                if let Some(e) = err {
                    return Err(e);
                }
            }
            StatementKind::Function { .. } | StatementKind::Return(Some(_)) => {
                reject_block(source, std::slice::from_ref(statement))?;
            }
            _ => {}
        }
    }
    Ok(identities)
}
const PLACEMENT: &str = "reflect(...) must execute exactly once at module scope; move this input above the function, loop, or branch and refer to its binding inside the body";
fn failure(source: &str, message: &str, span: Span) -> Diagnostic {
    Diagnostic::new("S113", message, source, span)
}
fn reject(source: &str, expr: &Expr, message: &str) -> Result<(), Diagnostic> {
    let mut invalid = None;
    expr.visit_while(&mut |node| {
        if matches!(node.kind, ExprKind::Reflect { .. }) {
            invalid.get_or_insert(node.span);
        }
        invalid.is_none()
    });
    invalid.map_or(Ok(()), |span| Err(failure(source, message, span)))
}
fn reject_block(source: &str, body: &[Statement]) -> Result<(), Diagnostic> {
    for statement in body {
        let mut invalid = None;
        statement.visit_all_expressions(&mut |expr| {
            if invalid.is_none() && matches!(expr.kind, ExprKind::Reflect { .. }) {
                invalid = Some(expr.span);
            }
        });
        if let Some(span) = invalid {
            return Err(failure(source, PLACEMENT, span));
        }
    }
    Ok(())
}
fn semantic_name(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Call { callee, .. } => callee.qualified_name(),
        ExprKind::Reflect { value, .. } => semantic_name(value),
        _ => expr.qualified_name(),
    }
}
fn collect(
    source: &str,
    expr: &Expr,
    name: &str,
    identities: &mut BTreeMap<usize, String>,
    anonymous: bool,
) -> Result<(), Diagnostic> {
    // Count once per top expression; binary-search span ranges instead of rescanning subtrees.
    let mut positions = Vec::new();
    expr.visit(&mut |node| {
        if matches!(node.kind, ExprKind::Reflect { .. }) {
            positions.push(node.span.start);
        }
    });
    if positions.is_empty() {
        return Ok(());
    }
    positions.sort_unstable();
    Walker {
        source,
        positions: &positions,
        identities,
        anonymous,
    }
    .descend(expr, name)
}

struct Walker<'a> {
    source: &'a str,
    positions: &'a [usize],
    identities: &'a mut BTreeMap<usize, String>,
    anonymous: bool,
}

impl Walker<'_> {
    fn descend(&mut self, expr: &Expr, name: &str) -> Result<(), Diagnostic> {
        let count = self
            .positions
            .partition_point(|start| *start < expr.span.end)
            - self
                .positions
                .partition_point(|start| *start < expr.span.start);
        if count == 0 {
            return Ok(());
        }
        match &expr.kind {
            ExprKind::Reflect { value, .. } => {
                reject(
                    self.source,
                    value,
                    "reflect defaults cannot contain another reflect(...); bind the inner input first, then use that binding in this default",
                )?;
                self.identities.insert(expr.span.start, name.into());
            }
            ExprKind::Unary(_, value) | ExprKind::Member(value, _) => self.descend(value, name)?,
            ExprKind::Binary(op, left, right) => {
                if matches!(op.as_str(), "and" | "or") {
                    reject(
                        self.source,
                        right,
                        "reflect(...) cannot appear on the right side of 'and' or 'or', because short-circuit evaluation may skip it; bind the input before this expression",
                    )?;
                }
                for (side, value) in [("left", left), ("right", right)] {
                    let path = if count > 1 {
                        format!("{name}.{side}")
                    } else {
                        name.into()
                    };
                    self.descend(value, &path)?;
                }
            }
            ExprKind::Conditional { condition, yes, no } => {
                for arm in [yes, no] {
                    reject(self.source, arm, PLACEMENT)?;
                }
                self.descend(condition, name)?;
            }
            ExprKind::Index(base, index) => {
                for (side, value) in [("value", base), ("index", index)] {
                    let path = if count > 1 {
                        format!("{name}.{side}")
                    } else {
                        name.into()
                    };
                    self.descend(value, &path)?;
                }
            }
            ExprKind::Call { callee, args, .. } => {
                reject(
                    self.source,
                    callee,
                    "reflect(...) cannot be a function call target; reflect an argument value instead",
                )?;
                let call_name = if self.anonymous {
                    callee.qualified_name().unwrap_or_else(|| name.into())
                } else {
                    name.into()
                };
                for (index, (argument, value)) in args.iter().enumerate() {
                    let part = argument
                        .as_deref()
                        .map_or_else(|| index.to_string(), str::to_owned);
                    self.descend(value, &format!("{call_name}.{part}"))?;
                }
            }
            ExprKind::List(values) => {
                for (index, value) in values.iter().enumerate() {
                    self.descend(value, &format!("{name}.{index}"))?;
                }
            }
            ExprKind::Record(fields) => {
                for (field, value) in fields {
                    self.descend(value, &format!("{name}.{field}"))?;
                }
            }
            ExprKind::Dict(entries) => {
                for (index, (key, value)) in entries.iter().enumerate() {
                    self.descend(key, &format!("{name}.key{index}"))?;
                    let part = match &key.kind {
                        ExprKind::String(key) => key.clone(),
                        _ => index.to_string(),
                    };
                    self.descend(value, &format!("{name}.{part}"))?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Generic constraints describe admissible types, not a concrete editor schema.
pub(crate) fn concrete_schema(ty: &Type) -> bool {
    match ty {
        Type::Unknown | Type::Variable(_) | Type::BoundedVariable(..) => false,
        Type::List(inner, _) | Type::Option(inner) | Type::Array(inner) => concrete_schema(inner),
        Type::Record(fields) => fields.values().all(concrete_schema),
        Type::Union(values) => values.iter().all(concrete_schema),
        Type::Enum { variants, .. } => variants.values().flatten().all(concrete_schema),
        _ => true,
    }
}
