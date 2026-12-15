//! Typed GPU effects for rendered elements.

use crate::{Fraction, List, Type, Unit, Value, math};
use ika::compositing::{ColorCorrectionParams, PixelEffect};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

define_native_ops! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub enum Op {
        ColorCorrection => ("Effect.color_correction", "Adjust exposure, gamma, temperature, tint, brightness, contrast, hue, saturation, or value."),
        Invert => ("Effect.invert", "Invert the RGB channels. Amount ranges from zero to one."),
        Posterize => ("Effect.posterize", "Reduce each RGB channel to the specified number of levels."),
        Duotone => ("Effect.duotone", "Map luminance between the shadow and highlight colors."),
        Threshold => ("Effect.threshold", "Choose the low or high color by comparing luminance with the threshold."),
        ChannelMixer => ("Effect.channel_mixer", "Mix RGB channels with one row of three coefficients per output channel."),
    }
}

impl_variant_enum!(Op, "Effect", "Effect.", pub fn ty, "expected an Effect value");

macro_rules! ef {
    (@ty f32($d:expr)) => {
        (Type::number(), false)
    };
    (@ty u32($d:expr)) => {
        (Type::number(), false)
    };
    (@ty angle) => {
        (Type::angle(), false)
    };
    (@ty color) => {
        (Type::Color, true)
    };
    (@ty ch) => {
        (Type::vec(Type::number(), 3), true)
    };

    (@get $a:expr, $p:literal, f32($d:expr)) => {
        $a.get($p).cloned().unwrap_or_else(|| Value::scalar($d))
    };
    (@get $a:expr, $p:literal, u32($d:expr)) => {
        $a.get($p).cloned().unwrap_or_else(|| Value::scalar($d))
    };
    (@get $a:expr, $p:literal, angle) => {
        $a.get($p)
            .cloned()
            .unwrap_or_else(|| Value::num(0.into(), Unit::Angle))
    };
    (@get $a:expr, $p:literal, color) => {
        $a.get($p)
            .cloned()
            .ok_or_else(|| format!("missing effect parameter {}", $p))?
    };
    (@get $a:expr, $p:literal, ch) => {
        $a.get($p)
            .cloned()
            .ok_or_else(|| format!("missing effect parameter {}", $p))?
    };

    (@read $v:expr, f32($d:expr)) => {
        read_f32($v)?
    };
    (@read $v:expr, u32($d:expr)) => {
        u32::try_from($v.number()?.usize()?).map_err(|_| "too many posterize levels")?
    };
    (@read $v:expr, angle) => {
        read_f32($v)? / 360.
    };
    (@read $v:expr, color) => {
        panko::Color::from(
            $v.color()
                .map_err(|_| "expected an effect color")?
                .srgba()?,
        )
    };
    (@read $v:expr, ch) => {
        read_channels($v)?
    };

    (@write $x:expr, f32($d:expr)) => {
        write_num(f64::from($x), Unit::Number)?
    };
    (@write $x:expr, u32($d:expr)) => {
        Value::scalar(i64::from($x))
    };
    (@write $x:expr, angle) => {
        write_num(f64::from($x) * 360., Unit::Angle)?
    };
    (@write $x:expr, color) => {
        write_color($x)?
    };
    (@write $x:expr, ch) => {
        write_channels($x)?
    };
}

macro_rules! define_effects {
    ($( $op:ident ($tag:literal) => $variant:ident $( [ $inner:ident ] )? { $( $pname:literal => $field:ident : $kind:ident $( ($arg:expr) )? ),+ $(,)? } ),+ $(,)?) => {
        impl Op {
            fn parameters(self) -> Vec<(&'static str, Type, bool)> {
                match self {
                    $( Self::$op => vec![$( { let (ty, req) = ef!(@ty $kind $( ($arg) )?); ($pname, ty, req) } ),+], )+
                }
            }
            pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
                (self.parameters(), ty().as_ref().clone())
            }
            pub fn execute(self, args: &imbl::OrdMap<String, Value>) -> Result<Value, String> {
                let fields = match self {
                    $( Self::$op => vec![$( ef!(@get args, $pname, $kind $( ($arg) )?) ),+], )+
                };
                let value = self.value(fields);
                from_value(&value)?;
                Ok(value)
            }
        }
        fn from_value(value: &Value) -> Result<PixelEffect, String> {
            let (tag, fields) = expect_variant(value)?;
            let effect = match (tag, fields) {
                $( ($tag, [$($field),+]) => define_effects!(@build $variant $( [ $inner ] )? { $( $field : ef!(@read $field, $kind $( ($arg) )?) ),+ }), )+
                _ => return Err("invalid GPU effect".into()),
            };
            effect.validate()?;
            Ok(effect)
        }
        pub fn list_value(effects: &[PixelEffect]) -> Result<Value, String> {
            let items = effects.iter().map(|effect| {
                let (op, fields) = match *effect {
                    $( define_effects!(@pat $variant $( [ $inner ] )? { $($field),+ }) => (
                        Op::$op,
                        vec![$( ef!(@write $field, $kind $( ($arg) )?) ),+],
                    ), )+
                    other => return Err(format!("GPU effect cannot be represented by Ebi: {other:?}")),
                };
                Ok::<_, String>(op.value(fields))
            }).collect::<Result<Vec<_>, _>>()?;
            Ok(Value::List(List::typed(ty().as_ref().clone(), items)))
        }
    };
    (@build $variant:ident [ $inner:ident ] { $( $field:ident : $val:expr ),+ }) => { PixelEffect::$variant($inner { $( $field: $val ),+ }) };
    (@build $variant:ident { $( $field:ident : $val:expr ),+ }) => { PixelEffect::$variant { $( $field: $val ),+ } };
    (@pat $variant:ident [ $inner:ident ] { $( $field:ident ),+ }) => { PixelEffect::$variant($inner { $( $field ),+ }) };
    (@pat $variant:ident { $( $field:ident ),+ }) => { PixelEffect::$variant { $( $field ),+ } };
}

define_effects! {
    ColorCorrection ("color_correction") => ColorCorrection[ColorCorrectionParams] {
        "exposure" => exposure: f32(0),
        "gamma" => gamma: f32(1),
        "temperature" => temperature: f32(0),
        "tint" => tint: f32(0),
        "brightness" => brightness: f32(0),
        "contrast" => contrast: f32(0),
        "hue" => hue_turns: angle,
        "saturation" => saturation: f32(1),
        "value" => value: f32(1),
    },
    Invert ("invert") => Invert { "amount" => amount: f32(1) },
    Posterize ("posterize") => Posterize { "levels" => levels: u32(4) },
    Duotone ("duotone") => Duotone { "shadow" => shadow: color, "highlight" => highlight: color },
    Threshold ("threshold") => Threshold {
        "threshold" => amount: f32(Fraction::new(1u64, 2u64)),
        "low" => low: color,
        "high" => high: color,
    },
    ChannelMixer ("channel_mixer") => ChannelMixer { "red" => red: ch, "green" => green: ch, "blue" => blue: ch },
}

fn read_f32(v: &Value) -> Result<f32, String> {
    Ok(math::to_f64(v.number()?.value)? as f32)
}
fn read_channels(v: &Value) -> Result<[f32; 3], String> {
    let list = v.list()?;
    if list.len() != 3 {
        return Err("channel mixer rows require three numbers".into());
    }
    Ok([
        read_f32(&list[0])?,
        read_f32(&list[1])?,
        read_f32(&list[2])?,
    ])
}
fn write_num(v: f64, unit: Unit) -> Result<Value, String> {
    Ok(Value::num(math::from_visual_f64(v)?, unit))
}
fn write_color(v: panko::Color<f32>) -> Result<Value, String> {
    let [r, g, b, a] = v.to_array().map(|c| math::from_visual_f64(f64::from(c)));
    Ok(Value::Color([r?, g?, b?, a?].into()))
}
fn write_channels(v: [f32; 3]) -> Result<Value, String> {
    let [r, g, b] = v.map(|c| write_num(f64::from(c), Unit::Number));
    Ok(Value::List(List::typed(Type::number(), vec![r?, g?, b?])))
}

pub fn list_type() -> Type {
    Type::list(ty().as_ref().clone())
}

pub fn list(value: &Value) -> Result<Option<Arc<Vec<PixelEffect>>>, String> {
    const MAX_EFFECTS: usize = 8;
    let list = value.list()?;
    if list.len() > MAX_EFFECTS {
        return Err(format!(
            "an Ebi element supports up to {MAX_EFFECTS} GPU effects"
        ));
    }
    (!list.is_empty())
        .then(|| {
            list.iter()
                .map(from_value)
                .collect::<Result<Vec<_>, _>>()
                .map(Arc::new)
        })
        .transpose()
}
