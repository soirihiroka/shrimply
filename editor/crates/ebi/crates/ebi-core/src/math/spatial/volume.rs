//! Dense grids use x-fastest samples, with one surface-net vertex per active scalar cell.
use super::*;
use super::{geometry::Mesh, rasterize::Kernel};

define_string_enum! {
    #[derive(Clone,Copy,Debug,PartialEq,Eq)]
    pub enum Filter ("grid filter") { Offset => "offset", Mean => "mean", Median => "median", Laplacian => "laplacian", Smooth => "smooth", Dilate => "dilate", Erode => "erode", MeanCurvature => "mean_curvature", Fillet => "fillet", Poisson => "poisson" }
}

define_string_enum! {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Scheme ("advection scheme") {
        Euler => "semi_lagrangian", Midpoint => "midpoint", Rk3 => "rk3", Rk4 => "rk4",
        MacCormack => "maccormack", Bfecc => "bfecc",
    }
}
define_string_enum! {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Limiter ("advection limiter") {
        None => "none", Clamp => "clamp", Revert => "revert",
    }
}

pub(super) fn interpolation_type() -> Type {
    Type::string_choices(["nearest", "linear", "quadratic", "cubic"])
}

struct Stencil {
    dims: [usize; 3],
    kernel: Kernel,
    width: usize,
}

impl Stencil {
    fn new(dims: [usize; 3], name: &str) -> Result<Self, String> {
        let (kernel, width) = match name {
            "nearest" => (Kernel::Constant, 1),
            "linear" => (Kernel::Linear, 2),
            "quadratic" => (Kernel::Quadratic, 3),
            "cubic" => (Kernel::Cubic, 4),
            _ => {
                return Err(
                    "expected nearest, linear, quadratic or cubic grid interpolation".into(),
                );
            }
        };
        Ok(Self {
            dims,
            kernel,
            width,
        })
    }

    // Sample compact cardinal B-splines. A boundary stencil keeps all its
    // weights, including those on the constant exterior of the grid.
    fn visit(&self, p: DVec3, mut take: impl FnMut(Option<usize>, f64)) {
        if p.to_array()
            .into_iter()
            .zip(self.dims)
            .any(|(x, d)| x < -2. || x > d as f64 + 1.)
        {
            take(None, 1.);
            return;
        }
        let axis = |x: f64| {
            // Odd stencils center on the nearest voxel. Compare the
            // fraction directly so a rounded addition cannot move a tie.
            let base = x.floor();
            let shift = self.width.is_multiple_of(2) || x - base >= 0.5;
            let start = base as isize - (self.width / 2) as isize + isize::from(shift);
            let mut weights = [0.; 4];
            for (j, w) in weights.iter_mut().enumerate().take(self.width) {
                // Positive index minus query puts a half-voxel tie at the higher index.
                *w = self.kernel.weight((start + j as isize) as f64 - x);
            }
            (start..start + self.width as isize).zip(weights)
        };
        let xs = axis(p.x);
        let ys = axis(p.y);
        for (z, wz) in axis(p.z) {
            for (y, wy) in ys.clone() {
                for (x, wx) in xs.clone() {
                    let voxel = [x, y, z].map(|v| v as usize);
                    take(index(self.dims, voxel), wx * wy * wz);
                }
            }
        }
    }

    fn sample<T>(&self, values: &[T], p: DVec3, background: T) -> T
    where
        T: Copy + Default + std::ops::AddAssign + std::ops::Mul<f64, Output = T>,
    {
        let mut result = T::default();
        self.visit(p, |i, w| result += i.map_or(background, |j| values[j]) * w);
        result
    }
}

fn aligned<'a>(grid: Args<'_>, other: &'a Value) -> Result<Args<'a>, String> {
    let other = Args::new(other.fields()?);
    let layout = Layout::new(grid)?;
    let rhs = Layout::new(other)?;
    // Equivalent decompositions can differ by a roundoff after a VDB
    // round trip. Bound this relative to the length of each voxel step.
    let aligned = layout
        .frame
        .axes
        .into_iter()
        .zip(rhs.frame.axes)
        .all(|(a, b)| {
            let a = a * layout.spacing;
            let b = b * rhs.spacing;
            (a - b).length() <= 8. * f64::EPSILON * a.length().max(b.length())
        });
    if layout.dims != rhs.dims || layout.origin != rhs.origin || !aligned {
        return Err("grid transforms and sizes must match".into());
    }
    layout.validate(other)?;
    Ok(other)
}

fn vector_values<'a>(args: Args<'a>, key: &str) -> Result<Option<&'a crate::Values>, String> {
    match args.opt(key) {
        Some(v @ Value::Record(_)) => {
            let grid = Args::new(args.fields("volume")?);
            let source = aligned(grid, v)?;
            source.list("values").map(Some)
        }
        _ => args.opt_list(key),
    }
}

fn advect(
    a: Args<'_>,
    samples: &[f64],
    sampler: &Stencil,
    background: f64,
    layout: &Layout,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Vec<f64>, String> {
    let mut scheme = Scheme::parse(a.str_or("scheme", "semi_lagrangian")?)?;
    let limiter = Limiter::parse(a.str_or("limiter", "clamp")?)?;
    let field = vector_values(a, "velocities")?;
    let uniform = a.opt("velocity");
    if field.is_none() && uniform.is_none() {
        return Err("expected velocity or velocities for advection".into());
    }
    let n = samples.len();
    // Every Runge-Kutta stage sees the same displacement in uniform flow.
    if field.is_none() && matches!(scheme, Scheme::Midpoint | Scheme::Rk3 | Scheme::Rk4) {
        scheme = Scheme::Euler;
    }
    if field.is_some_and(|v| v.len() != n) {
        return Err("expected one velocity per voxel".into());
    }
    let dt = super::super::to_f64(a.fraction("duration", Unit::Duration)?)?;
    let (passes, stages) = match scheme {
        Scheme::Euler => (1, 0),
        Scheme::Midpoint => (1, 1),
        Scheme::Rk3 => (1, 2),
        Scheme::Rk4 => (1, 3),
        Scheme::MacCormack => (2, 0),
        Scheme::Bfecc => (3, 0),
    };
    reserve(NativeCost {
        work: n * (passes * sampler.width.pow(3) + stages * 24 + if passes > 1 { 16 } else { 0 }),
        bytes: field.map_or(0, |v| v.len() * size_of::<DVec3>()),
        output_bytes: 0,
    })?;
    // The uniform wind extends beyond the lattice. Only the local field fades to zero.
    let displacement = |v: &Value| -> Result<_, String> {
        Ok(layout
            .frame
            .project(DVec3::from_array(read_vector(v, Unit::Length)?) * (dt / layout.spacing)))
    };
    let wind = uniform.map(displacement).transpose()?.unwrap_or_default();
    let flow = field
        .map(|v| v.iter().map(displacement).collect::<Result<Vec<_>, _>>())
        .transpose()?;
    let linear = Stencil::new(sampler.dims, "linear")?;
    let at = |i: usize| flow.as_ref().map_or(wind, |v| wind + v[i]);
    let velocity = |p| {
        flow.as_ref()
            .map_or(wind, |v| wind + linear.sample(v, p, DVec3::ZERO))
    };
    let point = |i| DVec3::from_array(layout.xyz(i));
    let backtrace = |i: usize| {
        let p = point(i);
        let k1 = at(i);
        p - match scheme {
            Scheme::Midpoint => velocity(p - k1 * 0.5),
            Scheme::Rk3 => {
                let k2 = velocity(p - k1 * 0.5);
                let k3 = velocity(p + k1 - 2. * k2);
                (k1 + 4. * k2 + k3) / 6.
            }
            Scheme::Rk4 => {
                let k2 = velocity(p - k1 * 0.5);
                let k3 = velocity(p - k2 * 0.5);
                let k4 = velocity(p - k3);
                (k1 + 2. * (k2 + k3) + k4) / 6.
            }
            _ => k1,
        }
    };
    let forward = (0..n)
        .map(|i| sampler.sample(samples, backtrace(i), background))
        .collect::<Vec<_>>();
    if passes == 1 {
        return Ok(forward);
    }
    // Estimate transport error by reversing one step. MacCormack corrects
    // the transported field; BFECC corrects the input and transports again.
    let mut corrected = (0..n)
        .map(|i| {
            let reverse = sampler.sample(&forward, point(i) + at(i), background);
            let base = if scheme == Scheme::Bfecc {
                samples[i]
            } else {
                forward[i]
            };
            base + 0.5 * (samples[i] - reverse)
        })
        .collect::<Vec<_>>();
    if scheme == Scheme::Bfecc {
        corrected = (0..n)
            .map(|i| sampler.sample(&corrected, backtrace(i), background))
            .collect();
    }
    if limiter != Limiter::None {
        for (i, value) in corrected.iter_mut().enumerate() {
            let mut lo = f64::INFINITY;
            let mut hi = f64::NEG_INFINITY;
            linear.visit(backtrace(i), |j, _| {
                let v = j.map_or(background, |j| samples[j]);
                lo = lo.min(v);
                hi = hi.max(v);
            });
            if *value < lo || *value > hi {
                *value = if limiter == Limiter::Clamp {
                    value.clamp(lo, hi)
                } else {
                    forward[i]
                };
            }
        }
    }
    Ok(corrected)
}

pub(super) fn field_type() -> Type {
    typed_grid::field_type(NUM)
}
pub(super) fn named_grid_type() -> Type {
    Type::record([("name", Type::String), ("grid", field_type())])
}

pub(super) fn lattice(args: Args<'_>) -> Result<(Args<'_>, Layout), String> {
    let source = args
        .opt("volume")
        .map(Value::fields)
        .transpose()?
        .map(Args::new);
    let grid = source.unwrap_or(args);
    let layout = Layout::new(grid)?;
    if source.is_some() {
        layout.validate(grid)?;
    }
    Ok((grid, layout))
}

pub(super) struct Layout {
    pub(super) dims: [usize; 3],
    pub(super) count: usize,
    pub(super) origin: DVec3,
    pub(super) spacing: f64,
    pub(super) frame: grid_frame::Frame,
}

impl Layout {
    pub(super) fn new(a: Args<'_>) -> Result<Self, String> {
        let (dims, count) = grid_size(a)?;
        let origin = DVec3::from_array(read_vector(a.req("origin")?, Unit::Length)?);
        let spacing = a.positive_f64("spacing", 0.)?;
        Ok(Self {
            dims,
            count,
            frame: grid_frame::Frame::read(a)?,
            origin,
            spacing,
        })
    }

    pub(super) fn validate(&self, a: Args<'_>) -> Result<(), String> {
        if a.list("values")?.len() != self.count || a.list("active")?.len() != self.count {
            return Err("expected one value and active flag per voxel".into());
        }
        Ok(())
    }

    pub(super) fn xyz(&self, i: usize) -> [f64; 3] {
        let [nx, ny, _] = self.dims;
        [
            (i % nx) as f64,
            (i / nx % ny) as f64,
            (i / (nx * ny)) as f64,
        ]
    }

    pub(super) fn point(&self, i: usize) -> DVec3 {
        self.world(DVec3::from_array(self.xyz(i)))
    }

    pub(super) fn world(&self, p: DVec3) -> DVec3 {
        self.origin + self.frame.offset(p * self.spacing)
    }
    pub(super) fn voxel(&self, p: DVec3) -> DVec3 {
        self.frame.project((p - self.origin) / self.spacing)
    }
}

pub(super) fn index([nx, ny, nz]: [usize; 3], [x, y, z]: [usize; 3]) -> Option<usize> {
    (x < nx && y < ny && z < nz).then(|| x + nx * (y + ny * z))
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

pub(super) const MAX_VOXELS: usize = MAX_POINTS * 16;

pub fn voxel_count([nx, ny, nz]: [usize; 3]) -> Result<usize, String> {
    let n = nx.saturating_mul(ny).saturating_mul(nz);
    if nx.min(ny).min(nz) < 2 || n > MAX_VOXELS {
        return Err("invalid volume dimensions or voxel budget exceeded".into());
    }
    Ok(n)
}

pub(super) fn read_values(input: Args<'_>, n: usize) -> Result<Vec<f64>, String> {
    let values = input.list("values")?;
    if values.len() != n {
        return Err("grid values must match the size product".into());
    }
    values
        .iter()
        .map(|v| super::super::to_f64(v.number()?.value))
        .collect()
}

pub(super) fn grid(
    a: Args<'_>,
    mut values: Vec<f64>,
    active: &[bool],
    background: f64,
) -> Result<Value, String> {
    for (value, &enabled) in values.iter_mut().zip(active) {
        if !enabled {
            *value = background;
        }
    }
    typed_grid::record(
        a,
        numbers(values, Unit::Number)?,
        topology::flags(active.iter().copied()),
        Value::scalar(super::super::from_visual_f64(background)?),
    )
}

// MT19937 with two successive words per uniform double. The draw order is
// observable in both the number of points and their coordinates.
fn volume_random(seed: u32) -> impl FnMut() -> f64 {
    let mut state = [seed; 624];
    for i in 1..state.len() {
        let x = state[i - 1];
        state[i] = (x ^ (x >> 30))
            .wrapping_mul(1_812_433_253)
            .wrapping_add(i as u32);
    }
    let mut i = 0;
    let mut word = move || {
        let next = (i + 1) % state.len();
        let pair = (state[i] & 0x8000_0000) | (state[next] & 0x7fff_ffff);
        let mut x = state[(i + 397) % state.len()] ^ (pair >> 1) ^ ((pair & 1) * 0x9908_b0df);
        state[i] = x;
        i = next;
        x ^= x >> 11;
        x ^= (x << 7) & 0x9d2c_5680;
        x ^= (x << 15) & 0xefc6_0000;
        x ^ (x >> 18)
    };
    move || {
        let lo = u64::from(word());
        let draw = (lo | (u64::from(word()) << 32)) as f64 / (u64::MAX as f64);
        draw.min(1.0_f64.next_down())
    }
}

fn z_fastest([x, y, z]: [usize; 3]) -> impl Iterator<Item = [usize; 3]> {
    (0..x).flat_map(move |i| (0..y).flat_map(move |j| (0..z).map(move |k| [i, j, k])))
}

// Match the observable OpenVDB iteration order without allocating a tree.
// Each clipped child covers only the part inside the finite Ebi grid.
fn blocks(
    (base, dims): ([usize; 3], [usize; 3]),
    width: usize,
) -> impl Iterator<Item = ([usize; 3], [usize; 3])> {
    z_fastest(dims.map(|d| d.div_ceil(width))).map(move |tile| {
        let offset = tile.map(|x| x * width);
        (
            std::array::from_fn(|i| base[i] + offset[i]),
            std::array::from_fn(|i| (dims[i] - offset[i]).min(width)),
        )
    })
}

pub(super) fn voxel_order(dims: [usize; 3]) -> impl Iterator<Item = usize> {
    blocks(([0; 3], dims), 4096)
        .flat_map(|node| blocks(node, 128))
        .flat_map(|node| blocks(node, 8))
        .flat_map(move |(base, size)| {
            z_fastest(size).map(move |offset| {
                index(dims, std::array::from_fn(|k| base[k] + offset[k])).unwrap()
            })
        })
}

fn sample_grid(
    layout: &Layout,
    args: Args<'_>,
    grid: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let points = args.list("points")?;
    if points.len() > MAX_POINTS {
        return Err("too many grid queries".into());
    }
    let ty = typed_grid::item(&grid.req("background")?.ty())?;
    let bg = args.get("background").unwrap_or(grid.req("background")?);
    if !ty.accepts(&bg.ty()) {
        return Err(format!("expected {ty} grid background"));
    }
    let mut sampler = Stencil::new(layout.dims, args.str_or("interpolation", "linear")?)?;
    if ty == Type::Bool {
        sampler = Stencil::new(layout.dims, "nearest")?;
    }
    let width = if matches!(ty, Type::List(..)) { 3 } else { 1 };
    let decode = if sampler.width == 1 && ty != NUM {
        0
    } else {
        layout.count
    };
    reserve(NativeCost {
        work: width * (decode + points.len() * (8 + sampler.width.pow(3))),
        bytes: width * (decode + points.len()) * size_of::<f64>(),
        ..point_cost(points.len())
    })?;
    let points = points.iter().map(|v| {
        let p = DVec3::from_array(read_vector(v, Unit::Length)?);
        Ok::<_, String>(layout.voxel(p))
    });
    let mut results = Vec::with_capacity(points.len());
    if ty == NUM {
        let samples = read_values(grid, layout.count)?;
        let background = super::super::to_f64(bg.number()?.value)?;
        for p in points {
            results.push(Value::scalar(super::super::from_visual_f64(
                sampler.sample(&samples, p?, background),
            )?));
        }
    } else if sampler.width == 1 {
        // Boolean grids are categorical. Direct gathers also preserve exact
        // vector components and avoid decoding the full grid for sparse queries.
        let samples = grid.list("values")?;
        for p in points {
            sampler.visit(p?, |index, _| {
                results.push(index.map_or(bg, |i| &samples[i]).clone())
            });
        }
    } else {
        let Type::List(component, _) = &ty else {
            unreachable!()
        };
        let unit = component.numeric_unit().unwrap();
        let decode = |v: &Value| read_vector(v, unit).map(DVec3::from_array);
        let background = decode(bg)?;
        let samples = grid
            .list("values")?
            .iter()
            .map(decode)
            .collect::<Result<Vec<_>, _>>()?;
        for p in points {
            results.push(numbers(
                sampler.sample(&samples, p?, background).to_array(),
                unit,
            )?);
        }
    }
    Ok(Value::List(crate::List::typed(ty, results)))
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
                return Ok(Value::List(crate::List::typed(named_grid_type(), grids)));
            }
        }
    }
    let (a, layout) = if op == Op::Expand {
        let packed = Args::new(args.fields("volume")?);
        (packed, Layout::new(packed)?)
    } else {
        lattice(args)?
    };
    let Layout {
        dims,
        count: n,
        origin,
        spacing,
        frame,
    } = layout;
    let [nx, ny, nz] = dims;
    if matches!(op, Op::GridTransform | Op::GridInfo) {
        reserve(point_cost(if op == Op::GridInfo { 11 } else { 8 }))?;
        return if op == Op::GridTransform {
            grid_frame::set(args, a)
        } else {
            grid_frame::info(a, &layout)
        };
    }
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
            if let Some(i) = index(dims, p) {
                enabled.push(flags[i].clone());
                values.push(samples[i].clone());
            } else {
                enabled.push(Value::Bool(false));
                values.push(background.clone());
            }
        }
        return Ok(Value::record([
            (
                "values",
                Value::List(crate::List::typed(
                    typed_grid::item(&background.ty())?,
                    values,
                )),
            ),
            (
                "active",
                Value::List(crate::List::typed(Type::Bool, enabled)),
            ),
        ]));
    }
    let stride = [1, nx, nx * ny];
    let xyz = |i| layout.xyz(i);
    let point = |i| layout.point(i);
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
    if op == Op::SampleGrid {
        return sample_grid(&layout, args, a, reserve);
    }
    let iterations = args.usize_in("iterations", 1, 1024, 1)?;
    let mut cost = point_cost(if op == Op::ScatterVolume {
        // Distribution charges the actual point count below.
        0
    } else if op == Op::Iso {
        (n * 7).min(2 * MAX_POINTS)
    } else {
        n
    });
    cost.work = n.saturating_mul(iterations).saturating_mul(32);
    cost.bytes = n * size_of::<f64>() * 5;
    if matches!(op, Op::Density | Op::SdfPoints) {
        let count = args.list("points")?.len();
        if count == 0 || count > MAX_POINTS {
            return Err(format!("expected 1 to {MAX_POINTS} points"));
        }
        cost.work += count * 32;
        cost.bytes += count * size_of::<[f64; 32]>();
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
            let samples = (tolerance > 0.).then(|| read_values(a, n)).transpose()?;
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
    let mut rhs = None;
    if matches!(op, Op::CombineGrid | Op::GridBoolean) {
        let other = aligned(a, args.req("other")?)?;
        let b = other.list("active")?;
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
            rhs = Some((mode, other));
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
    if matches!(
        op,
        Op::GridClip | Op::GridBackground | Op::GridDeactivate | Op::GridActivate | Op::GridBoolean
    ) {
        let background = args.get("background").unwrap_or(a.req("background")?);
        let mut out = a.map.clone();
        out.insert("background".into(), background.clone());
        out.insert(
            "values".into(),
            typed_grid::masked(a.req("values")?, &active, background)?,
        );
        out.insert("active".into(), topology::flags(active));
        return Ok(Value::Record(out));
    }
    let mut background = args.f64_or("background", a.f64_or("background", 0.)?)?;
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
    let rhs = if let Some((mode, other)) = rhs {
        background = combine(mode, background, other.f64("background")?)?;
        Some((mode, read_values(other, n)?))
    } else {
        None
    };
    let grid = |values| grid(a, values, &active, background);
    if matches!(op, Op::Density | Op::SdfPoints) {
        use rstar::{
            AABB, PointDistance, RTree,
            primitives::{GeomWithData, Rectangle},
        };
        let points = read_points::<3>(args.req("points")?, Unit::Length)?;
        let radii = network::radii(args, points.len())?;
        // With a shared radius the closest center is the closest surface.
        // Avoid a per-voxel heap and overlapping box visits in this case.
        if op == Op::SdfPoints && radii.iter().all(|r| *r == radii[0]) {
            let r = super::super::to_f64(radii[0])?;
            let tree = RTree::bulk_load(points);
            return grid(
                (0..n)
                    .map(|i| {
                        let p = point(i).to_array();
                        tree.nearest_neighbor(p).unwrap().distance_2(&p).sqrt() - r
                    })
                    .collect(),
            );
        }
        let mut sources = Vec::with_capacity(points.len());
        for (p, r) in points.into_iter().zip(radii) {
            let r = super::super::to_f64(r)?;
            let bounds = Rectangle::from_corners(p.map(|v| v - r), p.map(|v| v + r));
            sources.push(GeomWithData::new(bounds, (p, r)));
        }
        let tree = RTree::bulk_load(sources);
        let mut result = Vec::with_capacity(n);
        let mut visits = 0usize;
        let mut visit = || -> Result<(), String> {
            visits += 1;
            if visits == 4096 {
                reserve(NativeCost {
                    work: visits,
                    bytes: 0,
                    output_bytes: 0,
                })?;
                visits = 0;
            }
            Ok(())
        };
        for i in 0..n {
            let p = point(i).to_array();
            let x = if op == Op::SdfPoints {
                let mut best = f64::INFINITY;
                // Distance to each enclosing box is a lower bound outside
                // the sphere. Inside, test every box containing the voxel.
                for (item, bound) in tree.nearest_neighbor_iter_with_distance_2(p) {
                    if bound > best.max(0.).powi(2) {
                        break;
                    }
                    visit()?;
                    let (center, r) = item.data;
                    best = best.min(center.distance_2(&p).sqrt() - r);
                }
                best
            } else {
                let mut sum = 0.;
                for item in tree.locate_in_envelope_intersecting(AABB::from_point(p)) {
                    visit()?;
                    let (center, r) = item.data;
                    if r > 0. {
                        sum += (1. - center.distance_2(&p) / (r * r)).max(0.).powi(3);
                    }
                }
                sum
            };
            result.push(x);
        }
        reserve(NativeCost {
            work: visits,
            bytes: 0,
            output_bytes: 0,
        })?;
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
    let mut samples = read_values(a, n)?;
    if op == Op::Advect {
        let sampler = Stencil::new(dims, args.str_or("interpolation", "linear")?)?;
        return grid(advect(
            args, &samples, &sampler, background, &layout, reserve,
        )?);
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
    if op == Op::ScatterVolume && args.get("count").is_none() {
        // Quantize both spacings at the socket boundary before comparing
        // voxel and site coordinates. Mixed precision loses boundary sites.
        let axes = frame
            .axes
            .map(|v| DVec3::from_array((v * spacing).to_array().map(|x| f64::from(x as f32))));
        let pitch = DVec3::from_array(axes.map(DVec3::length));
        let site = |p: DVec3| (origin + axes[0] * p.x + axes[1] * p.y + axes[2] * p.z).to_array();
        if !pitch.is_finite() || pitch.min_element() <= 0. {
            return Err("voxel spacing outside distribution precision".into());
        }
        let voxels = voxel_order(dims)
            .filter(|&i| active[i])
            .map(|i| (DVec3::from_array(layout.xyz(i)), samples[i] as f32));
        let mut points = Vec::new();
        let mut charge = |len: usize, count: usize| {
            if count > MAX_POINTS - len {
                return Err("too many distributed volume points".into());
            }
            reserve(NativeCost {
                work: 64 * count,
                bytes: 2 * count * size_of::<[f64; 3]>(),
                ..point_cost(count)
            })
        };
        let grid = args.get("spacing").is_some() || args.get("threshold").is_some();
        match args.str_or("mode", if grid { "grid" } else { "random" })? {
            "grid" => {
                if args.get("density").is_some() || args.get("seed").is_some() {
                    return Err("grid distribution uses spacing and threshold".into());
                }
                let threshold = args.f64_or("threshold", 0.1)? as f32;
                let step = match args.get("spacing") {
                    Some(v) => read_vector(v, Unit::Length)?,
                    None => [0.3; 3],
                };
                let step = DVec3::from_array(step.map(|x| f64::from(x as f32))).abs() / pitch;
                if !step.is_finite() || !threshold.is_finite() {
                    return Err("expected finite grid spacing and threshold".into());
                }
                // The minimum site interval is measured in voxels, not world units.
                if step.min_element() < 1e-4 {
                    return sockets::vectors(std::iter::empty::<[f64; 3]>(), Unit::Length);
                }
                for (center, value) in voxels {
                    if value < threshold {
                        continue;
                    }
                    // Half-open voxel bounds assign a boundary site exactly once.
                    let first = ((center - 0.5) / step).ceil();
                    let end = ((center + 0.5) / step).ceil();
                    let size = (end - first).to_array().map(|x| x as usize);
                    if size.contains(&0) {
                        continue;
                    }
                    charge(
                        points.len(),
                        size.into_iter().fold(1usize, usize::saturating_mul),
                    )?;
                    points.extend(z_fastest(size).map(|index| {
                        let p = first + DVec3::from_array(index.map(|x| x as f64));
                        site(p * step)
                    }));
                }
            }
            "random" if !grid => {
                let seed = args
                    .get("seed")
                    .map(elements::signed)
                    .transpose()?
                    .unwrap_or(0);
                let mut random = volume_random(seed as u32);
                let density = args.f64_or("density", 1.)?.max(0.);
                let rate = f64::from(density as f32) * (pitch.x * pitch.y * pitch.z);
                for (center, value) in voxels {
                    let expected = f64::from(value.max(0.)) * rate;
                    if !expected.is_finite() || expected > MAX_POINTS as f64 {
                        return Err("invalid or excessive volume density".into());
                    }
                    // Emit guaranteed sites before drawing for a fractional site.
                    // Draw even at zero density to keep later voxels in sync.
                    for i in 0..=expected as usize {
                        if i == expected as usize && random() >= expected.fract() {
                            break;
                        }
                        charge(points.len(), 1)?;
                        let [z, y, x] = [random(), random(), random()];
                        let p = center + DVec3::new(x, y, z) - 0.5;
                        points.push(site(p));
                    }
                }
            }
            _ => return Err("random distribution uses density and seed".into()),
        }
        return sockets::vectors(points.into_iter(), Unit::Length);
    }
    if op == Op::ScatterVolume {
        if ["mode", "density", "threshold", "spacing"]
            .iter()
            .any(|k| args.get(k).is_some())
        {
            return Err("count distribution only accepts seed".into());
        }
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
            let jitter = DVec3::from_array([0; 3].map(|_| spacing * (rng() - 0.5)));
            pts.push((point(index) + frame.offset(jitter)).to_array());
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
            frame
                .gradient([0, 1, 2].map(|axis| {
                    let [lo, hi] = adjacent(i, axis);
                    (field[hi] - field[lo]) / (spacing * if lo == i || hi == i { 1. } else { 2. })
                }))
                .to_array()
        };
        if op == Op::Gradient {
            return vector_list(
                &(0..n).map(|i| gradient(i, &samples)).collect::<Vec<_>>(),
                Unit::Number,
            );
        }
        let vectors = vector_values(args, "vectors")?.ok_or("expected vectors")?;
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
        // The world Hessian is B^-T H B^-1 / spacing^2. Contract its
        // diagonal for the Laplacian, including mixed terms under shear.
        let weights = DVec3::from_array(frame.dual.map(DVec3::length_squared));
        let trace = weights.x + weights.y + weights.z;
        let cross = [(0, 1), (1, 2), (0, 2)].map(|(j, k)| frame.dual[j].dot(frame.dual[k]));
        let relaxation = 1. / (2. * trace + cross.into_iter().map(f64::abs).sum::<f64>());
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
                let axes = [x, y, z];
                let diagonal =
                    || DVec3::from_array(axes.map(|[l, h]| samples[l] + samples[h] - 2. * c));
                let mixed = |j: usize, k: usize| {
                    let [l, h] = axes[j];
                    let [ll, lh] = adjacent(l, k);
                    let [hl, hh] = adjacent(h, k);
                    (samples[hh] + samples[ll] - samples[hl] - samples[lh]) * 0.25
                };
                let laplacian = || {
                    let mut value = weights.dot(diagonal());
                    for ((j, k), w) in [(0, 1), (1, 2), (0, 2)].into_iter().zip(cross) {
                        if w != 0. {
                            value += 2. * w * mixed(j, k);
                        }
                    }
                    value
                };
                next[i] = match mode {
                    Filter::Offset => c - amount,
                    Filter::Mean => (sum + c) / 7.,
                    Filter::Median => {
                        hood.sort_unstable_by(f64::total_cmp);
                        hood[3]
                    }
                    Filter::Laplacian => laplacian() / (spacing * spacing),
                    Filter::Smooth => c + amount * (sum / 6. - c),
                    Filter::Dilate => hood.into_iter().fold(c, f64::max),
                    Filter::Erode => hood.into_iter().fold(c, f64::min),
                    Filter::MeanCurvature | Filter::Fillet => {
                        // Restrict the finite difference Hessian to the tangent plane.
                        // The explicit time step scales with spacing squared, cancelling
                        // the world-unit denominator in the second differences.
                        let grad = frame.gradient(axes.map(|[l, h]| samples[h] - samples[l]));
                        if axes.iter().any(|pair| pair.contains(&i))
                            || grad.length_squared() <= f64::EPSILON * spacing * spacing
                        {
                            c
                        } else {
                            let normal = grad.normalize();
                            let u = normal.any_orthonormal_vector();
                            let v = normal.cross(u);
                            let v = frame.project(v);
                            let u = frame.project(u);
                            let d = diagonal();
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
                            c + amount * flow * relaxation
                        }
                    }
                    Filter::Poisson => {
                        if [x, y, z].iter().any(|pair| pair.contains(&i)) {
                            0.
                        } else {
                            c + (laplacian() - spacing * spacing * source.as_ref().unwrap()[i])
                                * relaxation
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
                    if (samples[i] <= 0.) != (frame.det < 0.) {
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
