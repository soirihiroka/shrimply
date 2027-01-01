//! Named fields on captured geometry. The schema and evaluation use the same
//! domain keys so later operations can see and propagate newly written fields.
use super::{attributes::Kind, geometry_domain::item_type, *};
use crate::List;
use std::collections::BTreeMap;

type Schema = BTreeMap<String, Type>;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let (mut params, result) = attributes::signature(op);
    for (key, ty, required) in &mut params {
        match *key {
            "mesh" => *required = false,
            "values" => *ty = Type::list(Type::Unknown),
            "selection" => *ty = selection_type(),
            "fallback" => *ty = Type::Unknown,
            _ => {}
        }
    }
    params.push(("geometry", Type::Unknown, false));
    (params, result)
}

// Low to high priority when joining multiple domains of one field.
pub(super) fn domains(source: &str) -> &'static [(&'static str, &'static str)] {
    match source {
        "network" => &[
            ("face_fields", "face"),
            ("edge_fields", "edge"),
            ("point_fields", "point"),
            ("corner_fields", "corner"),
        ],
        "curves" => &[("fields", "curve"), ("point_fields", "point")],
        "instances" | "strands" | "batches" => &[("fields", "instance")],
        "mesh" => &[("fields", "face")],
        _ => &[("fields", "point")],
    }
}

// Native columns have one canonical storage location. A typed edit uses
// the same setter as the dedicated operation (including Gaussian matrices).
const BUILTINS: [&str; 4] = ["id", "radius", "tilt", "cyclic"];
fn builtin(source: &str, name: &str) -> Option<(&'static str, &'static str, Type, Op)> {
    Some(match (source, name) {
        ("mesh", _) => return None,
        (_, "id") => (
            context::id_column(source),
            context::default_domain(source),
            NUM,
            Op::SetId,
        ),
        ("points" | "elements", "radius") => ("radii", "point", LEN, Op::CloudRadius),
        ("curves" | "instances" | "strands" | "batches", "radius") => (
            "radii",
            context::default_domain(source),
            LEN,
            Op::SetCurveRadius,
        ),
        ("curves" | "points" | "elements" | "instances" | "strands" | "batches", "tilt") => (
            "tilts",
            context::default_domain(source),
            Type::angle(),
            Op::SetCurveTilt,
        ),
        ("curves", "cyclic") => ("cyclic", "curve", Type::Bool, Op::SetCyclic),
        _ => return None,
    })
}

fn location(source: &str, domain: &str) -> Result<&'static str, String> {
    domains(source)
        .iter()
        .find(|(_, d)| *d == domain)
        .map(|(k, _)| *k)
        .ok_or_else(|| format!("invalid {domain} domain for {source}"))
}

fn literal<'a>(args: &'a Schema, key: &str) -> Result<&'a str, String> {
    match args.get(key) {
        Some(Type::StringLiteral(s)) if !s.is_empty() => Ok(s),
        _ => Err(format!("expected a nonempty literal {key}")),
    }
}

fn read_type(args: &Schema, field: Option<&Type>) -> Result<Type, String> {
    if args.contains_key("data_type") {
        return attributes::checked_result(Op::Attribute, args);
    }
    if let Some(ty) = args.get("fallback") {
        return Ok(Type::list(ty.clone().widen_literals()));
    }
    Ok(Type::list(field.map(item_type).transpose()?.unwrap_or(NUM)))
}

pub(super) fn checked_result(op: Op, args: &Schema, result: Type) -> Result<Type, String> {
    if args.contains_key("mesh") == args.contains_key("geometry") {
        return Err("supply mesh or geometry".into());
    }
    if !args.contains_key("geometry") {
        if op == Op::Attribute {
            return attributes::checked_result(op, args);
        }
        if op == Op::Store {
            Kind::infer(&item_type(&args["values"])?)?;
        }
        return Ok(result);
    }
    let mut schema = elements::carrier_types(args)?;
    let source = elements::source(|k| schema.contains_key(k))?;
    if matches!(op, Op::Names | Op::HasAttribute) {
        return Ok(result);
    }
    if source == "points" {
        cloud::extend_schema(&args["geometry"], &mut schema)?;
    }
    let name = literal(args, "name")?;
    let mut found = None;
    for &(k, _) in domains(source) {
        if let Some(Type::Record(fields)) = schema.get(k)
            && let Some(field) = fields.get(name)
            && found.replace((k, field)).is_some()
        {
            return Err(format!("ambiguous attribute {name}"));
        }
    }
    if let Some((column, domain, ty, _)) = builtin(source, name) {
        if found.is_some() {
            return Err(format!("field {name} shadows a built-in column"));
        }
        match op {
            Op::Attribute => return read_type(args, Some(&Type::list(ty))),
            Op::Rename => return Err("cannot rename a built-in field".into()),
            Op::Store => {
                if args.contains_key("domain") && literal(args, "domain")? != domain {
                    return Err(format!("attribute {name} belongs to the {domain} domain"));
                }
                let input = item_type(&args["values"])?;
                if !ty.accepts(&input) && !(ty.numeric_unit().is_some() && NUM.accepts(&input)) {
                    return Err(format!("expected {ty} values for {name}"));
                }
                schema.insert(column.into(), Type::list(ty));
            }
            Op::Remove => {
                if column == "radii" && schema.contains_key("kind") {
                    return Err("physical clouds require radii".into());
                }
                schema.remove(column).ok_or("attribute does not exist")?;
            }
            _ => unreachable!(),
        }
        return Ok(Type::Record(schema));
    }
    if op == Op::Attribute {
        return read_type(args, found.map(|(_, v)| v));
    }
    let previous = found.map(|(k, _)| k);
    let target = if op == Op::Rename {
        literal(args, "new_name")?
    } else {
        name
    };
    if op == Op::Rename {
        let occupied=domains(source).iter().any(|(key,_)|{
            matches!(schema.get(*key),Some(Type::Record(cols)) if cols.contains_key(target))
        });
        if occupied || builtin(source, target).is_some() {
            return Err(format!("attribute {target} already exists or is reserved"));
        }
    }
    if source == "mesh" && previous.is_none() {
        if op == Op::Store {
            Kind::infer(&item_type(&args["values"])?)?;
        }
        return Ok(Type::Record(schema));
    }
    let old = previous.map(|k| {
        let Some(Type::Record(fields)) = schema.get_mut(k) else {
            unreachable!()
        };
        fields.remove(name).unwrap()
    });
    let (key, ty) = match op {
        Op::Store => {
            let domain = if args.contains_key("domain") {
                literal(args, "domain")?
            } else {
                context::default_domain(source)
            };
            (
                location(source, domain)?,
                Type::list(item_type(&args["values"])?),
            )
        }
        Op::Rename => (previous.ok_or("attribute does not exist")?, old.unwrap()),
        Op::Remove => {
            old.ok_or("attribute does not exist")?;
            return Ok(Type::Record(schema));
        }
        _ => unreachable!(),
    };
    let Type::Record(fields) = schema
        .entry(key.into())
        .or_insert_with(|| Type::Record(Schema::new()))
    else {
        unreachable!()
    };
    fields.insert(target.into(), ty);
    Ok(Type::Record(schema))
}

pub(super) fn convert(
    field: &Value,
    item: &Type,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let Value::List(list) = field else {
        return Err("expected field list".into());
    };
    if item.accepts(&list.element_type) {
        return Ok(field.clone());
    }
    reserve(point_cost(list.len()))?;
    if list.is_empty() {
        return Ok(Value::List(List::typed(item.clone(), Vec::new())));
    }
    let (from, u) = Kind::domain(&list.element_type)?;
    let (to, t) = Kind::domain(item)?;
    if (t.is_some() || u.is_some()) && (from != Kind::Scalar || t.is_some() && to != Kind::Scalar) {
        return Err("unit-bearing vectors must keep their units".into());
    }
    if u.is_some() && t.is_some() && u != t {
        return Err("incompatible field units".into());
    }
    Ok(Value::List(list.try_map_values(item.clone(), |_, v| {
        if let Some(unit) = t {
            if unit == Unit::Angle {
                return Value::approx(guides::scalar(v)?.to_degrees(), unit);
            }
            return Ok(Value::num(v.number()?.value, unit));
        }
        if let Some(unit) = u {
            let number = if unit == Unit::Angle {
                Value::approx(guides::scalar(v)?.to_radians(), Unit::Number)?
            } else {
                Value::scalar(v.number()?.value)
            };
            return from.convert(&number, to);
        }
        from.convert(v, to)
    })?))
}

pub(super) fn selected_values(
    a: Args<'_>,
    field: &Value,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
    previous: impl FnOnce(
        &mut dyn FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Option<Value>, String>,
) -> Result<Value, String> {
    let Value::List(input) = field else {
        return Err("expected field list".into());
    };
    if a.get("selection").is_none() {
        return Ok(field.clone());
    }
    let mask = topology::mask(a, input.len())?;
    if mask.iter().all(|&v| v) {
        return Ok(field.clone());
    }
    let item = item_type(&field.ty())?;
    let old = previous(reserve)?
        .as_ref()
        .map(|v| convert(v, &item, reserve))
        .transpose()?;
    let rows = old.as_ref().map(Value::list).transpose()?;
    reserve(point_cost(input.len()))?;
    let zero = rows
        .is_none()
        .then(|| lookup::default_value(&item))
        .transpose()?;
    Ok(Value::List(input.try_map_values(item, |i, v| {
        if mask[i] {
            Ok(v.clone())
        } else if let Some(rows) = rows {
            Ok(rows[i].clone())
        } else {
            Ok(zero.as_ref().unwrap().clone())
        }
    })?))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if a.get("geometry").is_none() {
        return attributes::evaluate(op, a, reserve);
    }
    let raw = a.fields("geometry")?;
    let mut out = if raw.contains_key("points") && raw.contains_key("kind") {
        raw.clone()
    } else {
        elements::persistent_columns(raw)
    };
    let g = Args::new(&out);
    let key = elements::source(|k| g.get(k).is_some())?;
    let name = a.str_or("name", "")?;
    let mut fields = BTreeMap::new();
    for &(k, d) in domains(key) {
        if let Some(cols) = g.get(k) {
            for (n, v) in cols.fields()? {
                if fields.insert(n.as_str(), (Some(k), d, v)).is_some() {
                    return Err(format!("ambiguous attribute {n}"));
                }
            }
        }
    }
    if let Some(mesh) = g.opt("mesh")
        && let Some(attrs) = Args::new(mesh.fields()?).opt_list("attributes")?
    {
        for attr in attrs {
            let row = Args::new(attr.fields()?);
            let n = row.str("name")?;
            if fields
                .insert(n, (None, row.str("domain")?, row.req("values")?))
                .is_some()
            {
                return Err(format!("ambiguous attribute {n}"));
            }
        }
    }
    for alias in BUILTINS {
        if let Some((column, d, _, _)) = builtin(key, alias)
            && let Some(v) = g.opt(column)
            && fields.insert(alias, (Some(column), d, v)).is_some()
        {
            return Err(format!("field {alias} shadows a built-in column"));
        }
    }
    reserve(point_cost(fields.len()))?;
    let found = fields.get(name).copied();
    if matches!(op, Op::Names | Op::HasAttribute) {
        context::validate(g, &mut reserve)?;
        return if op == Op::Names {
            Ok(Value::List(List::typed(
                Type::String,
                fields.keys().map(|k| Value::String((*k).into())).collect(),
            )))
        } else {
            Ok(Value::Bool(found.is_some()))
        };
    }
    let native = builtin(key, name);
    let default = native
        .as_ref()
        .map_or(context::default_domain(key), |v| v.1);
    let domain = a.str_or("domain", default)?;
    if op == Op::Attribute {
        let fallback = a.get("fallback");
        let mut item = fallback.map(Value::ty);
        if let Some(ty) = a.opt_str("data_type")? {
            item = Some(attributes::requested(Some(ty), item.as_ref())?.ty());
        }
        if let Some((slot, from, values)) = found {
            let adapted =
                geometry_domain::adapt(g, values, from, a.str_or("domain", from)?, &mut reserve)?;
            if item.is_none() && slot.is_none() {
                item = Some(NUM)
            }
            return if let Some(t) = item {
                convert(&adapted, &t, &mut reserve)
            } else {
                Ok(adapted)
            };
        }
        geometry_domain::validate_domain(key, domain)?;
        let sizes = context::inspect(g, key, domain == "edge", &mut reserve)?;
        let count = context::domain_size(domain, sizes)?;
        reserve(point_cost(count))?;
        let ty = item.or_else(|| native.map(|v| v.2)).unwrap_or(NUM);
        let v = match fallback {
            Some(v) => v.clone(),
            None => lookup::default_value(&ty)?,
        };
        return Ok(Value::List(List::typed(ty, vec![v; count])));
    }
    if let Some((column, _, ty, setter)) = native {
        if op == Op::Remove {
            context::validate(g, &mut reserve)?;
            out.remove(column).ok_or("attribute does not exist")?;
            return Ok(Value::Record(out));
        }
        let mut args = a.map.clone();
        args.remove("domain");
        args.remove("name");
        let input = args.remove("values").ok_or("expected values")?;
        let values = convert(&input, &ty, &mut reserve)?;
        let updated = if setter == Op::SetId {
            args.insert("ids".into(), values);
            context::evaluate(setter, Args::new(&args), reserve)?
        } else {
            args.insert(column.into(), values);
            curve_properties::evaluate(setter, Args::new(&args), reserve)?
        };
        // Setters return the columns they own. Retain physical cloud metadata.
        let Value::Record(columns) = updated else {
            unreachable!()
        };
        out.extend(columns);
        return Ok(Value::Record(out));
    }
    if op == Op::Rename && fields.contains_key(a.str("new_name")?) {
        return Err("attribute name already used".into());
    }
    if key == "mesh" && found.and_then(|v| v.0).is_none() {
        context::validate(g, &mut reserve)?;
        let Some(mesh) = g.opt("mesh") else {
            if op == Op::Store {
                geometry_domain::validate_domain(key, domain)?;
                if !a.list("values")?.is_empty() {
                    return Err("nonempty field on an empty mesh".into());
                }
                topology::mask(a, 0)?;
            } else {
                return Err("attribute does not exist".into());
            }
            return Ok(Value::Record(out));
        };
        let mut args = a.map.clone();
        args.remove("geometry");
        args.insert("mesh".into(), mesh.clone());
        let edited = attributes::evaluate(op, Args::new(&args), reserve)?;
        out.insert(
            "mesh".into(),
            if matches!(g.get("mesh"), Some(Value::Some(_))) {
                Value::some(edited)
            } else {
                edited
            },
        );
        return Ok(Value::Record(out));
    }
    let src = found.and_then(|v| v.0);
    let write = if op == Op::Store {
        let target = location(key, domain)?;
        let field = a.req("values")?;
        geometry_domain::adapt(g, field, domain, domain, &mut reserve)?;
        let values = selected_values(a, field, &mut reserve, |mut reserve| {
            found
                .map(|(_, d, v)| {
                    if d == domain {
                        Ok(v.clone())
                    } else {
                        geometry_domain::adapt(g, v, d, domain, &mut reserve)
                    }
                })
                .transpose()
        })?;
        Some((target, name, values))
    } else {
        context::validate(g, &mut reserve)?;
        let (slot, _, v) = found.ok_or("attribute does not exist")?;
        if op == Op::Rename {
            Some((slot.unwrap(), a.str("new_name")?, v.clone()))
        } else {
            None
        }
    };
    if let Some(k) = src {
        let Some(Value::Record(cols)) = out.get_mut(k) else {
            unreachable!()
        };
        cols.remove(name);
    }
    if let Some((k, target, value)) = write {
        let Value::Record(cols) = out
            .entry(k.to_owned())
            .or_insert_with(|| Value::Record(ArgMap::new()))
        else {
            unreachable!()
        };
        cols.insert(target.into(), value);
    }
    Ok(Value::Record(out))
}
