use super::{operations::*, *};
use crate::args::Args;
use crate::{Type, Unit, Value};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Space {
    Rgb,
    Hsl,
    Hsv,
    Oklab,
    Oklch,
}
type Definition = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    [(&'static str, Unit); 3],
);
const DEFINITIONS: [Definition; 5] = [
    (
        "Rgb",
        "Construct a color from red, green, blue, and optional alpha components.",
        "Color.to_rgb",
        "Convert the color to red, green, blue, and alpha components.",
        [
            ("red", Unit::Number),
            ("green", Unit::Number),
            ("blue", Unit::Number),
        ],
    ),
    (
        "Hsl",
        "Construct a color from hue, saturation, lightness, and optional alpha.",
        "Color.to_hsl",
        "Convert the color to hue, saturation, lightness, and alpha components.",
        [
            ("hue", Unit::Angle),
            ("saturation", Unit::Number),
            ("lightness", Unit::Number),
        ],
    ),
    (
        "Hsv",
        "Construct a color from hue, saturation, value, and optional alpha.",
        "Color.to_hsv",
        "Convert the color to hue, saturation, value, and alpha components.",
        [
            ("hue", Unit::Angle),
            ("saturation", Unit::Number),
            ("value", Unit::Number),
        ],
    ),
    (
        "Oklab",
        "Construct a color from OKLab lightness, a, b, and optional alpha.",
        "Color.to_oklab",
        "Convert the color to OKLab lightness, a, b, and alpha components.",
        [
            ("lightness", Unit::Number),
            ("a", Unit::Number),
            ("b", Unit::Number),
        ],
    ),
    (
        "Oklch",
        "Construct a color from OKLCH lightness, chroma, hue, and optional alpha.",
        "Color.to_oklch",
        "Convert the color to OKLCH lightness, chroma, hue, and alpha components.",
        [
            ("lightness", Unit::Number),
            ("chroma", Unit::Number),
            ("hue", Unit::Angle),
        ],
    ),
];
impl Space {
    pub const ALL: [Self; 5] = [Self::Rgb, Self::Hsl, Self::Hsv, Self::Oklab, Self::Oklch];
    pub(super) fn definition(self) -> &'static Definition {
        &DEFINITIONS[self as usize]
    }
    pub(super) fn signature(self, constructor: bool) -> (Vec<(&'static str, Type, bool)>, Type) {
        let ch = self.definition().4;
        if constructor {
            let mut params: Vec<_> = ch
                .into_iter()
                .map(|(n, u)| (n, Type::num(u), true))
                .collect();
            params.push(("alpha", Type::number(), false));
            if matches!(self, Self::Oklab | Self::Oklch) {
                params.push(gamut_parameter());
            }
            (params, Type::Color)
        } else {
            let fields = Type::record(
                ch.into_iter()
                    .chain([("alpha", Unit::Number)])
                    .map(|(n, u)| (n, Type::num(u))),
            );
            (vec![("color", Type::Color, true)], fields)
        }
    }
    pub(super) fn construct(self, args: &imbl::OrdMap<String, Value>) -> Result<Value, String> {
        let a = Args::named(args, "color");
        let defs = self.definition().4;
        let alpha_f = bounded(&a, "alpha", Some(1.0))?;
        let alpha = a
            .opt_number("alpha")?
            .map_or(crate::Fraction::from(1), |n| n.value);
        if self == Self::Rgb {
            let mut exact = [alpha; 4];
            for (out, (name, _)) in exact.iter_mut().zip(defs) {
                *out = bounded_fraction(a.fraction(name, Unit::Number)?, name)?;
            }
            return Ok(Value::Color(exact.into()));
        }
        let mut ch = [0.0, 0.0, 0.0, alpha_f];
        for (out, (name, unit)) in ch.iter_mut().zip(defs) {
            *out = if unit == Unit::Angle {
                angle(&a, name)?
            } else if matches!(self, Self::Oklab) && matches!(name, "a" | "b")
                || matches!(self, Self::Oklch) && name == "chroma"
            {
                scalar(&a, name, None)?
            } else {
                bounded(&a, name, None)?
            };
        }
        let rgba = match self {
            Self::Rgb => unreachable!(),
            Self::Hsl => hsl_to_rgba(ch),
            Self::Hsv => hsv_to_rgba(ch),
            Self::Oklab => map_oklab(
                panko::Oklab {
                    l: ch[0],
                    a: ch[1],
                    b: ch[2],
                },
                ch[3],
                gamut(&a)?,
            )?,
            Self::Oklch => {
                if ch[1] < 0.0 {
                    return Err("Oklch chroma must be nonnegative".into());
                }
                map_oklab(oklch_to_oklab([ch[0], ch[1], ch[2]]), ch[3], gamut(&a)?)?
            }
        };
        let mut result = from_rgba(rgba)?;
        result.0.a = alpha;
        Ok(Value::Color(result))
    }
    pub(super) fn convert(self, args: &imbl::OrdMap<String, Value>) -> Result<Value, String> {
        let color = Args::named(args, "color").color("color")?;
        let ch = self.definition().4;
        let [v0, v1, v2] = if self == Self::Rgb {
            [color.0.r, color.0.g, color.0.b].map(Value::scalar)
        } else {
            let rgba = color.srgba()?;
            let raw = match self {
                Self::Rgb => unreachable!(),
                Self::Hsl => {
                    let v = rgba_to_hsl(rgba);
                    [v[0], v[1], v[2]]
                }
                Self::Hsv => {
                    let v = rgba_to_hsv(rgba);
                    [v[0], v[1], v[2]]
                }
                Self::Oklab => {
                    let lab = rgba_to_oklab(rgba);
                    [lab.l, lab.a, lab.b]
                }
                Self::Oklch => oklab_to_oklch(rgba_to_oklab(rgba)),
            };
            [
                value(raw[0], ch[0].1)?,
                value(raw[1], ch[1].1)?,
                value(raw[2], ch[2].1)?,
            ]
        };
        Ok(Value::record([
            (ch[0].0, v0),
            (ch[1].0, v1),
            (ch[2].0, v2),
            ("alpha", Value::scalar(color.0.a)),
        ]))
    }
}
