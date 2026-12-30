//! Scalar grids use x-fastest samples, with one surface-net vertex per active cell.
use super::geometry::Mesh;
use super::*;

define_string_enum! {
    #[derive(Clone,Copy,Debug,PartialEq,Eq)]
    pub enum Filter ("grid filter") { Offset => "offset", Mean => "mean", Median => "median", Laplacian => "laplacian", Smooth => "smooth", Dilate => "dilate", Erode => "erode", MeanCurvature => "mean_curvature", Fillet => "fillet", Poisson => "poisson" }
}

pub(super) fn field_type() -> Type {
    grid_type(false)
}
pub(super) fn grid_type(packed: bool) -> Type {
    Type::record(
        [
            ("origin", Type::vec(LEN, 3)),
            ("spacing", LEN),
            ("size", Type::vec(NUM, 3)),
            ("values", Type::list(NUM)),
            ("active", Type::list(Type::Bool)),
            ("background", NUM),
        ]
        .into_iter()
        .chain(packed.then(|| ("runs", Type::list(NUM)))),
    )
}

pub fn grid_size(a: Args<'_>) -> Result<([usize; 3], usize), String> {
    let size = a.list("size")?;
    if size.len() != 3 {
        return Err("volume size needs three dimensions".into());
    }
    let [nx, ny, nz] = [
        size[0].number()?.usize()?,
        size[1].number()?.usize()?,
        size[2].number()?.usize()?,
    ];
    let dims = [nx, ny, nz];
    Ok((dims, voxel_count(dims)?))
}

pub fn voxel_count([nx, ny, nz]: [usize; 3]) -> Result<usize, String> {
    let n = nx.saturating_mul(ny).saturating_mul(nz);
    if nx.min(ny).min(nz) < 2 || n > MAX_POINTS * 16 {
        return Err("invalid volume dimensions or voxel budget exceeded".into());
    }
    Ok(n)
}

pub(super) fn evaluate(
    op: Op,
    args: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if matches!(op, Op::GetGrid | Op::GridNames | Op::StoreGrid) {
        let mut grids: Vec<_> = args
            .opt_list("grids")?
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        reserve(point_cost(grids.len() + 1))?;
        let name = args.str_or("name", "")?;
        if op != Op::GridNames && name.is_empty() {
            return Err("grid name cannot be empty".into());
        }
        let mut names = Vec::new();
        let mut found = None;
        for (i, entry) in grids.iter().enumerate() {
            let item = Args::new(entry.fields()?);
            if item.str("name")? == name {
                found = Some(i);
            }
            names.push(item.req("name")?.clone());
        }
        match op {
            Op::GridNames => return Ok(Value::List(names.into())),
            Op::GetGrid => {
                return Ok(Args::new(grids[found.ok_or("unknown grid")?].fields()?)
                    .req("grid")?
                    .clone());
            }
            _ => {
                let entry = Value::record([
                    ("name", Value::String(name.into())),
                    ("grid", args.req("grid")?.clone()),
                ]);
                if let Some(i) = found {
                    grids[i] = entry;
                } else {
                    grids.push(entry);
                }
                return Ok(Value::List(grids.into()));
            }
        }
    }
    let a = if args.get("volume").is_some() {
        Args::new(args.req("volume")?.fields()?)
    } else {
        args
    };
    let origin = DVec3::from_array(read_vector(a.req("origin")?, Unit::Length)?);
    let spacing = a.positive_f64("spacing", 0.)?;
    let ([nx, ny, nz], n) = grid_size(a)?;
    if args.get("volume").is_some()
        && op != Op::Expand
        && (a.list("values")?.len() != n || a.list("active")?.len() != n)
    {
        return Err("expected one value and active flag per voxel".into());
    }
    if op == Op::GridTransform {
        reserve(point_cost(2))?;
        args.positive_f64("spacing", spacing)?;
        let mut result = a.map.clone();
        for key in ["origin", "spacing"] {
            if let Some(value) = args.get(key) {
                result.insert(key.into(), value.clone());
            }
        }
        return Ok(Value::Record(result));
    }
    let dims = [nx, ny, nz];
    if op == Op::SampleVoxel {
        let indices = args.list("indices")?;
        if indices.len() > MAX_POINTS {
            return Err("too many voxel queries".into());
        }
        let samples = a.list("values")?;
        let flags = a.list("active")?;
        let background = a.req("background")?;
        reserve(point_cost(indices.len() * 2))?;
        let mut values = Vec::with_capacity(indices.len());
        let mut enabled = Vec::with_capacity(indices.len());
        for p in indices {
            let p = p.list()?;
            if p.len() != 3 {
                return Err("expected XYZ indices".into());
            }
            let component = |i: usize| -> Result<usize, String> {
                let x = super::super::slice::integer(p[i].number()?)
                    .ok_or("voxel indices must be integers")?;
                Ok(usize::try_from(x).unwrap_or(usize::MAX))
            };
            let p = [component(0)?, component(1)?, component(2)?];
            let inside = p.iter().zip(dims).all(|(&x, d)| x < d);
            if inside {
                let [x, y, z] = p;
                let i = x + nx * (y + ny * z);
                enabled.push(flags[i].clone());
                values.push(samples[i].clone());
            } else {
                enabled.push(Value::Bool(false));
                values.push(background.clone());
            }
        }
        return Ok(Value::record([
            ("values", Value::List(values.into())),
            ("active", Value::List(enabled.into())),
        ]));
    }
    let stride = [1, nx, nx * ny];
    let xyz = |i: usize| {
        [
            (i % nx) as f64,
            (i / nx % ny) as f64,
            (i / (nx * ny)) as f64,
        ]
    };
    let point = |i| origin + DVec3::from_array(xyz(i)) * spacing;
    if op == Op::VoxelIndex {
        let ids = args.list("indices")?;
        if ids.len() > MAX_POINTS {
            return Err("too many voxel queries".into());
        }
        reserve(point_cost(ids.len()))?;
        let coords = ids
            .iter()
            .map(|v| {
                let i = v.number()?.usize()?;
                if i >= n {
                    return Err("voxel index out of bounds".to_string());
                }
                Ok(xyz(i))
            })
            .collect::<Result<Vec<_>, _>>()?;
        return vector_list(&coords, Unit::Number);
    }
    let read = |input: Args<'_>| -> Result<Vec<f64>, String> {
        let values = input.list("values")?;
        if values.len() != n {
            return Err("grid values must match the size product".into());
        }
        values
            .iter()
            .map(|v| super::super::to_f64(v.number()?.value))
            .collect()
    };
    let iterations = args.usize_in("iterations", 1, 1024, 1)?;
    let mut cost = point_cost(if op == Op::Iso {
        (n * 7).min(2 * MAX_POINTS)
    } else {
        n
    });
    cost.work = n.saturating_mul(iterations).saturating_mul(32);
    cost.bytes = n * size_of::<f64>() * 5;
    if matches!(op, Op::Density | Op::SdfPoints) {
        cost.work += args.list("points")?.len() * 32;
    }
    reserve(cost)?;
    if matches!(op, Op::Prune | Op::Expand) {
        let values = a.list("values")?;
        let flags = a.list("active")?;
        if values.len() != flags.len() || values.len() > n {
            return Err("invalid grid data".into());
        }
        let mut result = a.map.clone();
        let mut out = Vec::new();
        let mut active = Vec::new();
        if op == Op::Prune {
            let tolerance = args.f64_in("tolerance", 0., f64::MAX, 0.)?;
            let samples = (tolerance > 0.).then(|| read(a)).transpose()?;
            let mut runs = Vec::new();
            let mut start = 0;
            for i in 1..=n {
                if i == n
                    || flags[start] != flags[i]
                    || match &samples {
                        Some(v) => (v[i] - v[start]).abs() > tolerance,
                        None => values[i] != values[start],
                    }
                {
                    runs.push(i - start);
                    out.push(values[start].clone());
                    active.push(flags[start].clone());
                    start = i;
                }
            }
            result.insert("runs".into(), topology::indices(runs));
        } else {
            let runs = a.list("runs")?;
            if runs.len() != values.len() {
                return Err("invalid grid run count".into());
            }
            for (i, run) in runs.iter().enumerate() {
                let len = run.number()?.usize()?;
                if len == 0 || len > n - out.len() {
                    return Err("invalid voxel run length".into());
                }
                out.extend(std::iter::repeat_n(values[i].clone(), len));
                active.extend(std::iter::repeat_n(flags[i].clone(), len));
            }
            if out.len() != n {
                return Err("voxel runs do not cover the grid".into());
            }
            result.remove("runs");
        }
        result.insert("values".into(), Value::List(out.into()));
        result.insert("active".into(), Value::List(active.into()));
        return Ok(Value::Record(result));
    }
    let mut background = args.f64_or("background", a.f64_or("background", 0.)?)?;
    let mut active = if let Some(values) = a.opt_list("active")? {
        if values.len() != n {
            return Err("expected one active flag per voxel".into());
        }
        values
            .iter()
            .map(Value::boolean)
            .collect::<Result<Vec<_>, _>>()?
    } else {
        vec![true; n]
    };
    let combine = |mode: &str, x: f64, y: f64| -> Result<f64, String> {
        Ok(match mode {
            "union" => x.min(y),
            "intersection" => x.max(y),
            "difference" => x.max(-y),
            "add" => x + y,
            "multiply" => x * y,
            "subtract" => x - y,
            _ => return Err("unknown grid operation".into()),
        })
    };
    let mut rhs = None;
    if matches!(op, Op::CombineGrid | Op::GridBoolean) {
        let other = Args::new(args.req("other")?.fields()?);
        for key in ["size", "spacing", "origin"] {
            if a.req(key)? != other.req(key)? {
                return Err("grid transforms and sizes must match".into());
            }
        }
        let b = other.list("active")?;
        if b.len() != n {
            return Err("invalid grid topology".into());
        }
        let mode = args.str("operation")?;
        for (x, y) in active.iter_mut().zip(b) {
            let y = y.boolean()?;
            *x = match mode {
                "intersection" => *x && y,
                "difference" if op == Op::GridBoolean => *x && !y,
                "union" | "difference" => *x || y,
                _ if op == Op::CombineGrid => *x || y,
                _ => return Err("invalid grid topology operation".into()),
            };
        }
        if op == Op::CombineGrid {
            background = combine(mode, background, other.f64("background")?)?;
            rhs = Some((mode, read(other)?));
        }
    }
    match op {
        Op::GridActivate => active.fill(true),
        Op::GridDeactivate => {
            for (x, selected) in active.iter_mut().zip(topology::mask(args, n)?) {
                *x &= !selected;
            }
        }
        Op::GridClip => {
            let lo = read_vector::<3>(args.req("min")?, Unit::Length)?;
            let hi = read_vector::<3>(args.req("max")?, Unit::Length)?;
            if (0..3).any(|j| lo[j] > hi[j]) {
                return Err("invalid grid clipping bounds".into());
            }
            for (i, x) in active.iter_mut().enumerate() {
                let p = point(i);
                *x &= (0..3).all(|j| p[j] >= lo[j] && p[j] <= hi[j]);
            }
        }
        _ => {}
    }
    let grid = |mut values: Vec<f64>| -> Result<Value, String> {
        for (value, &enabled) in values.iter_mut().zip(&active) {
            if !enabled {
                *value = background;
            }
        }
        Ok(Value::record([
            ("origin", a.req("origin")?.clone()),
            ("size", a.req("size")?.clone()),
            ("spacing", a.req("spacing")?.clone()),
            ("values", numbers(values, Unit::Number)?),
            ("active", topology::flags(active.iter().copied())),
            (
                "background",
                Value::scalar(super::super::from_visual_f64(background)?),
            ),
        ]))
    };
    if matches!(
        op,
        Op::GridClip | Op::GridBackground | Op::GridDeactivate | Op::GridActivate | Op::GridBoolean
    ) {
        return grid(read(a)?);
    }
    if op == Op::GridField {
        if args.get("values").is_some() && args.get("background").is_some() {
            return Err("provide values or a constant background".into());
        }
        return grid(if args.get("values").is_some() {
            read(a)?
        } else {
            vec![args.f64_or("background", 0.)?; n]
        });
    }
    if matches!(op, Op::Density | Op::SdfPoints) {
        use rstar::{PointDistance, RTree};
        let sources = RTree::bulk_load(read_points::<3>(args.req("points")?, Unit::Length)?);
        if sources.size() == 0 {
            return Err("expected at least one point".into());
        }
        let radius = args.positive_f64("radius", 0.)?;
        let mut result = Vec::with_capacity(n);
        let mut visits = 0;
        for i in 0..n {
            let p = point(i).to_array();
            let x = if op == Op::SdfPoints {
                sources.nearest_neighbor(p).unwrap().distance_2(&p).sqrt() - radius
            } else {
                let mut sum = 0.;
                for c in sources.locate_within_distance(p, radius * radius) {
                    visits += 1;
                    if visits == 4096 {
                        reserve(NativeCost {
                            work: visits,
                            bytes: 0,
                            output_bytes: 0,
                        })?;
                        visits = 0;
                    }
                    sum += (1. - c.distance_2(&p) / (radius * radius)).max(0.).powi(3);
                }
                sum
            };
            result.push(x);
        }
        return grid(result);
    }
    if matches!(op, Op::SdfMesh | Op::MeshDensity) {
        let density = args.nonnegative_f64_unit("density", Unit::Number, 1.)?;
        let falloff = args.nonnegative_f64_unit("falloff", Unit::Length, 0.)?;
        use parry3d::{math::Vector, query::PointQuery};
        let target = surface::surface(&Mesh::read(args.req("mesh")?)?, true)?;
        return grid(
            (0..n)
                .map(|i| {
                    let p = Vector::from_array(point(i).to_array().map(|x| x as f32));
                    let proj = target.project_local_point(p, false);
                    let d =
                        f64::from(p.distance(proj.point)) * if proj.is_inside { -1. } else { 1. };
                    if op == Op::SdfMesh {
                        d
                    } else if d <= 0. {
                        density
                    } else if falloff > 0. {
                        density * (1. - d / falloff).max(0.)
                    } else {
                        0.
                    }
                })
                .collect(),
        );
    }
    let mut samples = read(a)?;
    let sample = |pos: DVec3| {
        let v = ((pos - origin) / spacing).to_array();
        if v.iter().zip(dims).any(|(&x, d)| x <= -1. || x >= d as f64) {
            return background;
        }
        let mut result = 0.;
        for corner in 0..8 {
            let mut index = 0;
            let mut weight = 1.;
            let mut inside = true;
            for axis in 0..3 {
                let x = v[axis];
                let upper = (corner >> axis) & 1;
                let j = x.floor() as isize + upper;
                let t = x - x.floor();
                weight *= if upper == 1 { t } else { 1. - t };
                if j < 0 || j as usize >= dims[axis] {
                    inside = false;
                } else {
                    index += stride[axis] * (j as usize);
                }
            }
            result += weight * if inside { samples[index] } else { background };
        }
        result
    };
    if op == Op::SampleGrid {
        let points = read_points::<3>(args.req("points")?, Unit::Length)?;
        reserve(point_cost(points.len() * 8))?;
        return numbers(
            points.into_iter().map(|p| sample(DVec3::from_array(p))),
            Unit::Number,
        );
    }
    if op == Op::Advect {
        let field = args.list("velocities")?;
        if field.len() != n {
            return Err("expected one velocity per voxel".into());
        }
        let dt = super::super::to_f64(args.fraction("duration", Unit::Duration)?)?;
        return grid(
            field
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let velocity = DVec3::from_array(read_vector(v, Unit::Length)?);
                    Ok(sample(point(i) - velocity * dt))
                })
                .collect::<Result<_, String>>()?,
        );
    }
    if op == Op::GridPoints {
        let threshold = args.f64_or("threshold", 0.)?;
        let points: Vec<_> = (0..n)
            .filter(|&i| active[i] && samples[i] > threshold)
            .take(MAX_POINTS + 1)
            .map(|i| point(i).to_array())
            .collect();
        if points.len() > MAX_POINTS {
            return Err("too many grid points".into());
        }
        return vector_list(&points, Unit::Length);
    }
    if op == Op::ScatterVolume {
        let count = args.usize_in("count", 1, MAX_POINTS, 0)?;
        reserve(point_cost(count))?;
        let mut rng = scatter::random_stream(args)?;
        let mut total = 0.;
        for (value, &enabled) in samples.iter_mut().zip(&active) {
            if !enabled {
                *value = 0.;
            }
            if *value < 0. {
                return Err("volume density must be nonnegative".into());
            }
            total += *value;
            *value = total;
        }
        if !total.is_finite() || total <= 0. {
            return Err("empty volume".into());
        }
        let mut pts = Vec::with_capacity(count);
        for _ in 0..count {
            let target = rng() * total;
            let index = samples.partition_point(|&x| x <= target).min(n - 1);
            pts.push(point(index).to_array().map(|x| x + spacing * (rng() - 0.5)));
        }
        return vector_list(&pts, Unit::Length);
    }
    if let Some((mode, other)) = rhs {
        for (x, y) in samples.iter_mut().zip(other) {
            *x = combine(mode, *x, y)?;
        }
        return grid(samples);
    }
    let adjacent = |i: usize, axis: usize| {
        let step = stride[axis];
        let k = i / step % dims[axis];
        [
            if k == 0 { i } else { i - step },
            if k + 1 == dims[axis] { i } else { i + step },
        ]
    };
    if matches!(op, Op::Gradient | Op::Curl | Op::Divergence) {
        let gradient = |i, field: &[f64]| {
            [0, 1, 2].map(|axis| {
                let [lo, hi] = adjacent(i, axis);
                (field[hi] - field[lo]) / (spacing * if lo == i || hi == i { 1. } else { 2. })
            })
        };
        if op == Op::Gradient {
            return vector_list(
                &(0..n).map(|i| gradient(i, &samples)).collect::<Vec<_>>(),
                Unit::Number,
            );
        }
        let vectors = args.list("vectors")?;
        if vectors.len() != n {
            return Err("expected one vector per voxel".into());
        }
        let mut axes: [Vec<f64>; 3] = std::array::from_fn(|_| Vec::with_capacity(n));
        for v in vectors {
            for (axis, x) in axes.iter_mut().zip(read_vector::<3>(v, Unit::Number)?) {
                axis.push(x);
            }
        }
        let jacobian = |i| axes.each_ref().map(|v| gradient(i, v));
        if op == Op::Divergence {
            return grid(
                (0..n)
                    .map(|i| {
                        let [x, y, z] = jacobian(i);
                        x[0] + y[1] + z[2]
                    })
                    .collect(),
            );
        }
        return vector_list(
            &(0..n)
                .map(|i| {
                    let [x, y, z] = jacobian(i);
                    [z[1] - y[2], x[2] - z[0], y[0] - x[1]]
                })
                .collect::<Vec<_>>(),
            Unit::Number,
        );
    }
    if op == Op::FilterGrid {
        let mode = Filter::parse(args.str("operation")?)?;
        let amount = args.f64_or("amount", 1.)?;
        if matches!(mode, Filter::MeanCurvature | Filter::Fillet) {
            if !(0. ..=1.).contains(&amount) {
                return Err("curvature step must be in [0,1]".into());
            }
            reserve(NativeCost {
                work: n.saturating_mul(iterations).saturating_mul(96),
                bytes: 0,
                output_bytes: 0,
            })?;
        }
        let mut next = vec![0.; n];
        let source = (mode == Filter::Poisson).then(|| samples.clone());
        if source.is_some() {
            samples.fill(0.);
        }
        for _ in 0..iterations {
            for i in 0..n {
                if !active[i] {
                    next[i] = background;
                    continue;
                }
                let c = samples[i];
                let [x, y, z] = [0, 1, 2].map(|axis| adjacent(i, axis));
                let mut hood = [i, x[0], x[1], y[0], y[1], z[0], z[1]].map(|k| samples[k]);
                let sum = hood[1..].iter().sum::<f64>();
                next[i] = match mode {
                    Filter::Offset => c - amount,
                    Filter::Mean => (sum + c) / 7.,
                    Filter::Median => {
                        hood.sort_unstable_by(f64::total_cmp);
                        hood[3]
                    }
                    Filter::Laplacian => (sum - 6. * c) / (spacing * spacing),
                    Filter::Smooth => c + amount * (sum / 6. - c),
                    Filter::Dilate => hood.into_iter().fold(c, f64::max),
                    Filter::Erode => hood.into_iter().fold(c, f64::min),
                    Filter::MeanCurvature | Filter::Fillet => {
                        // Restrict the finite difference Hessian to the tangent plane.
                        // The explicit time step scales with spacing squared, cancelling
                        // the world-unit denominator in the second differences.
                        let axes = [x, y, z];
                        let grad = DVec3::from_array(axes.map(|[l, h]| samples[h] - samples[l]));
                        if axes.iter().any(|pair| pair.contains(&i))
                            || grad.length_squared() <= f64::EPSILON * spacing * spacing
                        {
                            c
                        } else {
                            let normal = grad.normalize();
                            let u = normal.any_orthonormal_vector();
                            let v = normal.cross(u);
                            let d = DVec3::from_array(
                                axes.map(|[l, h]| samples[l] + samples[h] - 2. * c),
                            );
                            let mixed = |j: usize, k: usize| {
                                let [l, h] = axes[j];
                                let s = stride[k];
                                (samples[h + s] + samples[l - s] - samples[h - s] - samples[l + s])
                                    * 0.25
                            };
                            let (xy, yz, xz) = (mixed(0, 1), mixed(1, 2), mixed(0, 2));
                            let hessian = |p: DVec3| {
                                d * p
                                    + DVec3::new(
                                        xy * p.y + xz * p.z,
                                        xy * p.x + yz * p.z,
                                        xz * p.x + yz * p.y,
                                    )
                            };
                            let hu = hessian(u);
                            let (a, b, e) = (u.dot(hu), v.dot(hu), v.dot(hessian(v)));
                            let mean = (a + e) * 0.5;
                            let flow = if mode == Filter::Fillet {
                                (mean - ((a - e) * 0.5).hypot(b)).min(0.)
                            } else {
                                mean
                            };
                            c + amount * flow / 6.
                        }
                    }
                    Filter::Poisson => {
                        if [x, y, z].iter().any(|pair| pair.contains(&i)) {
                            0.
                        } else {
                            (sum - spacing * spacing * source.as_ref().unwrap()[i]) / 6.
                        }
                    }
                };
            }
            std::mem::swap(&mut samples, &mut next);
        }
        return grid(samples);
    }
    let level = args.f64("threshold")?;
    let invert = args.bool_or("inside_below", false)?;
    for x in &mut samples {
        *x = if invert { level - *x } else { *x - level };
    }
    let mut mesh = Mesh::default();
    let mut cells = vec![usize::MAX; n];
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let coord = [x, y, z];
                let i = x + nx * (y + ny * z);
                let mut count = 0;
                let mut center = DVec3::ZERO;
                for axis in 0..3 {
                    let [a, b, c] = [axis, (axis + 1) % 3, (axis + 2) % 3].map(|j| stride[j]);
                    for j in [i, i + b, i + c, i + b + c] {
                        let (s, t) = (samples[j], samples[j + a]);
                        if (s > 0.) != (t > 0.) {
                            center += point(j).lerp(point(j + a), s / (s - t));
                            count += 1;
                        }
                    }
                }
                if count == 0 {
                    continue;
                }
                let v = mesh.points.len();
                cells[i] = v;
                mesh.points.push((center / count as f64).to_array());
                for axis in 0..3 {
                    let (u, w) = ((axis + 1) % 3, (axis + 2) % 3);
                    if coord[u] == 0
                        || coord[w] == 0
                        || (samples[i] > 0.) == (samples[i + stride[axis]] > 0.)
                    {
                        continue;
                    }
                    let (a, b) = (stride[u], stride[w]);
                    let (p, q, r) = (cells[i - a], cells[i - a - b], cells[i - b]);
                    let mut faces = [[v, p, q], [v, q, r]];
                    if samples[i] <= 0. {
                        for face in &mut faces {
                            face.swap(1, 2);
                        }
                    }
                    mesh.faces.extend(faces);
                }
                mesh.check()?;
            }
        }
    }
    mesh.finish(args.map)
}
