//! One operator contract used by both the type checker and preparation evaluator.
use super::linear;
use crate::{Fraction, Number, Type, Unit, Value};

pub fn scalar_unit(ty: &Type) -> Option<Unit> {
    match ty {
        Type::Numeric(unit) => Some(*unit),
        Type::RefinedNumeric(domain) => Some(domain.unit),
        Type::Fraction => Some(Unit::Number),
        Type::BoundedVariable(_, bound) => match bound.as_ref() {
            crate::TypeBound::Numeric => Some(Unit::Number),
            crate::TypeBound::Type(ty) => scalar_unit(ty),
            _ => None,
        },
        _ => None,
    }
}

fn is_refined_var(ty: &Type) -> bool {
    matches!(ty, Type::BoundedVariable(_, b) if matches!(b.as_ref(), crate::TypeBound::Type(t) if matches!(t.as_ref(), Type::RefinedNumeric(_))))
}

pub fn binary_type(op: &str, a: &Type, b: &Type) -> Result<Type, String> {
    if op == "concat" {
        return a.concatenate(b);
    }
    if let Type::Signal(inner) = a {
        return binary_type(op, inner, b);
    }
    if let Type::Signal(inner) = b {
        return binary_type(op, a, inner);
    }
    if matches!(a, Type::Series(_)) || matches!(b, Type::Series(_)) {
        fn strip(ty: &Type) -> &Type {
            match ty {
                Type::Series(inner) => inner.as_ref(),
                _ => ty,
            }
        }
        return crate::dataframe::binary_type(op, strip(a), strip(b)).map(Type::series);
    }
    if matches!(op, "and" | "or") && *a == Type::Bool && *b == Type::Bool {
        return Ok(Type::Bool);
    }
    let same_scale = scalar_unit(a)
        .zip(scalar_unit(b))
        .is_some_and(|(a, b)| a.comparable(b));
    let both_str = Type::String.accepts(a) && Type::String.accepts(b);
    if matches!(op, "==" | "!=")
        && (a.accepts(b)
            || b.accepts(a)
            || matches!((a, b), (Type::List(x, _), Type::List(y, _)) if **x == Type::Unknown || **y == Type::Unknown || x.accepts(y) || y.accepts(x))
            || both_str
            || same_scale)
    {
        return Ok(Type::Bool);
    }
    if matches!(op, "<" | ">" | "<=" | ">=") && (both_str || same_scale) {
        return Ok(Type::Bool);
    }
    let arith = matches!(op, "+" | "-" | "*" | "/" | "%" | "**");
    if arith {
        let var = if matches!(a, Type::BoundedVariable(..)) {
            Some((a, b))
        } else if matches!(b, Type::BoundedVariable(..)) {
            Some((b, a))
        } else {
            None
        };
        if let Some((var, other)) = var
            && scalar_unit(var) == Some(Unit::Number)
            && scalar_unit(other) == Some(Unit::Number)
        {
            if is_refined_var(var) {
                return Ok(Type::Numeric(Unit::Number));
            }
            if other == var || matches!(other, Type::Numeric(Unit::Number)) {
                return Ok(var.clone());
            }
            return Err("arithmetic across distinct generic numeric types is ambiguous; use the same type parameter for both operands".into());
        }
    }
    if let (Some(x), Some(y)) = (scalar_unit(a), scalar_unit(b)) {
        let unit = Number::binary_unit(op, x, y)?;
        return Ok(
            if unit == Unit::Number && (*a == Type::Fraction || *b == Type::Fraction) {
                Type::Fraction
            } else {
                Type::Numeric(unit)
            },
        );
    }
    if matches!(op, "+" | "/") && both_str {
        return Ok(Type::String);
    }
    if op == "*"
        && matches!(b, Type::List(..))
        && let Some(result) = linear::matrix::product_type(a, b)
    {
        return result;
    }
    if let (Type::List(x, lx), Type::List(y, ly)) = (a, b)
        && arith
    {
        let length = match (*lx, *ly) {
            (crate::ListLength::Exact(x), crate::ListLength::Exact(y)) if x != y => {
                return Err(format!(
                    "pointwise List arithmetic requires matching lengths, found {x} and {y}; use concat(a,b) to concatenate"
                ));
            }
            (crate::ListLength::Exact(len), _) | (_, crate::ListLength::Exact(len)) => {
                crate::ListLength::Exact(len)
            }
            _ => crate::ListLength::Unknown,
        };
        if unary_type("+", x).is_err() || unary_type("+", y).is_err() {
            return Err("List arithmetic requires numeric elements; concatenate lists explicitly with concat(a,b)".into());
        }
        return Ok(Type::List(Box::new(binary_type(op, x, y)?), length));
    }
    if matches!(op, "*" | "/")
        && let Type::List(inner, len) = a
        && scalar_unit(b).is_some()
    {
        return Ok(Type::List(Box::new(binary_type(op, inner, b)?), *len));
    }
    if op == "*"
        && let Type::List(inner, len) = b
        && scalar_unit(a).is_some()
    {
        return Ok(Type::List(Box::new(binary_type(op, a, inner)?), *len));
    }
    Err(format!(
        "operator '{op}' requires compatible operands; found {a} and {b}"
    ))
}

pub fn unary_type(op: &str, ty: &Type) -> Result<Type, String> {
    if let Type::Signal(inner) = ty {
        return unary_type(op, inner);
    }
    if let Type::Series(inner) = ty {
        return crate::dataframe::unary_type(op, inner).map(Type::series);
    }
    if matches!(op, "not" | "!") && *ty == Type::Bool {
        return Ok(Type::Bool);
    }
    if matches!(op, "+" | "-")
        && (scalar_unit(ty).is_some()
            || matches!(ty, Type::List(inner, _) if unary_type(op, inner).is_ok()))
    {
        if is_refined_var(ty) {
            return Ok(Type::Numeric(Unit::Number));
        }
        return Ok(if let Type::RefinedNumeric(d) = ty {
            Type::Numeric(d.unit)
        } else {
            ty.clone()
        });
    }
    Err(format!("operator '{op}' is not defined for {ty}"))
}

fn map_list(
    list: crate::List,
    inner: Box<Type>,
    mut apply: impl FnMut(usize, &Value) -> Result<Value, String>,
) -> Result<Value, String> {
    let mut values = list.values.clone();
    for (i, orig) in list.values.iter().enumerate() {
        let v = apply(i, orig)?;
        if v != *orig {
            values.set(i, v);
        }
    }
    let inner = if inner.as_ref() == list.element_type.as_ref() {
        list.element_type.clone()
    } else {
        inner.into()
    };
    Ok(Value::List(crate::List::from_values(inner, values)))
}

pub fn unary(op: &str, value: Value) -> Result<Value, String> {
    match value {
        Value::Series(s) => s.unary(op).map(|s| Value::Series(std::sync::Arc::new(s))),
        Value::Bool(v) if matches!(op, "not" | "!") => Ok(Value::Bool(!v)),
        Value::Number(mut n) if op == "-" => {
            n.value = -n.value;
            Ok(Value::Number(n))
        }
        Value::Fraction(v) if op == "-" => Ok(Value::Fraction(-v)),
        Value::Number(_) | Value::Fraction(_) if op == "+" => Ok(value),
        _ => {
            let ty = unary_type(op, &value.ty())?;
            if op == "+" {
                return Ok(value);
            }
            if let (Value::List(list), Type::List(inner, _)) = (value, ty) {
                return map_list(list, inner, |_, v| unary(op, v.clone()));
            }
            Err("unsupported unary operand".into())
        }
    }
}

fn identity_list<'a>(op: &str, a: &'a Value, b: &'a Value) -> Option<&'a Value> {
    let is_one = |n: &Number| n.unit == Unit::Number && n.value == Fraction::from(1);
    let (list, val) = match (a, b) {
        (Value::List(l), Value::Number(n)) if matches!(op, "*" | "/") && is_one(n) => (l, a),
        (Value::Number(n), Value::List(l)) if op == "*" && is_one(n) => (l, b),
        _ => return None,
    };
    unary_type("+", list.element_type.as_ref())
        .is_ok()
        .then_some(val)
}

/// The interpreter and performance diagnostics charge work after no-op proofs.
pub fn binary_work(op: &str, a: &Value, b: &Value) -> usize {
    if !matches!((a, b), (Value::List(_), _) | (_, Value::List(_)))
        || !matches!(op, "+" | "-" | "*" | "/" | "%" | "**")
        || identity_list(op, a, b).is_some()
    {
        return 0;
    }
    match (a, b) {
        (Value::List(a), Value::List(b))
            if op == "*" && linear::matrix::shape(&Value::List(a.clone()).ty()).is_some() =>
        {
            let cols = a
                .values
                .front()
                .and_then(|v| v.list().ok())
                .map_or(0, |r| r.len());
            let out_cols = b
                .values
                .front()
                .and_then(|v| v.list().ok())
                .map_or(1, |r| r.len());
            a.len()
                .saturating_mul(cols)
                .saturating_mul(out_cols)
                .saturating_mul(2)
        }
        (Value::List(a), Value::List(b)) => a.len().max(b.len()),
        (Value::List(v), _) | (_, Value::List(v)) => v.len(),
        _ => 0,
    }
}

pub fn binary(op: &str, a: Value, b: Value) -> Result<Value, String> {
    if let (Some(x), Some(y)) = (a.as_number(), b.as_number()) {
        if matches!(op, "+" | "-" | "*" | "/" | "%" | "**") {
            let res = x.binary(op, y)?;
            return Ok(
                if res.unit == Unit::Number
                    && (matches!(a, Value::Fraction(_)) || matches!(b, Value::Fraction(_)))
                {
                    Value::Fraction(res.value)
                } else {
                    Value::Number(res)
                },
            );
        }
        if x.unit.comparable(y.unit) && matches!(op, "==" | "!=" | "<" | ">" | "<=" | ">=") {
            return Ok(compare(op, x.value.cmp(&y.value)));
        }
    }
    if matches!(a, Value::Series(_)) || matches!(b, Value::Series(_)) {
        return crate::dataframe::Series::binary(op, a, b)
            .map(|s| Value::Series(std::sync::Arc::new(s)));
    }
    let ty = match binary_type(op, &a.ty(), &b.ty()) {
        Ok(ty) => ty,
        Err(_) if matches!(op, "==" | "!=") => return Ok(Value::Bool(op == "!=")),
        Err(msg) => return Err(msg),
    };
    if let Some(value) = identity_list(op, &a, &b) {
        return Ok(value.clone());
    }
    if matches!(op, "==" | "!=") {
        return Ok(Value::Bool(if op == "==" { a == b } else { a != b }));
    }
    if matches!(op, "<" | ">" | "<=" | ">=") {
        return Ok(compare(op, a.string()?.cmp(b.string()?)));
    }
    if matches!(op, "and" | "or") {
        return Ok(b);
    }
    match (a, b) {
        (Value::String(a), Value::String(b)) if op == "/" => std::path::Path::new(a.as_ref())
            .join(b.as_ref())
            .into_os_string()
            .into_string()
            .map(|p| Value::String(p.into()))
            .map_err(|_| "joined path is not valid UTF-8".into()),
        (Value::String(a), Value::String(b)) => Ok(Value::String(format!("{a}{b}").into())),
        (Value::List(a), Value::List(b)) => {
            if op == "*" && linear::matrix::shape(&Value::List(a.clone()).ty()).is_some() {
                return linear::matrix::product(&a, &b);
            }
            let Type::List(inner, _) = ty else {
                unreachable!("checked List result")
            };
            if op == "concat" {
                let mut values = a.values;
                values.append(b.values);
                return Ok(Value::List(crate::List::from_values(inner.into(), values)));
            }
            if a.len() != b.len() {
                return Err(format!(
                    "pointwise List arithmetic requires matching lengths, found {} and {}",
                    a.len(),
                    b.len()
                ));
            }
            map_list(a, inner, |i, left| binary(op, left.clone(), b[i].clone()))
        }
        (Value::List(list), scalar) | (scalar, Value::List(list)) => {
            let Type::List(inner, _) = ty else {
                unreachable!("checked List result")
            };
            map_list(list, inner, |_, v| binary(op, v.clone(), scalar.clone()))
        }
        _ => Err("unsupported arithmetic operands".into()),
    }
}

fn compare(op: &str, ord: std::cmp::Ordering) -> Value {
    Value::Bool(match op {
        "==" => ord.is_eq(),
        "!=" => !ord.is_eq(),
        "<" => ord.is_lt(),
        ">" => ord.is_gt(),
        "<=" => ord.is_le(),
        ">=" => ord.is_ge(),
        _ => unreachable!("comparison operator"),
    })
}
