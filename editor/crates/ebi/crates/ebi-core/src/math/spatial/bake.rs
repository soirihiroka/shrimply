//! Storable scene data. Keep each instance batch intact and reject runtime resources.
use super::*;

const RESOURCE_FIELDS: [&str; 7] = [
    "texture",
    "alternate_fill",
    "vertex_shader",
    "fragment_shader",
    "generator",
    "model_3d",
    "pose_3d",
];

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let series = Series::ty();
    let Type::Record(mut fields) = series.clone() else {
        unreachable!()
    };
    let objects = Type::list(series);
    for key in RESOURCE_FIELDS {
        fields.remove(key);
    }
    fields.insert("fill".into(), Type::Color);
    fields.insert(
        "attributes".into(),
        Type::list(attributes::column_type(true)),
    );
    let cache = Type::record([("objects", Type::list(Type::Record(fields)))]);
    if op == Op::Bake {
        (vec![("objects", objects, true)], cache)
    } else {
        (vec![("cache", cache, true)], objects)
    }
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let baking = op == Op::Bake;
    let source = if baking {
        a
    } else {
        Args::new(a.fields("cache")?)
    };
    let objects = source.list("objects")?;
    if objects.len() > MAX_POINTS {
        return Err("too many objects to bake".into());
    }
    reserve(point_cost(objects.len() * RESOURCE_FIELDS.len()))?;
    let mut out = Vec::with_capacity(objects.len());
    for object in objects {
        let mut fields = object.fields()?.clone();
        if let Some(Value::List(cols)) = fields.get("attributes") {
            reserve(point_cost(cols.len()))?;
            let tagged = cols.try_map_values(attributes::column_type(baking), |_, col| {
                let mut entry = col.fields()?.clone();
                let values = entry.get("values").ok_or("missing attribute values")?;
                let Some(updated) = attributes::cached_field(values, baking)? else {
                    return Ok(col.clone());
                };
                entry.insert("values".into(), updated);
                Ok(Value::Record(entry))
            })?;
            fields.insert("attributes".into(), Value::List(tagged));
        }
        if baking {
            for key in RESOURCE_FIELDS {
                if !matches!(fields.remove(key), Some(Value::None)) {
                    return Err(format!("baking needs explicit geometry without {key}"));
                }
            }
            Args::new(&fields).color("fill")?;
            out.push(Value::Record(fields));
        } else {
            for key in RESOURCE_FIELDS {
                fields.insert(key.into(), Value::None);
            }
            let obj = Value::Record(fields);
            let values = Args::new(obj.fields()?);
            reserve(point_cost(
                values.list("points")?.len()
                    + values.list("triangles")?.len()
                    + values.list("instance_models")?.len(),
            ))?;
            Series::read(&obj)?;
            out.push(obj);
        }
    }
    let list = Value::List(out.into());
    Ok(if baking {
        Value::record([("objects", list)])
    } else {
        list
    })
}
