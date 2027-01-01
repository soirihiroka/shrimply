//! Piecewise splines retain editable controls alongside a sampled polyline.
use super::{guides::Columns, *};

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let points = points_type(3, Unit::Length);
    let radii = Type::list(LEN);
    let tilts = Type::list(Type::angle());
    let mut controls = [
        ("controls", points.clone()),
        ("left", points.clone()),
        ("right", points.clone()),
        ("left_types", Type::list(Type::String)),
        ("right_types", Type::list(Type::String)),
        ("radii", radii.clone()),
        ("order", NUM),
        ("knot_mode", Type::String),
        ("knots", Type::list(NUM)),
        ("weights", Type::list(NUM)),
        ("tilts", tilts.clone()),
        ("kind", Type::String),
        ("cyclic", Type::Bool),
        ("resolution", NUM),
        ("point_fields", Type::list(Type::list(NUM))),
    ];
    let spline = Type::record(controls.clone().into_iter().chain([
        ("points", points),
        ("sample_radii", radii),
        ("sample_tilts", tilts),
        ("sample_fields", Type::list(Type::list(NUM))),
    ]));
    // The return schema keeps the positional default for read<Spline3D>.
    // Call checking specializes both field sets from the supplied columns.
    for (name, ty) in &mut controls {
        if *name == "point_fields" {
            *ty = Type::Unknown;
        }
    }
    let mut params = Vec::new();
    if op == Op::BezierSegment {
        params.push(("mode", Type::string_choices(["position", "offset"]), false));
        params.extend(
            ["start", "start_handle", "end_handle", "end"].map(|k| (k, Type::vec(LEN, 3), false)),
        );
        params.extend(
            controls
                .into_iter()
                .filter(|(k, _)| matches!(*k, "resolution" | "radii" | "tilts" | "point_fields"))
                .map(|(k, ty)| (k, ty, false)),
        );
        return (params, spline);
    }
    if op != Op::Spline {
        let Type::Record(mut input) = spline.clone() else {
            unreachable!()
        };
        for key in ["point_fields", "sample_fields"] {
            input.insert(key.into(), Type::Unknown);
        }
        params.push(("spline", Type::Record(input), true));
        if matches!(
            op,
            Op::ReverseSpline | Op::DivideSpline | Op::TrimSpline | Op::ResampleSpline
        ) {
            params.push(("selection", Type::Bool, false));
            match op {
                Op::DivideSpline => {
                    params.extend([("cuts", NUM, false), ("edge_cuts", Type::list(NUM), false)])
                }
                Op::TrimSpline => params.extend([
                    ("start", NUM, false),
                    ("end", NUM, false),
                    ("start_distance", LEN, false),
                    ("end_distance", LEN, false),
                ]),
                Op::ResampleSpline => params.extend([
                    ("count", NUM, false),
                    ("length", LEN, false),
                    ("keep_last_segment", Type::Bool, false),
                ]),
                _ => {}
            }
            return (params, spline);
        }
        if op == Op::HandleSelection {
            params.extend([("kind", Type::String, true), ("side", Type::String, false)]);
            return (params, Type::list(Type::Bool));
        }
        params.push(("selection", Type::list(Type::Bool), false));
    }
    params.extend(controls.map(|(key, ty)| (key, ty, key == "controls" && op == Op::Spline)));
    (params, spline)
}

#[derive(Clone, Copy)]
struct Control<'a> {
    p: DVec3,
    h: [DVec3; 2],
    types: [&'a str; 2],
}

fn automatic(prev: DVec3, c: DVec3, next: DVec3) -> [DVec3; 2] {
    let edges = [c - prev, next - c];
    let widths = edges.map(|e| if e == DVec3::ZERO { 1. } else { e.length() });
    let Some(axis) = (edges[0] / widths[0] + edges[1] / widths[1]).try_normalize() else {
        return [c.lerp(prev, 1. / 3.), c.lerp(next, 1. / 3.)];
    };
    [
        c - axis * (widths[0].min(5. * widths[1]) / 2.5614),
        c + axis * (widths[1].min(5. * widths[0]) / 2.5614),
    ]
}

fn update_handles(
    controls: &mut [Control<'_>],
    cyclic: bool,
    aligned_pair: impl Fn(usize) -> Option<usize>,
) {
    let n = controls.len();
    if n < 2 {
        return;
    }
    for i in 0..n {
        let c = controls[i].p;
        let prev = if i == 0 && !cyclic {
            2. * c - controls[1].p
        } else {
            controls[(i + n - 1) % n].p
        };
        let next = if i + 1 == n && !cyclic {
            2. * c - controls[n - 2].p
        } else {
            controls[(i + 1) % n].p
        };
        let auto = automatic(prev, c, next);
        let knot = &mut controls[i];
        for side in 0..2 {
            match knot.types[side] {
                "auto" => knot.h[side] = auto[side],
                // Equal neighbors must produce an exactly coincident handle.
                // An ulp of drift would be normalized into a false alignment axis.
                "vector" => knot.h[side] = c + ([prev, next][side] - c) / 3.,
                _ => continue,
            }
        }
        // A single aligned handle follows its opposite, including a free one.
        // Subdivision already supplies both tangents for an aligned pair.
        let align = match knot.types {
            ["aligned", "aligned"] => aligned_pair(i),
            ["aligned", _] => Some(0),
            [_, "aligned"] => Some(1),
            _ => None,
        };
        if let Some(side) = align
            && let Some(axis) = (c - knot.h[1 - side]).try_normalize()
        {
            knot.h[side] = c + axis * c.distance(knot.h[side]);
        }
    }
}

// The first three columns carry radius, tilt and rational weight. All other
// columns are user fields, evaluated with the same basis as radius and tilt.
struct Spline<'a> {
    controls: Vec<Control<'a>>,
    columns: Vec<Vec<f64>>,
    kind: &'a str,
    cyclic: bool,
    resolution: usize,
}

fn vector_span(a: Control<'_>, b: Control<'_>) -> bool {
    a.types[1] == "vector" && b.types[0] == "vector"
}

impl<'a> Spline<'a> {
    fn segments(&self) -> usize {
        self.controls.len() - usize::from(!self.cyclic || self.controls.len() == 1)
    }
    fn steps(&self, i: usize) -> usize {
        match self.kind {
            "catmull_rom" => self.resolution,
            "bezier"
                if !vector_span(
                    self.controls[i],
                    self.controls[(i + 1) % self.controls.len()],
                ) =>
            {
                self.resolution
            }
            _ => 1,
        }
    }

    fn interpolate(&self, (i, j, t): guides::Span, output: &mut [Vec<f64>]) -> Control<'a> {
        let n = self.controls.len();
        let (i, j) = (i % n, j % n);
        let a = self.controls[i];
        let b = self.controls[j];
        if t == 0. {
            for (src, dst) in self.columns.iter().zip(output) {
                dst.push(src[i]);
            }
            return a;
        }
        let mut knot = a;
        if self.kind == "catmull_rom" {
            let (ids, w) = catmull(n, i, j, t, self.cyclic);
            knot.p = ids
                .into_iter()
                .zip(w)
                .map(|(k, f)| self.controls[k].p * f)
                .sum();
            for (src, dst) in self.columns.iter().zip(output) {
                dst.push(ids.into_iter().zip(w).map(|(k, f)| src[k] * f).sum());
            }
        } else {
            for (src, dst) in self.columns.iter().zip(output) {
                dst.push(src[i] + (src[j] - src[i]) * t);
            }
            if self.kind == "bezier" {
                let (p, slope) = cubic_sample(a.p, a.h[1], b.h[0], b.p, t);
                knot.p = p;
                knot.h = [p - slope * t, p + slope * (1. - t)];
            } else {
                knot.p = a.p.lerp(b.p, t);
            }
        }
        knot
    }

    fn polynomial(&self, values: &mut [Vec<f64>], mut emit: impl FnMut(DVec3, Option<usize>)) {
        let segments = self.segments();
        for i in 0..=segments {
            let steps = if i == segments { 1 } else { self.steps(i) };
            for k in 0..steps {
                let point = self
                    .interpolate((i, i + 1, k as f64 / steps as f64), values)
                    .p;
                emit(point, (k == 0).then_some(i % self.controls.len()));
            }
        }
    }

    fn edit(
        &mut self,
        op: Op,
        a: Args<'_>,
        source: Args<'_>,
        fields: &Columns<'_>,
        reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Option<Vec<guides::Span>>, String> {
        let mut spans = Vec::new();
        let n = self.controls.len();
        let subdivide = op == Op::DivideSpline;
        if subdivide {
            let cuts = a.opt_usize_in("cuts", 0, MAX_POINTS - 1)?;
            let edge = a.opt_list("edge_cuts")?;
            if edge.is_some_and(|v| v.len() != n) {
                return Err("expected one edge_cuts value per control".into());
            }
            if cuts.is_some() && edge.is_some() {
                return Err("choose either cuts or edge_cuts".into());
            }
            if cuts == Some(0) || n == 1 {
                return Ok(None);
            }
            guides::divide(
                n,
                self.cyclic,
                MAX_POINTS,
                |i| match edge {
                    Some(v) => v[i].number()?.usize(),
                    None => Ok(cuts.unwrap_or(1)),
                },
                |s| spans.push(s),
            )?;
        } else {
            let size = source.list("points")?.len();
            let to_poly = op == Op::ResampleSpline || self.kind == "nurbs";
            if size == 0 || size > MAX_POINTS {
                return Err("invalid evaluated spline size".into());
            }
            if to_poly {
                if source.list("sample_radii")?.len() != size
                    || source.list("sample_tilts")?.len() != size
                {
                    return Err("sample attributes must match evaluated positions".into());
                }
                reserve(point_cost(size.saturating_mul(4 + self.columns.len())))?;
            }
            let evaluated = read_points::<3>(source.req("points")?, Unit::Length)?
                .into_iter()
                .map(DVec3::from_array)
                .collect::<Vec<_>>();
            let arc = curves::arc_lengths(&evaluated);
            let end = arc[arc.len() - 1];
            if to_poly {
                // Ebi evaluated loops repeat the first control at the seam.
                let len = evaluated.len() - usize::from(self.cyclic && evaluated.len() > 1);
                // Catmull-Rom can overshoot the public Color range. Evaluate
                // the raw channels before the second, arc-length interpolation.
                let columns = if self.kind == "catmull_rom" && fields.has_color() {
                    if self.segments() * self.resolution + 1 != size {
                        return Err("evaluated points disagree with spline spans".into());
                    }
                    let mut cols = vec![Vec::new(); self.columns.len()];
                    self.polynomial(&mut cols, |_, _| {});
                    fields.quantize_booleans(&mut cols[3..]);
                    cols[2].fill(1.);
                    cols
                } else {
                    let mut cols = vec![
                        attributes::scalars(source.req("sample_radii")?)?,
                        attributes::scalars(source.req("sample_tilts")?)?,
                        vec![1.; arc.len()],
                    ];
                    cols.extend(fields.channels(&mut *reserve)?);
                    cols
                };
                self.controls = evaluated
                    .into_iter()
                    .take(len)
                    .map(|p| Control {
                        p,
                        h: [p; 2],
                        types: ["auto"; 2],
                    })
                    .collect();
                self.kind = "poly";
                self.columns = columns;
            }
            if op == Op::ResampleSpline {
                let count = a.opt_usize_in("count", 1, MAX_POINTS)?;
                let step = a.get("length").map(guides::scalar).transpose()?;
                let size = match (count, step) {
                    (Some(_), Some(_)) => return Err("choose count or length".into()),
                    (Some(c), None) => c,
                    (None, Some(d)) => {
                        guides::count_from_length(end, d, a.bool_or("keep_last_segment", true)?)?
                    }
                    _ => self.controls.len(),
                };
                if size > MAX_POINTS {
                    return Err("resampling exceeds point budget".into());
                }
                let distances = if size == 1 || (count.is_none() && step.is_none()) {
                    &[][..]
                } else {
                    &arc
                };
                for i in 0..size {
                    spans.push(guides::sample_indices(
                        distances,
                        i,
                        size + usize::from(self.cyclic),
                    ));
                }
            } else {
                let by_length =
                    a.get("start_distance").is_some() || a.get("end_distance").is_some();
                let (start, finish) = if by_length {
                    if a.get("start").is_some() || a.get("end").is_some() {
                        return Err("cannot mix trim factors and distances".into());
                    }
                    (
                        a.f64_unit_or("start_distance", Unit::Length, 0.)?,
                        a.f64_unit_or("end_distance", Unit::Length, end)?,
                    )
                } else {
                    (
                        a.f64_unit_or("start", Unit::Number, 0.)? * end,
                        a.f64_unit_or("end", Unit::Number, 1.)? * end,
                    )
                };
                let mut offsets = vec![0];
                for i in 0..self.segments() {
                    offsets.push(offsets[i] + self.steps(i));
                }
                if offsets.last() != Some(&(arc.len() - 1)) {
                    return Err("evaluated points disagree with spline spans".into());
                }
                guides::trim(
                    &arc,
                    self.cyclic,
                    start.clamp(0., end),
                    finish.clamp(0., end),
                    Some(&offsets),
                    |s| spans.push(s),
                );
            }
        }
        if spans.len() > MAX_POINTS {
            return Err("edited spline exceeds point limit".into());
        }
        reserve(point_cost(
            spans.len().saturating_mul(4 + self.columns.len()),
        ))?;
        let mut columns = self
            .columns
            .iter()
            .map(|_| Vec::with_capacity(spans.len()))
            .collect::<Vec<_>>();
        let mut controls = spans
            .iter()
            .map(|&s| self.interpolate(s, &mut columns))
            .collect::<Vec<_>>();
        // Cubic overshoot may cross zero. A new radius or rational weight
        // must remain valid for the next operation on this spline.
        for index in [0, 2] {
            for value in &mut columns[index] {
                *value = value.max(0.);
            }
        }
        if self.kind == "bezier" {
            self.split_handles(&spans, &mut controls, subdivide);
        }
        self.cyclic &= op != Op::TrimSpline;
        if subdivide || self.kind != "bezier" {
            update_handles(&mut controls, self.cyclic, |_| None);
        }
        fields.quantize_booleans(&mut columns[3..]);
        self.controls = controls;
        self.columns = columns;
        Ok(Some(spans))
    }

    fn split_handles(&self, spans: &[guides::Span], dst: &mut [Control<'a>], subdivide: bool) {
        let n = self.controls.len();
        let m = dst.len();
        let closed = subdivide && self.cyclic;
        // A loop opened at its seam has two copies of the seam control.
        // The unused outer handles stop at the boundaries of the cut.
        if !subdivide
            && self.cyclic
            && m > 1
            && spans[0].0 % n == spans[m - 1].0 % n
            && spans[m - 1].2 == 0.
        {
            if spans[0].2 == 0. {
                dst[0].h[0] = dst[0].p;
            }
            let end = &mut dst[m - 1];
            end.h[1] = end.p.lerp(end.h[1], spans[0].2);
        }
        let fixed = |mode: &'a str| {
            if matches!(mode, "aligned" | "auto") {
                "aligned"
            } else {
                "free"
            }
        };
        for k in 0..m - usize::from(!closed) {
            let next = (k + 1) % m;
            let (i, _, t) = spans[k];
            let (j, _, u) = spans[next];
            let a = self.controls[i % n];
            let b = self.controls[(i + 1) % n];
            if subdivide && vector_span(a, b) {
                dst[k].types[1] = "vector";
                dst[next].types[0] = "vector";
                continue;
            }
            // A cubic restricted to [t,u] scales its endpoint derivatives by
            // the interval width. The uncut sides keep their original handles.
            let upper = if u == 0. { 1. } else { u };
            let span = upper - t;
            let l = dst[k];
            let r = dst[next];
            dst[k].h[1] = l.p.lerp(l.h[1], span / (1. - t));
            dst[next].h[0] = r.p.lerp(r.h[0], span / upper);
            if subdivide {
                dst[k].types[1] = if t > 0. { "aligned" } else { fixed(a.types[1]) };
                dst[next].types[0] = if u > 0. { "aligned" } else { fixed(b.types[0]) };
            } else if u > 0. {
                dst[k].types[1] = a.types[0];
                dst[next].types = b.types;
                if j == spans[0].0 && spans[0].2 > u {
                    dst[0].h[0] = dst[0].p.lerp(dst[0].h[0], 1. - u / spans[0].2);
                }
            }
        }
    }
}

fn segment(a: Args<'_>) -> Result<ArgMap, String> {
    let offset = match a.str_or("mode", "position")? {
        "position" => false,
        "offset" => true,
        _ => return Err("expected position or offset handle mode".into()),
    };
    let start = curves::position(a, "start", -DVec3::X)?;
    let end = curves::position(a, "end", DVec3::X)?;
    let mut right = curves::position(a, "start_handle", DVec3::new(-0.5, 0.5, 0.))?;
    let mut left = curves::position(a, "end_handle", DVec3::ZERO)?;
    if offset {
        right += start;
        left += end;
    }
    // Reflect the two unused handles so either end can be extended or reversed.
    let pair = |x: DVec3, y: DVec3| vector_list(&[x.to_array(), y.to_array()], Unit::Length);
    let aligned = Value::List(vec![Value::String("aligned".into()); 2].into());
    let mut inputs = a.map.clone();
    inputs.insert("controls".into(), pair(start, end)?);
    inputs.insert("left".into(), pair(2. * start - right, left)?);
    inputs.insert("right".into(), pair(right, 2. * end - left)?);
    inputs.insert("left_types".into(), aligned.clone());
    inputs.insert("right_types".into(), aligned);
    inputs.insert(
        "resolution".into(),
        Value::scalar(curves::count(a, "resolution", 16, 1)? as u64),
    );
    Ok(inputs)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let inputs;
    let (op, a) = if op == Op::BezierSegment {
        inputs = segment(a)?;
        (Op::Spline, Args::new(&inputs))
    } else {
        (op, a)
    };
    let source = if op == Op::Spline {
        a
    } else {
        Args::new(a.fields("spline")?)
    };
    let reverse = op == Op::ReverseSpline;
    let whole = matches!(
        op,
        Op::ReverseSpline | Op::DivideSpline | Op::TrimSpline | Op::ResampleSpline
    );
    if whole && !a.bool_or("selection", true)? {
        return Ok(a.req("spline")?.clone());
    }
    let controls = read_points::<3>(source.req("controls")?, Unit::Length)?;
    let n = controls.len();
    let cyclic = a.bool_or("cyclic", source.bool_or("cyclic", false)?)?;
    let kind = a.str_or("kind", source.str_or("kind", "bezier")?)?;
    if n == 0 {
        return Err("expected at least one spline control".into());
    }
    let valid_handle = |s: &str| matches!(s, "vector" | "auto" | "aligned" | "free");
    if op == Op::HandleSelection {
        let side = a.str_or("side", "either")?;
        if !valid_handle(kind) || !matches!(side, "left" | "right" | "either" | "both") {
            return Err("invalid handle type or side".into());
        }
        let (left, right) = (source.list("left_types")?, source.list("right_types")?);
        if left.len() != n || right.len() != n {
            return Err("handle types must match controls".into());
        }
        reserve(point_cost(n))?;
        let mut result = Vec::with_capacity(n);
        for i in 0..n {
            let l = left[i].string()? == kind;
            let r = right[i].string()? == kind;
            result.push(Value::Bool(match side {
                "left" => l,
                "right" => r,
                "both" => l && r,
                _ => l || r,
            }));
        }
        return Ok(Value::List(result.into()));
    }
    if !matches!(kind, "poly" | "bezier" | "catmull_rom" | "nurbs") {
        return Err("expected poly, bezier, catmull_rom or nurbs".into());
    }
    let resolution = a.usize_in(
        "resolution",
        1,
        MAX_POINTS - 1,
        source.usize_in("resolution", 1, MAX_POINTS - 1, 12)?,
    )?;
    let order = a.usize_in("order", 2, 127, source.usize_in("order", 2, 127, 4)?)?;
    let input = a.opt_list("knots")?;
    let mode = a.str_or(
        "knot_mode",
        if input.is_some() {
            "custom"
        } else {
            source.str_or("knot_mode", "normal")?
        },
    )?;
    let custom =
        if mode == "custom" && input.is_none() && source.opt_str("knot_mode")? == Some("custom") {
            source.opt_list("knots")?
        } else {
            input
        };
    // Reflect custom knot intervals into a parameter range starting at zero.
    // Generated knot modes keep their construction rule.
    let reflected;
    let custom = if reverse && let Some(knots) = custom {
        if knots.len() != n + order {
            return Err("expected control count + order custom knots".into());
        }
        reserve(point_cost(knots.len()))?;
        let values = attributes::scalars(source.req("knots")?)?;
        let last = values[values.len() - 1];
        reflected = numbers(values.into_iter().rev().map(|k| last - k), Unit::Number)?;
        Some(reflected.list()?)
    } else {
        custom
    };
    reserve(point_cost(n * 6))?;
    let mask = if whole {
        vec![false; n]
    } else {
        topology::mask(a, n)?
    };
    let list = |args: Args<'_>, key: &str| -> Result<(), String> {
        if args.opt_list(key)?.is_some_and(|v| v.len() != n) {
            return Err(format!("{key} must have one value per spline control"));
        }
        Ok(())
    };
    for key in [
        "controls",
        "left",
        "right",
        "left_types",
        "right_types",
        "radii",
        "weights",
        "tilts",
    ] {
        list(a, key)?;
        list(source, key)?;
    }
    let index = |i: usize| if reverse { n - i - 1 } else { i };
    let field = |key: &str, i: usize| -> Result<Option<&Value>, String> {
        Ok(if mask[i] { a.opt_list(key)? } else { None }
            .or(source.opt_list(key)?)
            .map(|v| &v[index(i)]))
    };
    let mut p = Vec::with_capacity(n);
    let mut radii = Vec::with_capacity(n);
    let mut tilts = Vec::with_capacity(n);
    let mut weights = Vec::with_capacity(n);
    for i in 0..n {
        p.push(DVec3::from_array(read_vector(
            field("controls", i)?.ok_or("missing control")?,
            Unit::Length,
        )?));
        let scalar = |key, default| {
            field(key, i)?.map_or(Ok(default), |v| super::super::to_f64(v.number()?.value))
        };
        let r = scalar("radii", 1.)?;
        if r < 0. {
            return Err("curve radii must be nonnegative".into());
        }
        weights.push(nurbs::weight(field("weights", i)?)?);
        radii.push(r);
        tilts.push(scalar("tilts", 0.)?);
    }
    let old = source.get("point_fields");
    let supplied = a.get("point_fields");
    let partial = op == Op::EditSpline && supplied.is_some() && mask.contains(&false);
    let selected;
    let value = if partial || reverse {
        let original = Columns::new(old, n)?;
        if partial {
            let edits = Columns::new(supplied, n)?;
            selected = edits.select(Some(&original), &mask, &mut reserve)?;
        } else {
            selected = original.select(None, &mask, &mut reserve)?;
        }
        Some(&selected)
    } else {
        supplied.or(old)
    };
    let mut fields = Columns::new(value, n)?;
    let mut columns = vec![radii, tilts, weights];
    columns.extend(fields.channels(&mut reserve)?);
    let mut data = Vec::with_capacity(n);
    for i in 0..n {
        let c = p[i];
        let shift = c - DVec3::from_array(controls[index(i)]);
        let handle = |key: &str, types: &str| -> Result<_, String> {
            let edited = a.get(key).is_some() && mask[i];
            let mut mode = field(types, i)?
                .map(Value::string)
                .transpose()?
                .unwrap_or("auto");
            if edited && a.get(types).is_none() && mode != "aligned" {
                mode = "free";
            }
            if !valid_handle(mode) {
                return Err("invalid spline handle type".into());
            }
            let h = match field(key, i)? {
                Some(v) => {
                    DVec3::from_array(read_vector(v, Unit::Length)?)
                        + if edited { DVec3::ZERO } else { shift }
                }
                None if matches!(mode, "auto" | "vector") => DVec3::ZERO,
                None => return Err("free and aligned handles require positions".into()),
            };
            Ok((h, mode))
        };
        let (l, lt) = handle("left", "left_types")?;
        let (r, rt) = handle("right", "right_types")?;
        let mut knot = Control {
            p: c,
            h: [l, r],
            types: [lt, rt],
        };
        if reverse {
            knot.h.reverse();
            knot.types.reverse();
        }
        data.push(knot);
    }
    let shape_edit = op == Op::EditSpline
        && (cyclic != source.bool_or("cyclic", false)?
            || mask.contains(&true)
                && ["controls", "left", "right", "left_types", "right_types"]
                    .iter()
                    .any(|name| a.get(name).is_some()));
    if op == Op::Spline || shape_edit {
        let align_left = a.get("left").is_none() && a.get("right").is_some();
        update_handles(&mut data, cyclic, |i| {
            mask[i].then_some(usize::from(!align_left))
        });
    }
    let mut data = Spline {
        controls: data,
        columns,
        kind,
        cyclic,
        resolution,
    };
    let mut source_count = n;
    if op == Op::ResampleSpline || (op == Op::TrimSpline && kind == "nurbs") {
        source_count = source.list("points")?.len();
        let evaluated = Columns::new(source.get("sample_fields"), source_count)?;
        fields.check_layout(&evaluated)?;
        fields = evaluated;
    }
    let edits = if whole && !reverse {
        data.edit(op, a, source, &fields, &mut reserve)?
    } else {
        None
    };
    let point_fields = if let Some(spans) = edits {
        fields.output(&data.columns[3..], |i| {
            Some(guides::endpoint(spans[i])? % source_count)
        })?
    } else {
        value
            .cloned()
            .unwrap_or_else(|| Value::List(Vec::new().into()))
    };
    let n = data.controls.len();
    let kind = data.kind;
    let cyclic = data.cyclic;
    let topology_changed = matches!(op, Op::TrimSpline | Op::ResampleSpline)
        || op == Op::DivideSpline && n != controls.len();
    let mode = if topology_changed && (kind != "nurbs" || mode == "custom") {
        "normal"
    } else {
        mode
    };
    let custom = custom.filter(|_| mode == "custom");
    let basis = if kind == "nurbs" || custom.is_some() || mode != "normal" {
        nurbs::Basis::new(n, order, cyclic, mode, custom)?
    } else {
        None
    };
    let knots = basis.as_ref().map_or(&[][..], nurbs::Basis::knots);
    let rational = basis.as_ref().filter(|_| kind == "nurbs");
    let segments = data.segments();
    let count = rational.map_or_else(
        || 1 + (0..segments).map(|i| data.steps(i)).sum::<usize>(),
        |b| b.count(resolution),
    );
    if count > MAX_POINTS {
        return Err("sampled spline exceeds point limit".into());
    }
    let reuse_fields = kind == "poly" && n == count;
    let width = if reuse_fields { 3 } else { data.columns.len() };
    let mut cost = point_cost(count.saturating_mul(width).saturating_add(knots.len()));
    if let Some(b) = rational {
        b.charge(&mut cost, count);
        cost.work = cost
            .work
            .saturating_add(count.saturating_mul(width).saturating_mul(order));
    }
    reserve(cost)?;
    let mut samples = Vec::with_capacity(count);
    let mut original = Vec::new();
    let mut values = (0..width)
        .map(|_| Vec::with_capacity(count))
        .collect::<Vec<_>>();
    if let Some(b) = rational {
        b.evaluate(
            count,
            Some(resolution),
            &data.columns[2],
            |start, coefficients| {
                let active = coefficients
                    .iter()
                    .enumerate()
                    .map(|(j, &w)| ((start + j) % n, w));
                if width > 3 {
                    // A dominant coefficient can round to one even when a
                    // much smaller term still contributes to a field.
                    let mut nonzero = active.clone().filter(|&(_, w)| w != 0.);
                    original.push(match (nonzero.next(), nonzero.next()) {
                        (Some((i, 1.)), None) => Some(i),
                        _ => None,
                    });
                }
                samples.push(
                    active
                        .clone()
                        .map(|(i, w)| data.controls[i].p * w)
                        .sum::<DVec3>()
                        .to_array(),
                );
                for (dst, src) in values.iter_mut().zip(&data.columns) {
                    dst.push(active.clone().map(|(i, w)| src[i] * w).sum());
                }
            },
        );
    } else {
        data.polynomial(&mut values, |p, id| {
            samples.push(p.to_array());
            if width > 3 {
                original.push(id);
            }
        });
    }
    let sample_fields = if reuse_fields {
        point_fields.clone()
    } else {
        Columns::new(Some(&point_fields), n)?.output(&values[3..], |i| original[i])?
    };
    let types = |side: usize| {
        Value::List(
            data.controls
                .iter()
                .map(|c| Value::String(c.types[side].into()))
                .collect(),
        )
    };
    let vectors = |value: fn(&Control<'_>) -> DVec3| -> Result<Value, String> {
        data.controls
            .iter()
            .map(|c| numbers(value(c).to_array(), Unit::Length))
            .collect::<Result<crate::List, _>>()
            .map(Value::List)
    };
    Ok(Value::record([
        ("order", Value::scalar(order as u64)),
        ("knot_mode", Value::String(mode.into())),
        ("knots", numbers(knots.iter().copied(), Unit::Number)?),
        (
            "weights",
            numbers(data.columns[2].iter().copied(), Unit::Number)?,
        ),
        ("kind", Value::String(kind.into())),
        ("resolution", Value::scalar(resolution as u64)),
        ("cyclic", Value::Bool(cyclic)),
        ("controls", vectors(|c| c.p)?),
        ("left", vectors(|c| c.h[0])?),
        ("right", vectors(|c| c.h[1])?),
        ("left_types", types(0)),
        ("right_types", types(1)),
        (
            "radii",
            numbers(data.columns[0].iter().copied(), Unit::Length)?,
        ),
        (
            "tilts",
            numbers(data.columns[1].iter().copied(), Unit::Angle)?,
        ),
        ("point_fields", point_fields),
        ("points", vector_list(&samples, Unit::Length)?),
        (
            "sample_radii",
            numbers(values[0].iter().copied(), Unit::Length)?,
        ),
        (
            "sample_tilts",
            numbers(values[1].iter().copied(), Unit::Angle)?,
        ),
        ("sample_fields", sample_fields),
    ]))
}

pub(super) fn catmull(
    n: usize,
    i: usize,
    j: usize,
    t: f64,
    cyclic: bool,
) -> ([usize; 4], [f64; 4]) {
    let wrap = cyclic && n > 2;
    let before = if !wrap && (i == 0 || n == 2) {
        i
    } else {
        (i + n - 1) % n
    };
    let after = if !wrap && (j + 1 == n || n == 2) {
        j
    } else {
        (j + 1) % n
    };
    let u = 1. - t;
    let l = -0.5 * t * u * u;
    let r = -0.5 * u * t * t;
    let w = [l, u * u * (1. + 2. * t) - r, t * t * (1. + 2. * u) - l, r];
    let ids = [before, i, j, after];
    (ids, w)
}
