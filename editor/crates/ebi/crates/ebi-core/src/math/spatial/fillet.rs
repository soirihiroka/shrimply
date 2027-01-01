//! Circular corner trims on polylines, also available as editable cubic arcs.
use super::*;
use crate::List;
use std::collections::BTreeMap;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let points = points_type(3, Unit::Length);
    if op == Op::Fillet {
        return (
            vec![
                ("points", points.clone(), true),
                ("radius", LEN, true),
                ("segments", NUM, false),
            ],
            points,
        );
    }
    let fields = Type::list(Type::list(NUM));
    (
        vec![
            ("curves", Type::list(points.clone()), true),
            ("radius", strands::field_type(LEN), false),
            ("count", strands::field_type(NUM), false),
            ("mode", Type::string_choices(["bezier", "poly"]), false),
            ("limit_radius", Type::Bool, false),
            ("cyclic", selection_type(), false),
            ("selection", selection_type(), false),
            ("point_fields", Type::Unknown, false),
            ("curve_fields", Type::Unknown, false),
            ("resolution", NUM, false),
        ],
        Type::record([
            ("curves", Type::list(points.clone())),
            ("points", points.clone()),
            ("point_indices", Type::list(NUM)),
            ("cyclic", Type::list(Type::Bool)),
            ("left", points.clone()),
            ("right", points),
            ("left_types", Type::list(Type::String)),
            ("right_types", Type::list(Type::String)),
            ("point_fields", fields.clone()),
            ("curve_fields", fields),
            ("splines", Type::list(splines::signature(Op::Spline).1)),
        ]),
    )
}

pub(super) fn checked_result(args: &BTreeMap<String, Type>, result: Type) -> Result<Type, String> {
    let Type::Record(mut out) = guides::checked_result(args, result)? else {
        unreachable!()
    };
    let Type::Record(mut spline) = splines::signature(Op::Spline).1 else {
        unreachable!()
    };
    for key in ["point_fields", "sample_fields"] {
        spline.insert(key.into(), out["point_fields"].clone());
    }
    out.insert("splines".into(), Type::list(Type::Record(spline)));
    Ok(Type::Record(out))
}

struct Corner {
    point: DVec3,
    incoming: DVec3,
    outgoing: DVec3,
    radius: f64,
    offset: f64,
    angle: f64,
    steps: usize,
}

impl Corner {
    fn new(
        points: &[DVec3],
        i: usize,
        radius: f64,
        steps: usize,
        legacy: bool,
    ) -> Result<Self, String> {
        let n = points.len();
        let point = points[i];
        let before = point - points[(i + n - 1) % n];
        let after = points[(i + 1) % n] - point;
        let incoming = before.normalize_or_zero();
        let outgoing = after.normalize_or_zero();
        let mut angle = topology::angle(incoming, outgoing);
        let mut steps = if radius == 0. { 0 } else { steps };
        if angle == 0. || angle == PI {
            if legacy {
                if angle == PI && steps > 0 {
                    return Err("cannot fillet a reversing corner".into());
                }
                steps = 0;
            }
            angle = 0.;
        }
        let tangent = (0.5 * angle).tan();
        let radius = if legacy && tangent > 0. {
            radius.min(0.5 * before.length().min(after.length()) / tangent)
        } else {
            radius
        };
        Ok(Self {
            point,
            incoming,
            outgoing,
            radius,
            offset: radius * tangent,
            angle,
            steps,
        })
    }

    // Both ends of an edge must use the original requested offsets. Updating
    // a corner in place would bias the following one, especially at the seam.
    fn limit(&self, other: &Self) -> f64 {
        let sum = self.offset + other.offset;
        if sum <= 0. {
            0.
        } else {
            (self.point.distance(other.point) / sum).min(1.)
        }
    }
}

struct Control {
    point: DVec3,
    handle: Option<(usize, DVec3)>,
}

fn rounded(
    corners: &[Corner],
    limit: bool,
    bezier: bool,
    base: usize,
    sources: &mut Vec<usize>,
) -> Vec<Control> {
    let n = corners.len();
    let mut result = Vec::new();
    for (i, c) in corners.iter().enumerate() {
        let mut push = |point, handle| {
            result.push(Control { point, handle });
            sources.push(base + i);
        };
        if c.steps == 0 {
            push(c.point, None);
            continue;
        }
        let scale = if limit {
            c.limit(&corners[(i + n - 1) % n])
                .min(c.limit(&corners[(i + 1) % n]))
        } else {
            1.
        };
        let radius = c.radius * scale;
        let offset = c.offset * scale;
        let start = c.point - c.incoming * offset;
        let end = c.point + c.outgoing * offset;
        if bezier {
            let arm = radius * (4. / 3.) * (c.angle * 0.25).tan();
            push(start, Some((1, start + c.incoming * arm)));
            push(end, Some((0, end - c.outgoing * arm)));
        } else {
            push(start, None);
            let center =
                c.point + (c.outgoing - c.incoming).normalize_or_zero() * radius.hypot(offset);
            let axis = c.incoming.cross(c.outgoing).normalize_or_zero();
            for j in 1..c.steps {
                let p = if c.angle == 0. {
                    c.point
                } else {
                    center
                        + DQuat::from_axis_angle(axis, c.angle * j as f64 / c.steps as f64)
                            * (start - center)
                };
                push(p, None);
            }
            push(end, None);
        }
    }
    result
}

fn editable(
    mut controls: Vec<Control>,
    cyclic: bool,
    mode: &str,
    resolution: usize,
    fields: Value,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let n = controls.len();
    let mut input = OrdMap::new();
    input.insert("kind".into(), Value::String(mode.into()));
    input.insert("cyclic".into(), Value::Bool(cyclic));
    input.insert("resolution".into(), Value::scalar(resolution as u64));
    input.insert("point_fields".into(), fields);
    // Tangent points at the exact shared-edge limit can differ by a few
    // ulps. A microscopic vector span has no reliable alignment direction.
    if mode == "bezier" {
        for i in 0..n - 1 + usize::from(cyclic) {
            let j = (i + 1) % n;
            let p = controls[i].point;
            let q = controls[j].point;
            if matches!(controls[i].handle, Some((0, _)))
                || matches!(controls[j].handle, Some((1, _)))
            {
                let scale = p
                    .length()
                    .max(q.length())
                    .max(controls[i].handle.map_or(0., |(_, v)| v.length()))
                    .max(controls[j].handle.map_or(0., |(_, v)| v.length()));
                if p.distance(q) <= 32. * f64::EPSILON * scale {
                    if controls[j].handle.is_some() {
                        controls[j].point = p;
                    } else {
                        controls[i].point = q;
                    }
                }
            }
        }
    }
    let points: Vec<_> = controls.iter().map(|c| c.point.to_array()).collect();
    input.insert("controls".into(), vector_list(&points, Unit::Length)?);
    if mode == "poly" {
        let vector = Value::List(vec![Value::String("vector".into()); n].into());
        input.insert("left_types".into(), vector.clone());
        input.insert("right_types".into(), vector);
    } else {
        for (side, (key, types)) in [("left", "left_types"), ("right", "right_types")]
            .into_iter()
            .enumerate()
        {
            let mut h = Vec::with_capacity(n);
            let mut kinds = Vec::with_capacity(n);
            for (i, c) in controls.iter().enumerate() {
                let (position, kind) = match c.handle {
                    Some((k, p)) if k == side => {
                        let opposite = controls[if side == 0 {
                            (i + 1) % n
                        } else {
                            (i + n - 1) % n
                        }]
                        .point;
                        let overhang = (opposite - c.point).dot(p - c.point) > 0.;
                        (p, if overhang { "free" } else { "aligned" })
                    }
                    _ => (DVec3::ZERO, "vector"),
                };
                h.push(position.to_array());
                kinds.push(Value::String(kind.into()));
            }
            input.insert(types.into(), Value::List(List::typed(Type::String, kinds)));
            input.insert(key.into(), vector_list(&h, Unit::Length)?);
        }
    }
    splines::evaluate(Op::Spline, Args::new(&input), reserve)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::Fillet {
        let radius = a.positive_f64("radius", 0.)?;
        let steps = a.usize_in("segments", 1, MAX_RESOLUTION, 4)?;
        let (mut points, lengths, _) = curves::polyline(a)?;
        let cyclic = points.first() == points.last();
        if cyclic {
            points.pop();
        }
        let n = points.len();
        let corners = (0..n)
            .map(|i| {
                let r = if cyclic || i > 0 && i + 1 < n {
                    radius
                } else {
                    0.
                };
                Corner::new(&points, i, r, steps, true)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let count = n + corners.iter().map(|c| c.steps).sum::<usize>() + usize::from(cyclic);
        if count > MAX_POINTS {
            return Err("fillet exceeds point limit".into());
        }
        reserve(point_cost(count))?;
        let mut result: Vec<_> = rounded(&corners, false, false, 0, &mut Vec::new())
            .into_iter()
            .map(|c| c.point)
            .collect();
        if cyclic {
            result.push(result[0]);
        }
        result.dedup_by(|a, b| a.distance(*b) <= lengths[lengths.len() - 1] * f64::EPSILON * 32.);
        return vector_list(
            &result.iter().map(|v| v.to_array()).collect::<Vec<_>>(),
            Unit::Length,
        );
    }
    let curves = a.list("curves")?;
    let total = topology::curve_point_count(curves)?;
    let shape = (curves.len(), total);
    let mode = a.str_or("mode", "bezier")?;
    if !matches!(mode, "poly" | "bezier") {
        return Err("expected poly or bezier fillet mode".into());
    }
    let bezier = mode == "bezier";
    let resolution = a.usize_in("resolution", 1, MAX_POINTS - 1, 12)?;
    let limit = a.bool_or("limit_radius", false)?;
    reserve(NativeCost {
        bytes: total * size_of::<Corner>(),
        ..point_cost(total)
    })?;
    let cyclic = topology::bool_field(a, "cyclic", curves.len(), false)?;
    let selected = strands::profile_field(a, shape, "selection", true, Value::boolean)?;
    let radius = strands::profile_field(a, shape, "radius", 0.25, guides::scalar)?;
    let count = strands::profile_field(a, shape, "count", 1, |v| {
        Ok(elements::signed(v)?.max(0) as usize)
    })?;
    let fields = guides::Columns::new(a.opt("point_fields"), total)?;
    let curve_fields = guides::Columns::new(a.opt("curve_fields"), curves.len())?;
    let gather =
        |map: &[usize]| fields.map(|_, _, src| Ok(map.iter().map(|&i| src[i].clone()).collect()));
    let mut corners = Vec::with_capacity(total);
    let mut samples = total;
    for (row, curve) in curves.iter().enumerate() {
        let points = curves::controls(curve)?;
        let closed = cyclic[row];
        for i in 0..points.len() {
            let j = corners.len();
            let r = if (closed || i > 0 && i + 1 < points.len()) && selected(row, j) {
                radius(row, j)
            } else {
                0.
            };
            let c = Corner::new(&points, i, r, if bezier { 1 } else { count(row, j) }, false)?;
            samples += c.steps * if bezier { resolution } else { 1 };
            if samples > MAX_POINTS {
                return Err("fillet exceeds sampled point limit".into());
            }
            corners.push(c);
        }
        if closed && (points.len() > 1 || corners.last().unwrap().steps > 0) {
            samples += 1;
        }
    }
    if samples > MAX_POINTS {
        return Err("fillet exceeds sampled point limit".into());
    }
    let retained = samples
        .saturating_mul(32 + fields.width() * 3)
        .saturating_add(curves.len().saturating_mul(curve_fields.width() + 24));
    let bytes = retained.saturating_mul(size_of::<Value>());
    reserve(NativeCost {
        bytes,
        output_bytes: bytes,
        work: retained,
    })?;
    let mut sources = Vec::new();
    let mut splines = Vec::with_capacity(curves.len());
    let mut grouped = Vec::with_capacity(curves.len());
    let mut flat: [Vec<Value>; 5] = Default::default();
    let mut base = 0;
    for (row, curve) in curves.iter().enumerate() {
        let end = base + curve.list()?.len();
        let from = sources.len();
        let controls = rounded(&corners[base..end], limit, bezier, base, &mut sources);
        let spline = editable(
            controls,
            cyclic[row],
            mode,
            resolution,
            gather(&sources[from..])?,
            &mut reserve,
        )?;
        let args = Args::new(spline.fields()?);
        grouped.push(args.req("controls")?.clone());
        for (out, key) in
            flat.iter_mut()
                .zip(["controls", "left", "right", "left_types", "right_types"])
        {
            out.extend(args.list(key)?.iter().cloned());
        }
        splines.push(spline);
        base = end;
    }
    let [points, left, right, left_types, right_types] = flat;
    let vectors = |v| Value::List(List::typed(Type::vec(LEN, 3), v));
    Ok(Value::record([
        (
            "curves",
            Value::List(List::typed(points_type(3, Unit::Length), grouped)),
        ),
        ("points", vectors(points)),
        ("left", vectors(left)),
        ("right", vectors(right)),
        (
            "left_types",
            Value::List(List::typed(Type::String, left_types)),
        ),
        (
            "right_types",
            Value::List(List::typed(Type::String, right_types)),
        ),
        ("point_fields", gather(&sources)?),
        (
            "curve_fields",
            a.opt("curve_fields")
                .cloned()
                .unwrap_or_else(|| Value::List(Vec::new().into())),
        ),
        ("point_indices", topology::indices(sources)),
        ("cyclic", topology::flags(cyclic)),
        ("splines", Value::List(splines.into())),
    ]))
}
