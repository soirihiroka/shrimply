//! Guide transfer between sampled surfaces and between sparse and dense grooms.
use super::{geometry::Mesh, topology::indices, *};
use crate::{Fraction, Values};
use parry3d::query::PointQueryWithLocation;
use rstar::{RTree, primitives::GeomWithData};
use std::collections::BTreeMap;

fn frame(mesh: &Mesh, i: usize, weights: [f64; 3]) -> Result<DMat4, String> {
    let [p, q, r] = mesh.faces[i].map(|j| mesh.point(j));
    let u = (q - p).try_normalize().ok_or("zero attachment edge")?;
    let n = u
        .cross(r - p)
        .try_normalize()
        .ok_or("degenerate attachment triangle")?;
    let center = p * weights[0] + q * weights[1] + r * weights[2];
    Ok(DMat4::from_cols(
        u.extend(0.),
        n.cross(u).extend(0.),
        n.extend(0.),
        center.extend(1.),
    ))
}

fn column<'a>(a: Args<'a>, name: &str, n: usize) -> Result<Option<&'a Values>, String> {
    let values = a.opt_list(name)?;
    if values.is_some_and(|v| v.len() != n) {
        return Err(format!("wrong number of {name} entries"));
    }
    Ok(values)
}

fn groups(a: Args<'_>, name: &str, n: usize) -> Result<Vec<Fraction>, String> {
    let Some(values) = column(a, name, n)? else {
        return Ok(vec![Fraction::from(0); n]);
    };
    values
        .iter()
        .map(|v| {
            let id = v.number()?.value;
            if id.denom() != Some(&1) {
                return Err("expected integer group IDs".into());
            }
            Ok(id)
        })
        .collect()
}

fn sort_buckets(a: Args<'_>, n: usize, buckets: &mut [Vec<usize>]) -> Result<(), String> {
    let Some(values) = column(a, "weights", n)? else {
        return Ok(());
    };
    let weights = values
        .iter()
        .map(|v| v.number().map(|num| num.value))
        .collect::<Result<Vec<_>, _>>()?;
    for bucket in buckets {
        bucket.sort_unstable_by_key(|&i| (weights[i], i));
    }
    Ok(())
}

fn points_to_curves(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let points = a.list("points")?;
    let n = points.len();
    if n > MAX_POINTS {
        return Err("curve input exceeds point budget".into());
    }
    let mut cost = point_cost(n * 2);
    cost.work = n * (1 + 2 * n.max(1).ilog2() as usize);
    reserve(cost)?;
    let ids = groups(a, "groups", n)?;
    let mut by_id = BTreeMap::new();
    let mut buckets: Vec<Vec<usize>> = Vec::new();
    for (i, point) in points.iter().enumerate() {
        read_vector::<3>(point, Unit::Length)?;
        // Curve order follows first occurrence, even for negative IDs.
        let index = *by_id.entry(ids[i]).or_insert_with(|| {
            buckets.push(Vec::new());
            buckets.len() - 1
        });
        buckets[index].push(i);
    }
    sort_buckets(a, n, &mut buckets)?;
    let curves = Value::List(
        buckets
            .iter()
            .map(|bucket| Value::List(bucket.iter().map(|&i| points[i].clone()).collect()))
            .collect(),
    );
    if op == Op::PointsToCurves {
        return Ok(curves);
    }
    let ids = Value::List(buckets.iter().map(|b| Value::scalar(ids[b[0]])).collect());
    Ok(Value::record([
        ("curves", curves),
        ("groups", ids),
        ("indices", indices(buckets.into_iter().flatten())),
    ]))
}

struct Field {
    source: Vec<f64>,
    output: Vec<f64>,
}

fn fields(
    a: Args<'_>,
    name: &str,
    count: usize,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Vec<Field>, String> {
    let Some(columns) = a.opt_list(name)? else {
        return Ok(Vec::new());
    };
    let values = columns.len().saturating_mul(count.max(1));
    reserve(NativeCost {
        work: values,
        bytes: values.saturating_mul(size_of::<f64>()),
        output_bytes: 0,
    })?;
    columns
        .iter()
        .map(|column| {
            if column.list()?.len() != count {
                return Err(format!("expected {count} values per {name} column"));
            }
            Ok(Field {
                source: attributes::scalars(column)?,
                output: Vec::new(),
            })
        })
        .collect()
}

fn output_fields(fields: Vec<Field>) -> Result<Value, String> {
    fields
        .into_iter()
        .map(|field| numbers(field.output, Unit::Number))
        .collect::<Result<crate::List, _>>()
        .map(Value::List)
}

// Equal-count groups use control indices. In a mixed group all contributions
// use the same normalized arc length, including the closest guide itself.
fn sample_indices(lengths: &[f64], j: usize, count: usize) -> (usize, usize, f64) {
    if lengths.is_empty() {
        return (j, j, 0.);
    }
    let last = lengths.len() - 1;
    let distance = lengths[last] * (j as f64 / (count - 1).max(1) as f64);
    if distance >= lengths[last] {
        return (last, last, 0.);
    }
    let i = curves::segment(lengths, distance);
    let t = (distance - lengths[i]) / (lengths[i + 1] - lengths[i]);
    (i, i + 1, t)
}

fn integer(v: &Value) -> Result<i128, String> {
    crate::math::integer_i64(v.number()?.value)
        .map(i128::from)
        .ok_or_else(|| "expected a signed integer index or offset".into())
}

fn curve_topology(
    op: Op,
    a: Args<'_>,
    starts: Vec<usize>,
    counts: Vec<usize>,
    total: usize,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let requested = a.opt_list("indices")?;
    let domain = if op == Op::PointsOfCurve {
        counts.len()
    } else {
        total
    };
    let n = requested.map_or(domain, |v| v.len());
    if n > MAX_POINTS {
        return Err("curve queries exceed point budget".into());
    }
    reserve(point_cost(n))?;
    let query = |i: usize| requested.map_or(Ok(i as i128), |v| integer(&v[i]));
    let mut result = Vec::new();
    if op == Op::PointsOfCurve {
        let mut totals = Vec::with_capacity(n);
        let ranks = column(a, "sort_indices", n)?;
        let buckets = if a.opt("weights").is_some() {
            let mut order = starts
                .iter()
                .zip(&counts)
                .map(|(&s, &len)| (s..s + len).collect())
                .collect::<Vec<_>>();
            sort_buckets(a, total, &mut order)?;
            Some(order)
        } else {
            None
        };
        for i in 0..n {
            let id = usize::try_from(query(i)?).unwrap_or(usize::MAX);
            let rank = ranks.map_or(Ok(0), |v| integer(&v[i]))?;
            if let Some(&count) = counts.get(id) {
                let offset = rank.rem_euclid(count as i128) as usize;
                result.push(
                    buckets
                        .as_ref()
                        .map_or_else(|| starts[id] + offset, |order| order[id][offset]),
                );
                totals.push(count);
            } else {
                result.push(0);
                totals.push(0);
            }
        }
        return Ok(Value::record([
            ("indices", indices(result)),
            ("totals", indices(totals)),
        ]));
    }
    let cyclic = column(a, "cyclic", counts.len())?;
    let mut parent = Vec::with_capacity(total);
    for (id, &count) in counts.iter().enumerate() {
        parent.resize(parent.len() + count, id);
    }
    if op == Op::OffsetPoint {
        let shifts = column(a, "offsets", n)?.ok_or("expected offsets")?;
        let mut valid = Vec::with_capacity(n);
        for i in 0..n {
            let id = query(i)?;
            let offset = integer(&shifts[i])?;
            if total == 0 {
                result.push(0);
                valid.push(false);
                continue;
            }
            let last = total as i128 - 1;
            let point = id.clamp(0, last);
            let curve = parent[point as usize];
            let start = starts[curve] as i128;
            let count = counts[curve] as i128;
            let dest = point + offset;
            let wrap = cyclic.map_or(Ok(false), |v| v[curve].boolean())?;
            // Open curves signal a crossed boundary separately from the
            // globally clamped point index, as in Offset Point in Curve.
            valid.push(id == point && (wrap || (start..start + count).contains(&dest)));
            result.push(if wrap {
                start + (dest - start).rem_euclid(count)
            } else {
                dest.clamp(0, last)
            } as usize);
        }
        return Ok(Value::record([
            ("indices", indices(result)),
            ("valid", topology::flags(valid)),
        ]));
    }
    let mut local = Vec::with_capacity(n);
    if op == Op::CurveOfPoint {
        for i in 0..n {
            let point = usize::try_from(query(i)?).unwrap_or(usize::MAX);
            if let Some(&id) = parent.get(point) {
                result.push(id);
                local.push(point - starts[id]);
            } else {
                result.push(0);
                local.push(0);
            }
        }
        return Ok(Value::record([
            ("curves", indices(result)),
            ("offsets", indices(local)),
        ]));
    }
    let mut next = Vec::with_capacity(n);
    let mut previous = Vec::with_capacity(n);
    for (id, (&start, &count)) in starts.iter().zip(&counts).enumerate() {
        let wrap = cyclic.map_or(Ok(false), |v| v[id].boolean())?;
        let end = start + count - 1;
        for point in start..=end {
            local.push(point - start);
            previous.push(if point > start {
                point - 1
            } else if wrap {
                end
            } else {
                start
            });
            next.push(if point < end {
                point + 1
            } else if wrap {
                start
            } else {
                end
            });
        }
    }
    Ok(Value::record([
        ("curves", indices(parent)),
        ("offsets", indices(local)),
        ("starts", indices(starts)),
        ("counts", indices(counts)),
        ("next", indices(next)),
        ("previous", indices(previous)),
    ]))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if matches!(op, Op::PointsToCurves | Op::PointsToCurvesInfo) {
        return points_to_curves(op, a, reserve);
    }
    let input = a.list("curves")?;
    let mut total = 0;
    let mut starts = Vec::new();
    let mut counts = Vec::new();
    for curve in input {
        let count = curve.list()?.len();
        if count == 0 || count > MAX_POINTS - total {
            return Err("expected a nonempty guide within the point budget".into());
        }
        starts.push(total);
        counts.push(count);
        total += count;
    }
    let mut cost = point_cost(total * 5);
    cost.work = total * 48;
    reserve(cost)?;
    if matches!(
        op,
        Op::CurveTopology | Op::PointsOfCurve | Op::OffsetPoint | Op::CurveOfPoint
    ) {
        return curve_topology(op, a, starts, counts, total, reserve);
    }
    let mut output = Vec::new();
    if matches!(op, Op::GuideBlend | Op::InterpolateGuides) {
        let mut roots = read_points::<3>(a.req("roots")?, Unit::Length)?;
        let k = a.usize_in("neighbors", 1, MAX_POINTS, 4)?.min(input.len());
        let up = |name, n| -> Result<Vec<DVec3>, String> {
            let values = column(a, name, n)?;
            (0..n)
                .map(|i| {
                    let v = values
                        .map_or(Ok([0., 0., 1.]), |list| read_vector(&list[i], Unit::Number))?;
                    DVec3::from_array(v)
                        .try_normalize()
                        .ok_or_else(|| "up vector must be nonzero".into())
                })
                .collect()
        };
        let guide_up = up("guide_up", input.len())?;
        let point_up = up("point_up", roots.len())?;
        let ids = groups(a, "guide_groups", input.len())?;
        let targets = groups(a, "point_groups", roots.len())?;
        let mut curve_fields = fields(a, "curve_fields", input.len(), &mut reserve)?;
        let mut point_fields = fields(a, "point_fields", total, &mut reserve)?;
        let mut trees = BTreeMap::new();
        let mut guides = Vec::with_capacity(input.len());
        for (i, curve) in input.iter().enumerate() {
            let vertices = read_points::<3>(curve, Unit::Length)?;
            let (tree, count) = trees
                .entry(ids[i])
                .or_insert_with(|| (RTree::new(), counts[i]));
            if *count != counts[i] {
                *count = 0;
            }
            tree.insert(GeomWithData::new(vertices[0], i));
            guides.push(
                vertices
                    .into_iter()
                    .map(DVec3::from_array)
                    .collect::<Vec<_>>(),
            );
        }
        let lengths: Vec<_> = guides
            .iter()
            .zip(&ids)
            .map(|(guide, id)| {
                if trees[id].1 == 0 {
                    curves::arc_lengths(guide)
                } else {
                    Vec::new()
                }
            })
            .collect();
        let mut remaining = MAX_POINTS;
        // Byte limits are checked per reservation. Include results already
        // retained by previous roots while charging work only for this one.
        let mut retained = point_fields.len() + curve_fields.len();
        if roots.is_empty() || input.is_empty() {
            let bytes = retained.saturating_mul(size_of::<Value>());
            reserve(NativeCost {
                work: 0,
                bytes,
                output_bytes: bytes,
            })?;
        }
        let mut closest = Vec::new();
        let mut strengths = Vec::new();
        let mut neighbors = Vec::with_capacity(k + 1);
        if input.is_empty() {
            roots.clear();
        }
        for (index, pos) in roots.into_iter().enumerate() {
            let root = DVec3::from_array(pos);
            neighbors.clear();
            let mut common = 0;
            if let Some((tree, count)) = trees.get(&targets[index]) {
                common = *count;
                for (item, d2) in tree.nearest_neighbor_iter_with_distance_2(pos).take(k + 1) {
                    neighbors.push((item.data, d2.sqrt()));
                }
            }
            // The extra guide sets a continuous falloff to zero at the
            // boundary of the neighborhood. With no cutoff use 1/d.
            let visited = neighbors.len();
            let cutoff = (neighbors.len() > k).then(|| neighbors.pop().unwrap().1);
            if cutoff == Some(0.) {
                neighbors.truncate(1);
                neighbors[0].1 = 1.;
            } else {
                neighbors.retain_mut(|(_, d)| {
                    *d = cutoff.map_or(1., |radius| radius - *d) / d.max(1e-6);
                    *d > 0.
                });
            }
            let sum: f64 = neighbors.iter().map(|&(_, w)| w).sum();
            for (_, weight) in &mut neighbors {
                *weight /= sum;
            }
            let m = if neighbors.is_empty() {
                1
            } else if common != 0 {
                common
            } else {
                let blended: f64 = neighbors.iter().map(|&(id, w)| counts[id] as f64 * w).sum();
                (blended.round() as usize).max(1)
            };
            let start = MAX_POINTS - remaining;
            remaining = remaining
                .checked_sub(m)
                .ok_or("interpolated curves exceed point budget")?;
            let scalars = m
                .saturating_mul(point_fields.len())
                .saturating_add(curve_fields.len());
            retained = retained
                .saturating_add(4 * m + 1 + 2 * usize::from(op == Op::GuideBlend))
                .saturating_add(scalars);
            let bytes = retained.saturating_mul(size_of::<Value>());
            reserve(NativeCost {
                work: scalars
                    .saturating_add(m)
                    .saturating_mul(neighbors.len().max(1))
                    .saturating_add(visited),
                bytes,
                output_bytes: bytes,
            })?;
            for field in &mut curve_fields {
                field.output.push(
                    neighbors
                        .iter()
                        .map(|&(id, weight)| field.source[id] * weight)
                        .sum(),
                );
            }
            for field in &mut point_fields {
                field.output.resize(start + m, 0.);
            }
            if op == Op::GuideBlend {
                let (id, weight) = neighbors.first().copied().unwrap_or_default();
                closest.push(id);
                strengths.push(weight);
            }
            let mut points = vec![root; m];
            for &(id, weight) in &neighbors {
                let guide = &guides[id];
                let rotation = DQuat::from_rotation_arc(guide_up[id], point_up[index]);
                // A singleton in a mixed group contributes its absolute
                // position to every sample in Blender, including the root.
                let origin = if common == 0 && guide.len() == 1 {
                    DVec3::ZERO
                } else {
                    guide[0]
                };
                for (j, sample) in points.iter_mut().enumerate() {
                    let (lo, hi, t) = sample_indices(&lengths[id], j, m);
                    let position = guide[lo].lerp(guide[hi], t);
                    *sample += rotation * (position - origin) * weight;
                    for field in &mut point_fields {
                        let x = field.source[starts[id] + lo];
                        let y = field.source[starts[id] + hi];
                        field.output[start + j] += (x + (y - x) * t) * weight;
                    }
                }
            }
            output.push(Value::List(
                points
                    .into_iter()
                    .map(|p| numbers(p.to_array(), Unit::Length))
                    .collect::<Result<crate::List, _>>()?,
            ));
        }
        let curves = Value::List(output.into());
        if op == Op::GuideBlend {
            return Ok(Value::record([
                ("curves", curves),
                ("closest_index", indices(closest)),
                ("closest_weight", numbers(strengths, Unit::Number)?),
                ("curve_fields", output_fields(curve_fields)?),
                ("point_fields", output_fields(point_fields)?),
            ]));
        }
        return Ok(curves);
    }
    let mesh = Mesh::read(a.req("mesh")?)?;
    let deformed = a.get("deformed").map(Mesh::read).transpose()?;
    if deformed.as_ref().is_some_and(|m| m.faces != mesh.faces) {
        return Err("guide deformation requires identical indexed topology".into());
    }
    reserve(point_cost(mesh.points.len() + mesh.faces.len() * 3))?;
    let target = surface::surface(&mesh, false)?;
    let selected = topology::mask(a, input.len())?;
    let offset = a.f64_unit_or("offset", Unit::Length, 0.)?;
    let factor = a.f64_in("factor", 0., 1., 1.)?;
    let pin = a.bool_or("preserve_roots", true)?;
    let mut hits = Vec::new();
    let mut normals = Vec::new();
    let mut faces = Vec::new();
    let mut bary = Vec::new();
    for (k, curve) in input.iter().enumerate() {
        if !selected[k] {
            output.push(curve.clone());
            continue;
        }
        let mut path = if op == Op::GuideInfo {
            vec![read_vector(&curve.list()?[0], Unit::Length)?]
        } else {
            read_points::<3>(curve, Unit::Length)?
        };
        if op == Op::Shrinkwrap {
            for point in path.iter_mut().skip(usize::from(pin)) {
                let (proj, (i, _)) =
                    target.project_local_point_and_get_location(surface::vector(*point)?, false);
                let n = target
                    .triangle(i)
                    .normal()
                    .ok_or("invalid surface normal")?;
                let dest = DVec3::from_array(proj.point.to_array().map(f64::from))
                    + DVec3::from_array(n.to_array().map(f64::from)) * offset;
                *point = DVec3::from_array(*point).lerp(dest, factor).to_array();
            }
        } else {
            let (proj, (i, loc)) =
                target.project_local_point_and_get_location(surface::vector(path[0])?, false);
            let w = loc
                .barycentric_coordinates()
                .ok_or("invalid attachment")?
                .map(f64::from);
            let base = frame(&mesh, i as usize, w)?;
            if let Some(m) = &deformed {
                let transform = frame(m, i as usize, w)? * base.inverse();
                for p in &mut path {
                    *p = transform.transform_point3(DVec3::from_array(*p)).to_array();
                }
            } else {
                hits.push(proj.point.to_array().map(f64::from));
                normals.push(base.z_axis.truncate().to_array());
                faces.push(i as usize);
                bary.push(w);
                continue;
            }
        }
        output.push(vector_list(&path, Unit::Length)?);
    }
    if op == Op::GuideInfo {
        return Ok(Value::record([
            ("points", vector_list(&hits, Unit::Length)?),
            ("normals", vector_list(&normals, Unit::Number)?),
            ("faces", indices(faces)),
            ("barycentric", vector_list(&bary, Unit::Number)?),
            ("ids", indices(0..input.len())),
        ]));
    }
    Ok(Value::List(output.into()))
}
