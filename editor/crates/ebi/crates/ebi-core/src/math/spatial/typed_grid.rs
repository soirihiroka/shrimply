//! The voxel value, inactive background and sampled field share one element type.
use super::*;
use std::collections::BTreeMap;

fn items() -> [Type; 4] {
    [NUM, Type::Bool, Type::vec(NUM, 3), Type::vec(LEN, 3)]
}

pub(super) fn any_item() -> Type {
    Type::union_of(items())
}

pub(super) fn item(ty: &Type) -> Result<Type, String> {
    items()
        .into_iter()
        .find(|candidate| candidate.accepts(ty))
        .ok_or_else(|| format!("expected scalar, Boolean or XYZ grid data, got {ty}"))
}

pub(super) fn field_type(item: Type) -> Type {
    grid_type(item, false)
}

pub(super) fn grid_type(item: Type, packed: bool) -> Type {
    let mut columns = BTreeMap::from(
        [
            ("origin", Type::vec(LEN, 3)),
            ("spacing", LEN),
            ("size", Type::vec(NUM, 3)),
            ("values", Type::list(item.clone())),
            ("active", Type::list(Type::Bool)),
            ("background", item),
        ]
        .map(|(k, v)| (String::from(k), v)),
    );
    if packed {
        columns.insert("runs".into(), Type::list(NUM));
    }
    let simple = Type::Record(columns.clone());
    columns.insert("basis".into(), grid_frame::basis_type());
    Type::union_of([simple, Type::Record(columns)])
}

pub(super) fn vectors(unit: Type) -> Type {
    let item = Type::vec(unit, 3);
    Type::union_of([Type::list(item.clone()), field_type(item)])
}

pub(super) fn any_grid() -> Type {
    Type::union_of(items().map(field_type))
}

pub(super) fn item_type(grid: &Type) -> Result<Type, String> {
    let ty = item(&grid.record_field("background")?)?;
    if !field_type(ty.clone()).accepts(grid) {
        return Err(format!(
            "expected a grid with matching {ty} values and background"
        ));
    }
    Ok(ty)
}

pub(super) fn sample_result(
    op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    let ty = item_type(&args["volume"])?;
    if let Some(bg) = args.get("background")
        && !ty.accepts(bg)
    {
        return Err(format!("expected {ty} grid background, got {bg}"));
    }
    match op {
        Op::GridInfo => Ok(grid_frame::info_type(ty)),
        Op::GridTransform
            if args.contains_key("transform")
                && ["origin", "spacing", "basis"]
                    .iter()
                    .any(|k| args.contains_key(*k)) =>
        {
            Err("supply transform or separate lattice components".into())
        }
        Op::SampleGrid => {
            rasterize::checked_result(op, args, result)?;
            Ok(Type::list(ty))
        }
        Op::SampleVoxel => Ok(Type::record([
            ("values", Type::list(ty)),
            ("active", Type::list(Type::Bool)),
        ])),
        _ => Ok(field_type(ty)),
    }
}

pub(super) fn masked(values: &Value, active: &[bool], background: &Value) -> Result<Value, String> {
    let Value::List(values) = values else {
        return Err("expected a list of grid values".into());
    };
    let ty = item(&background.ty())?;
    if values.len() != active.len() || !ty.accepts(&values.element_type) {
        return Err(format!("expected one {ty} value per active flag"));
    }
    if *values.element_type == ty && active.iter().all(|&on| on) {
        return Ok(Value::List(values.clone()));
    }
    Ok(Value::List(values.try_map_values(ty, |i, value| {
        Ok(if active[i] { value } else { background }.clone())
    })?))
}

pub(super) fn record(
    a: Args<'_>,
    values: Value,
    active: Value,
    background: Value,
) -> Result<Value, String> {
    let mut fields = ArgMap::from_iter([
        ("origin".to_owned(), a.req("origin")?.clone()),
        ("size".to_owned(), a.req("size")?.clone()),
        ("spacing".to_owned(), a.req("spacing")?.clone()),
        ("values".to_owned(), values),
        ("active".to_owned(), active),
        ("background".to_owned(), background),
    ]);
    if let Some(basis) = a.opt("basis") {
        fields.insert("basis".into(), basis.clone());
    }
    Ok(Value::Record(fields))
}
