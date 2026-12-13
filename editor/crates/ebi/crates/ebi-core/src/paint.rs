//! A shape has exactly one native paint; gradients remain typed, inspectable values.
use crate::{Color, Fraction, List, Type, Unit, Value, math};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
pub const MAX_GRADIENT_STOPS: usize = 64;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    pub offset: Fraction,
    pub color: Color,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Paint {
    Solid(Color),
    LinearGradient {
        angle: Fraction,
        stops: Arc<[GradientStop]>,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub paint: Paint,
    pub width: Fraction,
}

define_string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    pub enum LineCap ("stroke cap") { #[default] Butt => "butt", Round => "round", Square => "square" }
}
define_string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    pub enum LineJoin ("stroke join") { #[default] Round => "round", Bevel => "bevel", Miter => "miter" }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrokeStyle {
    pub cap: LineCap,
    pub join: LineJoin,
}

impl StrokeStyle {
    pub const CAPS: [(&'static str, LineCap); 3] = [
        ("butt", LineCap::Butt),
        ("round", LineCap::Round),
        ("square", LineCap::Square),
    ];
    pub const JOINS: [(&'static str, LineJoin); 3] = [
        ("round", LineJoin::Round),
        ("bevel", LineJoin::Bevel),
        ("miter", LineJoin::Miter),
    ];

    pub fn from_values(cap: Option<&Value>, join: Option<&Value>) -> Result<Self, String> {
        Ok(Self {
            cap: cap.map_or(Ok(LineCap::default()), |v| LineCap::parse(v.string()?))?,
            join: join.map_or(Ok(LineJoin::default()), |v| LineJoin::parse(v.string()?))?,
        })
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn outset(self, width: f64, joined: bool) -> f64 {
        if joined && self.join == LineJoin::Miter {
            width / 2. * f64::from(ika::draw::StrokeOptions::DEFAULT_MITER_LIMIT)
        } else if self.cap == LineCap::Square {
            width
        } else {
            width / 2.
        }
    }
}
impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Self::Solid(color)
    }
}
impl Paint {
    pub fn gradient_type() -> Type {
        Type::record([
            ("angle", Type::angle()),
            (
                "stops",
                Type::list(Type::record([
                    ("offset", Type::number()),
                    ("color", Type::Color),
                ])),
            ),
        ])
    }
    pub fn ty() -> Type {
        Type::union_of([Type::Color, Self::gradient_type()])
    }
    pub fn from_value(value: &Value) -> Result<Self, String> {
        if let Value::Color(color) = value {
            return Ok(Self::Solid(color.clone()));
        }
        let fields = value
            .fields()
            .map_err(|_| "fill requires Color(...) or LinearGradient(...)")?;
        if !Self::gradient_type().accepts(&value.ty()) {
            return Err(format!(
                "fill requires Color or LinearGradient, found {}",
                value.ty()
            ));
        }
        let angle = fields["angle"].number()?.value;
        if !math::finite(&angle) {
            return Err("gradient angle must be finite".into());
        }
        let rows = fields["stops"].list()?;
        if !(2..=MAX_GRADIENT_STOPS).contains(&rows.len()) {
            return Err(format!(
                "LinearGradient requires 2 to {MAX_GRADIENT_STOPS} color stops"
            ));
        }
        let mut stops = Vec::with_capacity(rows.len());
        let mut previous = None;
        for (index, row) in rows.iter().enumerate() {
            let fields = row.fields().expect("typed stop");
            let offset = fields["offset"].number()?.value;
            if !math::finite(&offset)
                || !(Fraction::from(0)..=Fraction::from(1)).contains(&offset)
                || previous.is_some_and(|prev| offset < prev)
            {
                return Err(format!(
                    "gradient stop {} requires an offset in [0,1], in nondecreasing order",
                    index + 1
                ));
            }
            let color = fields["color"].color().expect("typed stop");
            if !color.has_valid_channels() {
                return Err(format!(
                    "gradient stop {} has an invalid color channel",
                    index + 1
                ));
            }
            stops.push(GradientStop {
                offset,
                color: color.clone(),
            });
            previous = Some(offset);
        }
        if stops[0].offset != Fraction::from(0)
            || stops.last().expect("gradient stops").offset != Fraction::from(1)
        {
            return Err("gradient stops must start at offset 0 and end at offset 1".into());
        }
        Ok(Self::LinearGradient {
            angle,
            stops: stops.into(),
        })
    }
    pub fn value(&self) -> Value {
        match self {
            Self::Solid(color) => Value::Color(color.clone()),
            Self::LinearGradient { angle, stops } => Value::record([
                ("angle", Value::num(*angle, Unit::Angle)),
                (
                    "stops",
                    Value::List(List::from(
                        stops
                            .iter()
                            .map(|stop| {
                                Value::record([
                                    ("offset", Value::scalar(stop.offset)),
                                    ("color", Value::Color(stop.color.clone())),
                                ])
                            })
                            .collect::<Vec<_>>(),
                    )),
                ),
            ]),
        }
    }
}
