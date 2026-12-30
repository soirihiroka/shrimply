//! Join like components in input order, retaining shared placement prototypes.
//! Heterogeneous sets expose each component independently for the next edit.
use super::{attributes::Kind, *};
use crate::List;
use std::collections::BTreeMap;

type Schema = BTreeMap<String, Type>;
pub(super) struct Part {
    pub(super) source: &'static str,
    pub(super) columns: Schema,
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let (mut params, result) = collection::signature(op);
    params[0].2 = false;
    if op == Op::Join {
        params[1].1 = Type::Unknown;
    }
    params.push(("geometry", Type::Unknown, false));
    (params, result)
}

fn component(columns: Schema) -> Result<(&'static str, Part), String> {
    let source = elements::source(|k| columns.contains_key(k))?;
    let name = match source {
        "batches" => match &columns[source] {
            Type::List(item, _) if matches!(item.as_ref(),Type::Record(row) if row.contains_key("profiles")) => {
                "strands"
            }
            _ => "instances",
        },
        _ => source,
    };
    Ok((name, Part { source, columns }))
}

pub(super) fn parts(ty: &Type) -> Result<BTreeMap<&'static str, Part>, String> {
    if let Type::Record(record) = ty
        && let Some(Type::Record(children)) = record.get("components")
    {
        if children.is_empty() || record.len() != 1 {
            return Err("expected only a nonempty components record".into());
        }
        return children
            .iter()
            .map(|(name, child)| {
                let (key, part) = component(elements::geometry_types(child)?)?;
                if key != name {
                    return Err(format!("incorrect component name {name}, expected {key}"));
                }
                Ok((key, part))
            })
            .collect();
    }
    Ok(BTreeMap::from([component(elements::geometry_types(ty)?)?]))
}

fn list_item(ty: &Type) -> Result<Type, String> {
    let Type::List(t, _) = ty else {
        return Err("expected a column".into());
    };
    Ok(t.as_ref().clone().widen_literals())
}

fn promoted(left: &Type, right: &Type) -> Result<Type, String> {
    if left == right || *right == Type::Unknown {
        return Ok(left.clone());
    }
    if *left == Type::Unknown {
        return Ok(right.clone());
    }
    let rank = |ty| {
        Ok::<_, String>(match Kind::infer(ty)? {
            Kind::Bool => 0,
            Kind::Scalar => 1,
            Kind::Vector(n) => n,
            Kind::Color => 5,
        })
    };
    if let (Ok(a), Ok(b)) = (rank(left), rank(right)) {
        return Ok(if a >= b { left } else { right }.clone());
    }
    left.join_list_lengths(right)
        .ok_or_else(|| format!("cannot join {left} and {right} fields"))
}

fn fields<'a>(name: &str, part: &'a Part) -> Result<BTreeMap<&'a str, (usize, &'a Type)>, String> {
    let mut out = BTreeMap::new();
    for (i, &(domain, _)) in named::domains(name).iter().enumerate() {
        if let Some(Type::Record(columns)) = part.columns.get(domain) {
            for (k, t) in columns {
                if out.insert(k.as_str(), (i, t)).is_some() {
                    return Err(format!("ambiguous geometry field {k} on multiple domains"));
                }
            }
        }
    }
    Ok(out)
}

fn merged_column(a: Option<&Type>, b: Option<&Type>) -> Result<Type, String> {
    let item = match (a, b) {
        (Some(a), Some(b)) => promoted(&list_item(a)?, &list_item(b)?)?,
        (Some(t), None) | (None, Some(t)) => {
            let item = list_item(t)?;
            lookup::default_value(&item)?;
            item
        }
        _ => unreachable!(),
    };
    Ok(Type::list(item))
}

fn merged_schema(name: &str, a: &Part, b: &Part) -> Result<Schema, String> {
    let first = &a.columns[a.source];
    let second = &b.columns[b.source];
    let (source, ty) = match name {
        "instances" => ("batches", Type::list(Series::ty())),
        "strands" => ("batches", Type::list(StrandInstances::ty(true))),
        "mesh" => (
            "mesh",
            if matches!((first, second), (Type::Option(_), Type::Option(_))) {
                Type::opt(Series::ty())
            } else {
                Series::ty()
            },
        ),
        "network" => (name, network::ty()),
        "curves" => (name, Type::list(points_type(3, Unit::Length))),
        _ => (
            name,
            Type::list(
                list_item(first)?
                    .join_list_lengths(&list_item(second)?)
                    .ok_or("incompatible element lists")?,
            ),
        ),
    };
    let mut result = Schema::from([(source.to_owned(), ty)]);
    // Use the declared type even for untyped empty metadata lists.
    for (key, ty, _) in elements::metadata() {
        if a.columns.contains_key(key) || b.columns.contains_key(key) {
            result.insert(key.to_owned(), ty);
        }
    }
    for &(key, _) in named::domains(name) {
        if a.columns.contains_key(key) || b.columns.contains_key(key) {
            result.insert(key.to_owned(), Type::Record(Schema::new()));
        }
    }
    let mut right = fields(name, b)?;
    let mut add = |field: &str, rank: usize, ty: Type| {
        let key: &str = named::domains(name)[rank].0;
        let Some(Type::Record(cols)) = result.get_mut(key) else {
            unreachable!()
        };
        cols.insert(field.to_owned(), ty);
    };
    for (key, (rank, left)) in fields(name, a)? {
        let (r, t) = right
            .remove(key)
            .map_or((rank, None), |(r, t)| (r, Some(t)));
        add(key, rank.max(r), merged_column(Some(left), t)?);
    }
    for (key, (rank, right)) in right {
        add(key, rank, merged_column(None, Some(right))?);
    }
    Ok(result)
}

pub(super) fn checked_result(op: Op, args: &Schema, result: Type) -> Result<Type, String> {
    if args.contains_key("objects") == args.contains_key("geometry") {
        return Err("supply objects or geometry".into());
    }
    let Some(g) = args.get("geometry") else {
        if op == Op::Join && !Type::list(Series::ty()).accepts(&args["other"]) {
            return Err("joining object lists requires another object list".into());
        }
        return Ok(result);
    };
    let mut left = parts(g)?;
    if op == Op::Join {
        for (name, b) in parts(&args["other"])? {
            let part = if let Some(a) = left.remove(name) {
                let columns = merged_schema(name, &a, &b)?;
                let source = elements::source(|k| columns.contains_key(k))?;
                Part { source, columns }
            } else {
                b
            };
            left.insert(name, part);
        }
        if left.len() == 1 {
            return Ok(Type::Record(left.pop_first().unwrap().1.columns));
        }
    }
    let components = Type::record(left.into_iter().map(|(k, v)| (k, Type::Record(v.columns))));
    Ok(if op == Op::Separate {
        components
    } else {
        Type::record([("components", components)])
    })
}

fn column(
    ty: &Type,
    inputs: [Option<&Value>; 2],
    sizes: [usize; 2],
    curve_radius: bool,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let item = list_item(ty)?;
    reserve(point_cost(sizes.iter().sum()))?;
    let mut values = crate::Values::new();
    for (input, n) in inputs.into_iter().zip(sizes) {
        let Some(Value::List(src)) = input else {
            if n > 0 {
                let default = if curve_radius {
                    Value::length(1)
                } else {
                    lookup::default_value(&item)?
                };
                values.extend(std::iter::repeat_n(default, n));
            }
            continue;
        };
        if src.len() != n {
            return Err("geometry column length mismatch".into());
        }
        if item.accepts(&src.element_type) || src.is_empty() {
            values.append(src.values.clone());
            continue;
        }
        let from = Kind::infer(&src.element_type)?;
        let to = Kind::infer(&item)?;
        for value in src.iter() {
            values.push_back(from.convert(value, to)?);
        }
    }
    Ok(Value::List(List::from_values(item.into(), values)))
}

struct Side<'a> {
    g: Args<'a>,
    input: Option<&'a Value>,
    counts: [usize; 6],
    network: Option<(geometry::Mesh, topology::Topology)>,
}

impl Side<'_> {
    fn field(
        &self,
        name: &str,
        key: &str,
        target: &str,
        reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Option<Value>, String> {
        for &(src, _) in named::domains(name) {
            let Some(values) = self.g.opt(src) else {
                continue;
            };
            let Some(v) = values.fields()?.get(key) else {
                continue;
            };
            if src == target {
                return Ok(Some(v.clone()));
            }
            if name == "curves" {
                reserve(point_cost(self.counts[0]))?;
                return attributes::broadcast_curves(self.g.list("curves")?, v, self.counts[0])
                    .map(Some);
            }
            let (mesh, graph) = self
                .network
                .as_ref()
                .ok_or("domain conversion requires network")?;
            let src = src.trim_end_matches("_fields");
            let dest = target.trim_end_matches("_fields");
            let size = self.counts.iter().sum::<usize>();
            reserve(point_cost(size * 3))?;
            return attributes::adapt(mesh, &graph, v, src, dest).map(Some);
        }
        Ok(None)
    }
}

fn join_network(
    data: &[Side<'_>; 2],
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let [(a, ga), (b, gb)] = data.each_ref().map(|s| s.network.as_ref().unwrap());
    let mut points = crate::Values::new();
    reserve(point_cost(
        a.points.len()
            + b.points.len()
            + ga.edges.len()
            + gb.edges.len()
            + 3 * (a.faces.len() + b.faces.len()),
    ))?;
    for s in data {
        points.append(Args::new(s.g.fields("network")?).list("points")?.clone());
    }
    let mut edges = ga.edges.clone();
    edges.extend(gb.edges.iter().map(|e| e.map(|v| v + a.points.len())));
    let mut faces = a.faces.clone();
    faces.extend(b.faces.iter().map(|f| f.map(|v| v + a.points.len())));
    let mut indices = ga.face_edges.clone();
    indices.extend(gb.face_edges.iter().map(|f| f.map(|e| e + ga.edges.len())));
    network::value(
        Value::List(List::from_values(Type::vec(LEN, 3).into(), points)),
        &edges,
        &faces,
        &indices,
    )
}

fn combine(
    sides: [&ArgMap; 2],
    name: &str,
    schema: Schema,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let [left, right] = sides.map(|map| {
        let g = Args::new(map);
        let key = elements::source(|k| map.contains_key(k))?;
        let (counts, network) = if key == "network" {
            let (mesh, graph, counts) = context::mesh(g, true, reserve)?;
            (counts, Some((mesh, graph.unwrap())))
        } else {
            (context::inspect(g, key, false, reserve)?, None)
        };
        Ok::<_, String>(Side {
            g,
            input: g.opt(key),
            counts,
            network,
        })
    });
    let data = [left?, right?];
    let input = data.each_ref().map(|s| s.input);
    let sizes = |domain: usize| data.each_ref().map(|s| s.counts[domain]);
    for (domain, max) in [
        MAX_POINTS,
        3 * MAX_POINTS,
        MAX_POINTS,
        3 * MAX_POINTS,
        MAX_POINTS,
        MAX_POINTS,
    ]
    .into_iter()
    .enumerate()
    {
        if sizes(domain).iter().sum::<usize>() > max {
            return Err("joined geometry exceeds element limit".into());
        }
    }
    let primary = match name {
        "instances" | "strands" => 5,
        "curves" => 4,
        "mesh" => 2,
        _ => 0,
    };
    let source = elements::source(|k| schema.contains_key(k))?;
    let mut out = ArgMap::new();
    for (key, ty) in schema {
        let k = key.as_str();
        let pair = data.each_ref().map(|s| s.g.opt(k));
        let value = if k == source {
            match k {
                "network" => join_network(&data, reserve)?,
                "mesh" => {
                    let mut items = input.into_iter().flatten().cloned().collect::<Vec<_>>();
                    let value = if let [a, b] = items.as_slice() {
                        let a = Args::new(a.fields()?);
                        let b = Args::new(b.fields()?);
                        for key in geometry::MATERIAL_FIELDS {
                            if a.opt(key) != b.opt(key) {
                                return Err(format!(
                                    "cannot join meshes with different {key}, join object lists to retain both materials"
                                ));
                            }
                        }
                        let args = ArgMap::from_iter([(
                            "instances".to_owned(),
                            Value::List(List::typed(Series::ty(), items)),
                        )]);
                        Some(geometry::evaluate(
                            Op::Realize,
                            Args::new(&args),
                            &mut *reserve,
                        )?)
                    } else {
                        items.pop()
                    };
                    if matches!(ty, Type::Option(_)) {
                        value.map_or(Value::None, Value::some)
                    } else {
                        value.ok_or("expected mesh")?
                    }
                }
                "batches" => {
                    let mut rows = crate::Values::new();
                    for batch in input.into_iter().flatten() {
                        match batch {
                            Value::List(list) => rows.append(list.values.clone()),
                            v => rows.push_back(v.clone()),
                        }
                    }
                    reserve(point_cost(rows.len()))?;
                    Value::List(List::from_values(list_item(&ty)?.into(), rows))
                }
                _ => column(&ty, input, sizes(primary), false, reserve)?,
            }
        } else if let Type::Record(fields) = ty {
            let domain = match k {
                "point_fields" => 0,
                "edge_fields" => 1,
                "face_fields" => 2,
                "corner_fields" => 3,
                _ => primary,
            };
            let mut result = ArgMap::new();
            for (field, kind) in fields {
                let [a, b] = data.each_ref().map(|s| s.field(name, &field, k, reserve));
                result.insert(
                    field,
                    column(
                        &kind,
                        [a?.as_ref(), b?.as_ref()],
                        sizes(domain),
                        false,
                        reserve,
                    )?,
                );
            }
            Value::Record(result)
        } else {
            let domain = match k {
                "point_ids" => 0,
                "radii" | "tilts" if name == "curves" => 0,
                _ => primary,
            };
            column(
                &ty,
                pair,
                sizes(domain),
                name == "curves" && k == "radii",
                reserve,
            )?
        };
        out.insert(key, value);
    }
    Ok(Value::Record(out))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let Some(g) = a.get("geometry") else {
        return collection::evaluate(op, a, reserve);
    };
    let mut result = ArgMap::new();
    let mut layouts = BTreeMap::new();
    for input in std::iter::once(g).chain(a.get("other")) {
        let children = input
            .fields()?
            .get("components")
            .map(Value::fields)
            .transpose()?;
        let parts = children
            .into_iter()
            .flat_map(|c| c.values())
            .chain(children.is_none().then_some(input));
        for raw in parts {
            let src = elements::persistent_columns(raw.fields()?);
            // A materialized mesh no longer carries the compiler's full
            // union schema for optional paint and shader sockets. Use the
            // declared source kind and only inspect actual field columns.
            let columns = src
                .iter()
                .map(|(k, v)| {
                    let ty = match k.as_str() {
                        "mesh" | "instances" | "strands" => {
                            if matches!(v, Value::None | Value::Some(_)) {
                                Type::opt(Type::Unknown)
                            } else {
                                Type::Unknown
                            }
                        }
                        "network" => Type::Unknown,
                        _ => v.ty(),
                    };
                    (k.clone(), ty)
                })
                .collect();
            let (key, part) = component(columns)?;
            let joined = if let Some(first) = layouts.remove(key) {
                let prev: Value = result.remove(key).ok_or("invalid component layout")?;
                combine(
                    [prev.fields()?, &src],
                    key,
                    merged_schema(key, &first, &part)?,
                    &mut reserve,
                )?
            } else {
                layouts.insert(key, part);
                Value::Record(src)
            };
            result.insert(key.into(), joined);
        }
    }
    for key in layouts.keys() {
        context::validate(Args::new(result[*key].fields()?), &mut reserve)?;
    }
    if op == Op::Separate {
        return Ok(Value::Record(result));
    }
    if result.len() == 1 {
        return Ok(result.values().next().unwrap().clone());
    }
    Ok(Value::record([("components", Value::Record(result))]))
}
