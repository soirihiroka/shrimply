//! Deterministic surface sampling, placement, and point dynamics.
use super::*;
use rstar::RTree;

pub(super) fn samples_type() -> Type {
    Type::record([
        ("points", points_type(3, Unit::Length)),
        ("normals", points_type(3, Unit::Number)),
        ("faces", Type::list(NUM)),
        ("barycentric", points_type(3, Unit::Number)),
        ("ids", Type::list(NUM)),
    ])
}

pub(super) fn random_stream(a: Args<'_>) -> Result<impl FnMut() -> f64, String> {
    let mut seed = u32::try_from(a.usize_or("seed", 0)?).map_err(|_| "seed must fit in 32 bits")?;
    Ok(move || {
        seed = seed.wrapping_add(1);
        f64::from(panko::math::noise::mix_bits(seed)) / (f64::from(u32::MAX) + 1.)
    })
}

pub(super) fn landscape(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let (scale, bed) = super::super::projection::Landscape::read_terrain(a, a)?;
    let (sites, world) = match (a.opt_list("sites")?, a.opt_list("points")?) {
        (Some(s), None) => (s, false),
        (None, Some(p)) => (p, true),
        _ => return Err("choose either terrain sites or world points".into()),
    };
    let offsets = guides::column(a, "offsets", sites.len())?;
    if sites.len() > MAX_POINTS {
        return Err(format!("expected at most {MAX_POINTS} landscape sites"));
    }
    let radius = a.positive_f64("normal_radius", f64::from(scale * bed.relief[0]))? as f32 / scale;
    if !radius.is_normal() || radius > 32768. {
        return Err("invalid landscape normal radius".into());
    }
    // One center and four secant samples, each with at most three
    // refinement steps and six octaves of recursive displacement.
    let mut cost = point_cost(sites.len() * 2);
    cost.work = sites.len() * 5 * 3 * 6;
    cost.bytes = sites.len() * 2 * size_of::<[f64; 3]>();
    reserve(cost)?;
    let mut points = Vec::with_capacity(sites.len());
    let mut normals = Vec::with_capacity(sites.len());
    let unit = f64::from(scale);
    for (i, site) in sites.iter().enumerate() {
        // Ebi world coordinates run south, east, up. Project vertically
        // after lateral offsets, then apply the offset's height above the bed.
        let [ds, de, up] = offsets.map_or(Ok([0.; 3]), |o| read_vector(&o[i], Unit::Length))?;
        let [south, east] = if world {
            let [s, e, _] = read_vector(site, Unit::Length)?;
            [s + ds, e + de]
        } else {
            let [x, y] = read_vector(site, Unit::Number)?;
            [-y * unit + ds, x * unit + de]
        };
        // Only the shader-matched terrain evaluator needs single precision.
        let (x, y) = ((east / unit) as f32, (-south / unit) as f32);
        if ![x, y].iter().all(|v| v.abs() <= 32768.) {
            return Err("invalid landscape site".into());
        }
        let z = bed.height(x, y, 0.);
        let n = bed.normal(x, y, radius);
        if !n.is_finite() || !z.is_finite() {
            return Err("landscape sample exceeds numeric precision".into());
        }
        points.push([south, east, f64::from(z) * unit + up]);
        normals.push([-n.y, n.x, n.z].map(f64::from));
    }
    Ok(Value::record([
        ("points", vector_list(&points, Unit::Length)?),
        ("normals", vector_list(&normals, Unit::Number)?),
    ]))
}

// Preserve the original weighted count/density stream for direct mesh calls.
pub(super) fn uses_density_fields(has: impl Fn(&str) -> bool) -> bool {
    [
        "geometry",
        "network",
        "mode",
        "density_max",
        "density_domain",
        "selection_domain",
    ]
    .into_iter()
    .any(has)
}

fn density_fields(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if a.get("count").is_some() || a.get("weights").is_some() {
        return Err(
            "count and weights require direct mesh sampling without a distribution mode".into(),
        );
    }
    let has_spacing = ["min_distance", "density_max", "density_factors"]
        .into_iter()
        .any(|key| a.get(key).is_some());
    let mode = a.str_or("mode", if has_spacing { "poisson" } else { "random" })?;
    let poisson =
        match mode {
            "poisson" if a.get("density").is_none() => {
                let max = a.f64_in("density_max", 0., f32::MAX.into(), 10.)? as f32;
                let distance = a.nonnegative_f64_unit("min_distance", Unit::Length, 0.)? as f32;
                if !(distance * distance).is_finite() {
                    return Err("minimum distance exceeds sampling precision".into());
                }
                Some((max, distance))
            }
            "random" if !has_spacing => None,
            _ => return Err(
                "random uses density, poisson uses density_max, density_factors and min_distance"
                    .into(),
            ),
        };
    let seed = a
        .opt("seed")
        .map(elements::signed)
        .transpose()?
        .unwrap_or(0);
    let smooth = a.bool_or("smooth", true)?;
    let order = instances::order(a)?;
    let density_domain = a.str_or("density_domain", "corner")?;
    let selection_domain = a.str_or("selection_domain", "corner")?;
    let edges = density_domain == "edge" || selection_domain == "edge";
    let (mesh, graph, _) = topology::mesh_graph(a, edges, &mut reserve)?;
    let graph = std::cell::LazyCell::new(|| graph);
    let corners = mesh.faces.len() * 3;
    let mut column = |name: &str, domain: &str, default: Value| -> Result<Value, String> {
        let count = attributes::size(&mesh, &graph, domain)?;
        let Some(value @ Value::List(_)) = a.opt(name) else {
            return Ok(a.opt(name).cloned().unwrap_or(default));
        };
        if domain != "corner" {
            reserve(NativeCost {
                work: count + corners * 3,
                bytes: (count + corners) * size_of::<[f64; 4]>()
                    + corners * size_of::<(usize, Value)>(),
                output_bytes: 0,
            })?;
        }
        attributes::adapt(&mesh, &graph, value, domain, "corner")
    };
    let rate = if poisson.is_some() {
        column("density_factors", density_domain, Value::scalar(1))?
    } else {
        column("density", density_domain, Value::scalar(10))?
    };
    let mask = column("selection", selection_domain, Value::Bool(true))?;
    fn at(field: &Value, i: usize) -> &Value {
        match field {
            Value::List(values) => &values[i],
            value => value,
        }
    }
    reserve(NativeCost {
        work: corners * 3,
        bytes: corners * size_of::<f32>(),
        output_bytes: 0,
    })?;
    let mut density = vec![[0.; 3]; mesh.faces.len()];
    for (i, dst) in density.iter_mut().flatten().enumerate() {
        if at(&mask, i).boolean()? {
            let rate = guides::scalar(at(&rate, i))? as f32;
            if !rate.is_finite() {
                return Err("density exceeds sampling precision".into());
            }
            *dst = rate.max(0.);
        }
    }
    let sites = face_sites::generate(&mesh, seed, &density, poisson, &mut reserve)?;
    let n = sites.len();
    let mut cost = point_cost(7 * n);
    cost.work += n * 24;
    cost.bytes = n * size_of::<DVec3>();
    if smooth && n > 0 {
        cost.work += corners * 12;
        cost.bytes +=
            mesh.points.len() * size_of::<(DVec3, bool)>() + mesh.faces.len() * size_of::<DVec3>();
    }
    reserve(cost)?;
    let (normals, rotations) = scatter_frames::frames(&mesh, &sites, smooth, order)?;
    let mut out = OrdMap::new();
    out.insert("normals".into(), normals);
    out.insert("rotations".into(), rotations);
    out.insert(
        "points".into(),
        sockets::vectors(sites.iter().map(|s| s.position), Unit::Length)?,
    );
    out.insert(
        "barycentric".into(),
        sockets::vectors(sites.iter().map(|s| s.weights), Unit::Number)?,
    );
    out.insert(
        "ids".into(),
        Value::List(crate::List::typed(
            NUM,
            sites.iter().map(|s| Value::scalar(s.id as i64)).collect(),
        )),
    );
    out.insert(
        "faces".into(),
        topology::indices(sites.iter().map(|s| s.face)),
    );
    out.insert(
        "radii".into(),
        Value::List(crate::List::typed(
            LEN,
            vec![Value::length(network::default_radius()); n],
        )),
    );
    surface::transfer(
        Op::Distribute,
        a,
        &mesh,
        &graph,
        sites.iter().map(|s| Some((s.face, s.weights))),
        &mut out,
        &mut reserve,
    )?;
    Ok(Value::Record(out))
}

pub(super) fn distribute(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if uses_density_fields(|key| a.get(key).is_some()) {
        return density_fields(a, reserve);
    }
    let mesh = geometry::Mesh::read(a.req("mesh")?)?;
    let order = instances::order(a)?;
    let requested = a.opt_usize_in("count", 1, MAX_POINTS)?;
    if requested.is_some() == a.get("density").is_some() {
        return Err("choose count or density per square point".into());
    }
    let density = a.f64_in("density", 0., f64::MAX, 0.)?;
    let selection = topology::mask(a, mesh.faces.len())?;
    let factors = a
        .get("density_factors")
        .map(attributes::scalars)
        .transpose()?;
    if let Some(values) = &factors
        && (values.len() != mesh.points.len() || values.iter().any(|x| !(0. ..=1.).contains(x)))
    {
        return Err("density_factors must contain one value in [0,1] per vertex".into());
    }
    let source = Args::new(a.fields("mesh")?);
    let mut shading = if a.bool_or("smooth", true)? {
        read_points::<3>(source.req("normals")?, Unit::Number)?
    } else {
        Vec::new()
    };
    if !shading.is_empty() {
        if shading.len() != mesh.points.len() {
            return Err("expected one normal per vertex".into());
        }
        let matrix = super::super::mesh_shader::model(source.get("model"))?
            .inverse()
            .transpose();
        for v in &mut shading {
            *v = matrix
                .transform_point3(DVec3::from_array(*v))
                .try_normalize()
                .ok_or("invalid vertex normal")?
                .to_array();
        }
    }
    let distance = a.nonnegative_f64_unit("min_distance", Unit::Length, 0.)?;
    let weights = a.opt_list("weights")?;
    if weights.is_some_and(|v| v.len() != mesh.faces.len()) {
        return Err("weights must match the face count".into());
    }
    let mut rng = random_stream(a)?;
    let mut targets = Vec::new();
    // The interpolant is bounded by the largest corner. Thin a proposal
    // distribution proportional to that bound, skipping empty areas entirely.
    let bound = |i: usize| {
        factors.as_ref().map_or(1., |f| {
            let [u, v, w] = mesh.faces[i];
            f[u].max(f[v]).max(f[w])
        })
    };
    let mut total = 0.;
    let mut cdf = Vec::with_capacity(mesh.faces.len());
    let face = |i: usize| mesh.faces[i].map(|j| DVec3::from_array(mesh.points[j]));
    for (i, selected) in selection.into_iter().enumerate() {
        let [p, q, r] = face(i);
        let weight = weights.map_or(Ok(1.), |v| super::super::to_f64(v[i].number()?.value))?;
        if weight < 0. {
            return Err("face weights cannot be negative".into());
        }
        let area = if selected {
            (q - p).cross(r - p).length() * weight * 0.5
        } else {
            0.
        };
        let area = area * bound(i);
        if requested.is_none() {
            let samples = (area * density + rng()).floor();
            if !samples.is_finite() || samples > (MAX_POINTS - targets.len()) as f64 {
                return Err("density exceeds point limit".into());
            }
            targets.extend(std::iter::repeat_n(i, samples as usize));
        } else {
            total += area;
            cdf.push(total);
        }
    }
    if !total.is_finite() {
        return Err("nonfinite weighted area".into());
    }
    let count = requested.filter(|_| total > 0.).unwrap_or(targets.len());
    let attempts = if requested.is_some() && (distance > 0. || factors.is_some()) {
        count * 16
    } else {
        count
    };
    let mut cost = point_cost(count * 6);
    cost.work = mesh.faces.len() + attempts * 32;
    reserve(cost)?;
    let mut rotations = Vec::with_capacity(count);
    let mut tree = RTree::new();
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut bary = Vec::new();
    let mut ids = Vec::new();
    let mut faces = Vec::new();
    'candidate: for id in 0..attempts {
        let index = if let Some(&target) = targets.get(id) {
            target
        } else {
            let target = rng() * total;
            cdf.partition_point(|&end| end <= target).min(cdf.len() - 1)
        };
        let [p, q, r] = face(index);
        let t = rng().sqrt();
        let v = t * rng();
        let weights = [1. - t, t - v, v];
        let [i, j, k] = mesh.faces[index];
        let blend = |x, y, z| weights[0] * x + weights[1] * y + weights[2] * z;
        if let Some(f) = &factors
            && rng() * bound(index) >= blend(f[i], f[j], f[k])
        {
            continue;
        }
        let interpolate =
            |x: DVec3, y: DVec3, z: DVec3| x * weights[0] + y * weights[1] + z * weights[2];
        let pos = interpolate(p, q, r);
        if distance > 0. {
            if tree
                .locate_within_distance(pos.to_array(), distance * distance)
                .next()
                .is_some()
            {
                continue 'candidate;
            }
            tree.insert(pos.to_array());
        }
        positions.push(pos.to_array());
        let normal = if shading.is_empty() {
            None
        } else {
            let [a, b, c] = [i, j, k].map(|index| DVec3::from_array(shading[index]));
            interpolate(a, b, c).try_normalize()
        }
        .unwrap_or_else(|| (q - p).cross(r - p).normalize());
        rotations.push(scatter_frames::rotation(normal, order));
        normals.push(normal.to_array());
        bary.push(weights);
        ids.push(Value::scalar(id as u64));
        faces.push(Value::scalar(index as u64));
        if positions.len() == count {
            break;
        }
    }
    Ok(Value::record([
        ("points", vector_list(&positions, Unit::Length)?),
        ("normals", vector_list(&normals, Unit::Number)?),
        ("rotations", vector_list(&rotations, Unit::Angle)?),
        ("barycentric", vector_list(&bary, Unit::Number)?),
        ("ids", Value::List(ids.into())),
        ("faces", Value::List(faces.into())),
    ]))
}
