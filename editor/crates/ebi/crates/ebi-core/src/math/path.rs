use super::to_f64;
use crate::{CornerStyle, Element, Fraction, List, Type, Unit, Value, Vec2, verify::Bounds};
use ika::draw::{self, Corners, Path, Point};
use serde::{Deserialize, Serialize};

pub const MAX_SEGMENTS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Segment {
    Line(Vec2),
    Arc {
        center: Vec2,
        sweep: Fraction,
    },
    Quad {
        control: Vec2,
        to: Vec2,
    },
    Cubic {
        control1: Vec2,
        control2: Vec2,
        to: Vec2,
    },
}

pub(crate) fn curve_count(segments: &[Segment]) -> usize {
    segments
        .iter()
        .map(|s| match s {
            Segment::Line(_) | Segment::Quad { .. } | Segment::Cubic { .. } => 1,
            Segment::Arc { .. } => 8,
        })
        .sum()
}

pub fn point_type() -> Type {
    Type::vec(Type::length(), 2)
}

fn segment_type() -> Type {
    let pt = point_type();
    Type::union_of([
        Type::record([("to", pt.clone())]),
        Type::record([("center", pt.clone()), ("sweep", Type::angle())]),
        Type::record([("control", pt.clone()), ("to", pt.clone())]),
        Type::record([
            ("control1", pt.clone()),
            ("control2", pt.clone()),
            ("to", pt),
        ]),
    ])
}

pub fn segments_type() -> Type {
    Type::list(segment_type())
}

pub fn parse(value: &Value) -> Result<Vec<Segment>, String> {
    let segments = value.list()?;
    if !(1..=MAX_SEGMENTS).contains(&segments.len()) {
        return Err(format!("Path requires 1 to {MAX_SEGMENTS} segments"));
    }
    segments
        .iter()
        .map(|value| {
            let fields = value
                .fields()
                .map_err(|_| "Path segments must be records".to_owned())?;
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
            if fields.len() == 2
                && let (Some(control), Some(to)) = (fields.get("control"), fields.get("to"))
            {
                return Ok(Segment::Quad {
                    control: control.vec2()?,
                    to: to.vec2()?,
                });
            }
            if fields.len() == 3
                && let (Some(control1), Some(control2), Some(to)) = (
                    fields.get("control1"),
                    fields.get("control2"),
                    fields.get("to"),
                )
            {
                return Ok(Segment::Cubic {
                    control1: control1.vec2()?,
                    control2: control2.vec2()?,
                    to: to.vec2()?,
                });
            }
            Err(
                "use {to} for a line, {center, sweep} for an arc, {control, to} for a quadratic curve, or {control1, control2, to} for a cubic curve"
                    .into(),
            )
        })
        .collect()
}

pub fn value(segments: &[Segment]) -> Result<Value, String> {
    let pt = |p: Vec2| Value::from_vector(p.values.to_vec(), p.unit);
    let items = segments
        .iter()
        .map(|seg| match *seg {
            Segment::Line(to) => Ok(Value::record([("to", pt(to)?)])),
            Segment::Arc { center, sweep } => Ok(Value::record([
                ("center", pt(center)?),
                ("sweep", Value::num(sweep, Unit::Angle)),
            ])),
            Segment::Quad { control, to } => {
                Ok(Value::record([("control", pt(control)?), ("to", pt(to)?)]))
            }
            Segment::Cubic {
                control1,
                control2,
                to,
            } => Ok(Value::record([
                ("control1", pt(control1)?),
                ("control2", pt(control2)?),
                ("to", pt(to)?),
            ])),
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Value::List(List::typed(segment_type(), items)))
}

pub fn build(start: Vec2, segments: &[Segment], closed: bool) -> Result<Path, String> {
    let point = |v: Vec2| -> Result<Point, String> {
        if v.unit != Unit::Length
            || v.values
                .iter()
                .any(|x| !x.is_finite() || x.abs() > f64::from(f32::MAX) / 8.)
        {
            return Err("path points must be finite parent-local Lengths".into());
        }
        Ok(Point::new(v.values[0] as f32, v.values[1] as f32))
    };
    let mut path = Path::builder();
    let mut current = point(start)?;
    path.begin(current);
    for seg in segments {
        current = match *seg {
            Segment::Line(to) => {
                let to = point(to)?;
                path.line_to(to);
                to
            }
            Segment::Arc { center, sweep } => draw::append_circular_arc(
                &mut path,
                current,
                point(center)?,
                super::to_f64(sweep)?.to_radians() as f32,
            )?,
            Segment::Quad { control, to } => {
                let to = point(to)?;
                path.quadratic_bezier_to(point(control)?, to);
                to
            }
            Segment::Cubic {
                control1,
                control2,
                to,
            } => {
                let to = point(to)?;
                path.cubic_bezier_to(point(control1)?, point(control2)?, to);
                to
            }
        };
    }
    path.end(closed);
    Ok(path.build())
}

pub fn bounds(path: &Path) -> Bounds {
    let b = draw::bounds(path);
    let to_vec = |p: [f32; 2]| Vec2::length(f64::from(p[0]), f64::from(p[1]));
    Bounds {
        min: to_vec(b.min.to_array()),
        max: to_vec(b.max.to_array()),
    }
}

pub fn box_corners(element: &Element) -> Result<Corners, String> {
    let radius = to_f64(element.resolved_corner_radius()?)? as f32;
    Ok(match element.layout.corner_style {
        CornerStyle::Round => Corners::Round(radius),
        CornerStyle::Continuous => Corners::Continuous(radius),
    })
}
