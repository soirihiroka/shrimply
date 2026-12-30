//! Persistent scalar fields with explicit domains. Edges follow MeshTopology3D order.
use super::{geometry::Mesh, topology::Topology, *};
use std::collections::BTreeMap;
use std::sync::Arc;

pub(super) fn scalars(v: &Value) -> Result<Vec<f64>, String> {
    v.list()?
        .iter()
        .map(|x| super::super::to_f64(x.number()?.value))
        .collect()
}

fn aggregate(op: Op, a: Args<'_>) -> Result<Value, String> {
    let mut values = scalars(a.req("values")?)?;
    if op == Op::Accumulate {
        let groups = a.opt_list("groups")?;
        if groups.is_some_and(|g| g.len() != values.len()) {
            return Err("expected one group per value".into());
        }
        let ids = (0..values.len())
            .map(|i| groups.map_or(Ok(0), |g| g[i].number()?.usize()))
            .collect::<Result<Vec<_>, String>>()?;
        let mut sums = BTreeMap::new();
        let mut leading = Vec::new();
        let mut trailing = Vec::new();
        for (&id, x) in ids.iter().zip(values) {
            let sum = sums.entry(id).or_insert(0.);
            trailing.push(*sum);
            *sum += x;
            leading.push(*sum);
        }
        return Ok(Value::record([
            ("leading", numbers(leading, Unit::Number)?),
            ("trailing", numbers(trailing, Unit::Number)?),
            ("total", numbers(ids.iter().map(|i| sums[i]), Unit::Number)?),
        ]));
    }
    let mut selected = topology::mask(a, values.len())?.into_iter();
    values.retain(|_| selected.next().unwrap());
    let n = values.len();
    if n == 0 {
        return Err("empty statistics selection".into());
    }
    let sum = values.iter().sum::<f64>();
    let mean = sum / n as f64;
    let variance = values.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
    values.sort_unstable_by(f64::total_cmp);
    let median = (values[(n - 1) / 2] + values[n / 2]) * 0.5;
    let number = |x| super::super::from_visual_f64(x).map(Value::scalar);
    Ok(Value::record([
        ("count", Value::scalar(n as u64)),
        ("sum", number(sum)?),
        ("mean", number(mean)?),
        ("median", number(median)?),
        ("min", number(values[0])?),
        ("max", number(values[n - 1])?),
        ("range", number(values[n - 1] - values[0])?),
        ("variance", number(variance)?),
        ("standard_deviation", number(variance.sqrt())?),
    ]))
}

pub(super) struct Sources<'a> {
    faces: &'a [[usize; 3]],
    edges: std::cell::OnceCell<BTreeMap<[usize; 2], usize>>,
}
impl<'a> Sources<'a> {
    pub fn new(faces: &'a [[usize; 3]]) -> Self {
        Self {
            faces,
            edges: Default::default(),
        }
    }
}

// Face edits preserve a map from each destination corner to its original corner.
// Derive the other domains lazily so unpainted meshes pay no connectivity cost.
pub(super) fn remap(
    a: Args<'_>,
    output: &Mesh,
    source: &Sources,
    corners: &[[usize; 3]],
    style: &mut ArgMap,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(), String> {
    let input = Args::new(a.req("mesh")?.fields()?);
    let Some(attrs) = input.opt_list("attributes")?.filter(|v| !v.is_empty()) else {
        return Ok(());
    };
    reserve(point_cost(
        attrs
            .len()
            .saturating_mul(output.points.len().max(corners.len() * 3)),
    ))?;
    let points = std::cell::LazyCell::new(|| {
        let mut ids: Vec<_> = (0..output.points.len()).collect();
        for (face, src) in output.faces.iter().zip(corners) {
            for (&i, &c) in face.iter().zip(src) {
                ids[i] = source.faces[c / 3][c % 3];
            }
        }
        ids
    });
    let edges = std::cell::LazyCell::new(|| {
        let lookup = source.edges.get_or_init(|| {
            let mut lookup = BTreeMap::new();
            for face in source.faces {
                for j in 0..3 {
                    let (a, b) = (face[j], face[(j + 1) % 3]);
                    let index = lookup.len();
                    lookup.entry([a.min(b), a.max(b)]).or_insert(index);
                }
            }
            lookup
        });
        Topology::new(output)
            .edges
            .iter()
            .map(|&[a, b]| {
                let (a, b) = (points[a], points[b]);
                lookup[&[a.min(b), a.max(b)]]
            })
            .collect::<Vec<_>>()
    });
    let mut out = Vec::new();
    for item in attrs {
        let mut fields = item.fields()?.clone();
        let attr = Args::new(&fields);
        let values = attr.list("values")?;
        let take = |i: usize| values.get(i).cloned().ok_or("invalid attribute length");
        let v: Result<crate::List, _> = match attr.str("domain")? {
            "point" => points.iter().copied().map(take).collect(),
            "edge" => edges.iter().copied().map(take).collect(),
            "face" => corners.iter().map(|c| take(c[0] / 3)).collect(),
            "corner" => corners.iter().flatten().copied().map(take).collect(),
            _ => return Err("invalid attribute domain".into()),
        };
        fields.insert("values".into(), Value::List(v?));
        out.push(Value::Record(fields));
    }
    style.insert("attributes".into(), Value::List(out.into()));
    Ok(())
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::Enable {
        return Ok(if a.req("enabled")?.boolean()? {
            Value::some(a.req("value")?.clone())
        } else {
            Value::None
        });
    }
    if op == Op::Gather {
        let Value::List(values) = a.req("values")? else {
            return Err("expected field list".into());
        };
        let ids = a.list("indices")?;
        if ids.len() > MAX_POINTS {
            return Err("too many field queries".into());
        }
        let clamp = a.bool_or("clamp", false)?;
        let fallback = a.get("fallback");
        if clamp && fallback.is_some() {
            return Err("choose clamping or a fallback".into());
        }
        reserve(point_cost(ids.len()))?;
        let mut out = Vec::with_capacity(ids.len());
        for item in ids {
            let index = super::super::integer_i64(item.number()?.value)
                .ok_or("expected an integer index")?;
            let id = if clamp && !values.is_empty() {
                index.clamp(0, values.len() as i64 - 1)
            } else {
                index
            };
            let value = usize::try_from(id)
                .ok()
                .and_then(|i| values.get(i))
                .or(fallback)
                .ok_or("field index out of bounds")?;
            out.push(value.clone());
        }
        return Ok(Value::List(crate::List::typed(
            values.element_type.as_ref().clone(),
            out,
        )));
    }
    if matches!(op, Op::Statistics | Op::Accumulate) {
        let n = a.list("values")?.len();
        let mut cost = point_cost(n.saturating_mul(3));
        cost.work = n.saturating_mul(24);
        reserve(cost)?;
        return aggregate(op, a);
    }
    let mut fields = a.req("mesh")?.fields()?.clone();
    let mut attrs: Vec<_> = Args::new(&fields)
        .opt_list("attributes")?
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    let name_of = |item: &Value| -> Result<Arc<str>, String> {
        Ok(Args::new(item.fields()?).str("name")?.into())
    };
    let names = attrs.iter().map(name_of).collect::<Result<Vec<_>, _>>()?;
    reserve(point_cost(names.len()))?;
    if op == Op::Names {
        return Ok(Value::List(names.into_iter().map(Value::String).collect()));
    }
    let name = a.str_or("name", "")?;
    let found = names.iter().position(|s| s.as_ref() == name);
    if matches!(op, Op::Store | Op::Remove | Op::Rename | Op::Attribute) && name.is_empty() {
        return Err("attribute name is empty".into());
    }
    if matches!(op, Op::Remove | Op::Rename) {
        let i = found.ok_or("attribute does not exist")?;
        if op == Op::Remove {
            attrs.remove(i);
        } else {
            let new = a.str("new_name")?;
            if new.is_empty() || names.iter().any(|s| s.as_ref() == new) {
                return Err("attribute name must be nonempty and unused".into());
            }
            let mut attr = attrs[i].fields()?.clone();
            attr.insert("name".into(), Value::String(new.into()));
            attrs[i] = Value::Record(attr);
        }
        fields.insert("attributes".into(), Value::List(attrs.into()));
        return Ok(Value::Record(fields));
    }
    let mesh = Mesh::read(a.req("mesh")?)?;
    let mut budget = point_cost(mesh.points.len() + mesh.faces.len() * 3);
    budget.work *= 16;
    reserve(budget)?;
    let source = if op == Op::Attribute {
        Args::new(attrs[found.ok_or("attribute does not exist")?].fields()?)
    } else {
        a
    };
    let domain = source.str_or("domain", "point")?;
    let target = if op == Op::Attribute {
        a.str_or("domain", domain)?
    } else {
        a.str_or("target", domain)?
    };
    let topology = std::cell::LazyCell::new(|| Topology::new(&mesh));
    let size = |name: &str| match name {
        "point" => Ok(mesh.points.len()),
        "edge" => Ok(topology.edges.len()),
        "face" => Ok(mesh.faces.len()),
        "corner" => Ok(mesh.faces.len() * 3),
        _ => Err("expected point, edge, face or corner domain"),
    };
    let field = source.req("values")?;
    if field.list()?.len() != size(domain)? {
        return Err(format!("expected one value per {domain}"));
    }
    if op == Op::Store {
        let item = Value::record([
            ("name", Value::String(name.into())),
            ("domain", Value::String(domain.into())),
            ("values", field.clone()),
        ]);
        if let Some(i) = found {
            attrs[i] = item;
        } else {
            attrs.push(item);
        }
        fields.insert("attributes".into(), Value::List(attrs.into()));
        return Ok(Value::Record(fields));
    }
    let values = scalars(field)?;
    if op == Op::SampleAttribute {
        let faces = a.list("faces")?;
        let weights = read_points::<3>(a.req("barycentric")?, Unit::Number)?;
        if faces.len() != weights.len() {
            return Err("expected one weight triple per sample".into());
        }
        reserve(point_cost(faces.len()))?;
        let mut result = Vec::new();
        for (face, w) in faces.iter().zip(weights) {
            let i = face.number()?.usize()?;
            let tri = mesh.faces.get(i).ok_or("sample face out of range")?;
            let ids = match domain {
                "point" => *tri,
                "corner" => [3 * i, 3 * i + 1, 3 * i + 2],
                "face" => [i; 3],
                _ => return Err("cannot interpolate an edge attribute directly".into()),
            };
            result.push((0..3).map(|j| values[ids[j]] * w[j]).sum::<f64>());
        }
        return numbers(result, Unit::Number);
    }
    if domain == target {
        return Ok(field.clone());
    }
    let mut sums = vec![0.; size(target)?];
    let mut counts = vec![0usize; sums.len()];
    let mut add = |src: usize, dst: usize| {
        sums[dst] += values[src];
        counts[dst] += 1;
    };
    if matches!((domain, target), ("point", "edge") | ("edge", "point")) {
        for (e, ends) in topology.edges.iter().enumerate() {
            for &v in ends {
                if target == "edge" {
                    add(v, e);
                } else {
                    add(e, v);
                }
            }
        }
    } else {
        for (i, tri) in mesh.faces.iter().enumerate() {
            for j in 0..3 {
                let id = |d: &str| match d {
                    "point" => tri[j],
                    "edge" => topology.face_edges[i][j],
                    "face" => i,
                    _ => i * 3 + j,
                };
                add(id(domain), id(target));
                if domain == "corner" && target == "edge" {
                    add(id(domain), topology.face_edges[i][(j + 2) % 3]);
                }
                if domain == "edge" && target == "corner" {
                    add(topology.face_edges[i][(j + 2) % 3], id(target));
                }
            }
        }
    }
    numbers(
        sums.into_iter()
            .zip(counts)
            .map(|(s, n)| s / n.max(1) as f64),
        Unit::Number,
    )
}

// Triangle refinement interpolates continuous values at edge midpoints. The two
// triangles of an extruded wall use the original boundary corner values.
pub(super) fn refine(
    style: &mut ArgMap,
    graph: &Topology,
    output: &Mesh,
    extrude: bool,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<(), String> {
    let Some(attrs) = style
        .get("attributes")
        .or_else(|| style.get("mesh")?.fields().ok()?.get("attributes"))
    else {
        return Ok(());
    };
    let attrs = attrs.list()?;
    if attrs.is_empty() {
        return Ok(());
    }
    let n = graph.neighbors.len();
    let faces = graph.face_edges.len();
    let limit = output.points.len().max(output.faces.len() * 3);
    reserve(point_cost(attrs.len().saturating_mul(limit)))?;
    let boundary = || {
        graph.corners.iter().filter_map(|c| match c.as_slice() {
            [i] => Some(*i),
            _ => None,
        })
    };
    let edges = std::cell::LazyCell::new(|| Topology::new(output).edges);
    let inherited = std::cell::LazyCell::new(|| {
        let lookup = graph
            .edges
            .iter()
            .enumerate()
            .map(|(i, &[a, b])| ([a.min(b), a.max(b)], i))
            .collect::<BTreeMap<_, _>>();
        edges
            .iter()
            .map(|&[u, v]| {
                let (a, b) = (u % n, v % n);
                if a == b {
                    Err(a)
                } else {
                    Ok(lookup[&[a.min(b), a.max(b)]])
                }
            })
            .collect::<Vec<_>>()
    });
    let mut result = Vec::with_capacity(attrs.len());
    for item in attrs {
        let mut fields = item.fields()?.clone();
        let field = Args::new(&fields);
        let values = scalars(field.req("values")?)?;
        let domain = field.str("domain")?;
        let size = match domain {
            "point" => n,
            "face" => faces,
            "edge" => graph.edges.len(),
            "corner" => 3 * faces,
            _ => return Err("invalid attribute domain".into()),
        };
        if size != values.len() {
            return Err("incorrect source attribute length".into());
        }
        let mut out = Vec::new();
        match domain {
            "point" => {
                out.extend_from_slice(&values);
                if extrude {
                    out.extend_from_slice(&values)
                } else {
                    out.extend(
                        graph
                            .edges
                            .iter()
                            .map(|&[a, b]| (values[a] + values[b]) * 0.5),
                    )
                }
            }
            "face" => {
                for &v in &values {
                    out.extend(std::iter::repeat_n(v, if extrude { 2 } else { 4 }))
                }
                if extrude {
                    for c in boundary() {
                        out.extend([values[c / 3]; 2])
                    }
                }
            }
            "corner" => {
                for &[a, b, c] in values.as_chunks::<3>().0 {
                    if extrude {
                        out.extend([a, c, b, a, b, c])
                    } else {
                        let (u, v, w) = ((a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5);
                        out.extend([a, u, w, u, b, v, w, v, c, u, v, w]);
                    }
                }
                if extrude {
                    for i in boundary() {
                        let (a, b) = (values[i], values[i / 3 * 3 + (i + 1) % 3]);
                        out.extend([a, b, b, a, b, a]);
                    }
                }
            }
            "edge" if extrude => {
                let mut incident = vec![0.; n];
                for (&[a, b], &v) in graph.edges.iter().zip(&values) {
                    incident[a] += v;
                    incident[b] += v
                }
                out.extend(inherited.iter().map(|&id| match id {
                    Ok(i) => values[i],
                    Err(v) => incident[v] / graph.neighbors[v].len() as f64,
                }));
            }
            "edge" => {
                for &[a, b] in edges.iter() {
                    let (i, j) = (a.min(b), a.max(b));
                    out.push(if i < n {
                        values[j - n]
                    } else {
                        (values[i - n] + values[j - n]) * 0.5
                    });
                }
            }
            _ => unreachable!(),
        }
        fields.insert("values".into(), numbers(out, Unit::Number)?);
        result.push(Value::Record(fields));
    }
    style.insert("attributes".into(), Value::List(result.into()));
    Ok(())
}
