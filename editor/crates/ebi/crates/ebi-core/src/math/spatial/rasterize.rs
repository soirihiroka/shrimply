//! Deposit independent point fields into the same finite, x-fastest grid.
use super::*;
use std::collections::BTreeMap;

define_string_enum! {
    #[derive(Clone, Copy)]
    pub enum Kernel ("point kernel") {
        Constant => "constant", Linear => "linear", Quadratic => "quadratic", Cubic => "cubic",
    }
}

const CHANNELS: [(&str, Unit); 2] = [("vectors", Unit::Number), ("velocities", Unit::Length)];

pub(super) fn signature() -> (Vec<(&'static str, Type, bool)>, Type) {
    let mut args = vec![
        ("points", points_type(3, Unit::Length), false),
        ("origin", Type::vec(LEN, 3), true),
        ("spacing", LEN, true),
        ("basis", grid_frame::basis_type(), false),
        ("size", Type::vec(NUM, 3), true),
        ("values", strands::field_type(NUM), false),
        ("kernel", Kernel::ty(), false),
    ];
    args.extend(CHANNELS.map(|(key, unit)| (key, points_type(3, unit), false)));
    args.extend([
        ("geometry", Type::Unknown, false),
        ("domain", Type::string_choices(context::DOMAINS), false),
    ]);
    (args, volume::field_type())
}

pub(super) fn checked_result(
    op: Op,
    args: &BTreeMap<String, Type>,
    result: Type,
) -> Result<Type, String> {
    let captured = args.contains_key("geometry");
    if captured == args.contains_key("points") {
        return Err("supply exactly one of geometry or points".into());
    }
    if args.contains_key("domain") && !captured {
        return Err("domain requires captured geometry".into());
    }
    if captured {
        read_geometry::checked_result(Op::InputPosition, args, Type::Unknown)?;
    }
    if matches!(op, Op::Density | Op::SdfPoints)
        && !args.contains_key("radius")
        && !matches!(args.get("geometry"), Some(Type::Record(g)) if g.contains_key("radii"))
    {
        return Err("supply radius or geometry with captured radii".into());
    }
    if op != Op::Rasterize {
        return Ok(result);
    }
    // Scalar consumers require the exact grid record. Keep additional
    // channels beside the grid so it can flow directly into those sockets.
    if !CHANNELS.iter().any(|(key, _)| args.contains_key(*key)) {
        return Ok(result);
    }
    let mut output = BTreeMap::from([("volume".into(), result)]);
    for (key, unit) in CHANNELS {
        if args.contains_key(key) {
            output.insert(key.into(), points_type(3, unit));
        }
    }
    Ok(Type::Record(output))
}

// Evaluate positions on the consumer's domain before entering the grid
// kernels. The capture stays immutable and can feed multiple grids.
pub(super) fn resolve(
    op: Op,
    a: Args<'_>,
    reserve: &mut impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<ArgMap, String> {
    if let Some(domain) = a.opt_str("domain")? {
        let g = a.fields("geometry")?;
        geometry_domain::validate_domain(elements::source(|k| g.contains_key(k))?, domain)?;
    }
    let mut resolved = a.map.clone();
    let points = read_geometry::evaluate(Op::InputPosition, a, reserve)?;
    resolved.insert("points".into(), points);
    if matches!(op, Op::Density | Op::SdfPoints) && a.get("radius").is_none() {
        let radii = a
            .fields("geometry")?
            .get("radii")
            .ok_or("missing captured radii")?;
        resolved.insert("radius".into(), radii.clone());
    }
    Ok(resolved)
}

impl Kernel {
    // Cardinal B-splines centered at the voxel, with half-way ties going
    // to the lower index for the piecewise constant kernel.
    pub(super) fn weight(self, delta: f64) -> f64 {
        let x = delta.abs();
        match self {
            Self::Constant => f64::from(delta > -0.5 && delta <= 0.5),
            Self::Linear => (1. - x).max(0.),
            Self::Quadratic if x < 0.5 => 0.75 - x * x,
            Self::Quadratic => 0.5 * (1.5 - x).max(0.).powi(2),
            Self::Cubic if x < 1. => (4. + x * x * (3. * x - 6.)) / 6.,
            Self::Cubic => (2. - x).max(0.).powi(3) / 6.,
        }
    }
}

pub(super) fn evaluate(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let points = a.list("points")?;
    let count = points.len();
    if count > MAX_POINTS {
        return Err("too many rasterization points".into());
    }
    let layout = volume::Layout::new(a)?;
    let [nx, ny, nz] = layout.dims;
    let n = layout.count;
    let kernel = Kernel::parse(a.str_or("kernel", "linear")?)?;
    let radius = match kernel {
        Kernel::Constant | Kernel::Linear => 1usize,
        Kernel::Quadratic | Kernel::Cubic => 2,
    };
    let channels = CHANNELS
        .iter()
        .filter(|(key, _)| a.opt(key).is_some())
        .count();
    let extent = (2 * radius + 1).pow(3);
    reserve(NativeCost {
        work: count * (32 + extent * (3 + 6 * channels)) + n * (2 + 3 * channels),
        bytes: n * (size_of::<f64>() + size_of::<bool>())
            + (count + n) * channels * size_of::<[f64; 3]>(),
        ..point_cost(n * (1 + channels))
    })?;
    let (column, constant) = match a.opt("values") {
        Some(Value::List(_)) => (guides::column(a, "values", count)?, 0.),
        _ => (None, a.f64_unit_or("values", Unit::Number, 1.)?),
    };
    let mut fields = Vec::with_capacity(channels);
    for (key, unit) in CHANNELS {
        if let Some(input) = a.opt(key) {
            let data = read_points::<3>(input, unit)?;
            if data.len() != count {
                return Err(format!("expected one {key} entry per point"));
            }
            fields.push((key, unit, data, vec![[0.; 3]; n]));
        }
    }
    let mut values = vec![0.; n];
    let mut active = vec![false; n];
    for (i, point) in points.iter().enumerate() {
        let p = layout.voxel(DVec3::from_array(read_vector(point, Unit::Length)?));
        let scalar = column.map_or(Ok(constant), |v| guides::scalar(&v[i]))?;
        // The active halo includes zero-weight samples on both sides of
        // floor(p). Clip at the requested bounds without redistributing mass.
        let axis = |x: f64, size: usize| {
            let start = x.floor() - radius as f64;
            let mut weights = [0.; 5];
            let lo = start.clamp(0., size as f64) as usize;
            let hi = (start + (2 * radius + 1) as f64).clamp(0., size as f64) as usize;
            for j in lo..hi {
                weights[j - lo] = kernel.weight(x - j as f64);
            }
            (lo..hi).zip(weights)
        };
        let xs = axis(p.x, nx);
        let ys = axis(p.y, ny);
        for (z, wz) in axis(p.z, nz) {
            for (y, wy) in ys.clone() {
                let base = nx * (y + ny * z);
                for (x, wx) in xs.clone() {
                    let j = base + x;
                    active[j] = true;
                    let weight = wx * wy * wz;
                    if weight == 0. {
                        continue;
                    }
                    values[j] += weight * scalar;
                    for (_, _, source, target) in &mut fields {
                        for (out, v) in target[j].iter_mut().zip(source[i]) {
                            *out += weight * v;
                        }
                    }
                }
            }
        }
    }
    let grid = volume::grid(a, values, &active, 0.)?;
    if fields.is_empty() {
        return Ok(grid);
    }
    let mut output = OrdMap::new();
    output.insert("volume".into(), grid);
    for (key, unit, _, data) in fields {
        output.insert(key.into(), vector_list(&data, unit)?);
    }
    Ok(Value::Record(output))
}
