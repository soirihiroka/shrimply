//! One native color registry/evaluator for preparation and retained playback.
use super::*;
use crate::args::Args;
use crate::{Color, Fraction, Number, Type, Unit, Value, math};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    Construct(Space),
    Convert(Space),
    Mix,
    Alpha,
    Lightness,
    Chroma,
    Hue,
    Rotate,
    Luminance,
    Contrast,
    Over,
    Distance,
}

const METHODS: [(Op, &str, &str); 10] = [
    (
        Op::Mix,
        "Color.mix",
        "Interpolate toward another color using an amount, color space, hue path, and gamut policy.",
    ),
    (
        Op::Alpha,
        "Color.with_alpha",
        "Return the same color with the requested opacity.",
    ),
    (
        Op::Lightness,
        "Color.with_lightness",
        "Set the perceptual lightness, applying the specified gamut policy.",
    ),
    (
        Op::Chroma,
        "Color.with_chroma",
        "Set the OKLCH chroma, applying the specified gamut policy.",
    ),
    (
        Op::Hue,
        "Color.with_hue",
        "Set the OKLCH hue, applying the specified gamut policy.",
    ),
    (
        Op::Rotate,
        "Color.rotate_hue",
        "Rotate the color's hue by an angle.",
    ),
    (
        Op::Luminance,
        "Color.luminance",
        "Calculate the color's relative luminance from linear RGB.",
    ),
    (
        Op::Contrast,
        "Color.contrast",
        "Calculate the WCAG contrast ratio between two colors from their relative luminance.",
    ),
    (
        Op::Over,
        "Color.over",
        "Alpha-composite this foreground color over a background.",
    ),
    (
        Op::Distance,
        "Color.distance",
        "Calculate the perceptual distance between two colors in OKLab.",
    ),
];

pub(super) fn gamut_parameter() -> (&'static str, Type, bool) {
    (
        "gamut",
        Type::string_choices(Gamut::ALL.map(Gamut::name)),
        false,
    )
}

impl Op {
    pub const ALPHA_ALIAS: &'static str = "Color.alpha";

    pub fn all() -> impl Iterator<Item = Self> {
        Space::ALL
            .into_iter()
            .flat_map(|s| [Self::Construct(s), Self::Convert(s)])
            .chain(METHODS.map(|(op, _, _)| op))
    }

    pub fn from_name(name: &str) -> Option<Self> {
        if name == Self::ALPHA_ALIAS {
            return Some(Self::Alpha);
        }
        Self::all().find(|op| op.name() == name)
    }

    pub fn name(self) -> &'static str {
        self.declaration().0
    }
    pub fn documentation(self) -> &'static str {
        self.declaration().1
    }

    pub fn declaration(self) -> (&'static str, &'static str) {
        match self {
            Self::Construct(s) => (s.definition().0, s.definition().1),
            Self::Convert(s) => (s.definition().2, s.definition().3),
            _ => METHODS
                .iter()
                .find_map(|&(op, n, d)| (op == self).then_some((n, d)))
                .expect("native color operation"),
        }
    }

    pub fn is_method(self) -> bool {
        !matches!(self, Self::Construct(_))
    }

    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        if let Self::Construct(s) | Self::Convert(s) = self {
            return s.signature(matches!(self, Self::Construct(_)));
        }
        let (c, n, ang) = (Type::Color, Type::number(), Type::angle());
        let mut params = vec![("color", c.clone(), true)];
        let mut result = c.clone();
        match self {
            Self::Mix => params.extend([
                ("other", c, true),
                ("amount", n, true),
                (
                    "space",
                    Type::string_choices(MixSpace::ALL.map(MixSpace::name)),
                    false,
                ),
                (
                    "hue",
                    Type::string_choices(HueInterpolation::ALL.map(HueInterpolation::name)),
                    false,
                ),
                gamut_parameter(),
            ]),
            Self::Alpha => params.push(("alpha", Type::union_of([n, Type::percent()]), true)),
            Self::Lightness => params.extend([("lightness", n, true), gamut_parameter()]),
            Self::Chroma => params.extend([("chroma", n, true), gamut_parameter()]),
            Self::Hue => params.extend([("hue", ang, true), gamut_parameter()]),
            Self::Rotate => params.extend([("angle", ang, true), gamut_parameter()]),
            Self::Luminance => result = n,
            Self::Contrast | Self::Distance => {
                params.push(("other", c, true));
                result = n;
            }
            Self::Over => params.push(("background", c, true)),
            _ => unreachable!(),
        }
        (params, result)
    }

    pub fn work(self) -> usize {
        if matches!(self, Self::Convert(_)) {
            3
        } else {
            Ramp::MAX_SAMPLE_WORK
        }
    }

    pub fn execute(self, args: &imbl::OrdMap<String, Value>) -> Result<Value, String> {
        match self {
            Self::Construct(s) => return s.construct(args),
            Self::Convert(s) => return s.convert(args),
            _ => {}
        }
        let a = Args::named(args, "color");
        let color = a.color("color")?;
        let rgba = color.srgba()?;
        let (zero, one) = (Fraction::from(0), Fraction::from(1));
        match self {
            Self::Mix => {
                let other = a.color("other")?;
                let amount = bounded_fraction(a.number("amount")?.value, "amount")?;
                if amount == zero {
                    return Ok(Value::Color(color));
                }
                if amount == one {
                    return Ok(Value::Color(other));
                }
                let options = MixOptions {
                    space: a.str_or("space", "oklab")?.parse()?,
                    hue: a.str_or("hue", "shorter")?.parse()?,
                    gamut: gamut(&a)?,
                };
                let mut mixed = from_rgba(mix_rgba(
                    rgba,
                    other.srgba()?,
                    math::to_f64(amount)?,
                    options,
                )?)?;
                if color.0.a == other.0.a {
                    mixed.0.a = color.0.a;
                }
                Ok(Value::Color(mixed))
            }
            Self::Alpha => {
                let alpha = a.number("alpha")?;
                if !matches!(alpha.unit, Unit::Number | Unit::Percent) {
                    return Err("color argument 'alpha' requires a Number or Percent".into());
                }
                let mut out = color;
                out.0.a = bounded_fraction(alpha.value, "alpha")?;
                Ok(Value::Color(out))
            }
            Self::Lightness | Self::Chroma | Self::Hue | Self::Rotate => {
                let mut lch = oklab_to_oklch(rgba_to_oklab(rgba));
                match self {
                    Self::Lightness => lch[0] = bounded(&a, "lightness", None)?,
                    Self::Chroma => {
                        lch[1] = scalar(&a, "chroma", None)?;
                        if lch[1] < 0.0 {
                            return Err("chroma must be nonnegative".into());
                        }
                    }
                    Self::Hue => lch[2] = angle(&a, "hue")?,
                    Self::Rotate => lch[2] = (lch[2] + angle(&a, "angle")?).rem_euclid(360.0),
                    _ => unreachable!(),
                }
                let mut adjusted = from_rgba(map_oklab(oklch_to_oklab(lch), rgba[3], gamut(&a)?)?)?;
                adjusted.0.a = color.0.a;
                Ok(Value::Color(adjusted))
            }
            Self::Luminance => value(relative_luminance(rgba)?, Unit::Number),
            Self::Contrast => {
                let other = a.color("other")?;
                if color.0.a != one || other.0.a != one {
                    return Err(
                        "contrast requires opaque colors; use .over(background) first".into(),
                    );
                }
                value(contrast(rgba, other.srgba()?)?, Unit::Number)
            }
            Self::Over => {
                let bg = a.color("background")?;
                let bg_rgba = bg.srgba()?;
                if color.0.a == zero && bg.0.a == zero {
                    return Ok(Value::Color(Color::from([zero; 4])));
                }
                if color.0.a == one || bg.0.a == zero {
                    return Ok(Value::Color(color));
                }
                if color.0.a == zero {
                    return Ok(Value::Color(bg));
                }
                from_rgba(over(rgba, bg_rgba)?).map(Value::Color)
            }
            Self::Distance => {
                let (p, q) = (
                    rgba_to_oklab(rgba),
                    rgba_to_oklab(a.color("other")?.srgba()?),
                );
                value((p.l - q.l).hypot(p.a - q.a).hypot(p.b - q.b), Unit::Number)
            }
            _ => unreachable!(),
        }
    }
}

pub(super) fn scalar(a: &Args<'_>, name: &str, default: Option<f64>) -> Result<f32, String> {
    let v = match default {
        Some(d) => a.f64_unit_or(name, Unit::Number, d)?,
        None => math::to_f64(a.fraction(name, Unit::Number)?)?,
    } as f32;
    if !v.is_finite() {
        return Err(format!(
            "color argument '{name}' must be finite and representable"
        ));
    }
    Ok(v)
}

pub(super) fn bounded(a: &Args<'_>, name: &str, default: Option<f64>) -> Result<f32, String> {
    if let Some(v) = a.get(name) {
        bounded_fraction(v.number()?.value, name)?;
    }
    scalar(a, name, default)
}

pub(super) fn bounded_fraction(value: Fraction, name: &str) -> Result<Fraction, String> {
    if !value.is_finite() || !(Fraction::from(0)..=Fraction::from(1)).contains(&value) {
        return Err(format!(
            "color argument '{name}' must be finite within 0..=1"
        ));
    }
    Ok(value)
}

pub(super) fn angle(a: &Args<'_>, name: &str) -> Result<f32, String> {
    let n = a.number(name)?;
    if n.unit != Unit::Angle {
        return Err(format!(
            "color argument '{name}' requires an angle, such as 45deg"
        ));
    }
    let wrapped = if n.value > Fraction::from(-360) && n.value < Fraction::from(360) {
        n.value
    } else {
        n.binary(
            "%",
            Number {
                value: Fraction::from(360),
                unit: Unit::Angle,
            },
        )?
        .value
    };
    Ok(math::to_f64(wrapped)?.rem_euclid(360.0) as f32)
}

pub(super) fn gamut(a: &Args<'_>) -> Result<Gamut, String> {
    a.str_or("gamut", "chroma")?.parse()
}

pub(super) fn value(v: f32, unit: Unit) -> Result<Value, String> {
    Ok(Value::num(
        math::functions::approximate(f64::from(v))?,
        unit,
    ))
}
