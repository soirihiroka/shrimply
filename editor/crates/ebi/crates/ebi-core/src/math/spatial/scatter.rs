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

pub(super) fn distribute(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mesh = geometry::Mesh::read(a.req("mesh")?)?;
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
        let (x, y, z) = DQuat::from_rotation_arc(DVec3::Z, normal).to_euler(EulerRot::XYZ);
        rotations.push([x, y, z].map(f64::to_degrees));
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
