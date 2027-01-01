//! Scene-linear color operations for numeric geometry fields.
use super::*;
use panko::Vec4;

define_string_enum! {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Space ("color space") { Rgb => "rgb", Hsv => "hsv", Hsl => "hsl" }
}
define_string_enum! {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Interpolation ("ramp interpolation") {
        Linear => "linear", Constant => "constant", Ease => "ease",
        Cardinal => "cardinal", BSpline => "b_spline",
    }
}
define_string_enum! {
    #[derive(Clone, Copy)]
    pub enum Hue ("hue path") {
        Near => "near", Far => "far", Clockwise => "cw", Counterclockwise => "ccw",
    }
}

const CHANNELS: [&str; 4] = ["first", "second", "third", "alpha"];

pub(super) fn signature(op: Op) -> (Vec<(&'static str, Type, bool)>, Type) {
    let space = ("space", Space::ty(), false);
    let colors = ("colors", texture::color_type(), true);
    let args = match op {
        Op::LinearRamp => vec![
            ("values", Type::list(NUM), true),
            colors,
            ("positions", Type::list(NUM), false),
            space,
            ("interpolation", Interpolation::ty(), false),
            ("hue", Hue::ty(), false),
        ],
        Op::LinearGamma => vec![colors, ("gamma", strands::field_type(NUM), true)],
        Op::CombineColor => {
            let mut args = CHANNELS
                .map(|name| (name, strands::field_type(NUM), name != "alpha"))
                .to_vec();
            args.push(space);
            args
        }
        Op::SeparateColor => {
            return (
                vec![colors, space],
                Type::record(CHANNELS.map(|name| (name, Type::list(NUM)))),
            );
        }
        _ => unreachable!(),
    };
    (args, texture::color_outputs())
}

impl Space {
    fn split(self, [r, g, b, a]: [f32; 4]) -> [f32; 4] {
        if self == Self::Rgb {
            return [r, g, b, a];
        }
        let [h, s, v] = blend::rgb_to_hsv([r, g, b]);
        if self == Self::Hsv {
            return [h, s, v, a];
        }
        let low = r.min(g).min(b);
        let sum = v + low;
        let l = (sum * 0.5).min(1.);
        let s = if v == low {
            0.
        } else {
            (v - low) / if l > 0.5 { 2. - sum } else { sum }
        };
        [h, s, l, a]
    }

    fn join(self, [h, s, v, a]: [f32; 4]) -> [f32; 4] {
        let hue = h.clamp(0., 1.);
        let [r, g, b] = match self {
            Self::Rgb => [h, s, v],
            Self::Hsv => blend::hsv_to_rgb([hue, s, v]),
            Self::Hsl => {
                let chroma = s * (1. - (2. * v - 1.).abs());
                blend::hsv_to_rgb([hue, 1., 1.]).map(|x| v + chroma * (x - 0.5))
            }
        };
        [r, g, b, a]
    }
}

impl Hue {
    fn delta(self, d: f32) -> f32 {
        match self {
            Self::Near if d.abs() > 0.5 => d - d.signum(),
            Self::Far if d == 0. => 1.,
            Self::Far if d.abs() < 0.5 => d - d.signum(),
            Self::Clockwise if d < 0. => d + 1.,
            Self::Counterclockwise if d > 0. => d - 1.,
            _ => d,
        }
    }
}

struct Stops {
    colors: Vec<[f32; 4]>,
    endpoints: [[f32; 4]; 2],
    positions: Vec<f32>,
    space: Space,
    hue: Hue,
    interpolation: Interpolation,
}

impl Stops {
    fn read(a: Args<'_>, space: Space, n: usize) -> Result<Self, String> {
        let interpolation = Interpolation::parse(a.str_or("interpolation", "linear")?)?;
        let hue = Hue::parse(a.str_or("hue", "near")?)?;
        if space != Space::Rgb && interpolation != Interpolation::Linear {
            return Err("HSV and HSL ramps interpolate along a hue path".into());
        }
        if space == Space::Rgb && a.opt("hue").is_some() {
            return Err("a hue path requires HSV or HSL".into());
        }
        if n == 0 {
            return Err("expected at least one color stop".into());
        }
        let mut colors = texture::color_field(a, "colors", n, [0.; 4])?;
        let positions = if a.opt("positions").is_some() {
            texture::field(&a, "positions", n, 0.)?
        } else {
            (0..n).map(|i| i as f32 / (n - 1).max(1) as f32).collect()
        };
        if positions.iter().any(|x| !(0. ..=1.).contains(x))
            || positions.windows(2).any(|p| p[0] > p[1])
        {
            return Err("expected ordered color positions from 0 to 1".into());
        }
        // Hue conversion can lose out-of-gamut values. Outside the
        // interpolated span, return the exact original end colors.
        let endpoints = [colors[0], colors[n - 1]];
        if space != Space::Rgb && n > 1 {
            for c in &mut colors {
                *c = space.split(*c);
                if !c.iter().all(|value| value.is_finite()) {
                    return Err("undefined saturation at a color stop".into());
                }
            }
        }
        Ok(Self {
            endpoints,
            colors,
            positions,
            space,
            hue,
            interpolation,
        })
    }

    fn sample(&self, x: f32) -> [f32; 4] {
        let p = &self.positions;
        let n = p.len();
        let spline = matches!(
            self.interpolation,
            Interpolation::Cardinal | Interpolation::BSpline
        );
        let right = p.partition_point(|&v| v <= x);
        let left = right.saturating_sub(1);
        let c = &self.colors;
        if n == 1 || !spline && x <= p[0] {
            return self.endpoints[0];
        }
        if !spline && right == n {
            return self.endpoints[1];
        }
        if self.interpolation == Interpolation::Constant {
            return c[left];
        }
        // Virtual end stops at 0 and 1 continue the cubic outside the palette.
        let lo = if right == 0 { 0. } else { p[left] };
        let hi = p.get(right).copied().unwrap_or(1.);
        let t = if hi == lo {
            f32::from(right == 0)
        } else {
            ((x - lo) / (hi - lo)).clamp(0., 1.)
        };
        let a = Vec4::from_array(c[left]);
        let b = Vec4::from_array(c[right.min(n - 1)]);
        if spline {
            let prev = Vec4::from_array(c[left.saturating_sub(1)]);
            let next = Vec4::from_array(c[(right + 1).min(n - 1)]);
            let value = if self.interpolation == Interpolation::Cardinal {
                // Cubic Hermite with the cardinal tension used by color stops.
                let u = 1. - t;
                a.lerp(b, texture::smooth(t)) + 0.71 * t * u * ((b - prev) * u - (next - a) * t)
            } else {
                let weight = |i: f64| rasterize::Kernel::Cubic.weight(i - f64::from(t)) as f32;
                // Evaluate relative to the left stop. Constant channels,
                // notably opaque alpha for instance tints, stay exact.
                a + (prev - a) * weight(-1.) + (b - a) * weight(1.) + (next - a) * weight(2.)
            };
            return value.clamp(Vec4::ZERO, Vec4::ONE).to_array();
        }
        let t = if self.interpolation == Interpolation::Ease {
            texture::smooth(t)
        } else {
            t
        };
        let mut value = a.lerp(b, t);
        if self.space != Space::Rgb {
            value.x = (a.x + self.hue.delta(b.x - a.x) * t).rem_euclid(1.);
        }
        self.space.join(value.to_array())
    }
}

pub(super) fn evaluate(
    op: Op,
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let n = match op {
        Op::LinearRamp => a.list("values")?.len(),
        Op::CombineColor => sockets::count(a, &CHANNELS, &[])?,
        _ => sockets::count(a, &["gamma"], &["colors"])?,
    };
    let stops = if op == Op::LinearRamp {
        sockets::tuple_len(a.req("colors")?)?.unwrap_or(1)
    } else {
        0
    };
    if n > MAX_POINTS || stops > MAX_POINTS {
        return Err("color field exceeds point limit".into());
    }
    reserve(NativeCost {
        work: (n + stops) * 128,
        bytes: (n + stops) * 48,
        ..point_cost(2 * n)
    })?;
    let space = Space::parse(a.str_or("space", "rgb")?)?;
    let mut rows = Vec::new();
    match op {
        Op::LinearRamp => {
            let palette = Stops::read(a, space, stops)?;
            rows.extend(
                texture::field(&a, "values", n, 0.)?
                    .into_iter()
                    .map(|x| palette.sample(x)),
            );
        }
        Op::CombineColor => {
            let [x, y, z, alpha] = CHANNELS.map(|key| texture::field(&a, key, n, 1.));
            let (x, y, z, alpha) = (x?, y?, z?, alpha?);
            rows.extend((0..n).map(|i| space.join([x[i], y[i], z[i], alpha[i]])));
        }
        Op::SeparateColor | Op::LinearGamma => {
            let mut input = texture::color_field(a, "colors", n, [0.; 4])?;
            if op == Op::SeparateColor {
                for row in &mut input {
                    *row = space.split(*row);
                }
                let mut fields = Vec::with_capacity(4);
                for (i, key) in CHANNELS.into_iter().enumerate() {
                    fields.push((
                        key,
                        numbers(input.iter().map(|v| f64::from(v[i])), Unit::Number)?,
                    ));
                }
                return Ok(Value::record(fields));
            }
            for (color, g) in input.iter_mut().zip(texture::field(&a, "gamma", n, 1.)?) {
                for x in &mut color[..3] {
                    if *x > 0. {
                        *x = x.powf(g);
                    }
                }
            }
            rows = input;
        }
        _ => unreachable!(),
    }
    texture::color_result(&rows)
}
