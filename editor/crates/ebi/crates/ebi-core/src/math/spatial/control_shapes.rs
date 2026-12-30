//! Open line and quadratic samples, and cyclic quadrilaterals without a repeated seam.
use super::*;
use curves::position;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let point = Type::vec(LEN, 3);
    let points = points_type(3, Unit::Length);
    let args = match op {
        Op::CurveLine => vec![
            ("mode", Type::string_choices(["points", "direction"]), false),
            ("start", point.clone(), false),
            ("end", point, false),
            ("direction", Type::vec(NUM, 3), false),
            ("length", LEN, false),
        ],
        Op::Quadratic => vec![
            ("start", point.clone(), false),
            ("middle", point.clone(), false),
            ("end", point, false),
            ("resolution", NUM, false),
            ("passing", Type::Bool, false),
        ],
        Op::Quadrilateral => vec![
            (
                "mode",
                Type::string_choices(["rectangle", "parallelogram", "trapezoid", "kite", "points"]),
                false,
            ),
            ("width", LEN, false),
            ("height", LEN, false),
            ("bottom_width", LEN, false),
            ("top_width", LEN, false),
            ("offset", LEN, false),
            ("bottom_height", LEN, false),
            ("top_height", LEN, false),
            ("points", points.clone(), false),
        ],
        _ => unreachable!(),
    };
    (args, points)
}

fn quadrilateral(a: Args<'_>) -> Result<Value, String> {
    let default = if a.opt("points").is_some() {
        "points"
    } else {
        "rectangle"
    };
    let mode = a.str_or("mode", default)?;
    let allowed: &[&str] = match mode {
        "rectangle" => &["width", "height"],
        "parallelogram" => &["width", "height", "offset"],
        "trapezoid" => &["bottom_width", "top_width", "height", "offset"],
        "kite" => &["width", "bottom_height", "top_height"],
        "points" => &["points"],
        _ => return Err("unknown quadrilateral mode".into()),
    };
    for key in a.map.keys() {
        if key != "mode" && a.opt(key).is_some() && !allowed.contains(&key.as_str()) {
            return Err(format!("{key} is unavailable in {mode} mode"));
        }
    }
    let length = |name, default| a.f64_unit_or(name, Unit::Length, default);
    let half = |name, default| length(name, default).map(|v| 0.5 * v.max(0.));
    if mode == "points" {
        if let Some(points) = a.opt("points") {
            let rows = points.list()?;
            if rows.len() != 4 {
                return Err("expected four quadrilateral points".into());
            }
            for p in rows {
                read_vector::<3>(p, Unit::Length)?;
            }
            return Ok(points.clone());
        }
        return vector_list(
            &[[-1., -1., 0.], [1., -1., 0.], [1., 1., 0.], [-1., 1., 0.]],
            Unit::Length,
        );
    }
    if mode == "kite" {
        // A negative top height produces a concave dart.
        let x = half("width", 2.)?;
        let bottom = length("bottom_height", 3.)?.max(0.);
        let top = length("top_height", 1.)?;
        return vector_list(
            &[[0., -bottom, 0.], [x, 0., 0.], [0., top, 0.], [-x, 0., 0.]],
            Unit::Length,
        );
    }
    // Parallelograms shear about the center. Trapezoids keep the base fixed.
    let y = half("height", 2.)?;
    let (top, bottom, tx, bx) = if mode == "trapezoid" {
        (
            half("top_width", 2.)?,
            half("bottom_width", 4.)?,
            length("offset", 1.)?,
            0.,
        )
    } else {
        let x = half("width", 2.)?;
        let shift = if mode == "parallelogram" {
            0.5 * length("offset", 1.)?
        } else {
            0.
        };
        (x, x, shift, -shift)
    };
    vector_list(
        &[
            [tx + top, y, 0.],
            [tx - top, y, 0.],
            [bx - bottom, -y, 0.],
            [bx + bottom, -y, 0.],
        ],
        Unit::Length,
    )
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::Quadrilateral {
        reserve(point_cost(4))?;
        return quadrilateral(a);
    }
    let quadratic = op == Op::Quadratic;
    let segments = if quadratic {
        curves::count(a, "resolution", 16, 3)?
    } else {
        1
    };
    if segments >= MAX_POINTS {
        return Err("curve resolution exceeds the point budget".into());
    }
    reserve(NativeCost {
        work: 12 * segments,
        ..point_cost(segments + 1)
    })?;
    let start = position(a, "start", if quadratic { -DVec3::X } else { DVec3::ZERO })?;
    let exact = |key, p: DVec3| {
        a.opt(key)
            .map_or_else(|| numbers(p.to_array(), Unit::Length), |v| Ok(v.clone()))
    };
    let mut points = Vec::with_capacity(segments + 1);
    points.push(exact("start", start)?);
    let end = if quadratic {
        let end = position(a, "end", DVec3::X)?;
        let middle = position(a, "middle", DVec3::Y * 2.)?;
        let passing = a.bool_or("passing", false)?;
        // Solve B(1/2) = middle when a point on the curve is requested.
        let control = if passing {
            middle * 2. - (start + end) * 0.5
        } else {
            middle
        };
        for i in 1..segments {
            if passing && 2 * i == segments {
                points.push(exact("middle", middle)?);
            } else {
                let t = i as f64 / segments as f64;
                let p = start.lerp(control, t).lerp(control.lerp(end, t), t);
                points.push(numbers(p.to_array(), Unit::Length)?);
            }
        }
        exact("end", end)?
    } else {
        let directed = a.opt("direction").is_some() || a.opt("length").is_some();
        match a.str_or("mode", if directed { "direction" } else { "points" })? {
            "points" if !directed => exact("end", position(a, "end", DVec3::Z)?)?,
            "direction" if a.opt("end").is_none() => {
                let length = a.f64_unit_or("length", Unit::Length, 1.)?;
                let axis = a
                    .opt("direction")
                    .map(|v| read_vector(v, Unit::Number).map(DVec3::from_array))
                    .transpose()?
                    .unwrap_or(DVec3::Z);
                // The GN direction socket normalizes in single precision.
                let norm = axis.as_vec3().length_squared();
                if length != 0. && norm > 1e-35 && norm.is_finite() {
                    let end = start + axis * (length / axis.length());
                    numbers(end.to_array(), Unit::Length)?
                } else {
                    points[0].clone()
                }
            }
            _ => return Err("choose endpoint or direction and length for the line".into()),
        }
    };
    points.push(end);
    Ok(Value::List(crate::List::typed(Type::vec(LEN, 3), points)))
}
