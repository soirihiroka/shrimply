//! All output channels share an immutable finite lattice and activity mask.
use super::*;
use std::collections::BTreeMap;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    if op == Op::GridPointsInfo {
        return (
            vec![
                ("volume", typed_grid::any_grid(), true),
                ("selection", selection_type(), false),
            ],
            points_result(NUM),
        );
    }
    (
        vec![
            ("origin", Type::vec(LEN, 3), false),
            ("spacing", LEN, false),
            ("basis", grid_frame::basis_type(), false),
            ("size", Type::vec(NUM, 3), false),
            ("values", Type::Unknown, false),
            ("background", typed_grid::any_item(), false),
            ("volume", typed_grid::any_grid(), false),
            ("fields", Type::Unknown, false),
            ("selection", selection_type(), false),
        ],
        volume::field_type(),
    )
}

fn points_result(item: Type) -> Type {
    Type::record([
        ("points", points_type(3, Unit::Length)),
        ("indices", Type::list(NUM)),
        ("extents", Type::list(NUM)),
        ("tiles", Type::list(Type::Bool)),
        ("voxels", points_type(3, Unit::Number)),
        ("values", Type::list(item)),
    ])
}

// A row callback over existing topology supplies one exterior sample in
// addition to the dense column. Plain lists use the type's neutral background.
fn channel_type(ty: &Type) -> Result<Type, String> {
    let input = |ty: &Type| {
        if *ty == Type::Color {
            Ok(Type::Color)
        } else {
            typed_grid::item(ty)
        }
    };
    let item = match ty {
        Type::Record(fields) => {
            let item = input(&ty.record_field("background")?)?;
            if fields.len() != 2 || !Type::list(item.clone()).accepts(&ty.record_field("samples")?)
            {
                return Err("grid channel requires matching samples and background".into());
            }
            Ok(item)
        }
        Type::List(item, _) => input(item),
        _ => input(ty),
    }?;
    Ok(if item == Type::Color {
        Type::vec(NUM, 3)
    } else {
        item
    })
}

fn rgb(v: &Value) -> Result<Value, String> {
    let [r, g, b, _] = attributes::Kind::Color.channels(v)?;
    numbers([r, g, b], Unit::Number)
}

pub(super) fn checked_result(op: Op, args: &BTreeMap<String, Type>) -> Result<Type, String> {
    if op == Op::GridPointsInfo {
        return Ok(points_result(typed_grid::item_type(&args["volume"])?));
    }
    let from_grid = args.contains_key("volume");
    if from_grid && args.contains_key("basis")
        || ["origin", "size", "spacing"]
            .iter()
            .any(|key| args.contains_key(*key) == from_grid)
    {
        return Err("provide either volume or all of origin, spacing and size".into());
    }
    if let Some(fields) = args.get("fields") {
        if args.contains_key("values") || args.contains_key("background") {
            return Err("fields cannot be combined with values or background".into());
        }
        let fields = field_context::fields(fields)?;
        if fields.is_empty() {
            return Err("provide at least one grid field".into());
        }
        let mut result = BTreeMap::new();
        for (key, ty) in fields {
            result.insert(key.clone(), typed_grid::field_type(channel_type(ty)?));
        }
        return Ok(Type::Record(result));
    }
    if args.contains_key("background") && args.contains_key("values") {
        return Err("provide values or a constant background".into());
    }
    let item = if let Some(v) = args.get("values") {
        channel_type(v)?
    } else if let Some(bg) = args.get("background") {
        typed_grid::item(bg)?
    } else {
        NUM
    };
    Ok(typed_grid::field_type(item))
}

pub(super) fn evaluate(
    op: Op,
    args: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let (lattice, layout) = volume::lattice(args)?;
    let n = layout.count;
    let channels = args.opt("fields").map(Value::fields).transpose()?;
    let width = channels.map_or(1, ArgMap::len);
    let mut cost = point_cost(n.saturating_mul(width.saturating_add(1)));
    cost.bytes = n.saturating_mul(size_of::<usize>() + 2);
    if op == Op::GridPointsInfo {
        cost.output_bytes = 0;
    }
    reserve(cost)?;
    let active = Op::row_mask(
        args.opt("selection"),
        args.opt("volume").and(lattice.opt("active")),
        n,
    )?
    .unwrap_or_else(|| vec![true; n]);
    if op == Op::GridPointsInfo {
        let indices: Vec<_> = volume::voxel_order(layout.dims)
            .filter(|&i| active[i])
            .take(MAX_POINTS + 1)
            .collect();
        if indices.len() > MAX_POINTS {
            return Err("too many grid points".into());
        }
        reserve(point_cost(indices.len() * 4))?;
        let data = elements::gather(lattice.req("values")?, n, indices.iter().copied())?;
        return Ok(Value::record([
            (
                "points",
                sockets::vectors(
                    indices.iter().map(|&i| layout.point(i).to_array()),
                    Unit::Length,
                )?,
            ),
            (
                "voxels",
                sockets::vectors(indices.iter().map(|&i| layout.xyz(i)), Unit::Number)?,
            ),
            (
                "extents",
                topology::indices(std::iter::repeat_n(1, indices.len())),
            ),
            (
                "tiles",
                topology::flags(std::iter::repeat_n(false, indices.len())),
            ),
            ("indices", topology::indices(indices)),
            ("values", data),
        ]));
    }
    let flags = topology::flags(active.iter().copied());
    let build = |v: &Value| -> Result<Value, String> {
        let (samples, background) = match v {
            Value::Record(row) => {
                let field = Args::new(row);
                (
                    Some(field.req("samples")?),
                    field.req("background")?.clone(),
                )
            }
            Value::List(col) if args.opt("background").is_none() => {
                (Some(v), lookup::default_value(&col.element_type)?)
            }
            _ => (None, v.clone()),
        };
        let color = matches!(background, Value::Color(_));
        let background = if color { rgb(&background)? } else { background };
        let values = match samples {
            None => Value::List(crate::List::typed(
                background.ty().widen_literals(),
                vec![background.clone(); n],
            )),
            Some(Value::List(col)) if color => {
                if col.len() != n {
                    return Err("expected one color per voxel".into());
                }
                Value::List(col.try_map_values(Type::vec(NUM, 3), |i, v| {
                    if active[i] {
                        rgb(v)
                    } else {
                        Ok(background.clone())
                    }
                })?)
            }
            Some(samples) => typed_grid::masked(samples, &active, &background)?,
        };
        typed_grid::record(lattice, values, flags.clone(), background)
    };
    if let Some(cols) = channels {
        let mut out = ArgMap::new();
        for (name, v) in cols {
            out.insert(name.clone(), build(v)?);
        }
        Ok(Value::Record(out))
    } else {
        build(
            args.opt("values")
                .or_else(|| args.opt("background"))
                .unwrap_or(&Value::scalar(0)),
        )
    }
}
