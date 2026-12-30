//! Heterogeneous collections retain object and instance boundaries.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let list = Type::list(Series::ty());
    let mask = Type::list(Type::Bool);
    let ids = Type::list(NUM);
    let paint = crate::Paint::ty();
    let bundle = Type::record([
        ("name", Type::String),
        ("objects", list.clone()),
        ("ids", ids.clone()),
        ("selection", mask.clone()),
    ]);
    let mut params = vec![("objects", list.clone(), true)];
    let result = match op {
        Op::Join => {
            params.push(("other", list.clone(), true));
            list
        }
        Op::Separate => Type::record(
            ["meshes", "curves", "points", "models", "instances"].map(|name| (name, list.clone())),
        ),
        Op::Materials => Type::list(paint),
        Op::MaterialMask => {
            params.push(("material", paint, true));
            mask
        }
        Op::ReplacePaint => {
            params.extend([
                ("material", paint.clone(), false),
                ("replacement", paint, true),
                ("selection", mask, false),
            ]);
            list
        }
        Op::GroupFaces => {
            return (
                vec![
                    ("mesh", Series::ty(), true),
                    ("groups", ids.clone(), true),
                    ("palette", Type::list(paint), false),
                ],
                Type::record([("objects", list), ("ids", ids)]),
            );
        }
        Op::Collection | Op::EditCollection => {
            if op == Op::EditCollection {
                params[0] = ("collection", bundle.clone(), true);
            }
            params.extend([
                ("name", Type::String, false),
                ("ids", ids, false),
                ("selection", mask, false),
            ]);
            bundle
        }
        Op::CollectionPlacement => {
            return (
                vec![
                    ("collection", bundle.clone(), true),
                    ("translation", Type::vec(LEN, 3), false),
                    ("scale", Type::union_of([NUM, Type::vec(NUM, 3)]), false),
                    ("rotation", Type::vec(Type::angle(), 3), false),
                ],
                bundle,
            );
        }
        _ => unreachable!(),
    };
    (params, result)
}
fn series(values: Vec<Value>) -> Value {
    Value::List(crate::List::typed(Series::ty(), values))
}

fn split(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let src = a.req("mesh")?;
    let input = geometry::Mesh::read(src)?;
    let groups = a.list("groups")?;
    if groups.len() != input.faces.len() {
        return Err("one group ID required per face".into());
    }
    let mut parts = BTreeMap::<usize, Vec<usize>>::new();
    for (i, g) in groups.iter().enumerate() {
        parts.entry(g.number()?.usize()?).or_default().push(i);
    }
    let mut cost = point_cost(groups.len() * 7 + parts.len() * 10);
    cost.work = groups.len() * 32;
    let source = attributes::Sources::new(&input.faces);
    reserve(cost)?;
    let mut objects = Vec::new();
    let palette = a.opt_list("palette")?;
    let fields = Args::new(src.fields()?);
    let normals = read_points::<3>(fields.req("normals")?, Unit::Number)?;
    if !normals.is_empty() && normals.len() != input.points.len() {
        return Err("incorrect normal count".into());
    }
    let normal_matrix = super::super::mesh_shader::model(fields.get("model"))?
        .inverse()
        .transpose();
    for (&id, faces) in &parts {
        let mut lookup = BTreeMap::new();
        let mut mesh = geometry::Mesh::default();
        let mut corners = Vec::with_capacity(faces.len());
        let mut split_normals = Vec::new();
        for &i in faces {
            let face = input.faces[i].map(|j| {
                *lookup.entry(j).or_insert_with(|| {
                    mesh.points.push(input.points[j]);
                    if !normals.is_empty() {
                        split_normals.push(geometry::transform_normal(normal_matrix, normals[j]));
                    }
                    if !input.uvs.is_empty() {
                        mesh.uvs.push(input.uvs[j]);
                    }
                    mesh.points.len() - 1
                })
            });
            mesh.faces.push(face);
            corners.push([3 * i, 3 * i + 1, 3 * i + 2]);
        }
        let mut style = a.map.clone();
        if !split_normals.is_empty() {
            style.insert("normals".into(), vector_list(&split_normals, Unit::Number)?);
        }
        if let Some(colors) = palette {
            style.insert(
                "fill".into(),
                colors
                    .get(id)
                    .ok_or("missing material slot in palette")?
                    .clone(),
            );
        }
        attributes::remap(a, &mesh, &source, &corners, &mut style, &mut reserve)?;
        objects.push(mesh.finish(&style)?);
    }
    Ok(Value::record([
        ("ids", topology::indices(parts.into_keys())),
        ("objects", series(objects)),
    ]))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::GroupFaces {
        return split(a, reserve);
    }
    let source = a
        .get("collection")
        .map(Value::fields)
        .transpose()?
        .map(Args::new)
        .unwrap_or(a);
    let objects = source.list("objects")?;
    let n = objects.len();
    let total = n + a.opt_list("other")?.map_or(0, |v| v.len());
    if total > MAX_POINTS {
        return Err("collection exceeds object limit".into());
    }
    reserve(point_cost(total * 4))?;
    match op {
        Op::Join => {
            return Ok(series(
                objects.iter().chain(a.list("other")?).cloned().collect(),
            ));
        }
        Op::Separate => {
            let mut parts: [Vec<Value>; 5] = Default::default();
            for object in objects {
                let entry = Args::new(object.fields()?);
                let index = if entry
                    .opt_list("instance_models")?
                    .is_some_and(|v| !v.is_empty())
                {
                    4
                } else {
                    match entry.str("kind")? {
                        "mesh" | "surface" => 0,
                        "points" => 2,
                        "model" => 3,
                        _ => 1,
                    }
                };
                parts[index].push(object.clone());
            }
            return Ok(Value::record(
                ["meshes", "curves", "points", "models", "instances"]
                    .into_iter()
                    .zip(parts.map(series)),
            ));
        }
        Op::Materials | Op::MaterialMask | Op::ReplacePaint => {
            let selected = topology::mask(a, n)?;
            let mut result = Vec::with_capacity(n);
            for (object, flag) in objects.iter().zip(selected) {
                let fields = object.fields()?;
                let paint = Args::new(fields).req("fill")?;
                let matches = flag && a.get("material").is_none_or(|p| p == paint);
                result.push(match op {
                    Op::Materials => paint.clone(),
                    Op::MaterialMask => Value::Bool(matches),
                    _ if matches => {
                        let mut fields = fields.clone();
                        fields.insert("fill".into(), a.req("replacement")?.clone());
                        Value::Record(fields)
                    }
                    _ => object.clone(),
                });
            }
            return Ok(match op {
                Op::Materials => Value::List(crate::List::typed(crate::Paint::ty(), result)),
                Op::MaterialMask => Value::List(result.into()),
                _ => series(result),
            });
        }
        _ => {}
    }
    let ids = a
        .get("ids")
        .or_else(|| source.get("ids"))
        .cloned()
        .unwrap_or_else(|| topology::indices(0..n));
    if ids.list()?.len() != n {
        return Err("one ID required per object".into());
    }
    let mut seen = BTreeSet::new();
    for id in ids.list()? {
        if !seen.insert(id.number()?.usize()?) {
            return Err("duplicate object ID".into());
        }
    }
    let mask = topology::mask(
        if a.get("selection").is_some() {
            a
        } else {
            source
        },
        n,
    )?;
    let name = a.str_or("name", source.str_or("name", "")?)?;
    let items = if op == Op::CollectionPlacement {
        let xform = trs_model_matrix(a.map, "TransformCollection3D")?;
        let mut result = Vec::with_capacity(n);
        for (obj, &apply) in objects.iter().zip(&mask) {
            if apply {
                result.push(transform(obj, xform, &mut reserve)?);
            } else {
                result.push(obj.clone());
            }
        }
        series(result)
    } else {
        source.req("objects")?.clone()
    };
    Ok(Value::record([
        ("objects", items),
        ("name", Value::String(name.into())),
        ("selection", topology::flags(mask)),
        ("ids", ids),
    ]))
}
