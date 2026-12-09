use std::sync::{Arc, LazyLock};

use panko::Vec2;
use shrimply_timeline_value::{
    TimelineExpressionValue,
    expression::{Fraction, List, ListLength, Number, Type, Unit, Value},
    expression_f32, expression_number,
};

use crate::PaintDrawing;

const NUMBER: Type = Type::Numeric(Unit::Number);

fn record_type<const N: usize>(fields: [(&str, Type); N]) -> Type {
    Type::Record(
        fields
            .into_iter()
            .map(|(name, ty)| (name.to_owned(), ty))
            .collect(),
    )
}

fn list_type(element: Type) -> Type {
    Type::List(Box::new(element), ListLength::Unknown)
}

static POINT: LazyLock<Type> = LazyLock::new(|| {
    record_type([
        ("position", Vec2::expression_type()),
        ("pressure", Type::Option(Box::new(NUMBER))),
    ])
});

static STROKE: LazyLock<Type> = LazyLock::new(|| {
    record_type([
        ("points", list_type(POINT.clone())),
        ("width_scale", NUMBER),
        ("color_index", NUMBER),
    ])
});

static FILL: LazyLock<Type> = LazyLock::new(|| {
    record_type([
        ("seed", Vec2::expression_type()),
        ("loops", list_type(list_type(Vec2::expression_type()))),
        ("color_index", NUMBER),
    ])
});

impl TimelineExpressionValue for PaintDrawing {
    fn expression_type() -> Type {
        record_type([
            ("strokes", list_type(STROKE.clone())),
            ("fills", list_type(FILL.clone())),
        ])
    }

    fn expression_input(&self) -> Result<Value, String> {
        let strokes = expression_list(
            &STROKE,
            self.strokes.iter().map(|stroke| {
                let points = expression_list(
                    &POINT,
                    stroke.points.iter().map(|point| {
                        let pressure = point
                            .pressure
                            .map(expression_number)
                            .transpose()?
                            .map_or(Value::None, |value| Value::Some(Arc::new(value)));
                        Ok(record([
                            ("position", point.position.expression_input()?),
                            ("pressure", pressure),
                        ]))
                    }),
                )?;
                Ok(record([
                    ("points", points),
                    ("width_scale", expression_number(stroke.width_scale)?),
                    ("color_index", expression_index(stroke.color_index)),
                ]))
            }),
        )?;
        let boundary_type = Vec2::expression_type();
        let loops_type = list_type(boundary_type.clone());
        let fills = expression_list(
            &FILL,
            self.fills.iter().map(|fill| {
                let loops = expression_list(
                    &loops_type,
                    fill.loops.iter().map(|boundary| {
                        expression_list(
                            &boundary_type,
                            boundary
                                .iter()
                                .map(TimelineExpressionValue::expression_input),
                        )
                    }),
                )?;
                Ok(record([
                    ("seed", fill.seed.expression_input()?),
                    ("loops", loops),
                    ("color_index", expression_index(fill.color_index)),
                ]))
            }),
        )?;
        Ok(record([("strokes", strokes), ("fills", fills)]))
    }

    fn expression_output(&self, output: Value) -> Option<Self> {
        let Value::Record(output) = output else {
            return None;
        };
        let strokes = output.get("strokes")?.list().ok()?;
        let fills = output.get("fills")?.list().ok()?;
        if strokes.len() != self.strokes.len() || fills.len() != self.fills.len() {
            return None;
        }
        let mut drawing = self.clone();
        for (output, stroke) in strokes.iter().zip(&mut drawing.strokes) {
            let Value::Record(output) = output else {
                return None;
            };
            let points = output.get("points")?.list().ok()?;
            if points.len() != stroke.points.len() {
                return None;
            }
            stroke.width_scale = expression_f32(output.get("width_scale")?)?.max(0.0);
            stroke.color_index = index(output.get("color_index")?)?;
            for (output, point) in points.iter().zip(&mut stroke.points) {
                let Value::Record(output) = output else {
                    return None;
                };
                point.position = Vec2::ZERO.expression_output(output.get("position")?.clone())?;
                point.pressure = match output.get("pressure")? {
                    Value::None => None,
                    Value::Some(value) => Some(expression_f32(value)?.clamp(0.0, 1.0)),
                    _ => return None,
                };
            }
        }
        for (output, fill) in fills.iter().zip(&mut drawing.fills) {
            let Value::Record(output) = output else {
                return None;
            };
            fill.seed = Vec2::ZERO.expression_output(output.get("seed")?.clone())?;
            fill.color_index = index(output.get("color_index")?)?;
            let loops = output.get("loops")?.list().ok()?;
            if loops.len() != fill.loops.len() {
                return None;
            }
            for (output, boundary) in loops.iter().zip(&mut fill.loops) {
                let points = output.list().ok()?;
                if points.len() != boundary.len() {
                    return None;
                }
                for (output, point) in points.iter().zip(boundary) {
                    *point = Vec2::ZERO.expression_output(output.clone())?;
                }
            }
        }
        Some(drawing)
    }
}

fn record<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Record(
        fields
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
    )
}

fn expression_list(
    element: &Type,
    values: impl Iterator<Item = Result<Value, String>>,
) -> Result<Value, String> {
    Ok(Value::List(List::typed(
        element.clone(),
        values.collect::<Result<Vec<_>, _>>()?,
    )))
}

fn expression_index(index: usize) -> Value {
    Value::Number(Number {
        value: Fraction::from(index as u64),
        unit: Unit::Number,
    })
}

fn index(value: &Value) -> Option<usize> {
    value.number().ok()?.usize().ok()
}
