//! Point-domain transfer functions. A curve map samples the parametric
//! Bézier path once, then all field rows share a uniform lookup table.
use super::*;
use panko::Vec2;

const SCALAR: &[(&str, &str)] = &[("curve", "handles")];
const VECTOR: &[(&str, &str)] = &[("x", "x_handles"), ("y", "y_handles"), ("z", "z_handles")];
const RGB: &[(&str, &str)] = &[
    ("red", "red_handles"),
    ("green", "green_handles"),
    ("blue", "blue_handles"),
    ("combined", "combined_handles"),
];

fn channels(op: Op) -> (&'static str, &'static [(&'static str, &'static str)]) {
    match op {
        Op::ScalarCurve => ("values", SCALAR),
        Op::VectorCurve => ("vectors", VECTOR),
        Op::ColorCurve | Op::LinearRgbCurve => ("colors", RGB),
        _ => unreachable!(),
    }
}

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let (name, channels) = channels(op);
    let output = match op {
        Op::ScalarCurve => Type::list(NUM),
        Op::VectorCurve => points_type(3, Unit::Number),
        Op::ColorCurve => Type::list(Type::Color),
        Op::LinearRgbCurve => texture::color_outputs(),
        _ => unreachable!(),
    };
    let input = if op == Op::LinearRgbCurve {
        texture::color_type()
    } else {
        output.clone()
    };
    let mut args = vec![(name, input, true)];
    args.extend(
        channels
            .iter()
            .map(|&(key, _)| (key, points_type(2, Unit::Number), op == Op::ScalarCurve)),
    );
    args.extend([
        (
            "interpolation",
            Type::string_choices(["linear", "auto", "auto_clamped", "vector"]),
            false,
        ),
        ("factor", strands::field_type(NUM), false),
        (
            "extend",
            Type::string_choices(["horizontal", "extrapolated"]),
            false,
        ),
    ]);
    args.extend(channels.iter().map(|&(_, key)| {
        (
            key,
            Type::list(Type::string_choices(["auto", "auto_clamped", "vector"])),
            false,
        )
    }));
    if op == Op::ScalarCurve {
        args.push(("clip", Type::Bool, false));
    }
    (args, output)
}

const BINS: usize = 256;
const STEPS: usize = 31;

struct Table {
    min: f32,
    max: f32,
    samples: [f32; BINS + 1],
    tangents: [Vec2; 2],
}

enum Channel {
    Identity,
    Linear(Vec<[f64; 2]>, bool),
    Cubic(Box<Table>),
}

fn handles(points: &[Vec2], modes: &[&str]) -> Vec<[Vec2; 2]> {
    let last = points.len() - 1;
    let mut arms = Vec::with_capacity(points.len());
    for (i, &p) in points.iter().enumerate() {
        let prev = if i == 0 {
            p * 2. - points[1]
        } else {
            points[i - 1]
        };
        let next = if i == last {
            p * 2. - points[i - 1]
        } else {
            points[i + 1]
        };
        let a = p - prev;
        let b = next - p;
        if modes[i] == "vector" {
            arms.push([p - a * (1. / 3.), p + b * (1. / 3.)]);
            continue;
        }
        // Curve-map handles use the bisector and independent chord lengths.
        // Editable 3D splines additionally limit the ratio of those lengths.
        let (l, r) = (a.length(), b.length());
        let bisector = a / l + b / r;
        let denom = bisector.length() * 2.5614;
        let mut left = p - bisector * (l / denom);
        let mut right = p + bisector * (r / denom);
        if modes[i] == "auto_clamped" && i != 0 && i != last {
            if a.y * b.y <= 0. {
                left.y = p.y;
                right.y = p.y;
            } else {
                left.y = left.y.clamp(prev.y.min(p.y), prev.y.max(p.y));
                right.y = right.y.clamp(next.y.min(p.y), next.y.max(p.y));
            }
        }
        arms.push([left, right]);
    }
    if last > 1 {
        // Automatic endpoints point toward the neighboring handle.
        for (i, j, side) in [(0, 1, 1), (last, last - 1, 0)] {
            if modes[i] != "auto" {
                continue;
            }
            let p = points[i];
            let mut d = arms[j][1 - side] - p;
            if d.x * (points[j].x - p.x) < 0. {
                d.x = 0.;
            }
            let length = d.length();
            if length > f32::EPSILON {
                let offset = d * ((arms[i][side] - p).length() / length);
                arms[i][side] = p + offset;
                arms[i][1 - side] = p - offset;
            }
        }
    }
    arms
}

// Evaluate a cubic span by forward differences. Restrict the total
// horizontal handle reach so each x has a single corresponding ordinate.
fn span(a: Vec2, mut b: Vec2, mut c: Vec2, d: Vec2) -> impl Iterator<Item = Vec2> {
    let reach = (b.x - a.x).abs() + (d.x - c.x).abs();
    if reach > d.x - a.x {
        let ratio = (d.x - a.x) / reach;
        b = a + (b - a) * ratio;
        c = d + (c - d) * ratio;
    }
    // Divide by exact integer step powers. Rounding a reciprocal first can
    // move a nearly vertical crossing to the wrong side of a table sample.
    let linear = (b - a) * 3. / STEPS as f32;
    let quadratic = (a - b * 2. + c) * 3. / STEPS.pow(2) as f32;
    let cubic = (d - a + (b - c) * 3.) / STEPS.pow(3) as f32;
    let mut p = a;
    let mut dp = linear + quadratic + cubic;
    let mut ddp = quadratic * 2. + cubic * 6.;
    (0..=STEPS).map(move |_| {
        let current = p;
        p += dp;
        dp += ddp;
        ddp += cubic * 6.;
        current
    })
}

fn extend(p: Vec2, tangent: Vec2, x: f32) -> f32 {
    if tangent.x == 0. {
        // Vertical endpoint tangents use the curve map's finite offset.
        p.y + 10_000. * tangent.y
    } else {
        p.y + tangent.y * (x - p.x) / tangent.x
    }
}

impl Table {
    fn build(
        points: &[Vec2],
        modes: &[&str],
        lo: f32,
        extrapolate: bool,
    ) -> Result<Box<Self>, String> {
        let last = points.len() - 1;
        let min = lo.min(points[0].x);
        let max = 1f32.max(points[last].x);
        let arms = handles(points, modes);
        let tangents = if extrapolate {
            [
                (arms[0][0] - points[0]).normalize_or_zero(),
                (arms[last][1] - points[last]).normalize_or_zero(),
            ]
        } else {
            [Vec2::X; 2]
        };
        let mut path =
            (0..last).flat_map(|i| span(points[i], arms[i][1], arms[i + 1][0], points[i + 1]));
        let mut left = path.next().unwrap();
        let mut right = path.next().unwrap();
        let step = (max - min) / BINS as f32;
        let mut samples = [0.; BINS + 1];
        for (i, y) in samples.iter_mut().enumerate() {
            let x = min + step * i as f32;
            while right.x <= x {
                let Some(next) = path.next() else {
                    break;
                };
                left = right;
                right = next;
            }
            *y = if x < points[0].x {
                extend(points[0], tangents[0], x)
            } else if x >= right.x {
                if (x - right.x).abs() <= 1e-6 {
                    right.y
                } else {
                    extend(right, tangents[1], x)
                }
            } else if right.x - left.x <= f32::EPSILON {
                right.y
            } else {
                let t = (right.x - x) / (right.x - left.x);
                t * left.y + (1. - t) * right.y
            };
            if !y.is_finite() {
                return Err("curve exceeds the supported mapping range".into());
            }
        }
        Ok(Box::new(Self {
            min,
            max,
            samples,
            tangents,
        }))
    }

    fn sample(&self, x: f32) -> f32 {
        let f = (x - self.min) * (BINS as f32 / (self.max - self.min));
        if f < 0. {
            return extend(Vec2::new(self.min, self.samples[0]), self.tangents[0], x);
        }
        if f > BINS as f32 {
            return extend(Vec2::new(self.max, self.samples[BINS]), self.tangents[1], x);
        }
        let i = f as usize;
        if i == BINS {
            return self.samples[BINS];
        }
        let t = f - i as f32;
        (1. - t) * self.samples[i] + t * self.samples[i + 1]
    }
}

impl Channel {
    fn new(
        a: Args<'_>,
        (name, key): (&str, &str),
        mode: &str,
        lo: f32,
        extrapolate: bool,
    ) -> Result<Self, String> {
        let handles = a.opt_list(key)?;
        let Some(value) = a.opt(name) else {
            if handles.is_some() {
                return Err(format!("{key} requires {name}"));
            }
            return Ok(if mode == "linear" || extrapolate {
                Self::Identity
            } else {
                Self::Linear(vec![[lo as f64; 2], [1.; 2]], false)
            });
        };
        let knots = read_points::<2>(value, Unit::Number)?;
        if mode == "linear" {
            fields::check_curve(&knots)?;
            if handles.is_some() {
                return Err("linear interpolation does not take handles".into());
            }
            return Ok(Self::Linear(knots, extrapolate));
        }
        let points: Vec<_> = knots
            .iter()
            .map(|p| Vec2::from_array(p.map(|x| x as f32)))
            .collect();
        if points.len() < 2
            || points.iter().any(|p| !p.is_finite())
            || points.windows(2).any(|w| w[0].x >= w[1].x)
        {
            return Err(format!(
                "{name} requires at least two distinct increasing single-precision positions"
            ));
        }
        let types = if let Some(values) = handles {
            if values.len() != points.len() {
                return Err(format!("expected one {key} entry per point"));
            }
            values
                .iter()
                .map(Value::string)
                .collect::<Result<Vec<_>, _>>()?
        } else {
            vec![mode; points.len()]
        };
        if types
            .iter()
            .any(|t| !matches!(*t, "auto" | "auto_clamped" | "vector"))
        {
            return Err("invalid curve handle mode".into());
        }
        Ok(Self::Cubic(Table::build(&points, &types, lo, extrapolate)?))
    }

    fn apply(&self, x: f64) -> f64 {
        match self {
            Self::Identity => x,
            Self::Cubic(t) => f64::from(t.sample(x as f32)),
            Self::Linear(curve, extrapolate) => fields::transfer(curve, x, *extrapolate),
        }
    }
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let (input, keys) = channels(op);
    let raw = op == Op::LinearRgbCurve;
    let color = raw || op == Op::ColorCurve;
    let count = if raw {
        sockets::count(a, &["factor"], &[input])?
    } else {
        a.list(input)?.len()
    };
    let extra = raw
        || ["factor", "extend", "combined", "clip"]
            .iter()
            .any(|k| a.opt(k).is_some())
        || keys.iter().any(|&(_, key)| a.opt(key).is_some());
    let mode = a.str_or("interpolation", if extra { "auto" } else { "linear" })?;
    let modern = mode != "linear" || raw;
    let extrapolate =
        match a.str_or("extend", if modern { "extrapolated" } else { "horizontal" })? {
            "horizontal" => false,
            "extrapolated" => true,
            _ => return Err("invalid curve extension".into()),
        };
    let clip = op == Op::ScalarCurve && a.bool_or("clip", modern)?;
    let mut knots = 0;
    for &(name, _) in keys {
        if let Some(row) = a.opt_list(name)? {
            if row.len() > MAX_POINTS {
                return Err("curve exceeds point limit".into());
            }
            knots += row.len();
        }
    }
    reserve(NativeCost {
        bytes: keys.len() * size_of::<Table>() + knots * 64 + count * 48,
        work: if mode == "linear" {
            knots * 4 + count * 64
        } else {
            knots * STEPS * 8 + keys.len() * BINS * 8 + count * 32
        },
        ..point_cost(count * if raw { 2 } else { 1 })
    })?;
    let factors = texture::field(&a, "factor", count, 1.)?;
    let lo = if op == Op::VectorCurve { -1. } else { 0. };
    let maps = keys
        .iter()
        .map(|&key| Channel::new(a, key, mode, lo, extrapolate))
        .collect::<Result<Vec<_>, _>>()?;
    let apply = |i: usize, k: usize, x: f64| {
        let factor = factors[i];
        if factor == 0. {
            return x;
        }
        let value = if color { maps[3].apply(x) } else { x };
        let y = maps[k].apply(value);
        let y = if clip { y.clamp(0., 1.) } else { y };
        if factor == 1. {
            y
        } else {
            x + f64::from(factor) * (y - x)
        }
    };
    if color {
        let mut colors = if modern {
            texture::color_field(a, input, count, [0.; 4])?
        } else {
            a.list(input)?
                .iter()
                .map(|v| v.color()?.srgba())
                .collect::<Result<Vec<_>, _>>()?
        };
        for (i, row) in colors.iter_mut().enumerate() {
            for (k, c) in row[..3].iter_mut().enumerate() {
                *c = apply(i, k, (*c).into()) as f32;
            }
            if raw {
                row[3] = 1.;
            }
        }
        if raw {
            return texture::color_result(&colors);
        }
        let values = if modern {
            attributes::Kind::Color.encode(colors.into_iter().map(|c| c.map(f64::from)))?
        } else {
            let colors = colors
                .into_iter()
                .map(|rgba| {
                    Ok(Value::Color(super::super::color::from_rgba(
                        rgba.map(|c| c.clamp(0., 1.)),
                    )?))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Value::List(crate::List::typed(Type::Color, colors))
        };
        return Ok(values);
    }
    if op == Op::ScalarCurve {
        let values = attributes::scalars(a.req(input)?)?;
        return numbers(
            values.into_iter().enumerate().map(|(i, x)| apply(i, 0, x)),
            Unit::Number,
        );
    }
    let vectors = a
        .list(input)?
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let p = read_vector::<3>(v, Unit::Number)?;
            numbers([0, 1, 2].map(|k| apply(i, k, p[k])), Unit::Number)
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Value::List(crate::List::typed(Type::vec(NUM, 3), vectors)))
}
