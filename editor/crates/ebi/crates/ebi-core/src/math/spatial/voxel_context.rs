//! Deferred grid inputs use the full x-fastest lattice. Masking happens in
//! the consumer, so source indices remain stable across activity changes.
use super::*;

pub(super) fn check(source: Option<&Type>, request: &Type) -> Result<(), String> {
    let item = source.map(typed_grid::item_type).transpose()?;
    let check_column = |key: &str, expected: &Type| -> Result<(), String> {
        let actual = match key {
            "count" => NUM,
            "domain" => Type::String,
            "origin" => Type::vec(LEN, 3),
            "spacing" => LEN,
            "basis" => grid_frame::basis_type(),
            "size" => Type::vec(NUM, 3),
            "indices" | "extents" => Type::list(NUM),
            "positions" => points_type(3, Unit::Length),
            "voxels" => points_type(3, Unit::Number),
            "activity" | "tiles" => Type::list(Type::Bool),
            "topology" if source.is_some() => Type::list(Type::Bool),
            "values" => Type::list(item.clone().ok_or("voxel values require a source volume")?),
            _ => return Err(format!("unknown voxel context input {key}")),
        };
        if !expected.accepts(&actual) {
            return Err(format!(
                "voxel context {key} supplies {actual}, requested {expected}"
            ));
        }
        Ok(())
    };
    for (key, expected) in field_context::fields(request)? {
        if key == "exterior" {
            source.ok_or("exterior requires a source volume")?;
            let row = field_context::row_request(expected)?.ok_or("expected a voxel row")?;
            for (k, ty) in field_context::fields(&row)? {
                check_column(k, ty)?;
            }
        } else {
            check_column(key, expected)?;
        }
    }
    Ok(())
}

pub(super) fn project(
    args: Args<'_>,
    request: &Type,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let (grid, layout) = volume::lattice(args)?;
    let source = args.opt("volume").map(|_| grid);
    let n = layout.count;
    let metadata = |key: &str| -> Result<Value, String> {
        match key {
            "count" => Ok(Value::scalar(n as u64)),
            "domain" => Ok(Value::String("voxel".into())),
            "basis" => grid_frame::basis_value(grid),
            "origin" | "spacing" | "size" => Ok(grid.req(key)?.clone()),
            _ => Err(format!("unknown voxel context input {key}")),
        }
    };
    let requested = field_context::fields(request)?;
    let mut out = ArgMap::new();
    for (key, ty) in requested {
        let value = match key.as_str() {
            // Blender evaluates the inactive exterior once, separately from
            // ordinary rows. Its sentinel coordinate has no dense grid index.
            "exterior" => {
                let input = source.ok_or("exterior requires a source volume")?;
                let fields = field_context::fields(ty)?;
                reserve(point_cost(fields.len()))?;
                let mut row = ArgMap::new();
                for name in fields.keys() {
                    let field = match name.as_str() {
                        "index" | "extent" => Value::scalar(0),
                        "voxel" => numbers([f64::from(i32::MIN); 3], Unit::Number)?,
                        "position" => {
                            numbers(layout.world(DVec3::splat(-0.5)).to_array(), Unit::Length)?
                        }
                        "active" => Value::Bool(false),
                        "tile" => Value::Bool(true),
                        "value" => input.req("background")?.clone(),
                        _ => metadata(name)?,
                    };
                    row.insert(name.clone(), field);
                }
                Value::Record(row)
            }
            "values" => source
                .ok_or("voxel values require a source volume")?
                .req(key)?
                .clone(),
            "activity" | "topology" if source.is_some() => grid.req("active")?.clone(),
            "activity" | "indices" | "tiles" | "extents" => {
                reserve(NativeCost {
                    work: n,
                    bytes: 0,
                    output_bytes: n * size_of::<Value>(),
                })?;
                match key.as_str() {
                    "indices" => topology::indices(0..n),
                    "extents" => topology::indices(std::iter::repeat_n(1, n)),
                    "tiles" => topology::flags(std::iter::repeat_n(false, n)),
                    _ => topology::flags(std::iter::repeat_n(true, n)),
                }
            }
            "positions" | "voxels" => {
                reserve(point_cost(n))?;
                if key == "positions" {
                    sockets::vectors((0..n).map(|i| layout.point(i).to_array()), Unit::Length)?
                } else {
                    sockets::vectors((0..n).map(|i| layout.xyz(i)), Unit::Number)?
                }
            }
            _ => metadata(key)?,
        };
        out.insert(key.clone(), value);
    }
    Ok(Value::Record(out))
}
