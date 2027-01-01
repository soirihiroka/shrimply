//! Guide transfer between sampled surfaces and between sparse and dense grooms.
use super::{attributes::Kind, geometry::Mesh, topology::indices, *};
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

pub(super) fn column<'a>(a: Args<'a>, name: &str, n: usize) -> Result<Option<&'a Values>, String> {
    let values = a.opt_list(name)?;
    if values.is_some_and(|v| v.len() != n) {
        return Err(format!("wrong number of {name} entries"));
    }
    Ok(values)
}

pub(super) fn groups(a: Args<'_>, name: &str, n: usize) -> Result<Vec<Fraction>, String> {
    sockets::read(a, name, n, Fraction::from(0), sockets::Shape::Scalar, |v| {
        let id = v.number()?.value;
        if id.denom() != Some(&1) {
            return Err("expected integer group IDs".into());
        }
        Ok(id)
    })
}

pub(super) fn group_indices(ids: &[Fraction], selected: &[bool]) -> Vec<Vec<usize>> {
    let mut by_id = BTreeMap::new();
    let mut buckets: Vec<Vec<usize>> = Vec::new();
    for (i, &id) in ids.iter().enumerate() {
        if !selected.is_empty() && !selected[i] {
            continue;
        }
        // Group order follows first selected occurrence, even for negative IDs.
        let index = *by_id.entry(id).or_insert_with(|| {
            buckets.push(Vec::new());
            buckets.len() - 1
        });
        buckets[index].push(i);
    }
    buckets
}

pub(super) fn sort_buckets(
    a: Args<'_>,
    n: usize,
    buckets: &mut [Vec<usize>],
) -> Result<(), String> {
    // A constant weight leaves every member at its original rank.
    let Some(Value::List(values)) = a.opt("weights") else {
        return Ok(());
    };
    if values.len() != n {
        return Err("wrong number of weights entries".into());
    }
    fn sort<T: PartialOrd>(weights: Vec<T>, buckets: &mut [Vec<usize>]) {
        for bucket in buckets {
            bucket.sort_unstable_by(|&i, &j| {
                weights[i]
                    .partial_cmp(&weights[j])
                    .unwrap()
                    .then_with(|| i.cmp(&j))
            });
        }
    }
    if a.get("geometry").is_some() {
        // Blender's weight socket rounds before ranking. Ties keep the
        // original point/edge/corner order, including signed zero.
        let weights = values
            .iter()
            .map(|v| {
                let w = scalar(v)? as f32;
                if !w.is_finite() {
                    return Err("weight outside finite float range".to_string());
                }
                Ok(w)
            })
            .collect::<Result<_, _>>()?;
        sort(weights, buckets);
    } else {
        let weights = values
            .iter()
            .map(|v| v.number().map(|num| num.value))
            .collect::<Result<_, _>>()?;
        sort(weights, buckets);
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
    for point in points {
        read_vector::<3>(point, Unit::Length)?;
    }
    let mut buckets = group_indices(&ids, &[]);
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

impl Field {
    fn sample(&self, lo: usize, hi: usize, f: f64) -> f64 {
        let x = self.source[lo];
        x + (self.source[hi] - x) * f
    }
}

// Scalar column lists remain positional. A record retains a distinct
// static type for each field, even when a query returns no samples.
pub(super) fn field_type(key: &str, input: &Type) -> Result<Type, String> {
    if let Type::Record(fields) = input {
        let mut types = BTreeMap::new();
        for (name, field) in fields {
            let Type::List(item, _) = field else {
                return Err(format!("expected a list for {key}.{name}"));
            };
            types.insert(name.clone(), Type::list(Kind::infer(item)?.ty()));
        }
        return Ok(Type::Record(types));
    }
    let scalar = Type::list(Type::list(NUM));
    if !scalar.accepts(input) {
        return Err(format!(
            "{key} requires scalar columns or a record of typed fields"
        ));
    }
    Ok(scalar)
}

pub(super) fn checked_result(args: &BTreeMap<String, Type>, result: Type) -> Result<Type, String> {
    let Type::Record(mut output) = result else {
        unreachable!()
    };
    if let Some(Type::Record(spline)) = args.get("spline") {
        let ty = field_type("point_fields", &spline["point_fields"])?;
        if field_type("sample_fields", &spline["sample_fields"])? != ty {
            return Err("spline control and sample fields must agree".into());
        }
        output.insert("point_fields".into(), ty);
    }
    for key in ["point_fields", "curve_fields"] {
        if let Some(input) = args.get(key) {
            output.insert(key.into(), field_type(key, input)?);
        }
    }
    if output.contains_key("sample_fields") {
        output.insert("sample_fields".into(), output["point_fields"].clone());
    }
    Ok(Type::Record(output))
}

// The host checks bytes per reservation, so include all live rows while
// charging only the additional work since the last reservation.
fn field_cost(retained: usize, work: usize) -> NativeCost {
    let bytes = retained.saturating_mul(size_of::<Value>());
    NativeCost {
        work,
        bytes,
        output_bytes: bytes,
    }
}

// Pack typed values into scalar lanes once for all curve evaluators.
// Keep references to exact source values for knots copied without mixing.
pub(super) struct Columns<'a> {
    record: bool,
    items: Vec<(Option<&'a str>, Kind, &'a Values)>,
    lanes: usize,
}

impl<'a> Columns<'a> {
    pub(super) fn new(value: Option<&'a Value>, count: usize) -> Result<Self, String> {
        let record = matches!(value, Some(Value::Record(_)));
        let mut result = Self {
            record,
            items: Vec::new(),
            lanes: 0,
        };
        let mut add = |name, field: &'a Value| -> Result<(), String> {
            let rows = field.list()?;
            if rows.len() != count {
                return Err(format!("expected {count} values per field column"));
            }
            let kind = Kind::read(field)?;
            if !record && kind != Kind::Scalar {
                return Err("positional fields must be scalar".into());
            }
            result.lanes += kind.width();
            result.items.push((name, kind, rows));
            Ok(())
        };
        match value {
            Some(Value::Record(items)) => {
                for (key, field) in items {
                    add(Some(key.as_str()), field)?;
                }
            }
            Some(columns) => {
                for field in columns.list()? {
                    add(None, field)?;
                }
            }
            None => {}
        }
        Ok(result)
    }

    pub(super) fn width(&self) -> usize {
        self.lanes + if self.record { self.items.len() } else { 0 }
    }

    pub(super) fn check_layout(&self, other: &Self) -> Result<(), String> {
        if self.record != other.record
            || !self
                .items
                .iter()
                .map(|&(k, t, _)| (k, t))
                .eq(other.items.iter().map(|&(k, t, _)| (k, t)))
        {
            return Err("expected matching field names, counts and types".into());
        }
        Ok(())
    }

    pub(super) fn channels(
        &self,
        mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Vec<Vec<f64>>, String> {
        let count = self.items.first().map_or(0, |(_, _, r)| r.len());
        let values = self.lanes.saturating_mul(count.max(1));
        reserve(NativeCost {
            work: values,
            bytes: values
                .saturating_mul(size_of::<f64>())
                .saturating_add(self.lanes.saturating_mul(size_of::<Field>())),
            output_bytes: 0,
        })?;
        let mut cols = Vec::with_capacity(self.lanes);
        for &(_, kind, rows) in &self.items {
            let start = cols.len();
            cols.resize_with(start + kind.width(), || Vec::with_capacity(count));
            for row in rows {
                for (dst, x) in cols[start..].iter_mut().zip(kind.channels(row)?) {
                    dst.push(x);
                }
            }
        }
        Ok(cols)
    }

    fn fields(
        &self,
        reserve: impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Vec<Field>, String> {
        Ok(self
            .channels(reserve)?
            .into_iter()
            .map(|source| Field {
                source,
                output: Vec::new(),
            })
            .collect())
    }

    pub(super) fn map(
        &self,
        mut encode: impl FnMut(usize, Kind, &Values) -> Result<Vec<Value>, String>,
    ) -> Result<Value, String> {
        let mut named = OrdMap::new();
        let mut list = Vec::new();
        for (i, &(key, kind, src)) in self.items.iter().enumerate() {
            let col = Value::List(crate::List::typed(kind.ty(), encode(i, kind, src)?));
            if let Some(name) = key {
                named.insert(name.into(), col);
            } else {
                list.push(col);
            }
        }
        Ok(if self.record {
            Value::Record(named)
        } else {
            Value::List(list.into())
        })
    }

    pub(super) fn select(
        &self,
        old: Option<&Self>,
        mask: &[bool],
        mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        if let Some(other) = old {
            self.check_layout(other)?;
        }
        let rows = self.items.len().saturating_mul(mask.len());
        reserve(field_cost(rows, rows))?;
        self.map(|col, _, src| {
            let Some(old) = old else {
                return Ok(src.iter().rev().cloned().collect());
            };
            let previous = old.items[col].2;
            Ok(mask
                .iter()
                .enumerate()
                .map(|(i, &selected)| {
                    if selected {
                        src[i].clone()
                    } else {
                        previous[i].clone()
                    }
                })
                .collect())
        })
    }

    pub(super) fn output(
        &self,
        fields: &[impl AsRef<[f64]>],
        original: impl Fn(usize) -> Option<usize>,
    ) -> Result<Value, String> {
        let mut start = 0;
        self.map(|_, kind, source| {
            let columns = &fields[start..start + kind.width()];
            start += kind.width();
            (0..columns[0].as_ref().len())
                .map(|i| {
                    if let Some(index) = original(i) {
                        return Ok(source[index].clone());
                    }
                    let mut row = [0.; 4];
                    for (x, col) in row.iter_mut().zip(columns) {
                        *x = col.as_ref()[i];
                    }
                    kind.value(row)
                })
                .collect()
        })
    }

    pub(super) fn has_color(&self) -> bool {
        self.items.iter().any(|&(_, kind, _)| kind == Kind::Color)
    }

    pub(super) fn quantize_booleans(&self, columns: &mut [Vec<f64>]) {
        let mut start = 0;
        for &(_, kind, _) in &self.items {
            if kind == Kind::Bool {
                for x in &mut columns[start] {
                    *x = f64::from(*x >= 0.5);
                }
            }
            start += kind.width();
        }
    }
}

impl AsRef<[f64]> for Field {
    fn as_ref(&self) -> &[f64] {
        &self.output
    }
}

pub(super) type Span = (usize, usize, f64);

pub(super) fn endpoint((l, r, f): Span) -> Option<usize> {
    if l == r || f == 0. {
        Some(l)
    } else if f == 1. {
        Some(r)
    } else {
        None
    }
}

pub(super) fn at_distance(arc: &[f64], distance: f64) -> Span {
    let last = arc.len() - 1;
    if distance >= arc[last] {
        return (last, last, 0.);
    }
    let i = curves::segment(arc, distance);
    (i, i + 1, (distance - arc[i]) / (arc[i + 1] - arc[i]))
}

// Equal-count groups use control indices. In a mixed group all contributions
// use the same normalized arc length, including the closest guide itself.
pub(super) fn sample_indices(lengths: &[f64], j: usize, count: usize) -> Span {
    if lengths.is_empty() {
        return (j, j, 0.);
    }
    let end = lengths[lengths.len() - 1];
    at_distance(lengths, end * (j as f64 / (count - 1).max(1) as f64))
}

pub(super) fn scalar(v: &Value) -> Result<f64, String> {
    super::super::to_f64(v.number()?.value)
}

// Retain the caller's query order, with one binary search for a global curve
// and one for its segment. Zero-length spans are skipped at interior boundaries.
fn queries(a: Args<'_>, paths: &[Guide]) -> Result<Vec<(usize, Span)>, String> {
    let (values, relative) = match (a.opt_list("factors")?, a.opt_list("distances")?) {
        (Some(f), None) => (f, true),
        (None, Some(d)) => (d, false),
        _ => return Err("choose either factors or distances".into()),
    };
    if values.len() > MAX_POINTS {
        return Err("curve queries exceed point budget".into());
    }
    let ids = column(a, "curve_indices", values.len())?;
    let mut combined = vec![0.];
    for path in paths {
        combined.push(combined[combined.len() - 1] + path.lengths[path.lengths.len() - 1]);
    }
    let mut result = Vec::with_capacity(values.len());
    for (i, v) in values.iter().enumerate() {
        let param = scalar(v)?;
        let distance = |end: f64| {
            if relative {
                param.clamp(0., 1.) * end
            } else {
                param.clamp(0., end)
            }
        };
        let (id, d) = if let Some(ids) = ids {
            let requested = integer(&ids[i])?;
            let id = if paths.len() == 1 {
                0
            } else {
                usize::try_from(requested).unwrap_or(usize::MAX)
            };
            (
                id,
                paths
                    .get(id)
                    .map_or(0., |p| distance(p.lengths[p.lengths.len() - 1])),
            )
        } else if paths.is_empty() {
            (0, 0.)
        } else {
            let d = distance(combined[paths.len()]);
            let id = curves::segment(&combined, d);
            (id, d - combined[id])
        };
        result.push((
            id,
            paths
                .get(id)
                .map_or((0, 0, 0.), |p| at_distance(&p.lengths, d)),
        ));
    }
    Ok(result)
}

pub(super) fn count_from_length(end: f64, step: f64, keep: bool) -> Result<usize, String> {
    if step <= 0. {
        return Err("expected positive curve sampling length".into());
    }
    Ok(((end / step).floor() as usize)
        .saturating_add(1)
        .max(1 + usize::from(keep)))
}

pub(super) fn divide(
    n: usize,
    closed: bool,
    mut remaining: usize,
    cuts: impl Fn(usize) -> Result<usize, String>,
    mut emit: impl FnMut(Span),
) -> Result<(), String> {
    for i in 0..n {
        let count = cuts(i)?;
        let steps = if n > 1 && (closed || i + 1 < n) {
            count.saturating_add(1)
        } else {
            1
        };
        remaining = remaining
            .checked_sub(steps)
            .ok_or("subdivision exceeds point budget")?;
        emit((i, i, 0.));
        for j in 1..steps {
            emit((i, i + 1, j as f64 / steps as f64));
        }
    }
    Ok(())
}

// A trimmed curve is open. Crossing the seam retains the seam point once.
// A complete turn splits a loop at its first point.
pub(super) fn trim(
    arc: &[f64],
    closed: bool,
    start: f64,
    end: f64,
    offsets: Option<&[usize]>,
    mut emit: impl FnMut(Span),
) {
    let total = arc[arc.len() - 1];
    let endpoint = |d| {
        if d == 0. {
            (0, 0, 0.)
        } else if let Some(boundary) = offsets {
            let (index, _, t) = at_distance(arc, d);
            let i = boundary.partition_point(|&x| x <= index) - 1;
            if i + 1 == boundary.len() {
                return (i, i, 0.);
            }
            let f = ((index - boundary[i]) as f64 + t) / (boundary[i + 1] - boundary[i]) as f64;
            (i, i + 1, f)
        } else {
            at_distance(arc, d)
        }
    };
    let from = endpoint(start);
    emit(from);
    if start == end || (start > end && (!closed || start == total && end == 0.)) {
        return;
    }
    // Keep interior controls by index so equal positions with distinct
    // attributes survive, even when the first edge has zero length.
    let to = endpoint(end);
    let last = offsets.map_or(arc.len(), <[usize]>::len) - 1;
    let stop = to.0 + usize::from(to.2 > 0.) + if start > end { last } else { 0 };
    for i in from.0 + 1..stop {
        let j = i % last;
        emit((j, j, 0.));
    }
    emit(to);
}

fn curve_points(
    op: Op,
    a: Args<'_>,
    input: &Values,
    starts: &[usize],
    total: usize,
    captured: bool,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let modes = ["count", "counts", "length", "lengths"]
        .iter()
        .filter(|name| a.get(name).is_some())
        .count();
    if modes > 1 {
        return Err("choose one of count, counts, length or lengths".into());
    }
    let count = a.opt_usize_in("count", 1, MAX_POINTS)?;
    let counts = column(a, "counts", input.len())?;
    let lengths = column(a, "lengths", input.len())?;
    let cyclic = column(a, "cyclic", input.len())?;
    let length = a.get("length").map(scalar).transpose()?;
    let keep = a.bool_or("keep_last_segment", op == Op::ResampleCurves)?;
    let cuts = a.opt_usize_in("cuts", 0, MAX_POINTS - 1)?;
    let edge_cuts = column(a, "edge_cuts", total)?;
    if cuts.is_some() && edge_cuts.is_some() {
        return Err("choose either cuts or edge_cuts".into());
    }
    let relative = [
        column(a, "starts", input.len())?,
        column(a, "ends", input.len())?,
    ];
    let absolute = [
        column(a, "start_distances", input.len())?,
        column(a, "end_distances", input.len())?,
    ];
    let by_length = absolute.iter().any(Option::is_some);
    if by_length && relative.iter().any(Option::is_some) {
        return Err("cannot mix trim factors and distances".into());
    }
    let selection = topology::mask(a, input.len())?;
    let point_columns = Columns::new(a.get("point_fields"), total)?;
    let mut point_fields = point_columns.fields(&mut reserve)?;
    let as_points = matches!(op, Op::CurveToPoints | Op::SampleCurves);
    // Each curve has a constant value. Gather it directly instead of
    // allocating per-channel interpolation buffers for every sample.
    let curve_columns = Columns::new(a.get("curve_fields"), input.len())?;
    let curve_width = curve_columns.width();
    reserve(field_cost(
        curve_width.saturating_mul(input.len() + 1),
        curve_width,
    ))?;
    let attribute = |name: &str, default| -> Result<Field, String> {
        let source = match column(a, name, total)? {
            Some(values) => values.iter().map(scalar).collect::<Result<_, _>>()?,
            None => vec![default; total],
        };
        Ok(Field {
            source,
            output: Vec::new(),
        })
    };
    let mut radii = attribute("radii", if captured { 0. } else { 1. })?;
    let mut tilts = attribute("tilts", 0.)?;
    if !captured && radii.source.iter().any(|&r| r < 0.) {
        return Err("curve radii must be nonnegative".into());
    }
    let mut paths = Vec::with_capacity(input.len());
    let mut sizes = Vec::with_capacity(input.len());
    let mut closed_flags = Vec::with_capacity(input.len());
    let mut samples = Vec::new();
    for (id, row) in input.iter().enumerate() {
        let mut path = read_points::<3>(row, Unit::Length)?
            .into_iter()
            .map(DVec3::from_array)
            .collect::<Vec<_>>();
        let repeats = path.len() > 1 && path.first() == path.last();
        let looped = cyclic.map_or(Ok(repeats), |flags| flags[id].boolean())?;
        let closed = looped && path.len() > 1;
        // Implicit loops repeat their first point. Explicit loops may have
        // coincident controls whose point attributes still differ.
        if closed && cyclic.is_some() {
            path.push(path[0]);
        }
        let n = path.len() - usize::from(closed);
        let arc = curves::arc_lengths(&path);
        let end = arc[path.len() - 1];
        let mut frames = if as_points {
            curves::point_frames(&path[..n], closed)?
        } else {
            Vec::new()
        };
        for (i, (t, u)) in frames.iter_mut().enumerate() {
            *u = DQuat::from_axis_angle(*t, tilts.source[starts[id] + i % n].to_radians()) * *u;
        }
        let begin = samples.len();
        let mut emit = |s: Span| samples.push((id, s));
        if !selection[id] || (modes == 0 && matches!(op, Op::CurveToPoints | Op::ResampleCurves)) {
            for i in 0..n {
                emit((i, i, 0.));
            }
        } else {
            match op {
                Op::SampleCurves => {}
                Op::ReverseCurves => {
                    for i in (0..n).rev() {
                        emit((i, i, 0.));
                    }
                }
                Op::TrimCurves => {
                    let [from, to] = if by_length { absolute } else { relative };
                    let param = |v: &Values| -> Result<f64, String> {
                        let t = scalar(&v[id])?;
                        Ok(if by_length {
                            t.clamp(0., end)
                        } else {
                            t.clamp(0., 1.) * end
                        })
                    };
                    trim(
                        &arc,
                        closed,
                        from.map_or(Ok(0.), param)?,
                        to.map_or(Ok(end), param)?,
                        None,
                        emit,
                    );
                }
                Op::DivideCurves => divide(
                    n,
                    closed,
                    MAX_POINTS - begin,
                    |i| match edge_cuts {
                        Some(values) => values[starts[id] + i].number()?.usize(),
                        None => Ok(cuts.unwrap_or(1)),
                    },
                    emit,
                )?,
                Op::CurveToPoints | Op::ResampleCurves => {
                    let size = if let Some(values) = counts {
                        values[id].number()?.usize()?
                    } else if let Some(n) = count {
                        n
                    } else {
                        let step = lengths
                            .map(|v| scalar(&v[id]))
                            .transpose()?
                            .or(length)
                            .ok_or("missing sample length")?;
                        count_from_length(end, step, keep)?
                    };
                    if size == 0 || size > MAX_POINTS - begin {
                        return Err(
                            "invalid curve sample count or aggregate point budget exceeded".into(),
                        );
                    }
                    for i in 0..size {
                        emit(sample_indices(
                            if size == 1 { &[] } else { &arc },
                            i,
                            size + usize::from(closed),
                        ));
                    }
                }
                _ => unreachable!(),
            }
        }
        if samples.len() > MAX_POINTS {
            return Err("curve output exceeds point budget".into());
        }
        closed_flags.push(looped && !(selection[id] && op == Op::TrimCurves));
        sizes.push((n, samples.len() - begin));
        paths.push(Guide {
            points: path,
            lengths: arc,
            frames,
        });
    }
    if op == Op::SampleCurves {
        samples = queries(a, &paths)?;
    }
    let order = instances::order(a)?;
    let columns = point_columns.width() + if as_points { curve_width } else { 0 };
    // Four vectors, a four-column pose and scalar outputs for point queries.
    // Curve edits only retain position, radius, tilt and explicit point fields.
    let width = if as_points {
        4 * 4 + 17 + 5 + usize::from(op == Op::SampleCurves)
    } else {
        6
    } + columns;
    let retained =
        (12 + columns + input.len() * 2).saturating_add(samples.len().saturating_mul(width));
    reserve(field_cost(
        retained,
        samples
            .len()
            .saturating_mul(width + 2 * total.max(1).ilog2() as usize),
    ))?;
    let mut points = Vec::with_capacity(samples.len());
    let mut tangents = Vec::new();
    let mut normals = Vec::new();
    let mut matrices = Vec::new();
    let mut rotations = Vec::new();
    let mut ids = Vec::new();
    let mut distances = Vec::new();
    let mut factors = Vec::new();
    let mut valid = Vec::new();
    for &(id, (l, r, f)) in &samples {
        let path = paths.get(id);
        let source = |i: usize| starts[id] + i % sizes[id].0;
        let p = path.map_or(DVec3::ZERO, |path| path.points[l].lerp(path.points[r], f));
        points.push(p.to_array());
        for field in point_fields.iter_mut().chain([&mut radii, &mut tilts]) {
            field.output.push(if path.is_some() {
                field.sample(source(l), source(r), f)
            } else {
                0.
            });
        }
        if !as_points {
            continue;
        }
        let (t, u, distance, end) = path.map_or((DVec3::ZERO, DVec3::ZERO, 0., 0.), |path| {
            let (a, b) = (path.frames[l], path.frames[r]);
            let arc = &path.lengths;
            (
                a.0.lerp(b.0, f).normalize_or_zero(),
                a.1.lerp(b.1, f).normalize_or_zero(),
                arc[l] + f * (arc[r] - arc[l]),
                arc[arc.len() - 1],
            )
        });
        // Preserve the sampled normal, but orthonormalize the instance frame.
        let model = if let Some(y) = t.cross(u).try_normalize() {
            DMat4::from_cols(
                y.cross(t).extend(0.),
                y.extend(0.),
                t.extend(0.),
                p.extend(1.),
            )
        } else {
            DMat4::from_translation(p)
        };
        matrices.push(model);
        rotations.push(instances::to_angles(
            order,
            model.to_scale_rotation_translation().1,
        ));
        tangents.push(t.to_array());
        normals.push(u.to_array());
        if op == Op::SampleCurves {
            valid.push(path.is_some());
        }
        ids.push(if path.is_some() { id } else { 0 });
        distances.push(distance);
        factors.push(if end > 0. { distance / end } else { 0. });
    }
    let mut output = vec![
        ("radii", numbers(radii.output, Unit::Length)?),
        ("tilts", numbers(tilts.output, Unit::Angle)?),
        (
            "point_fields",
            point_columns.output(&point_fields, |i| {
                let (id, span) = samples[i];
                let &(n, _) = sizes.get(id)?;
                Some(starts[id] + endpoint(span)? % n)
            })?,
        ),
    ];
    if as_points {
        if op == Op::SampleCurves {
            output.push(("valid", topology::flags(valid)));
        }
        output.extend([
            ("points", vector_list(&points, Unit::Length)?),
            ("tangents", vector_list(&tangents, Unit::Number)?),
            ("normals", vector_list(&normals, Unit::Number)?),
            ("rotations", vector_list(&rotations, Unit::Angle)?),
            (
                "matrices",
                super::super::mesh_shader::models_value(&matrices)?,
            ),
            ("factors", numbers(factors, Unit::Number)?),
            ("distances", numbers(distances, Unit::Length)?),
            ("curve_indices", indices(ids)),
            (
                "curve_fields",
                curve_columns.map(|_, kind, source| {
                    let zero = kind.zero();
                    let rows = samples
                        .iter()
                        .map(|&(id, _)| source.get(id).unwrap_or(&zero).clone())
                        .collect();
                    Ok(rows)
                })?,
            ),
        ]);
    } else {
        let mut offset = 0;
        let mut rows = Vec::with_capacity(input.len());
        for (_, len) in sizes {
            rows.push(vector_list(&points[offset..offset + len], Unit::Length)?);
            offset += len;
        }
        output.extend([
            ("curves", Value::List(rows.into())),
            ("cyclic", topology::flags(closed_flags)),
            (
                "curve_fields",
                a.get("curve_fields")
                    .cloned()
                    .unwrap_or_else(|| Value::List(Vec::new().into())),
            ),
        ]);
    }
    Ok(Value::record(output))
}

fn integer(v: &Value) -> Result<i128, String> {
    crate::math::integer_i64(v.number()?.value)
        .map(i128::from)
        .ok_or_else(|| "expected a signed integer index or offset".into())
}

// Omitting the index queries every element. An explicit scalar can be
// shared by a column of requested offsets or ranks.
pub(super) fn query_count(a: Args<'_>, default: usize) -> Result<usize, String> {
    let n = match a.opt("indices") {
        None => default,
        Some(Value::List(v)) => v.len(),
        Some(_) => sockets::count(a, &["sort_indices", "offsets"], &[])?,
    };
    if n > MAX_POINTS && (n != default || n > 3 * MAX_POINTS) {
        return Err("topology queries exceed the element budget".into());
    }
    Ok(n)
}

pub(super) fn query_field(
    a: Args<'_>,
    key: &str,
    n: usize,
    default: impl Fn(usize) -> i128,
) -> Result<impl Fn(usize) -> i128, String> {
    let values = a.opt(key);
    if let Some(Value::List(v)) = values
        && v.len() != n
    {
        return Err(format!("expected {n} values for {key}"));
    }
    let read = strands::profile_field(a, (n, n), key, 0, integer)?;
    Ok(move |i| {
        if values.is_some() {
            read(i, i)
        } else {
            default(i)
        }
    })
}

pub(super) fn curve_topology(
    op: Op,
    a: Args<'_>,
    data: Args<'_>,
    total: usize,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let lines = data.list("curves")?;
    let ranked = op == Op::PointsOfCurve;
    let n = query_count(a, if ranked { lines.len() } else { total })?;
    let mut cost = point_cost(if op == Op::CurveTopology {
        total * 4 + 2 * lines.len()
    } else {
        2 * n
    });
    cost.work = 3 * total + 2 * n;
    cost.bytes = total * size_of::<usize>()
        + lines.len() * size_of::<[usize; 4]>()
        + 2 * n * size_of::<i128>();
    if ranked && matches!(a.opt("weights"), Some(Value::List(_))) {
        cost.work += total * total.max(1).ilog2() as usize;
        cost.bytes += total * size_of::<Fraction>();
    }
    reserve(cost)?;
    let counts = curves::control_counts(lines)?;
    if ranked {
        let mut start = 0;
        let buckets = counts
            .into_iter()
            .map(|count| {
                let range = start..start + count;
                start += count;
                range.collect()
            })
            .collect();
        return mesh_query::ranked(a, n, total, buckets);
    }
    let mut starts = Vec::with_capacity(counts.len());
    let mut parent = Vec::with_capacity(total);
    for (id, &count) in counts.iter().enumerate() {
        starts.push(parent.len());
        parent.resize(parent.len() + count, id);
    }
    let query = query_field(a, "indices", n, |i| i as i128)?;
    let mut result = Vec::new();
    let cyclic = topology::bool_field(data, "cyclic", counts.len(), false)?;
    if op == Op::OffsetPoint {
        let shifts = query_field(a, "offsets", n, |_| 0)?;
        let mut valid = Vec::with_capacity(n);
        for i in 0..n {
            let id = query(i);
            let offset = shifts(i);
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
            let wrap = cyclic[curve];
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
            let point = usize::try_from(query(i)).unwrap_or(usize::MAX);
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
        let wrap = cyclic[id];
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

fn guide_map(a: Args<'_>, roots: &[[f64; 3]]) -> Result<Vec<usize>, String> {
    let n = roots.len();
    if let Some(indices) = column(a, "guide_indices", n)? {
        if ["groups", "guide_selection", "guide_distance"]
            .iter()
            .any(|k| a.opt(k).is_some())
        {
            return Err("guide_indices replaces guide_selection, guide_distance and groups".into());
        }
        return indices
            .iter()
            .map(|v| {
                let i = v.number()?.usize()?;
                if i >= n {
                    return Err("guide index out of range".into());
                }
                Ok(i)
            })
            .collect();
    }
    let ids = groups(a, "groups", n)?;
    let eligible = column(a, "guide_selection", n)?;
    let distance = a.nonnegative_f64_unit("guide_distance", Unit::Length, 0.)?;
    if distance == 0. && eligible.is_none() {
        return Ok((0..n).collect());
    }
    let mut trees = BTreeMap::new();
    let mut selected = vec![false; n];
    for (i, &root) in roots.iter().enumerate() {
        let tree = trees.entry(ids[i]).or_insert_with(RTree::new);
        if let Some(mask) = eligible
            && !mask[i].boolean()?
        {
            continue;
        }
        if distance > 0.
            && tree
                .nearest_neighbor_iter_with_distance_2(root)
                .next()
                .is_some_and(|(_, d2)| d2 < distance * distance)
        {
            continue;
        }
        tree.insert(GeomWithData::new(root, i));
        selected[i] = true;
    }
    roots
        .iter()
        .enumerate()
        .map(|(i, root)| {
            if selected[i] {
                return Ok(i);
            }
            trees[&ids[i]]
                .nearest_neighbor(*root)
                .map(|v| v.data)
                .ok_or_else(|| "each group needs at least one eligible guide".into())
        })
        .collect()
}

struct Guide {
    points: Vec<DVec3>,
    lengths: Vec<f64>,
    frames: Vec<(DVec3, DVec3)>,
}

impl Guide {
    fn sample(&self, t: f64) -> (DVec3, DVec3, DVec3) {
        let (j, k, u) = at_distance(&self.lengths, self.lengths[self.points.len() - 1] * t);
        let (a, b) = self.frames[j];
        let (c, e) = self.frames[k];
        let tangent = a.lerp(c, u).normalize_or_zero();
        let normal = b.lerp(e, u);
        let normal = (normal - tangent * normal.dot(tangent)).normalize_or_zero();
        (self.points[j].lerp(self.points[k], u), tangent, normal)
    }
}

fn clump(op: Op, a: Args<'_>, input: &Values) -> Result<Value, String> {
    let roots = input
        .iter()
        .map(|curve| read_vector::<3>(&curve.list()?[0], Unit::Length))
        .collect::<Result<Vec<_>, _>>()?;
    let map = guide_map(a, &roots)?;
    let mut used = vec![false; roots.len()];
    for &index in &map {
        used[index] = true;
    }
    if op == Op::GuideMap {
        let guides = input
            .iter()
            .zip(&used)
            .filter(|(_, active)| **active)
            .map(|(v, _)| v.clone())
            .collect();
        return Ok(Value::record([
            ("indices", indices(map)),
            ("selection", topology::flags(used)),
            ("guides", Value::List(guides)),
        ]));
    }
    let factor = a.f64_in("factor", 0., 1., 1.)?;
    let shape = strands::shape_fn(a.f64_in("shape", -1., 1., 0.5)?);
    let length = |name| a.nonnegative_f64_unit(name, Unit::Length, 0.);
    let threshold = length("distance_threshold")?;
    let falloff = length("distance_falloff")?;
    let spread = length("tip_spread")?;
    let offset = a.f64_unit_or("clump_offset", Unit::Length, 0.)?;
    let preserve = a.bool_or("preserve_length", false)?;
    let mut random = scatter::random_stream(a)?;
    let mut noise = || 2. * random() - 1.;
    let mut paths = Vec::with_capacity(input.len());
    for (row, is_guide) in input.iter().zip(used) {
        let points = read_points::<3>(row, Unit::Length)?
            .into_iter()
            .map(DVec3::from_array)
            .collect::<Vec<_>>();
        let lengths = curves::arc_lengths(&points);
        let frames = if !is_guide {
            Vec::new()
        } else if points.len() == 1 {
            vec![(DVec3::Z, DVec3::X)]
        } else {
            let directions = points
                .windows(2)
                .map(|p| (p[1] - p[0]).normalize_or_zero())
                .collect::<Vec<_>>();
            // Start in the horizontal plane, so interpolated frame normals keep the same roll as the guide.
            let initial = curves::horizontal(directions[0]);
            curves::transport_frames(&directions, &lengths, false, Some(initial), None)?
        };
        paths.push(Guide {
            points,
            lengths,
            frames,
        });
    }
    let offsets = (0..paths.len())
        .map(|_| [noise() * offset, noise() * offset])
        .collect::<Vec<_>>();
    let mut output = Vec::with_capacity(input.len());
    for (path, index) in paths.iter().zip(map) {
        let guide = &paths[index];
        let delta = path.points[0] - guide.points[0];
        let distance = delta.length();
        let weight = if falloff > 0. {
            let t = (1. - (distance - threshold) / falloff).clamp(0., 1.);
            t * t * (3. - 2. * t)
        } else if threshold > 0. && distance > threshold {
            0.
        } else {
            1.
        };
        // Transport the root separation in the guide's normal plane, dropping the longitudinal part.
        let (t0, n0) = guide.frames[0];
        let x = delta.dot(n0);
        let y = delta.dot(t0.cross(n0));
        let (_, tip, side) = guide.sample(1.);
        let [dx, dy] = offsets[index];
        let jitter = side * (dx + noise() * spread)
            + tip.cross(side) * (dy + noise() * spread)
            + tip * (noise() * spread);
        let mut row = Vec::with_capacity(path.points.len());
        let total = *path.lengths.last().unwrap();
        let mut last = path.points[0];
        let mut position = last;
        for (i, &p) in path.points.iter().enumerate() {
            let u = if total > 0. {
                path.lengths[i] / total
            } else {
                0.
            };
            let influence = shape(u as f32);
            let (target, t, n) = guide.sample(u);
            let separation = n * x + t.cross(n) * y;
            let goal = p.lerp(
                target + separation.lerp(jitter, influence),
                factor * weight * influence,
            );
            // Restore each segment along its deformed direction, accumulating from the root.
            position = if !preserve {
                goal
            } else if i == 0 {
                p
            } else {
                position
                    + (goal - last)
                        .try_normalize()
                        .map_or(p - path.points[i - 1], |direction| {
                            direction * (path.lengths[i] - path.lengths[i - 1])
                        })
            };
            last = goal;
            row.push(position.to_array());
        }
        output.push(vector_list(&row, Unit::Length)?);
    }
    Ok(Value::List(output.into()))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    captured: bool,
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
    if matches!(op, Op::GuideMap | Op::Clump) {
        cost.bytes = input.len() * (size_of::<Guide>() + 192)
            + total * (3 * size_of::<DVec3>() + size_of::<f64>());
        reserve(cost)?;
        return clump(op, a, input);
    }
    reserve(cost)?;
    if matches!(
        op,
        Op::CurveToPoints
            | Op::SampleCurves
            | Op::TrimCurves
            | Op::DivideCurves
            | Op::ResampleCurves
            | Op::ReverseCurves
    ) {
        return curve_points(op, a, input, &starts, total, captured, reserve);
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
        let curve_columns = Columns::new(a.get("curve_fields"), input.len())?;
        let mut curve_fields = curve_columns.fields(&mut reserve)?;
        let point_columns = Columns::new(a.get("point_fields"), total)?;
        let mut point_fields = point_columns.fields(&mut reserve)?;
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
        let point_width = point_columns.width();
        let curve_width = curve_columns.width();
        let mut retained = point_width + curve_width;
        if roots.is_empty() || input.is_empty() {
            reserve(field_cost(retained, 0))?;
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
            if cutoff.is_some_and(|d| d == neighbors[0].1) {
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
            let scalars = m.saturating_mul(point_width).saturating_add(curve_width);
            retained = retained
                .saturating_add(4 * m + 1 + 2 * usize::from(op == Op::GuideBlend))
                .saturating_add(scalars);
            let work = scalars
                .saturating_add(m)
                .saturating_mul(neighbors.len().max(1))
                .saturating_add(visited);
            reserve(field_cost(retained, work))?;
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
                        field.output[start + j] +=
                            field.sample(starts[id] + lo, starts[id] + hi, t) * weight;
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
                (
                    "curve_fields",
                    curve_columns.output(&curve_fields, |_| None)?,
                ),
                (
                    "point_fields",
                    point_columns.output(&point_fields, |_| None)?,
                ),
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
