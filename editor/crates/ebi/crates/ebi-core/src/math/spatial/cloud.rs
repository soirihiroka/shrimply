//! Isotropic particles and oriented Gaussian kernels. The same affine columns
//! drive spatial lookup and explicit GPU instancing of a unit prototype.
use super::*;
use rstar::{
    AABB, RTree,
    primitives::{GeomWithData, Rectangle},
};

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let pts = points_type(3, Unit::Length);
    let size = Type::list(LEN);
    let axes = points_type(3, Unit::Number);
    let angles = points_type(3, Unit::Angle);
    let kind = Type::string_choices(["points", "gaussian"]);
    let cloud = Type::record([
        ("points", pts.clone()),
        ("radii", size.clone()),
        ("kind", kind.clone()),
        ("scales", axes.clone()),
        ("rotations", angles.clone()),
        ("opacity", Type::list(NUM)),
        ("colors", Type::list(Type::Color)),
        ("matrices", Type::list(Type::vec(Type::vec(NUM, 3), 4))),
    ]);
    let mut params = if op == Op::Cloud {
        vec![("points", pts.clone(), true)]
    } else {
        vec![("cloud", cloud.clone(), true)]
    };
    match op {
        Op::SampleCloud => {
            params.push(("points", pts, true));
            return (params, Type::list(NUM));
        }
        Op::CloudRadius => params.push(("selection", Type::list(Type::Bool), false)),
        Op::Cloud | Op::CloudType => {
            params.extend([
                ("kind", kind, op == Op::CloudType),
                ("rotations", angles, false),
                ("scales", axes, false),
                ("opacity", Type::list(NUM), false),
                ("colors", Type::list(Type::Color), false),
            ]);
        }
        _ => unreachable!(),
    }
    if op != Op::CloudType {
        params.extend([("radius", LEN, false), ("radii", size, false)])
    }
    (params, cloud)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let source = if op == Op::Cloud {
        a
    } else {
        Args::new(a.fields("cloud")?)
    };
    let n = source.list("points")?.len();
    if !(1..=MAX_POINTS).contains(&n) {
        return Err(format!("expected 1 to {MAX_POINTS} particles"));
    }
    let kind = a.str_or("kind", source.str_or("kind", "points")?)?;
    let gaussian = match kind {
        "gaussian" => true,
        "points" => false,
        _ => return Err("unknown cloud type".into()),
    };
    let column = |key: &str| -> Result<_, String> {
        let (new, old) = (a.opt_list(key)?, source.opt_list(key)?);
        if [new, old].into_iter().flatten().any(|v| v.len() != n) {
            return Err(format!("expected one {key} value per particle"));
        }
        Ok(new.or(old))
    };
    let opacity = column("opacity")?;
    if op == Op::SampleCloud {
        let samples = read_points::<3>(a.req("points")?, Unit::Length)?;
        reserve(point_cost(2 * n + samples.len()))?;
        let matrices = column("matrices")?.ok_or("missing cloud matrices")?;
        let mut kernels = Vec::with_capacity(n);
        // A spherical kernel has compact support. Discard Gaussian tails outside 4 sigma.
        let cutoff = if gaussian { 4. } else { 1. };
        for (i, v) in matrices.iter().enumerate() {
            let m = super::super::mesh_shader::model(Some(v))?;
            let c = m.w_axis.truncate();
            // Project the unit ball onto each world axis.
            let r = DVec3::from_array(
                m.to_affine_rows()
                    .map(|[x, y, z, _]| (x * x + y * y + z * z).sqrt()),
            ) * cutoff;
            let inv = m.inverse();
            if !inv.to_affine_rows().iter().flatten().all(|v| v.is_finite()) {
                return Err("singular point cloud transform".into());
            }
            let alpha = opacity.map_or(Ok(1.), |xs| super::super::to_f64(xs[i].number()?.value))?;
            kernels.push(GeomWithData::new(
                Rectangle::from_corners((c - r).to_array(), (c + r).to_array()),
                (inv, alpha),
            ));
        }
        let tree = RTree::bulk_load(kernels);
        let mut output = Vec::with_capacity(samples.len());
        let mut work = 0;
        for p in samples {
            let mut value = 0.;
            for entry in tree.locate_in_envelope_intersecting(AABB::from_point(p)) {
                work += 1;
                if work == 1024 {
                    reserve(NativeCost {
                        work: work * 32,
                        bytes: 0,
                        output_bytes: 0,
                    })?;
                    work = 0
                }
                let (inv, alpha) = &entry.data;
                let d = inv.transform_point3(DVec3::from_array(p)).length_squared();
                if d <= cutoff * cutoff {
                    value += alpha * if gaussian { (-0.5 * d).exp() } else { 1. };
                }
            }
            output.push(value);
        }
        return numbers(output, Unit::Number);
    }
    reserve(point_cost(10 * n))?;
    let centers = read_points::<3>(source.req("points")?, Unit::Length)?;
    let colors = if column("colors")?.is_some() {
        a.get("colors")
            .or_else(|| source.get("colors"))
            .unwrap()
            .clone()
    } else {
        Value::List(vec![Value::Color(crate::Color::parse("white")?); n].into())
    };
    let radii = column("radii")?;
    if a.get("radius").is_some() && a.get("radii").is_some()
        || op == Op::CloudRadius && a.get("radius").is_none() && a.get("radii").is_none()
    {
        return Err("specify radius or radii".into());
    }
    let selected = topology::mask(a, n)?;
    let radius = a.positive_f64("radius", 1.)?;
    let scales = column("scales")?;
    let rotations = column("rotations")?;
    let mut sizes = Vec::with_capacity(n);
    let mut axes = Vec::with_capacity(n);
    let mut angles = Vec::with_capacity(n);
    let mut alphas = Vec::with_capacity(n);
    let mut matrices = Vec::with_capacity(n);
    for (i, p) in centers.into_iter().enumerate() {
        let r = if !selected[i] {
            super::super::to_f64(source.list("radii")?[i].number()?.value)?
        } else if a.get("radius").is_some() {
            radius
        } else {
            radii.map_or(Ok(radius), |xs| super::super::to_f64(xs[i].number()?.value))?
        };
        let s = scales.map_or(Ok([1.; 3]), |xs| read_vector(&xs[i], Unit::Number))?;
        let rot = rotations.map_or(Ok([0.; 3]), |xs| read_vector(&xs[i], Unit::Angle))?;
        let alpha = opacity.map_or(Ok(1.), |xs| super::super::to_f64(xs[i].number()?.value))?;
        if r <= 0. || s.iter().any(|&x| x <= 0.) || !(0. ..=1.).contains(&alpha) {
            return Err("expected positive particle radii and axes, opacity in [0,1]".into());
        }
        let (scale, q) = if gaussian {
            (DVec3::from_array(s) * r, instances::rotation(rot))
        } else {
            (DVec3::splat(r), DQuat::IDENTITY)
        };
        matrices.push(DMat4::from_scale_rotation_translation(
            scale,
            q,
            DVec3::from_array(p),
        ));
        sizes.push(r);
        axes.push(s);
        angles.push(rot);
        alphas.push(alpha);
    }
    Ok(Value::record([
        ("points", source.req("points")?.clone()),
        ("kind", Value::String(kind.into())),
        ("radii", numbers(sizes, Unit::Length)?),
        ("scales", vector_list(&axes, Unit::Number)?),
        ("rotations", vector_list(&angles, Unit::Angle)?),
        ("opacity", numbers(alphas, Unit::Number)?),
        ("colors", colors),
        (
            "matrices",
            super::super::mesh_shader::models_value(&matrices)?,
        ),
    ]))
}
