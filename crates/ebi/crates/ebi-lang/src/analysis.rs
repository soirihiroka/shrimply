//! Shared typed expression lookup and bounded constant evaluation.
use crate::{
    ast::{Expr, ExprKind},
    prelude,
};
use ebi_core::{Number, Type, Value, math};
use std::collections::BTreeMap;

pub(crate) fn lookup<'a>(expr: &Expr, env: &'a impl crate::checker::TypeScope) -> Option<&'a Type> {
    let declared = match &expr.kind {
        ExprKind::Name(name) => env.get_type(name),
        ExprKind::Member(base, name) => {
            if let Type::Record(fields) = lookup(base, env)? {
                fields.get(name)
            } else {
                None
            }
        }
        _ => None,
    };
    declared.or_else(|| env.expression_type(expr.span))
}
pub(crate) fn returns_signal(expr: &Expr, env: &impl crate::checker::TypeScope) -> bool {
    matches!(expr.kind, ExprKind::Call { .. }) && matches!(lookup(expr, env), Some(Type::Signal(_)))
}

pub(crate) fn constant(expr: &Expr, values: &BTreeMap<String, Value>) -> Option<Value> {
    match &expr.kind {
        ExprKind::Number(text) => Number::parse(text).ok().map(Value::Number),
        ExprKind::String(text) => Some(Value::String(text.as_str().into())),
        ExprKind::Bool(v) => Some(Value::Bool(*v)),
        ExprKind::Name(name) => values
            .get(name)
            .or_else(|| {
                prelude::values()
                    .get(name.as_str())
                    .map(|declaration| &declaration.value)
            })
            .cloned(),
        ExprKind::Unary(op, value) => math::operations::unary(op, constant(value, values)?).ok(),
        ExprKind::Binary(op, a, b) => {
            let left = constant(a, values)?;
            if let Value::Bool(value) = left
                && (op == "and" && !value || op == "or" && value)
            {
                return Some(Value::Bool(value));
            }
            math::operations::binary(op, left, constant(b, values)?).ok()
        }
        ExprKind::Conditional { condition, yes, no } => {
            let condition = constant(condition, values)?.boolean().ok()?;
            constant(if condition { yes } else { no }, values)
        }
        _ => None,
    }
}

pub(crate) fn remaining_signature(
    signature: &ebi_core::Signature,
    bindings: &BTreeMap<String, Type>,
    bound: impl Fn(&str) -> bool,
) -> ebi_core::Signature {
    let mut signature = signature.clone();
    let required = signature.parameters.len() - signature.default_count;
    signature.default_count = signature.parameters[required..]
        .iter()
        .filter(|parameter| !bound(&parameter.name))
        .count();
    signature
        .parameters
        .retain(|parameter| !bound(&parameter.name));
    if !bindings.is_empty() {
        signature
            .generics
            .retain(|generic| !bindings.contains_key(&generic.name));
        for parameter in &mut signature.parameters {
            parameter.ty = parameter.ty.substitute(bindings);
        }
        *signature.result = signature.result.substitute(bindings);
    }
    signature
}

pub(crate) fn constructor_name(name: &str, schemas: &BTreeMap<String, Type>) -> bool {
    schemas.contains_key(name) || name.rsplit_once('.').is_some_and(|(namespace, tag)| {
        matches!(schemas.get(namespace), Some(Type::Enum { variants, .. }) if variants.contains_key(tag))
    })
}
