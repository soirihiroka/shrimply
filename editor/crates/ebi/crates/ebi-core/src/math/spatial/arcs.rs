//! Circular polyline primitives. The list API repeats a cyclic seam; the
//! information API keeps the cyclic flag separate from the controls.
use super::*;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let points = points_type(3, Unit::Length);
    let mut inputs = vec![("radius", LEN, false), ("segments", NUM, false)];
    if matches!(op, Op::Arc | Op::ArcInfo) {
        inputs.extend([
            ("start", Type::angle(), false),
            ("end", Type::angle(), false),
            ("sweep", Type::angle(), false),
            ("offset", Type::angle(), false),
            ("connect_center", Type::Bool, false),
            ("invert", Type::Bool, false),
        ]);
    }
    inputs.extend([
        ("resolution", NUM, false),
        ("points", points.clone(), false),
        ("center", Type::vec(LEN, 3), false),
        ("mode", Type::string_choices(["radius", "points"]), false),
    ]);
    let result = if matches!(op, Op::ArcInfo | Op::CircleInfo) {
        Type::record([
            ("points", points),
            ("cyclic", Type::Bool),
            ("center", Type::vec(LEN, 3)),
            ("radius", LEN),
            ("normal", Type::vec(NUM, 3)),
        ])
    } else {
        points
    };
    (inputs, result)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let circle = matches!(op, Op::Circle | Op::CircleInfo);
    let info = matches!(op, Op::ArcInfo | Op::CircleInfo);
    let has = |key| a.opt(key).is_some();
    let mode = a.str_or("mode", if has("points") { "points" } else { "radius" })?;
    let through = match mode {
        "points"
            if !["radius", "center", "start", "end", "sweep"]
                .into_iter()
                .any(has) =>
        {
            true
        }
        "radius" if !has("points") && !has("offset") => false,
        _ => return Err("choose three points and optional offset or radius and angles".into()),
    };
    if has("resolution") && has("segments") || has("end") && has("sweep") {
        return Err("choose resolution or segments and end or sweep".into());
    }
    let connect = a.bool_or("connect_center", false)?;
    let invert = a.bool_or("invert", false)?;
    let cyclic = circle || connect;
    let legacy = !info
        && !through
        && ![
            "mode",
            "resolution",
            "sweep",
            "center",
            "invert",
            "connect_center",
        ]
        .into_iter()
        .any(has);
    let count = if has("segments") || legacy {
        a.usize_in("segments", if circle { 3 } else { 1 }, MAX_POINTS, 32)? + usize::from(!circle)
    } else if circle {
        curves::count(a, "resolution", 32, 3)?
    } else {
        curves::count(a, "resolution", 16, 2)?
    };
    let total = count + usize::from(connect) + usize::from(cyclic && !info);
    if total > MAX_POINTS {
        return Err("curve resolution exceeds the point budget".into());
    }
    reserve(NativeCost {
        work: 32 + total * 12,
        bytes: total * size_of::<DVec3>(),
        ..point_cost(total + if info { 3 } else { 0 })
    })?;
    let mut controls = Vec::with_capacity(total);
    let mut trace = |center: DVec3, u: DVec3, v: DVec3, start: f64, sweep: f64| {
        let steps = if circle { count } else { count - 1 };
        let sweep = if invert { sweep - TAU } else { sweep };
        for i in 0..count {
            let (sin, cos) = (start + sweep * (i as f64 / steps as f64)).sin_cos();
            controls.push((center + u * cos + v * sin).to_array());
        }
    };
    let (center, radius, normal) = if through {
        let [first, middle, last] = if let Some(points) = a.opt("points") {
            if points.list()?.len() != 3 {
                return Err("expected exactly three points".into());
            }
            curves::controls(points)?.try_into().unwrap()
        } else {
            [-DVec3::X, DVec3::Y * if circle { 1. } else { 2. }, DVec3::X]
        };
        let ab = middle - first;
        let ac = last - first;
        let bc = last - middle;
        let cross = ab.cross(ac);
        let cross_length = cross.length();
        let axis = cross.normalize_or_zero();
        // The arc normal faces up, independently of traversal or inversion.
        let normal = if circle || axis.z <= 0. { -axis } else { axis };
        if axis == DVec3::ZERO || count == 2 {
            if circle {
                (DVec3::ZERO, 0., DVec3::ZERO)
            } else {
                // A degenerate arc spans the longest unambiguous chord.
                let a2 = ab.length_squared();
                let b2 = bc.length_squared();
                let c2 = ac.length_squared();
                let (p, q) = if a2 > b2.max(c2) {
                    (first, middle)
                } else if b2 > a2.max(c2) {
                    (middle, last)
                } else {
                    (first, last)
                };
                controls.extend(
                    (0..count).map(|i| p.lerp(q, i as f64 / (count - 1) as f64).to_array()),
                );
                ((first + last) * 0.5, 0., normal)
            }
        } else {
            // Solve both chord-bisector constraints in the plane of the three points.
            let offset = (ac.cross(axis) * ab.length_squared()
                + axis.cross(ab) * ac.length_squared())
                / (2. * cross_length);
            let center = first + offset;
            let radius = offset.length();
            if circle {
                let v = ab.normalize() * radius;
                trace(center, v.cross(normal), v, 0., TAU);
            } else {
                // Twice the exterior angle at the middle selects the arc
                // passing through it, including sweeps greater than pi.
                let sweep = 2. * cross_length.atan2(ab.dot(bc));
                let angle = a.f64_unit_or("offset", Unit::Angle, 0.)?.to_radians();
                trace(center, -offset, axis.cross(-offset), angle, sweep);
                if angle == 0. {
                    controls[0] = first.to_array();
                    controls[count - 1] = last.to_array();
                }
            }
            (center, radius, normal)
        }
    } else {
        let radius = if legacy {
            a.positive_f64("radius", 0.)?
        } else {
            a.f64_unit_or("radius", Unit::Length, 1.)?
        };
        let center = curves::position(a, "center", DVec3::ZERO)?;
        let start = a.f64_unit_or("start", Unit::Angle, 0.)?.to_radians();
        let sweep = if circle {
            TAU
        } else if has("end") || legacy {
            let sweep = a.f64("end")?.to_radians() - start;
            if sweep == 0. {
                return Err("zero curve angle".into());
            }
            sweep
        } else {
            a.f64_unit_or("sweep", Unit::Angle, 315.)?.to_radians()
        };
        trace(center, DVec3::X * radius, DVec3::Y * radius, start, sweep);
        if !circle && sweep % TAU == 0. {
            controls[count - 1] = controls[0];
        }
        (center, radius.abs(), DVec3::Z)
    };
    if connect {
        controls.push(center.to_array());
    }
    if !info && cyclic && !controls.is_empty() {
        controls.push(controls[0]);
    }
    let points = vector_list(&controls, Unit::Length)?;
    if !info {
        return Ok(points);
    }
    Ok(Value::record([
        ("points", points),
        ("cyclic", Value::Bool(cyclic && !controls.is_empty())),
        ("center", numbers(center.to_array(), Unit::Length)?),
        (
            "radius",
            Value::length(super::super::from_visual_f64(radius)?),
        ),
        ("normal", numbers(normal.to_array(), Unit::Number)?),
    ]))
}
