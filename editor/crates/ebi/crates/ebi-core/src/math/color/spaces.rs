use super::{operations::*, *};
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
pub(super) struct Definition {
    pub constructor_docs: &'static str,
    pub constructor: &'static str,
    pub method_docs: &'static str,
    pub method: &'static str,
    pub channels: [(&'static str, Unit); 3],
}
const DEFINITIONS: [Definition; 5] = [
    Definition {
        constructor: "Rgb",
        constructor_docs: "Construct a color from red, green, blue, and optional alpha components.",
        method: "Color.to_rgb",
        method_docs: "Convert the color to red, green, blue, and alpha components.",
        channels: [
            ("red", Unit::Number),
            ("green", Unit::Number),
            ("blue", Unit::Number),
        ],
    },
    Definition {
        constructor: "Hsl",
        constructor_docs: "Construct a color from hue, saturation, lightness, and optional alpha.",
        method: "Color.to_hsl",
        method_docs: "Convert the color to hue, saturation, lightness, and alpha components.",
        channels: [
            ("hue", Unit::Angle),
            ("saturation", Unit::Number),
            ("lightness", Unit::Number),
        ],
    },
    Definition {
        constructor: "Hsv",
        constructor_docs: "Construct a color from hue, saturation, value, and optional alpha.",
        method: "Color.to_hsv",
        method_docs: "Convert the color to hue, saturation, value, and alpha components.",
        channels: [
            ("hue", Unit::Angle),
            ("saturation", Unit::Number),
            ("value", Unit::Number),
        ],
    },
    Definition {
        constructor: "Oklab",
        constructor_docs: "Construct a color from OKLab lightness, a, b, and optional alpha.",
        method: "Color.to_oklab",
        method_docs: "Convert the color to OKLab lightness, a, b, and alpha components.",
        channels: [
            ("lightness", Unit::Number),
            ("a", Unit::Number),
            ("b", Unit::Number),
        ],
    },
    Definition {
        constructor: "Oklch",
        constructor_docs: "Construct a color from OKLCH lightness, chroma, hue, and optional alpha.",
        method: "Color.to_oklch",
        method_docs: "Convert the color to OKLCH lightness, chroma, hue, and alpha components.",
        channels: [
            ("lightness", Unit::Number),
            ("chroma", Unit::Number),
            ("hue", Unit::Angle),
        ],
    },
];
impl Space {
    pub const ALL: [Self; 5] = [Self::Rgb, Self::Hsl, Self::Hsv, Self::Oklab, Self::Oklch];
    pub(super) fn definition(self) -> &'static Definition {
        &DEFINITIONS[self as usize]
    }
    pub(super) fn signature(self, constructor: bool) -> (Vec<(&'static str, Type, bool)>, Type) {
        let definition = self.definition();
        if constructor {
            let mut parameters = definition
                .channels
                .into_iter()
                .map(|(name, unit)| (name, Type::num(unit), true))
                .collect::<Vec<_>>();
            parameters.push(("alpha", Type::number(), false));
            if matches!(self, Self::Oklab | Self::Oklch) {
                parameters.push(gamut_parameter());
            }
            (parameters, Type::Color)
        } else {
            let fields = Type::record(
                definition
                    .channels
                    .into_iter()
                    .chain([("alpha", Unit::Number)])
                    .map(|(name, unit)| (name, Type::num(unit))),
            );
            (vec![("color", Type::Color, true)], fields)
        }
    }
    pub(super) fn construct(self, args: &imbl::OrdMap<String, Value>) -> Result<Value, String> {
        let mut channels = [0.0; 4];
        for (out, (name, unit)) in channels.iter_mut().zip(self.definition().channels) {
            *out = if unit == Unit::Angle {
                angle(args, name)?
            } else if matches!(self, Self::Oklab) && matches!(name, "a" | "b")
                || matches!(self, Self::Oklch) && name == "chroma"
            {
                scalar(args, name, None)?
            } else {
                bounded(args, name, None)?
            };
        }
        channels[3] = bounded(args, "alpha", Some(1.0))?;
        let alpha = args
            .get("alpha")
            .map(|value| value.number().map(|number| number.value))
            .transpose()?
            .unwrap_or(crate::Fraction::from(1));
        if self == Self::Rgb {
            let mut channels = [alpha; 4];
            for (out, (name, _)) in channels.iter_mut().zip(self.definition().channels) {
                *out = required(args, name)?.number()?.value;
            }
            return Ok(Value::Color(channels.into()));
        }
        let rgba = match self {
            Self::Rgb => unreachable!("exact RGB returned above"),
            Self::Hsl => hsl_to_rgba(channels),
            Self::Hsv => hsv_to_rgba(channels),
            Self::Oklab => map_oklab(
                panko::Oklab {
                    l: channels[0],
                    a: channels[1],
                    b: channels[2],
                },
                channels[3],
                gamut(args)?,
            )?,
            Self::Oklch => {
                if channels[1] < 0.0 {
                    return Err("Oklch chroma must be nonnegative".into());
                }
                map_oklab(
                    oklch_to_oklab([channels[0], channels[1], channels[2]]),
                    channels[3],
                    gamut(args)?,
                )?
            }
        };
        let mut result = from_rgba(rgba)?;
        result.0.a = alpha;
        Ok(Value::Color(result))
    }
    pub(super) fn convert(self, args: &imbl::OrdMap<String, Value>) -> Result<Value, String> {
        let color = color(args, "color")?;
        let channels = self.definition().channels;
        let [v0, v1, v2] = if self == Self::Rgb {
            [color.0.r, color.0.g, color.0.b].map(Value::scalar)
        } else {
            let rgba = color.srgba()?;
            let raw = match self {
                Self::Rgb => unreachable!(),
                Self::Hsl => rgba_to_hsl(rgba),
                Self::Hsv => rgba_to_hsv(rgba),
                Self::Oklab => {
                    let lab = rgba_to_oklab(rgba);
                    [lab.l, lab.a, lab.b, rgba[3]]
                }
                Self::Oklch => {
                    let lch = oklab_to_oklch(rgba_to_oklab(rgba));
                    [lch[0], lch[1], lch[2], rgba[3]]
                }
            };
            [
                value(raw[0], channels[0].1)?,
                value(raw[1], channels[1].1)?,
                value(raw[2], channels[2].1)?,
            ]
        };
        Ok(Value::record([
            (channels[0].0, v0),
            (channels[1].0, v1),
            (channels[2].0, v2),
            ("alpha", Value::scalar(color.0.a)),
        ]))
    }
}
