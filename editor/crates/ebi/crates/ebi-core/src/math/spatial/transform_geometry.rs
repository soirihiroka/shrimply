//! One affine map per geometry set. Placements retain their shared prototypes.
use super::{super::mesh_shader, *};
use std::collections::BTreeMap;

const COMPONENTS: [&str; 4] = ["translation", "rotation", "scale", "rotation_order"];

pub(super) fn signature() -> (Vec<(&'static str, Type, bool)>, Type) {
    let affine = Type::vec(Type::vec(NUM, 3), 4);
    let matrix = Type::union_of([
        strands::field_type(matrices::matrix_type()),
        strands::field_type(affine),
    ]);
    (
        vec![
            ("object", Series::input_type(), false),
            ("translation", Type::vec(LEN, 3), false),
            ("rotation", Type::vec(Type::angle(), 3), false),
            ("scale", Type::union_of([NUM, Type::vec(NUM, 3)]), false),
            ("rotation_order", Type::String, false),
            ("geometry", Type::Unknown, false),
            ("matrix", matrix, false),
        ],
        Series::ty(),
    )
}

pub(super) fn checked_result(args: &BTreeMap<String, Type>, result: Type) -> Result<Type, String> {
    if args.contains_key("object") == args.contains_key("geometry") {
        return Err("supply exactly one of object or geometry".into());
    }
    if args.contains_key("matrix") && COMPONENTS.iter().any(|&k| args.contains_key(k)) {
        return Err("supply a matrix or transform components".into());
    }
    let Some(geometry) = args.get("geometry") else {
        return Ok(result);
    };
    let components = match geometry {
        Type::Record(columns) => columns.get("components"),
        _ => None,
    };
    let mut children = BTreeMap::new();
    for (name, mut part) in join::parts(geometry)? {
        if part.source == "elements"
            && !points_type(3, Unit::Length).accepts(&part.columns["elements"])
        {
            return Err("expected 3D positions in geometry.elements".into());
        }
        if part.source == "points" {
            let child = match components {
                Some(Type::Record(fields)) => &fields[name],
                _ => geometry,
            };
            cloud::extend_schema(child, &mut part.columns)?;
        }
        if components.is_none() {
            return Ok(Type::Record(part.columns));
        }
        children.insert(name, Type::Record(part.columns));
    }
    Ok(Type::record([("components", Type::record(children))]))
}

fn matrix(a: Args<'_>) -> Result<DMat4, String> {
    if let Some(v) = a.opt("matrix") {
        let columns = v.list()?;
        let value = if columns.len() == 1 { &columns[0] } else { v };
        let cols = value.list()?;
        if cols.len() != 4 {
            return Err("expected one transform with four columns".into());
        }
        let m = if cols[0].list()?.len() == 3 {
            mesh_shader::model(Some(value))?
        } else {
            matrices::read(value)?
        };
        if !matrices::affine(&m) {
            return Err("expected an affine transform".into());
        }
        return Ok(m);
    }
    if a.get("object").is_some() {
        return trs_model_matrix(a.map, "Transform3D");
    }
    let scale = match a.opt("scale") {
        None => DVec3::ONE,
        Some(v) if v.number().is_ok() => DVec3::splat(a.f64("scale")?),
        Some(v) => DVec3::from_array(read_vector(v, Unit::Number)?),
    };
    // Geometry fields use fixed-axis XYZ. Object transforms keep their original order.
    let mut args = a.map.clone();
    args.entry("rotation_order".into())
        .or_insert_with(|| Value::String("XYZ".into()));
    trs_with_scale(&args, scale)
}

fn positions(row: &Value, m: DMat4) -> Result<Value, String> {
    let points = curves::controls(row)?;
    sockets::vectors(
        points.into_iter().map(|p| m.transform_point3(p).to_array()),
        Unit::Length,
    )
}

fn component(
    value: &Value,
    m: DMat4,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let raw = value.fields()?;
    let mut out = elements::persistent_columns(raw);
    let g = Args::new(&out);
    let key = elements::source(|k| out.contains_key(k))?;
    let Some(input) = g.opt(key) else {
        context::validate(g, reserve)?;
        return Ok(Value::Record(out));
    };
    let updated = if matches!(key, "instances" | "strands" | "batches") {
        let (batches, n) = instances::batches(input, reserve)?;
        context::validate_columns(g, n, [0, 0, 0, 0, 0, n], reserve)?;
        reserve(NativeCost {
            work: n * 32,
            bytes: n * size_of::<DMat4>(),
            ..point_cost(n * 5)
        })?;
        let apply = |batch: &instances::Batch<'_>| {
            let matrices = batch
                .models()
                .map(|v| v.map(|model| m * model))
                .collect::<Result<Vec<_>, _>>()?;
            batch.replace(mesh_shader::models_value(&matrices)?, None)
        };
        if let Value::List(list) = input {
            let rows = batches.iter().map(apply).collect::<Result<Vec<_>, _>>()?;
            Value::List(crate::List::from_values(
                list.element_type.clone(),
                rows.into(),
            ))
        } else {
            apply(&batches[0])?
        }
    } else {
        let [n, _] = context::validate(g, reserve)?;
        reserve(NativeCost {
            work: n * 12,
            bytes: n * size_of::<DVec3>(),
            ..point_cost(n)
        })?;
        match key {
            "points" | "elements" => positions(input, m)?,
            "curves" => {
                let rows = input
                    .list()?
                    .iter()
                    .map(|v| positions(v, m))
                    .collect::<Result<Vec<_>, _>>()?;
                Value::List(crate::List::typed(points_type(3, Unit::Length), rows))
            }
            "network" => {
                let mut fields = input.fields()?.clone();
                let points = positions(&fields["points"], m)?;
                fields.insert("points".into(), points);
                Value::Record(fields)
            }
            "mesh" => transform(input, m, &mut *reserve)?,
            _ => unreachable!(),
        }
    };
    let optional = matches!(g.get(key), Some(Value::Some(_)));
    out.insert(
        key.into(),
        if optional {
            Value::some(updated)
        } else {
            updated
        },
    );
    if key == "points" && raw.contains_key("kind") {
        // Radius and tilt are attributes, independent of the point transform.
        // Regenerate a physical cloud's acceleration matrices at its new centers.
        let mut cloud = raw.clone();
        cloud.insert("points".into(), out["points"].clone());
        let refreshed = cloud::evaluate(Op::Cloud, Args::new(&cloud), reserve)?;
        for (name, column) in refreshed.fields()? {
            out.insert(name.clone(), column.clone());
        }
    }
    Ok(Value::Record(out))
}

pub(super) fn evaluate(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let m = matrix(a)?;
    if !m.is_finite() {
        return Err("expected a finite transform".into());
    }
    if let Some(object) = a.get("object") {
        return transform(object, m, reserve);
    }
    let value = a.req("geometry")?;
    if let Some(components) = value.fields()?.get("components") {
        let mut children = ArgMap::new();
        for (name, child) in components.fields()? {
            children.insert(name.clone(), component(child, m, &mut reserve)?);
        }
        return Ok(Value::record([("components", Value::Record(children))]));
    }
    component(value, m, &mut reserve)
}
