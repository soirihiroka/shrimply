//! Mix Color on scene-linear channels. Only Mix interpolates alpha.
use super::*;

define_string_enum! {
    #[derive(Clone, Copy)]
    pub enum Mode ("color blend mode") {
        Mix => "mix", Darken => "darken", Multiply => "multiply", Burn => "burn",
        Lighten => "lighten", Screen => "screen", Dodge => "dodge", Add => "add",
        Overlay => "overlay", SoftLight => "soft_light", LinearLight => "linear_light",
        Difference => "difference", Exclusion => "exclusion", Subtract => "subtract",
        Divide => "divide", Hue => "hue", Saturation => "saturation", Color => "color",
        Value => "value",
    }
}

pub(super) fn signature() -> (Vec<(&'static str, Type, bool)>, Type) {
    (
        vec![
            ("a", texture::color_type(), false),
            ("b", texture::color_type(), false),
            ("factor", strands::field_type(NUM), false),
            ("mode", Mode::ty(), false),
            ("clamp_factor", Type::Bool, false),
            ("clamp_result", Type::Bool, false),
        ],
        texture::color_outputs(),
    )
}

// Hue in turns. Keep the saturation and value of out-of-gamut inputs,
// including the finite limit used by Geometry Nodes at zero value.
pub(super) fn rgb_to_hsv([r, g, b]: [f32; 3]) -> [f32; 3] {
    const EPS: f32 = 1e-20;
    let v = r.max(g).max(b);
    let chroma = v - r.min(g).min(b);
    let (offset, delta) = if v == r {
        (0., g - b)
    } else if v == g {
        (1. / 3., b - r)
    } else {
        (2. / 3., r - g)
    };
    let h = (offset + delta / (6. * chroma + EPS)).rem_euclid(1.);
    [h, chroma / (v + EPS), v]
}

pub(super) fn hsv_to_rgb([h, s, v]: [f32; 3]) -> [f32; 3] {
    let x = 6. * h.rem_euclid(1.);
    [
        (x - 3.).abs() - 1.,
        2. - (x - 2.).abs(),
        2. - (x - 4.).abs(),
    ]
    .map(|c| v * (1. + s * (c.clamp(0., 1.) - 1.)))
}

fn blend(mode: Mode, a: &mut [f32; 4], b: [f32; 4], t: f32) {
    let mix = |x: f32, y: f32| (1. - t) * x + t * y;
    if matches!(mode, Mode::Mix) {
        *a = std::array::from_fn(|i| mix(a[i], b[i]));
        return;
    }
    if matches!(
        mode,
        Mode::Hue | Mode::Color | Mode::Saturation | Mode::Value
    ) {
        let rgb = [a[0], a[1], a[2]];
        let [h, s, v] = rgb_to_hsv(rgb);
        let [h2, s2, v2] = rgb_to_hsv([b[0], b[1], b[2]]);
        let blended = match mode {
            Mode::Hue | Mode::Color if s2 != 0. => {
                let sat = if matches!(mode, Mode::Hue) { s } else { s2 };
                let target = hsv_to_rgb([h2, sat, v]);
                std::array::from_fn(|i| mix(rgb[i], target[i]))
            }
            Mode::Saturation if s != 0. => hsv_to_rgb([h, mix(s, s2), v]),
            Mode::Value => hsv_to_rgb([h, s, mix(v, v2)]),
            _ => rgb,
        };
        a[..3].copy_from_slice(&blended);
        return;
    }
    for (out, y) in a[..3].iter_mut().zip(b) {
        let x = *out;
        *out = match mode {
            Mode::Darken => mix(x, x.min(y)),
            Mode::Lighten => mix(x, x.max(y)),
            Mode::Multiply => x * mix(1., y),
            Mode::Burn => {
                let d = mix(1., y);
                if d <= 0. {
                    0.
                } else {
                    (1. - (1. - x) / d).clamp(0., 1.)
                }
            }
            Mode::Screen => x + t * y * (1. - x),
            Mode::Dodge => {
                let d = 1. - t * y;
                if x == 0. {
                    0.
                } else if d <= 0. {
                    1.
                } else {
                    (x / d).min(1.)
                }
            }
            Mode::Add => x + t * y,
            Mode::Overlay => x + t * (2. * y - 1.) * x.min(1. - x),
            Mode::SoftLight => x + t * (2. * y - 1.) * x * (1. - x),
            Mode::LinearLight => x + t * (2. * y - 1.),
            Mode::Difference => mix(x, (x - y).abs()),
            Mode::Exclusion => (x + t * y * (1. - 2. * x)).max(0.),
            Mode::Subtract => x - t * y,
            Mode::Divide => {
                if y == 0. {
                    x
                } else {
                    mix(x, x / y)
                }
            }
            _ => unreachable!(),
        };
    }
}

pub(super) fn evaluate(
    a: Args<'_>,
    mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
) -> Result<Value, String> {
    let mode = Mode::parse(a.str_or("mode", "mix")?)?;
    let clamp_factor = a.bool_or("clamp_factor", true)?;
    let clamp_result = a.bool_or("clamp_result", false)?;
    let n = sockets::count(a, &["factor"], &["a", "b"])?;
    reserve(NativeCost {
        work: n * 128,
        bytes: n * 48,
        ..point_cost(2 * n)
    })?;
    let gray = [0.5, 0.5, 0.5, 1.];
    let mut rows = texture::color_field(a, "a", n, gray)?;
    let other = texture::color_field(a, "b", n, gray)?;
    let factors = texture::field(&a, "factor", n, 1.)?;
    for ((row, b), t) in rows.iter_mut().zip(other).zip(factors) {
        blend(mode, row, b, if clamp_factor { t.clamp(0., 1.) } else { t });
        if clamp_result {
            *row = row.map(|x| x.clamp(0., 1.));
        }
    }
    texture::color_result(&rows)
}
