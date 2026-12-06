//! Typed GPU effects for rendered elements.

use crate::{Fraction, ListLength, Number, Type, Unit, Value, math};
use ika::compositing::{ColorCorrectionParams, PixelEffect};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

enum Input {
    Number(i64),
    Threshold,
    Angle,
    Color,
    Channels,
}

impl Input {
    fn ty(&self) -> Type {
        match self {
            Self::Number(_) | Self::Threshold => Type::Numeric(Unit::Number),
            Self::Angle => Type::Numeric(Unit::Angle),
            Self::Color => Type::Color,
            Self::Channels => {
                Type::List(Box::new(Type::Numeric(Unit::Number)), ListLength::Exact(3))
            }
        }
    }

    fn default_value(&self) -> Option<Value> {
        if matches!(self, Self::Threshold) {
            return Some(Value::Number(Number {
                value: Fraction::new(1u64, 2u64),
                unit: Unit::Number,
            }));
        }
        let (value, unit) = match self {
            Self::Number(value) => (*value, Unit::Number),
            Self::Angle => (0, Unit::Angle),
            Self::Color | Self::Channels | Self::Threshold => return None,
        };
        Some(Value::Number(Number {
            value: Fraction::from(value),
            unit,
        }))
    }
}

struct Constructor {
    name: &'static str,
    documentation: &'static str,
    inputs: &'static [(&'static str, Input)],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    ColorCorrection,
    Invert,
    Posterize,
    Duotone,
    Threshold,
    ChannelMixer,
}

impl Op {
    pub const ALL: [Self; 6] = [
        Self::ColorCorrection,
        Self::Invert,
        Self::Posterize,
        Self::Duotone,
        Self::Threshold,
        Self::ChannelMixer,
    ];

    fn constructor(self) -> &'static Constructor {
        &CONSTRUCTORS[self as usize]
    }

    pub fn declaration(self) -> (&'static str, &'static str) {
        let effect = self.constructor();
        (effect.name, effect.documentation)
    }

    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        let parameters = self
            .constructor()
            .inputs
            .iter()
            .map(|(name, input)| {
                (
                    *name,
                    input.ty(),
                    matches!(input, Input::Color | Input::Channels),
                )
            })
            .collect();
        (parameters, ty().as_ref().clone())
    }

    pub fn execute(self, args: &imbl::OrdMap<String, Value>) -> Result<Value, String> {
        let effect = self.constructor();
        let fields = effect
            .inputs
            .iter()
            .map(|(name, input)| {
                args.get(*name)
                    .cloned()
                    .or_else(|| input.default_value())
                    .ok_or_else(|| format!("missing effect parameter {name}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let value = self.value(fields);
        from_value(&value)?;
        Ok(value)
    }

    fn value(self, fields: Vec<Value>) -> Value {
        Value::Variant {
            ty: ty().clone(),
            tag: self.constructor().name.trim_start_matches("Effect.").into(),
            fields: fields.into(),
        }
    }
}

use Input::{Angle, Channels, Color, Number as Scalar};
const CONSTRUCTORS: [Constructor; Op::ALL.len()] = [
    Constructor {
        name: "Effect.color_correction",
        documentation: "Adjust exposure, gamma, temperature, tint, brightness, contrast, hue, saturation, or value.",
        inputs: &[
            ("exposure", Scalar(0)),
            ("gamma", Scalar(1)),
            ("temperature", Scalar(0)),
            ("tint", Scalar(0)),
            ("brightness", Scalar(0)),
            ("contrast", Scalar(0)),
            ("hue", Angle),
            ("saturation", Scalar(1)),
            ("value", Scalar(1)),
        ],
    },
    Constructor {
        name: "Effect.invert",
        documentation: "Invert the RGB channels. Amount ranges from zero to one.",
        inputs: &[("amount", Scalar(1))],
    },
    Constructor {
        name: "Effect.posterize",
        documentation: "Reduce each RGB channel to the specified number of levels.",
        inputs: &[("levels", Scalar(4))],
    },
    Constructor {
        name: "Effect.duotone",
        documentation: "Map luminance between the shadow and highlight colors.",
        inputs: &[("shadow", Color), ("highlight", Color)],
    },
    Constructor {
        name: "Effect.threshold",
        documentation: "Choose the low or high color by comparing luminance with the threshold.",
        inputs: &[
            ("threshold", Input::Threshold),
            ("low", Color),
            ("high", Color),
        ],
    },
    Constructor {
        name: "Effect.channel_mixer",
        documentation: "Mix RGB channels with one row of three coefficients per output channel.",
        inputs: &[("red", Channels), ("green", Channels), ("blue", Channels)],
    },
];

pub fn ty() -> &'static Arc<Type> {
    static EFFECT: OnceLock<Arc<Type>> = OnceLock::new();
    EFFECT.get_or_init(|| {
        Arc::new(Type::Enum {
            name: "Effect".into(),
            variants: CONSTRUCTORS
                .iter()
                .map(|effect| {
                    let tag = effect.name.trim_start_matches("Effect.");
                    (
                        tag.into(),
                        effect.inputs.iter().map(|(_, input)| input.ty()).collect(),
                    )
                })
                .collect(),
        })
    })
}

pub fn list_type() -> Type {
    Type::List(Box::new(ty().as_ref().clone()), ListLength::Unknown)
}

fn from_value(value: &Value) -> Result<PixelEffect, String> {
    let Value::Variant {
        ty: value_type,
        tag,
        fields,
    } = value
    else {
        return Err("expected an Effect value".into());
    };
    if value_type != ty() {
        return Err("expected an Effect value".into());
    }
    let scalar = |value: &Value| Ok::<_, String>(math::to_f64(value.number()?.value)? as f32);
    let color = |value: &Value| {
        let Value::Color(color) = value else {
            return Err("expected an effect color".into());
        };
        Ok::<_, String>(panko::Color::from(color.srgba()?))
    };
    let channels = |value: &Value| {
        let list = value.list()?;
        if list.len() != 3 {
            return Err("channel mixer rows require three numbers".into());
        }
        let [r, g, b] = [0, 1, 2].map(|index| &list[index]);
        Ok::<_, String>([scalar(r)?, scalar(g)?, scalar(b)?])
    };
    let effect = match (tag.as_str(), fields.as_ref()) {
        (
            "color_correction",
            [
                exposure,
                gamma,
                temperature,
                tint,
                brightness,
                contrast,
                hue,
                saturation,
                value,
            ],
        ) => PixelEffect::ColorCorrection(ColorCorrectionParams {
            exposure: scalar(exposure)?,
            gamma: scalar(gamma)?,
            temperature: scalar(temperature)?,
            tint: scalar(tint)?,
            brightness: scalar(brightness)?,
            contrast: scalar(contrast)?,
            hue_turns: scalar(hue)? / 360.,
            saturation: scalar(saturation)?,
            value: scalar(value)?,
        }),
        ("invert", [amount]) => PixelEffect::Invert {
            amount: scalar(amount)?,
        },
        ("posterize", [levels]) => PixelEffect::Posterize {
            levels: u32::try_from(levels.number()?.usize()?)
                .map_err(|_| "too many posterize levels")?,
        },
        ("duotone", [shadow, highlight]) => PixelEffect::Duotone {
            shadow: color(shadow)?,
            highlight: color(highlight)?,
        },
        ("threshold", [amount, low, high]) => PixelEffect::Threshold {
            amount: scalar(amount)?,
            low: color(low)?,
            high: color(high)?,
        },
        ("channel_mixer", [red, green, blue]) => PixelEffect::ChannelMixer {
            red: channels(red)?,
            green: channels(green)?,
            blue: channels(blue)?,
        },
        _ => return Err("invalid GPU effect".into()),
    };
    effect.validate()?;
    Ok(effect)
}

pub fn list(value: &Value) -> Result<Option<Arc<Vec<PixelEffect>>>, String> {
    const MAX_EFFECTS: usize = 8;
    let list = value.list()?;
    if list.len() > MAX_EFFECTS {
        return Err(format!(
            "an Ebi element supports up to {MAX_EFFECTS} GPU effects"
        ));
    }
    if list.is_empty() {
        return Ok(None);
    }
    Ok(Some(Arc::new(
        list.iter().map(from_value).collect::<Result<_, _>>()?,
    )))
}

pub fn list_value(effects: &[PixelEffect]) -> Result<Value, String> {
    let number = |value, unit| {
        Ok::<_, String>(Value::Number(Number {
            value: math::from_visual_f64(value)?,
            unit,
        }))
    };
    let scalar = |value: f32| number(f64::from(value), Unit::Number);
    let color = |value: panko::Color<f32>| {
        let [r, g, b, a] = value
            .to_array()
            .map(|channel| math::from_visual_f64(f64::from(channel)));
        Ok::<_, String>(Value::Color([r?, g?, b?, a?].into()))
    };
    let channels = |value: [f32; 3]| {
        let [r, g, b] = value.map(scalar);
        Ok::<_, String>(Value::List(crate::List::typed(
            Type::Numeric(Unit::Number),
            vec![r?, g?, b?],
        )))
    };
    let effects = effects
        .iter()
        .map(|effect| {
            let (operation, fields) = match *effect {
                PixelEffect::ColorCorrection(params) => (
                    Op::ColorCorrection,
                    vec![
                        scalar(params.exposure)?,
                        scalar(params.gamma)?,
                        scalar(params.temperature)?,
                        scalar(params.tint)?,
                        scalar(params.brightness)?,
                        scalar(params.contrast)?,
                        number(f64::from(params.hue_turns) * 360., Unit::Angle)?,
                        scalar(params.saturation)?,
                        scalar(params.value)?,
                    ],
                ),
                PixelEffect::Invert { amount } => (Op::Invert, vec![scalar(amount)?]),
                PixelEffect::Posterize { levels } => (
                    Op::Posterize,
                    vec![Value::Number(Number::scalar(i64::from(levels)))],
                ),
                PixelEffect::Duotone { shadow, highlight } => {
                    (Op::Duotone, vec![color(shadow)?, color(highlight)?])
                }
                PixelEffect::Threshold { amount, low, high } => (
                    Op::Threshold,
                    vec![scalar(amount)?, color(low)?, color(high)?],
                ),
                PixelEffect::ChannelMixer { red, green, blue } => (
                    Op::ChannelMixer,
                    vec![channels(red)?, channels(green)?, channels(blue)?],
                ),
            };
            Ok::<_, String>(operation.value(fields))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Value::List(crate::List::typed(
        ty().as_ref().clone(),
        effects,
    )))
}
