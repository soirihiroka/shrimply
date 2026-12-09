use crate::{Fraction, List, ListLength, Number, Type, Unit, Value, Vec2, verify::Bounds};
use ika::draw::{self, Path, Point};
use serde::{Deserialize, Serialize};

pub const MAX_SEGMENTS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Segment {
    Line(Vec2),
    Arc { center: Vec2, sweep: Fraction },
}

pub(crate) fn curve_count(segments: &[Segment]) -> usize {
    segments
        .iter()
        .map(|segment| match segment {
            Segment::Line(_) => 1,
            Segment::Arc { .. } => 8, // Lyon approximates a full circle with eight quadratics.
        })
        .sum()
}

pub fn point_type() -> Type {
    Type::List(Box::new(Type::Numeric(Unit::Length)), ListLength::Exact(2))
}

fn segment_type() -> Type {
    let point = point_type();
    Type::union([
        crate::code::values::record([("to", point.clone())]),
        crate::code::values::record([("center", point), ("sweep", Type::Numeric(Unit::Angle))]),
    ])
    .expect("path segment types")
}

pub fn segments_type() -> Type {
    Type::List(Box::new(segment_type()), ListLength::Unknown)
}

pub fn parse(value: &Value) -> Result<Vec<Segment>, String> {
    let segments = value.list()?;
    if !(1..=MAX_SEGMENTS).contains(&segments.len()) {
        return Err(format!("Path requires 1 to {MAX_SEGMENTS} segments"));
    }
    segments
        .iter()
        .map(|value| {
            let Value::Record(fields) = value else {
                return Err("Path segments must be records".into());
            };
            if let Some(to) = fields.get("to").filter(|_| fields.len() == 1) {
                return Ok(Segment::Line(to.vec2()?));
            }
            if fields.len() == 2
                && let (Some(center), Some(sweep)) = (fields.get("center"), fields.get("sweep"))
            {
                let sweep = sweep.number()?;
                let turn = Fraction::from(360);
                if sweep.unit != Unit::Angle
                    || !super::finite(&sweep.value)
                    || sweep.value < -turn
                    || sweep.value > turn
                {
                    return Err("an arc sweep must be an Angle between -360deg and 360deg".into());
                }
                return Ok(Segment::Arc {
                    center: center.vec2()?,
                    sweep: sweep.value,
                });
            }
            Err("use {to} for a line or {center, sweep} for an arc".into())
        })
        .collect()
}

pub fn value(segments: &[Segment]) -> Result<Value, String> {
    let items = segments
        .iter()
        .map(|segment| {
            let record = match *segment {
                Segment::Line(to) => [(String::from("to"), point_value(to)?)]
                    .into_iter()
                    .collect(),
                Segment::Arc { center, sweep } => [
                    (String::from("center"), point_value(center)?),
                    (
                        String::from("sweep"),
                        Value::Number(Number {
                            value: sweep,
                            unit: Unit::Angle,
                        }),
                    ),
                ]
                .into_iter()
                .collect(),
            };
            Ok(Value::Record(record))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Value::List(List::typed(segment_type(), items)))
}

fn point_value(point: Vec2) -> Result<Value, String> {
    Value::from_vector(point.values.to_vec(), point.unit)
}

pub fn build(start: Vec2, segments: &[Segment], closed: bool) -> Result<Path, String> {
    fn point(value: Vec2) -> Result<Point, String> {
        if value.unit != Unit::Length
            || value
                .values
                .iter()
                .any(|value| !value.is_finite() || value.abs() > f64::from(f32::MAX) / 8.)
        {
            return Err("path points must be finite parent-local Lengths".into());
        }
        Ok(Point::new(value.values[0] as f32, value.values[1] as f32))
    }
    let mut path = Path::builder();
    let mut current = point(start)?;
    path.begin(current);
    for segment in segments {
        current = match *segment {
            Segment::Line(to) => {
                let to = point(to)?;
                path.line_to(to);
                to
            }
            Segment::Arc { center, sweep } => {
                let sweep = super::to_f64(sweep)?.to_radians() as f32;
                draw::append_circular_arc(&mut path, current, point(center)?, sweep)?
            }
        };
    }
    path.end(closed);
    Ok(path.build())
}

pub fn bounds(path: &Path) -> Bounds {
    let bounds = draw::bounds(path);
    Bounds {
        min: Vec2 {
            values: bounds.min.to_array().map(f64::from),
            unit: Unit::Length,
        },
        max: Vec2 {
            values: bounds.max.to_array().map(f64::from),
            unit: Unit::Length,
        },
    }
}
