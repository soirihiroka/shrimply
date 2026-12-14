//! Bounded rectangular algebra; matrices have no representation beyond nested Lists.
use super::ListFunction;
use crate::{List, ListLength, Number, Type, Unit, Value};

pub const MAX_DIMENSION: usize = 64;

pub fn is_matrix(list: &List) -> bool {
    matches!(list.element_type.as_ref(), Type::List(element, _) if numeric(element))
}

pub fn shape(ty: &Type) -> Option<(ListLength, ListLength)> {
    let Type::List(row, rows) = ty else {
        return None;
    };
    let Type::List(element, cols) = row.as_ref() else {
        return None;
    };
    numeric(element).then_some((*rows, *cols))
}

fn numeric(ty: &Type) -> bool {
    super::super::operations::scalar_unit(ty) == Some(Unit::Number)
        || matches!(ty, Type::Union(opts) if !opts.is_empty() && opts.iter().all(numeric))
}

pub fn type_of(rows: ListLength, columns: ListLength) -> Type {
    Type::List(
        Box::new(Type::List(Box::new(Type::Numeric(Unit::Number)), columns)),
        rows,
    )
}

fn matching(a: ListLength, b: ListLength) -> Result<(), String> {
    if let (ListLength::Exact(a), ListLength::Exact(b)) = (a, b)
        && a != b
    {
        return Err(format!("matrix dimensions do not match: {a} versus {b}"));
    }
    Ok(())
}

fn bounded(length: ListLength) -> Result<(), String> {
    if let ListLength::Exact(len) = length
        && (len == 0 || len > MAX_DIMENSION)
    {
        return Err(format!(
            "matrix dimensions must be between 1 and {MAX_DIMENSION}; found {len}"
        ));
    }
    Ok(())
}

pub fn function_type(function: ListFunction, ty: &Type) -> Result<Type, String> {
    let (rows, cols) = shape(ty)
        .ok_or("matrix operation requires a rectangular nested List of dimensionless numbers")?;
    bounded(rows)?;
    bounded(cols)?;
    if matches!(function, ListFunction::Inverse) {
        matching(rows, cols)?;
        Ok(type_of(rows, cols))
    } else {
        let Type::List(row, _) = ty else {
            unreachable!()
        };
        let Type::List(element, _) = row.as_ref() else {
            unreachable!()
        };
        Ok(Type::List(
            Box::new(Type::List(element.clone(), rows)),
            cols,
        ))
    }
}

pub fn product_type(a: &Type, b: &Type) -> Option<Result<Type, String>> {
    let (rows, cols) = shape(a)?;
    Some((|| {
        bounded(rows)?;
        bounded(cols)?;
        if let Some((r_rows, r_cols)) = shape(b) {
            bounded(r_rows)?;
            bounded(r_cols)?;
            matching(cols, r_rows)?;
            Ok(type_of(rows, r_cols))
        } else if let Type::List(element, len) = b
            && numeric(element)
        {
            matching(cols, *len)?;
            Ok(Type::List(Box::new(Type::Numeric(Unit::Number)), rows))
        } else {
            Err("matrix multiplication requires a numeric List or rectangular nested List".into())
        }
    })())
}

fn rows(list: &List) -> Result<Vec<&List>, String> {
    bounded(ListLength::Exact(list.len()))?;
    let rows = list
        .iter()
        .map(|v| match v {
            Value::List(r) => Ok(r),
            _ => Err("matrix rows must be numeric Lists".to_owned()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let cols = rows[0].len();
    bounded(ListLength::Exact(cols))?;
    if rows.iter().any(|r| r.len() != cols) {
        return Err("matrix rows must all have the same length".into());
    }
    Ok(rows)
}

fn transpose_rows(rows: &[&List]) -> Vec<List> {
    (0..rows[0].len())
        .map(|col| {
            List::typed(
                rows[0].element_type.as_ref().clone(),
                rows.iter().map(|r| r[col].clone()).collect(),
            )
        })
        .collect()
}

fn collect(rows: impl IntoIterator<Item = List>, columns: usize) -> Value {
    let mut rows = rows.into_iter().peekable();
    let element = rows
        .peek()
        .expect("nonempty bounded matrix")
        .element_type
        .as_ref()
        .clone();
    Value::List(List::typed(
        Type::List(Box::new(element), ListLength::Exact(columns)),
        rows.map(Value::List).collect(),
    ))
}

pub fn product(a: &List, b: &List) -> Result<Value, String> {
    let left = rows(a)?;
    if !is_matrix(b) {
        if left[0].len() != b.len() {
            return Err("matrix column count must match vector length".into());
        }
        let vals = left
            .iter()
            .map(|r| super::list_dot(r, b).map(Value::Number))
            .collect::<Result<_, _>>()?;
        return Ok(Value::List(List::typed(Type::Numeric(Unit::Number), vals)));
    }
    let right = rows(b)?;
    if left[0].len() != right.len() {
        return Err("left matrix column count must match right matrix row count".into());
    }
    let cols = right[0].len();
    let transposed = transpose_rows(&right);
    let output = left
        .iter()
        .map(|row| {
            let vals = transposed
                .iter()
                .map(|col| super::list_dot(row, col).map(Value::Number))
                .collect::<Result<_, _>>()?;
            Ok(List::typed(Type::Numeric(Unit::Number), vals))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(collect(output, cols))
}

pub fn evaluate(function: ListFunction, list: &List) -> Result<Value, String> {
    let rows = rows(list)?;
    if matches!(function, ListFunction::Transpose) {
        return Ok(collect(transpose_rows(&rows), rows.len()));
    }
    let size = rows.len();
    if rows[0].len() != size {
        return Err("inverse requires a square nested List".into());
    }
    let mut left: Vec<Vec<Number>> = rows
        .iter()
        .map(|r| r.iter().map(Value::number).collect())
        .collect::<Result<_, _>>()?;
    let mut right: Vec<Vec<Number>> = (0..size)
        .map(|r| {
            (0..size)
                .map(|c| Number::scalar(i64::from(r == c)))
                .collect()
        })
        .collect();
    for col in 0..size {
        let pivot = (col..size)
            .find(|&r| left[r][col].value != 0.into())
            .ok_or("matrix is singular and has no inverse")?;
        for m in [&mut left, &mut right] {
            m.swap(col, pivot);
        }
        let divisor = left[col][col];
        for m in [&mut left, &mut right] {
            for cell in &mut m[col] {
                *cell = cell.binary("/", divisor)?;
            }
        }
        for row in 0..size {
            if row == col {
                continue;
            }
            let factor = left[row][col];
            for m in [&mut left, &mut right] {
                for i in 0..size {
                    let sub = factor.binary("*", m[col][i])?;
                    m[row][i] = m[row][i].binary("-", sub)?;
                }
            }
        }
    }
    Ok(collect(
        right.into_iter().map(|r| {
            List::typed(
                Type::Numeric(Unit::Number),
                r.into_iter().map(Value::Number).collect(),
            )
        }),
        size,
    ))
}

pub fn work(function: ListFunction, list: &List) -> Result<usize, String> {
    let rows = rows(list)?;
    let cells = rows.len() * rows[0].len();
    Ok(if matches!(function, ListFunction::Inverse) {
        cells * rows.len() * 6
    } else {
        cells
    })
}
