//! Transfer functions and texture fields sampled in batches.
use super::super::{
    color::{MixOptions, Ramp, from_rgba},
    to_f64,
};
use super::*;

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let scalars = || Type::list(NUM);
    let positions = || points_type(3, Unit::Length);
    let colors = || Type::list(Type::Color);
    match op {
        Op::Gamma => (
            vec![("colors", colors(), true), ("gamma", NUM, true)],
            colors(),
        ),
        Op::Blackbody => (vec![("kelvin", NUM, true)], Type::Color),
        Op::Ramp => (
            vec![
                ("values", scalars(), true),
                ("colors", colors(), true),
                ("positions", scalars(), false),
                ("space", Type::String, false),
                ("constant", Type::Bool, false),
            ],
            colors(),
        ),
        Op::Pattern => (
            vec![
                ("points", positions(), true),
                ("pattern", Type::String, true),
                ("size", LEN, true),
                ("phase", NUM, false),
                ("octaves", NUM, false),
                ("roughness", NUM, false),
                ("mortar", NUM, false),
            ],
            scalars(),
        ),
        Op::RadialTile => (
            vec![
                ("points", positions(), true),
                ("count", NUM, true),
                ("angle", Type::angle(), false),
                ("mirror", Type::Bool, false),
            ],
            positions(),
        ),
        _ => unreachable!(),
    }
}

// Integrate Planck spectral radiance against the CIE 1931 fit in Wyman, Sloan
// and Shirley, JCGT 2013, Table 1. https://cwyman.org/papers/jcgt13_xyzApprox.pdf
fn blackbody(k: f64) -> [f32; 4] {
    let mut xyz = DVec3::ZERO;
    for wavelength in (380..=780).step_by(5) {
        let w = wavelength as f64;
        let g = |peak: f64, left: f64, right: f64| {
            let t = (w - peak) * if w < peak { left } else { right };
            (-0.5 * t * t).exp()
        };
        let response = DVec3::new(
            0.362 * g(442., 0.0624, 0.0374) + 1.056 * g(599.8, 0.0264, 0.0323)
                - 0.065 * g(501.1, 0.049, 0.0382),
            0.821 * g(568.8, 0.0213, 0.0247) + 0.286 * g(530.9, 0.0613, 0.0322),
            1.217 * g(437., 0.0845, 0.0278) + 0.681 * g(459., 0.0385, 0.0725),
        );
        xyz += response / (w.powi(5) * (14_387_769. / (w * k)).exp_m1());
    }
    let [x, y, z] = xyz.to_array();
    let rgb = DVec3::new(
        3.2406 * x - 1.5372 * y - 0.4986 * z,
        -0.9689 * x + 1.8758 * y + 0.0415 * z,
        0.0557 * x - 0.204 * y + 1.057 * z,
    )
    .max(DVec3::ZERO);
    panko::Color::<f32>::from((rgb / rgb.max_element()).as_vec3().extend(1.).to_array())
        .linear_to_srgb::<true>()
        .to_array()
}

pub(super) fn transfer(curve: &[[f64; 2]], x: f64, extrapolate: bool) -> f64 {
    let i = curve.partition_point(|v| v[0] <= x);
    if curve.len() == 1 || i == 0 && !extrapolate {
        return curve[0][1];
    }
    if i == curve.len() && !extrapolate {
        return curve[i - 1][1];
    }
    let i = i.clamp(1, curve.len() - 1);
    let [a, b] = curve[i - 1];
    let [c, d] = curve[i];
    b + (d - b) * (x - a) / (c - a)
}

pub(super) fn check_curve(curve: &[[f64; 2]]) -> Result<(), String> {
    if curve.is_empty() || curve.windows(2).any(|w| w[0][0] >= w[1][0]) {
        return Err("expected nonempty curve with increasing input positions".into());
    }
    Ok(())
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    if op == Op::Blackbody {
        reserve(NativeCost {
            work: 81 * 16,
            bytes: 0,
            output_bytes: size_of::<Value>(),
        })?;
        return Ok(Value::Color(from_rgba(blackbody(
            a.f64_in("kelvin", 800., 100000., 6500.)?,
        ))?));
    }
    let input = match op {
        Op::Pattern | Op::RadialTile => "points",
        Op::Gamma => "colors",
        _ => "values",
    };
    let items = a.list(input)?;
    let mut cost = point_cost(items.len());
    cost.work = items.len() * 64;
    reserve(cost)?;
    if matches!(op, Op::Pattern | Op::RadialTile) {
        return pattern(op, a, reserve);
    }
    if op == Op::Gamma {
        let gamma = a.nonnegative_f64_unit("gamma", Unit::Number, 1.)?;
        let result = items
            .iter()
            .map(|v| {
                let mut rgba = v.color()?.srgba()?;
                for c in &mut rgba[..3] {
                    *c = f64::from(*c).powf(gamma).clamp(0., 1.) as f32;
                }
                Ok(Value::Color(from_rgba(rgba)?))
            })
            .collect::<Result<_, String>>()?;
        return Ok(Value::List(result));
    }
    let values = attributes::scalars(a.req("values")?)?;
    let colors = a.list("colors")?;
    reserve(NativeCost {
        work: colors.len() * 16,
        bytes: Ramp::allocation_bytes(colors.len())?,
        output_bytes: 0,
    })?;
    let ramp = Ramp::new(
        colors
            .iter()
            .map(|c| c.color()?.srgba())
            .collect::<Result<_, String>>()?,
        MixOptions {
            space: a.str_or("space", "oklab")?.parse()?,
            ..Default::default()
        },
    )?;
    let last = (colors.len() - 1).max(1) as f64;
    let constant = a.bool_or("constant", false)?;
    let mapping = a
        .opt_list("positions")?
        .map(|pos| -> Result<_, String> {
            if pos.len() != colors.len() {
                return Err("one position per color required".into());
            }
            let curve = pos
                .iter()
                .enumerate()
                .map(|(i, v)| Ok([to_f64(v.number()?.value)?, i as f64 / last]))
                .collect::<Result<Vec<_>, String>>()?;
            check_curve(&curve)?;
            Ok(curve)
        })
        .transpose()?;
    let output = values
        .into_iter()
        .map(|x| {
            let t = mapping.as_ref().map_or(x, |c| transfer(c, x, false));
            let p = if constant {
                (t * last).floor() / last
            } else {
                t
            };
            Ok(Value::Color(from_rgba(ramp.sample(p)?)?))
        })
        .collect::<Result<_, String>>()?;
    Ok(Value::List(output))
}

fn pattern(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let points = read_points::<3>(a.req("points")?, Unit::Length)?;
    if op == Op::RadialTile {
        let sector = TAU / a.usize_in("count", 1, MAX_POINTS, 1)? as f64;
        let offset = a.f64_unit_or("angle", Unit::Angle, 0.)?.to_radians();
        let mirror = a.bool_or("mirror", false)?;
        let output = points
            .into_iter()
            .map(|[x, y, z]| {
                let angle = (y.atan2(x) - offset + sector * 0.5).rem_euclid(sector) - sector * 0.5;
                let (s, c) = (if mirror { angle.abs() } else { angle }).sin_cos();
                let r = x.hypot(y);
                [r * c, r * s, z]
            })
            .collect::<Vec<_>>();
        return vector_list(&output, Unit::Length);
    }
    let scale = a.positive_f64("size", 0.)?;
    let phase = a.f64_or("phase", 0.)?;
    let mode = a.str("pattern")?;
    let octaves = a.usize_in("octaves", 1, 16, 5)?;
    let rough = a.f64_in("roughness", 0., 1., 0.5)?;
    let gap = a.f64_in("mortar", 0., 0.5, 0.04)?;
    let mut out = Vec::with_capacity(points.len());
    if mode == "fractal" {
        reserve(NativeCost {
            work: points.len() * octaves * 3 * 48,
            bytes: 0,
            output_bytes: 0,
        })?;
    }
    for p in points {
        let v = DVec3::from_array(p) / scale;
        let [x, y, z] = v.to_array();
        out.push(match mode {
            "gradient" => (x + phase).clamp(0., 1.),
            "radial" => (v.length() + phase).clamp(0., 1.),
            "wave" => 0.5 + 0.5 * ((x + phase) * TAU).sin(),
            "rings" => 0.5 + 0.5 * ((v.length() + phase) * TAU).sin(),
            "checker" => (x.floor() + y.floor() + z.floor()).rem_euclid(2.),
            "brick" => {
                let row = (y * 2.).floor();
                let u = (x + 0.5 * row + phase).rem_euclid(1.);
                let w = (y * 2.).rem_euclid(1.);
                if u.min(1. - u).min(w.min(1. - w) * 0.5) < gap * 0.5 {
                    0.
                } else {
                    1.
                }
            }
            "magic" => {
                0.5 + 0.5 * ((x + y + z + phase).sin() * 4. + (x - y - z + phase).cos() * 3.).sin()
            }
            "fractal" => {
                let mut magnitude = 1.;
                let mut point = v + DVec3::splat(phase);
                let mut value = 0.;
                let mut sum = 0.;
                for _ in 0..octaves {
                    let [x, y, z] = point.to_array().map(|v| v as f32);
                    let sample =
                        |u, v| f64::from(super::super::noise::simplex(panko::Vec2::new(u, v))[0]);
                    value += (sample(x, y) + sample(y, z) + sample(z, x)) * magnitude;
                    sum += 3. * magnitude;
                    magnitude *= rough;
                    point *= 2.;
                }
                0.5 + 0.5 * value / sum
            }
            _ => return Err("unknown texture pattern".into()),
        });
    }
    numbers(out, Unit::Number)
}
