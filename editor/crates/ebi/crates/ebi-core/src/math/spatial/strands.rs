//! Seeded strand ribbons with fixed segment lengths and local root frames.
use super::scatter::random_stream;
use super::*;

pub(super) fn generate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let roots = a.list("roots")?;
    if roots.is_empty() {
        return Err("Strands3D needs at least one root".into());
    }
    let count = a.usize_in("count", 1, u16::MAX as usize, 1)?;
    let segments = a.usize_in("segments", 1, MAX_RESOLUTION, 5)?;
    let strands = roots.len().saturating_mul(count);
    let ribbon = op == Op::Strands;
    let spikelets = a.usize_in("spikelets", 0, MAX_RESOLUTION, 0)?;
    let vertices =
        strands.saturating_mul((1 + usize::from(ribbon)) * (segments + 1) + 7 * spikelets);
    if vertices > MAX_POINTS {
        return Err("Strands3D exceeds the mesh vertex limit".into());
    }
    let faces = if ribbon {
        strands * (2 * segments + 5 * spikelets)
    } else {
        0
    };
    let textured = a.opt("texture").is_some();
    reserve(point_cost(
        vertices + faces + if textured { vertices } else { 0 },
    ))?;
    let length = a.positive_f64("length", 0.)?;
    let width = a.positive_f64("width", 1.)?;
    let radius = a.nonnegative_f64_unit("clump_radius", Unit::Length, 0.)?;
    let spread = a.nonnegative_f64_unit("spread", Unit::Number, 0.25)?;
    let bend = a.nonnegative_f64_unit("bend", Unit::Number, 0.5)?;
    let droop = a.nonnegative_f64_unit("droop", Unit::Number, 0.)?;
    let twist = a.f64_or("blade_twist", 0.)?;
    let taper = a.f64_in("taper", 0., 1., 0.96)?;
    let variation = a.f64_in("variation", 0., 1., 0.2)?;
    let vector = |name, unit, fallback| {
        a.get(name)
            .map(|v| read_vector::<3>(v, unit).map(DVec3::from_array))
            .transpose()
            .map(|v| v.unwrap_or(fallback))
    };
    let wind = vector("wind", Unit::Length, DVec3::ZERO)?;
    let axis = vector("direction", Unit::Number, DVec3::Z)?
        .try_normalize()
        .ok_or("Strands3D direction must be nonzero")?;
    let axes = a.opt_list("directions")?;
    if axes.is_some_and(|v| v.len() != roots.len() || a.get("direction").is_some()) {
        return Err("provide a single direction or one direction per root".into());
    }
    let clump = a.f64_in("clump", 0., 1., 0.)?;
    let frizz = a.nonnegative_f64_unit("frizz", Unit::Number, 0.)?;
    let curl = a.f64_or("curl", 0.)?;
    let mut random = random_stream(a)?;
    let guides = a.opt_list("guides")?;
    if guides.is_some_and(|v| v.is_empty()) {
        return Err("guides must contain curves".into());
    }
    let mut paths = Vec::new();
    if let Some(items) = guides {
        let mut cost = point_cost(items.len().saturating_mul(segments + 1));
        cost.work = cost.work.saturating_add(
            items
                .len()
                .saturating_mul(roots.len())
                .saturating_mul(segments),
        );
        reserve(cost)?;
        for item in items {
            if item.list()?.len() != segments + 1 {
                return Err("each guide must have segments + 1 points".into());
            }
            let guide = read_points(item, Unit::Length)?
                .into_iter()
                .map(DVec3::from_array)
                .collect::<Vec<_>>();
            let directions = guide
                .windows(2)
                .map(|p| {
                    (p[1] - p[0])
                        .try_normalize()
                        .ok_or("guide has repeated vertices")
                })
                .collect::<Result<Vec<_>, _>>()?;
            paths.push((guide[0], directions));
        }
    }
    let mut curves = Vec::with_capacity(if ribbon { 0 } else { strands });
    let mut points = Vec::with_capacity(if ribbon { vertices } else { segments + 1 });
    let mut triangles = Vec::with_capacity(faces);
    let mut uvs = Vec::new();
    for (index, root) in roots.iter().enumerate() {
        let origin = DVec3::from_array(read_vector(root, Unit::Length)?);
        let axis = if let Some(directions) = axes {
            DVec3::from_array(read_vector(&directions[index], Unit::Number)?)
                .try_normalize()
                .ok_or("zero root direction")?
        } else {
            axis
        };
        let side = axis.any_orthonormal_vector();
        let forward = axis.cross(side);
        let mut comb = vec![axis; segments];
        if !paths.is_empty() {
            comb.fill(DVec3::ZERO);
            for (base, tangents) in &paths {
                let weight = 1. / origin.distance_squared(*base).max(1e-12);
                for (t, d) in comb.iter_mut().zip(tangents) {
                    *t += *d * weight;
                }
            }
            for t in &mut comb {
                *t = t.try_normalize().ok_or("opposite guide directions")?;
            }
        }
        for _ in 0..count {
            let (sin, cos) = (TAU * random()).sin_cos();
            let radial = side * cos + forward * sin;
            let distance = random().sqrt();
            let mut center = origin + radial * (radius * distance);
            let size = 1. - variation * random();
            let step = length * size / segments as f64;
            let perpendicular = axis.cross(radial);
            let mut lateral = perpendicular;
            let mut last = axis;
            let start = points.len();
            for i in 0..=segments {
                if i > 0 {
                    let mid = (i as f64 - 0.5) / segments as f64;
                    let (s, c) = (TAU * curl * mid).sin_cos();
                    let outward = radial * c + perpendicular * s;
                    let flyaway = frizz * (2. * random() - 1.);
                    let slope = outward
                        * (distance * (spread + bend * mid) * (1. - clump * mid) + flyaway)
                        + (wind - radial * (radius * clump * distance)) * (2. * mid / length);
                    // Gravity acts most strongly near unsupported tips and on longer blades.
                    let gravity = axis * (droop * mid * mid * size * size);
                    let tangent = (comb[i - 1] + slope - gravity)
                        .try_normalize()
                        .ok_or("Strands3D forces cancel growth direction")?;
                    if ribbon {
                        lateral = DQuat::from_rotation_arc(last, tangent) * lateral;
                        if twist != 0. {
                            lateral = DQuat::from_axis_angle(
                                tangent,
                                TAU * twist * cos / segments as f64,
                            ) * lateral;
                        }
                        last = tangent;
                    }
                    center += tangent * step;
                }
                if !ribbon {
                    points.push(center.to_array());
                    continue;
                }
                let t = i as f64 / segments as f64;
                push_pair(
                    &mut points,
                    &mut triangles,
                    center,
                    lateral * (width * size * 0.5 * (1. - taper * t)),
                    i,
                );
            }
            if !ribbon {
                curves.push(vector_list(&points, Unit::Length)?);
                points.clear();
                continue;
            }
            if textured {
                append_uvs(&mut uvs, segments, taper);
            }
            // Interpolate the upper culm after bending so the seed heads move with it.
            let end = points.len();
            for j in 0..spikelets {
                let f = (j as f64 + 0.5) / spikelets as f64;
                let segment = (0.7 + 0.3 * f) * segments as f64;
                let k = start + 2 * segment.floor() as usize;
                let mid = |i: usize| {
                    let left = DVec3::from_array(points[i]);
                    if i + 1 == end {
                        left
                    } else {
                        (left + DVec3::from_array(points[i + 1])) * 0.5
                    }
                };
                let (root, next) = (mid(k), mid(k + 2));
                let base = root.lerp(next, segment.fract());
                let tangent = (next - root)
                    .try_normalize()
                    .ok_or("zero-length seed stem")?;
                let edge = DVec3::from_array(points[k + 1]) - DVec3::from_array(points[k]);
                let across = tangent
                    .cross(edge)
                    .try_normalize()
                    .unwrap_or_else(|| tangent.any_orthonormal_vector());
                let (a, b) = (j as f64 * 2.399963229728653 + sin).sin_cos();
                let side = across.cross(tangent) * a + across * b;
                let extent = length * size;
                let tip =
                    base + (tangent * (0.053 + 0.034 * a) + side * (0.108 - 0.081 * f)) * extent;
                let half = tangent.cross(side) * (width * size);
                for (i, (p, w)) in [
                    (base, 0.113),
                    (tip, 0.075),
                    (tip + tangent * (0.007 * extent), 0.62),
                    (tip + tangent * (0.023 * extent), 0.),
                ]
                .into_iter()
                .enumerate()
                {
                    push_pair(&mut points, &mut triangles, p, half * w, i);
                }
                if textured {
                    append_uvs(&mut uvs, 3, 1.);
                }
            }
        }
    }
    if !ribbon {
        return Ok(Value::List(curves.into()));
    }
    finish_ribbons(
        geometry::Mesh {
            points,
            faces: triangles,
            uvs,
        },
        a,
        reserve,
    )
}

fn finish_ribbons(
    mesh: geometry::Mesh,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if !a.bool_or("smooth", false)? {
        return mesh.finish(a.map);
    }
    reserve(point_cost(mesh.points.len() + mesh.faces.len()))?;
    let mut style = a.map.clone();
    modeling::smooth_normals(&mesh, &mut style)?;
    mesh.finish(&style)
}

fn push_pair(
    points: &mut Vec<[f64; 3]>,
    triangles: &mut Vec<[usize; 3]>,
    center: DVec3,
    half: DVec3,
    i: usize,
) {
    let k = points.len();
    points.push((center - half).to_array());
    if half != DVec3::ZERO {
        points.push((center + half).to_array());
    }
    if i != 0 {
        triangles.push([k - 2, k - 1, k]);
        if half != DVec3::ZERO {
            triangles.push([k, k - 1, k + 1]);
        }
    }
}

fn append_uvs(uvs: &mut Vec<[f64; 2]>, segments: usize, taper: f64) {
    for i in 0..=segments {
        let t = i as f64 / segments as f64;
        if i == segments && taper == 1. {
            uvs.push([0.5, 0.]);
        } else {
            uvs.extend([[0., 1. - t], [1., 1. - t]]);
        }
    }
}

// Blender's profile shape sets the midpoint factor to 1 - |shape|.
// Negative values reverse the profile. Zero selects a constant width.
pub(super) fn shape_fn(shape: f64) -> impl Fn(f32) -> f64 + Copy {
    shape_curve(shape, 2.)
}

pub(super) fn shape_curve(shape: f64, base: f64) -> impl Fn(f32) -> f64 + Copy {
    let midpoint = shape.abs().min(0.999999);
    let exponent = -(1. - 2. * (1. - 1. / base) * midpoint.min(1. - midpoint)).log(base);
    move |t| {
        let u = f64::from(if shape < 0. { 1. - t } else { t });
        if midpoint <= 1e-5 {
            1.
        } else if midpoint == 0.5 {
            u
        } else if midpoint > 0.5 {
            1. - (1. - u).powf(exponent)
        } else {
            u.powf(exponent)
        }
    }
}

// A field may vary independently on the spline or control domain. Decode
// each entry once, especially the exponent for a shared profile shape.
pub(super) fn profile_field<T: Copy>(
    a: Args<'_>,
    (curves, total): (usize, usize),
    name: &str,
    default: T,
    read: impl Fn(&Value) -> Result<T, String>,
) -> Result<impl Fn(usize, usize) -> T, String> {
    let (constant, values) = match a.opt(name) {
        Some(Value::List(list)) => {
            let rows = &list.values;
            if rows.len() != curves && rows.len() != total {
                return Err(format!("expected one {name} per curve or control"));
            }
            (
                default,
                rows.iter().map(read).collect::<Result<Vec<_>, _>>()?,
            )
        }
        Some(v) => (read(v)?, Vec::new()),
        None => (default, Vec::new()),
    };
    Ok(move |curve, point| match values.len() {
        0 => constant,
        n if n == curves => values[curve],
        _ => values[point],
    })
}

pub(super) fn field_type(ty: Type) -> Type {
    Type::union_of([ty.clone(), Type::list(ty)])
}

pub(super) fn field<T: Copy>(
    a: Args<'_>,
    name: &str,
    counts: &[usize],
    default: T,
    read: impl Fn(&Value) -> Result<T, String>,
) -> Result<Vec<T>, String> {
    let total = counts.iter().sum();
    let sample = profile_field(a, (counts.len(), total), name, default, read)?;
    let mut result = Vec::with_capacity(total);
    for (curve, &count) in counts.iter().enumerate() {
        for _ in 0..count {
            result.push(sample(curve, result.len()));
        }
    }
    Ok(result)
}

fn profile(a: Args<'_>, total: usize) -> Result<Value, String> {
    let curves = a.list("curves")?;
    let counts = (curves.len(), total);
    let number = |name: &'static str, min, max| {
        move |v: &Value| {
            let n = v.number()?;
            let x = super::super::to_f64(n.value)?;
            if n.unit != Unit::Number || !(min..=max).contains(&x) {
                return Err(format!("invalid hair profile {name}"));
            }
            Ok(x)
        }
    };
    let length = |name| {
        profile_field(
            a,
            counts,
            name,
            crate::Fraction::new(1u64, 100u64),
            move |v| {
                let n = v.number()?;
                if n.unit != Unit::Length || !super::super::finite(&n.value) || n.value < 0.into() {
                    return Err(format!("expected finite, nonnegative lengths for {name}"));
                }
                Ok(n.value)
            },
        )
    };
    let radius = length("radius")?;
    let base = a.opt("radii").map(|_| length("radii")).transpose()?;
    let replace = profile_field(a, counts, "replace_radius", base.is_none(), |v| {
        let replace = v.boolean()?;
        if !replace && base.is_none() {
            return Err("replace_radius=false requires radii".into());
        }
        Ok(replace)
    })?;
    let selection = profile_field(a, counts, "selection", true, Value::boolean)?;
    let shape = number("shape", -1., 1.);
    let influence = profile_field(a, counts, "shape", shape_fn(0.5), |v| {
        shape(v).map(shape_fn)
    })?;
    let factor = |name, default| profile_field(a, counts, name, default, number(name, 0., 10000.));
    let low = factor("factor_min", 0.)?;
    let high = factor("factor_max", 1.)?;
    let mut radii = Vec::with_capacity(total);
    for (curve_index, curve) in curves.iter().enumerate() {
        let (lengths, length) = curves::measure(&curves::controls(curve)?, false);
        for t in curve_info::factors(&lengths, length) {
            // Match the profile node's single-precision spline factor,
            // including the reversal at the root of a negative taper.
            let remaining = 1.0_f32 - t as f32;
            let k = radii.len();
            let selected = selection(curve_index, k);
            let r = match &base {
                Some(values) if !selected || !replace(curve_index, k) => values(curve_index, k),
                _ => radius(curve_index, k),
            };
            if selected {
                let factor = influence(curve_index, k)(remaining);
                let min = low(curve_index, k);
                let scale = min + (high(curve_index, k) - min) * factor;
                radii.push(Value::length(super::super::from_visual_f64(
                    super::super::to_f64(r)? * scale,
                )?));
            } else {
                radii.push(Value::length(r));
            }
        }
    }
    let mut result = vec![
        ("curves", a.req("curves")?.clone()),
        ("radii", Value::List(crate::List::typed(LEN, radii))),
        ("color", Value::Color(a.color_or("color", "#b18a54")?)),
    ];
    if let Some(guide) = a.get("wind_guide") {
        let (arc, length) = curves::measure(&curves::controls(guide)?, false);
        if length <= 0. || !length.is_finite() {
            return Err("wind_guide must have positive length".into());
        }
        let factors =
            guides::column(a, "wind_factors", curves.len())?.ok_or("missing wind_factors")?;
        let mut offsets = Vec::with_capacity(curves.len());
        for factor in factors {
            let t = number("wind_factors", 0., 1.)(factor)?;
            let (left, right, w) = guides::at_distance(&arc, t * length);
            // The renderer bends the guide's controls, then intersects the
            // straight segment between them. Interpolate their displacements.
            let bend = |i: usize| arc[i] * arc[i] / length;
            offsets.push((1. - w) * bend(left) + w * bend(right));
        }
        result.push(("wind_offsets", numbers(offsets, Unit::Length)?));
    }
    Ok(Value::record(result))
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::Braid {
        let (points, lengths, dirs) = curves::polyline(a)?;
        let strands = a.usize_in("strands", 2, 32, 3)?;
        let turns = a.f64("turns")?;
        let radius = a.positive_f64("radius", 0.)?;
        let n = points.len();
        if n * strands > MAX_POINTS {
            return Err("braid exceeds point limit".into());
        }
        reserve(point_cost(n * strands))?;
        let mut curves = vec![Vec::with_capacity(n); strands];
        let frames = curves::frames(a, &dirs, &lengths, points.first() == points.last())?;
        for (i, p) in points.iter().enumerate() {
            let (tangent, u) = frames[i];
            let v = tangent.cross(u);
            for (j, curve) in curves.iter_mut().enumerate() {
                let phase = TAU * (j as f64 / strands as f64 + turns * lengths[i] / lengths[n - 1]);
                // Even plaits need an odd harmonic to separate opposite strands.
                let vertical = if strands.is_multiple_of(2) {
                    phase.cos()
                } else {
                    0.5 * (phase * 2.).sin()
                };
                let delta = u * phase.sin() + v * vertical;
                curve.push((*p + delta * radius).to_array());
            }
        }
        return curves
            .iter()
            .map(|curve| vector_list(curve, Unit::Length))
            .collect::<Result<_, _>>()
            .map(Value::List);
    }
    let curves = a.list("curves")?;
    let total = topology::curve_point_count(curves)?;
    let ribbon = op == Op::Ribbon;
    if total == 0 && op != Op::HairProfile || total > MAX_POINTS / (1 + usize::from(ribbon)) {
        return Err("invalid hair point count".into());
    }
    reserve(point_cost(total * if ribbon { 6 } else { 2 }))?;
    if op == Op::HairProfile {
        if let Some(guide) = a.opt_list("wind_guide")? {
            if guide.len() > MAX_POINTS {
                return Err("too many wind guide controls".into());
            }
            let mut cost = point_cost(guide.len() + curves.len());
            cost.work += curves.len() * guide.len().max(1).ilog2() as usize;
            reserve(cost)?;
        }
        return profile(a, total);
    }
    let width = a.positive_f64("width", 1.)?;
    let taper = a.f64_in("taper", 0., 1., 0.96)?;
    let smooth = if ribbon {
        0.
    } else {
        a.f64_in("smooth", 0., 1., 0.)?
    };
    let straighten = a.f64_in("straighten", 0., 1., 0.)?;
    let preserve = a.bool_or("preserve_length", true)?;
    let roll = a.f64_unit_or("roll", Unit::Angle, 0.)?.to_radians();
    let vec_or = |name, unit| {
        a.get(name)
            .map(|v| read_vector::<3>(v, unit))
            .transpose()
            .map(|v| v.unwrap_or_default())
    };
    let axis = DVec3::from_array(vec_or("axis", Unit::Number)?);
    let shift = DVec3::from_array(vec_or("displacement", Unit::Length)?);
    let rotation = instances::rotation(vec_or("rotation", Unit::Angle)?);
    let mut out = Vec::new();
    let mut mesh = geometry::Mesh::default();
    for curve in curves {
        let path: Vec<_> = read_points(curve, Unit::Length)?
            .into_iter()
            .map(DVec3::from_array)
            .collect();
        if path.len() < 2 {
            return Err("hair needs at least two points".into());
        }
        let end = path.len() - 1;
        let mut tangent = (path[1] - path[0])
            .try_normalize()
            .ok_or("degenerate hair segment")?;
        let mut side = (axis - tangent * axis.dot(tangent))
            .try_normalize()
            .unwrap_or_else(|| tangent.any_orthonormal_vector());
        let mut guide = vec![path[0].to_array()];
        let mut previous = path[0];
        let line = (path[end] - path[0]).try_normalize().unwrap_or(tangent);
        for (i, &p) in path.iter().enumerate() {
            let t = i as f64 / end as f64;
            if ribbon {
                if i > 0 {
                    let current = (p - path[i - 1])
                        .try_normalize()
                        .ok_or("degenerate hair segment")?;
                    side = DQuat::from_rotation_arc(tangent, current) * side;
                    tangent = current;
                }
                push_pair(
                    &mut mesh.points,
                    &mut mesh.faces,
                    p,
                    side * (0.5 * width * (1. - taper * t)),
                    i,
                );
            } else if i > 0 {
                let smoothed = if i == end {
                    p
                } else {
                    p.lerp((path[i - 1] + path[i + 1]) * 0.5, smooth)
                };
                let relative = (smoothed - path[0]).lerp((path[end] - path[0]) * t, straighten);
                let goal = path[0]
                    + rotation * (DQuat::from_axis_angle(line, roll * t) * relative)
                    + shift * (t * t);
                previous = if preserve {
                    previous
                        + (goal - previous)
                            .try_normalize()
                            .ok_or("groom collapsed a segment")?
                            * p.distance(path[i - 1])
                } else {
                    goal
                };
                guide.push(previous.to_array());
            }
        }
        if ribbon {
            append_uvs(&mut mesh.uvs, end, taper);
        } else {
            out.push(vector_list(&guide, Unit::Length)?);
        }
    }
    if ribbon {
        finish_ribbons(mesh, a, reserve)
    } else {
        Ok(Value::List(out.into()))
    }
}
