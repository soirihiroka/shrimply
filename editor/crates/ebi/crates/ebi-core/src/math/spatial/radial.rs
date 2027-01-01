//! Radial polyline primitives. Preserve the original total-segment convention.
use super::*;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let points = points_type(3, Unit::Length);
    let mut params = vec![("radius", LEN, false), ("segments", NUM, false)];
    match op {
        Op::Spiral => params.extend([
            ("end_radius", LEN, false),
            ("height", LEN, false),
            ("turns", NUM, false),
            ("resolution", NUM, false),
            ("rotations", NUM, false),
            ("start_radius", LEN, false),
            ("reverse", Type::Bool, false),
        ]),
        Op::Star | Op::StarInfo => {
            params.extend([
                ("inner_radius", LEN, false),
                ("twist", Type::angle(), false),
                ("points", NUM, false),
                ("outer_radius", LEN, false),
            ]);
            if op == Op::StarInfo {
                return (
                    params,
                    Type::record([
                        ("points", points),
                        ("outer_points", Type::list(Type::Bool)),
                        ("cyclic", Type::Bool),
                    ]),
                );
            }
        }
        _ => unreachable!(),
    }
    (params, points)
}

fn polar(angle: f64, radius: f64, height: f64) -> Result<Value, String> {
    let (y, x) = angle.sin_cos();
    numbers([x * radius, y * radius, height], Unit::Length)
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op != Op::Spiral {
        let info = op == Op::StarInfo;
        let legacy = a.opt("segments").is_some() || a.opt("radius").is_some();
        if legacy && (a.opt("points").is_some() || a.opt("outer_radius").is_some()) {
            return Err("choose radius and segments or outer_radius and points".into());
        }
        let tips = if legacy {
            a.usize_in("segments", 3, (MAX_POINTS - 1) / 2, 5)?
        } else {
            curves::count(a, "points", 8, 3)?
        };
        let n = tips * 2;
        let count = n + usize::from(!info);
        if count > MAX_POINTS {
            return Err("star exceeds point limit".into());
        }
        let outer = if legacy {
            a.positive_f64("radius", 0.)?
        } else {
            a.f64_unit_or("outer_radius", Unit::Length, 2.)?.max(0.)
        };
        let inner = if legacy {
            a.positive_f64("inner_radius", outer)?
        } else {
            a.f64_unit_or("inner_radius", Unit::Length, 1.)?.max(0.)
        };
        let twist = a.f64_unit_or("twist", Unit::Angle, 0.)?.to_radians();
        reserve(point_cost(count + if info { n.div_ceil(4) } else { 0 }))?;
        let pts = (0..count)
            .map(|i| {
                let angle = TAU * (i % n) as f64 / n as f64;
                if i % 2 == 0 {
                    polar(angle, outer, 0.)
                } else {
                    polar(angle + twist, inner, 0.)
                }
            })
            .collect::<Result<crate::List, _>>()?;
        if !info {
            return Ok(Value::List(pts));
        }
        return Ok(Value::record([
            ("points", Value::List(pts)),
            ("outer_points", topology::flags((0..n).map(|i| i % 2 == 0))),
            ("cyclic", Value::Bool(true)),
        ]));
    }
    let legacy = ["segments", "turns", "radius"]
        .iter()
        .any(|k| a.opt(k).is_some());
    let (start, end, angle, segments) = if legacy {
        if ["resolution", "rotations", "start_radius"]
            .iter()
            .any(|k| a.opt(k).is_some())
        {
            return Err(
                "choose total segments with turns or per-rotation resolution with rotations".into(),
            );
        }
        let start = a.positive_f64("radius", 0.)?;
        let turns = a.f64("turns")?;
        if turns == 0. {
            return Err("zero curve angle".into());
        }
        (
            start,
            a.nonnegative_f64_unit("end_radius", Unit::Length, start)?,
            turns * TAU,
            a.usize_in("segments", 3, MAX_POINTS - 1, 32)?,
        )
    } else {
        let resolution = curves::count(a, "resolution", 32, 1)?;
        let rotations = a.f64_or("rotations", 2.)?;
        if rotations <= 0. {
            return Ok(Value::List(crate::List::typed(Type::vec(LEN, 3), vec![])));
        }
        // Socket evaluation rounds the product in single precision before truncating.
        let intervals = ((rotations as f32 * resolution as f32) as usize).max(1);
        if intervals >= MAX_POINTS {
            return Err("spiral exceeds point limit".into());
        }
        (
            a.f64_unit_or("start_radius", Unit::Length, 1.)?,
            a.f64_unit_or("end_radius", Unit::Length, 2.)?,
            -rotations * TAU,
            intervals,
        )
    };
    let height = a.f64_unit_or("height", Unit::Length, if legacy { 0. } else { 2. })?;
    let angle = if a.bool_or("reverse", false)? {
        -angle
    } else {
        angle
    };
    reserve(point_cost(segments + 1))?;
    (0..=segments)
        .map(|i| {
            let t = i as f64 / segments as f64;
            polar(angle * t, start + (end - start) * t, height * t)
        })
        .collect::<Result<crate::List, _>>()
        .map(Value::List)
}
