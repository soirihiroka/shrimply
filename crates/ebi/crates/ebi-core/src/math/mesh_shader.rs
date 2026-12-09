//! Host-side interface for programmable mesh draws.
use crate::{Fraction, List, Number, Type, Unit, Value};
use imbl::OrdMap;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const MAX_SOURCE_BYTES: usize = 64 * 1024;
pub const MAX_WORDS: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    Vertex,
    Fragment,
}

impl Stage {
    pub const ALL: [Self; 2] = [Self::Vertex, Self::Fragment];

    pub fn declaration(self) -> (&'static str, &'static str) {
        match self {
            Self::Vertex => ("VertexShader", "Compile a function that moves Mesh3D vertices in object space."),
            Self::Fragment => ("FragmentShader", "Compile a function that shades Mesh3D fragments."),
        }
    }

    pub fn ty(self) -> Type {
        Type::Enum {
            name: self.declaration().0.into(),
            variants: [(
                "program".into(),
                vec![
                    Type::String,
                    super::projection::list_type(Type::Numeric(Unit::Number)),
                    Type::Numeric(Unit::Number),
                ],
            )]
            .into(),
        }
    }

    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        (vec![
            ("wgsl", Type::String, true),
            ("layout", Type::String, true),
            ("inputs", Type::Unknown, true),
            ("work", Type::Numeric(Unit::Number), true),
            ("text_ops", Type::Numeric(Unit::Number), true),
            ("text_bytes", Type::Numeric(Unit::Number), true),
        ], self.ty())
    }

    pub fn compile(self, args: &OrdMap<String, Value>) -> Result<Value, String> {
        let get = |key| args.get(key).ok_or_else(|| format!("missing shader {key}"));
        let source = get("wgsl")?;
        validate_source(source.string()?)?;
        let layout: Vec<(String, Input)> =
            serde_json::from_str(get("layout")?.string()?).map_err(|error| error.to_string())?;
        let Value::Record(inputs) = get("inputs")? else {
            return Err("expected a record of shader inputs".into());
        };
        let slots = layout.iter().try_fold(0usize, |slots, (_, input)| {
            slots.checked_add(input.width()?).filter(|n| *n <= MAX_WORDS)
                .ok_or_else(|| "mesh shader arguments exceed the buffer limit".to_owned())
        })?;
        let mut words = vec![0; slots.max(1)];
        let mut offset = 0;
        let mut text_bytes = get("text_bytes")?.number()?.usize()?;
        for (name, input) in layout {
            let value = inputs.get(&name).ok_or_else(|| format!("missing shader argument {name}"))?;
            input.pack(value, offset, &mut words, &mut text_bytes)?;
            offset += input.width()?;
        }
        let work = get("work")?.number()?.usize()?.saturating_add(
            get("text_ops")?.number()?.usize()?.saturating_mul(text_bytes),
        );
        Ok(self.program_value(source.clone(), &words, work))
    }

    pub fn value(self, program: Option<&Program>) -> Value {
        program.map_or(Value::None, |program| Value::Some(Arc::new(self.program_value(
            Value::String(program.source.clone()), &program.words, program.work,
        ))))
    }

    fn program_value(self, source: Value, words: &[u32], work: usize) -> Value {
        let number = |word| Value::Number(Number { unit: Unit::Number, value: Fraction::from(u64::from(word)) });
        Value::Variant {
            ty: Arc::new(self.ty()),
            tag: "program".into(),
            fields: vec![
                source,
                Value::List(List::typed(Type::Numeric(Unit::Number), words.iter().copied().map(number).collect())),
                Value::Number(Number { unit: Unit::Number, value: Fraction::from(work as u64) }),
            ].into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub source: Arc<str>,
    pub words: Arc<[u32]>,
    pub work: usize,
}

impl Program {
    pub fn bytes(&self) -> usize {
        self.source.len() + std::mem::size_of_val(self.words.as_ref())
    }

    pub fn read(stage: Stage, value: &Value) -> Result<Self, String> {
        let Value::Variant { ty, tag, fields } = value else {
            return Err(format!("expected {}", stage.declaration().0));
        };
        let [Value::String(source), Value::List(words), work] = fields.as_ref() else {
            return Err("invalid mesh shader program".into());
        };
        validate_source(source)?;
        if **ty != stage.ty() || tag != "program" || !(1..=MAX_WORDS).contains(&words.len()) {
            return Err("invalid mesh shader stage or argument buffer".into());
        }
        let words = words.iter().map(|value| {
            u32::try_from(value.number()?.usize()?).map_err(|_| "mesh shader word is outside u32".into())
        }).collect::<Result<Vec<_>, String>>()?;
        Ok(Self { source: source.clone(), words: words.into(), work: work.number()?.usize()?.max(1) })
    }
}

fn validate_source(source: &str) -> Result<(), String> {
    if (1..=MAX_SOURCE_BYTES).contains(&source.len()) {
        Ok(())
    } else {
        Err("mesh shader source exceeds its size limit or is empty".into())
    }
}

/// Layout in 32-bit words. Variable-length values reserve a fixed-size
/// descriptor and append their contents after the inline data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Input {
    Scalar(Unit),
    Bool,
    Color,
    Record(Vec<(String, Self)>),
    List(Box<Self>, usize),
    String,
    Array(Box<Self>),
    DynamicList(Box<Self>),
    Optional(Box<Self>),
}

impl Input {
    pub fn width(&self) -> Result<usize, String> {
        let limit = || "mesh shader argument exceeds the buffer limit".to_owned();
        match self {
            Self::Scalar(_) | Self::Bool => Ok(1),
            Self::Color | Self::Array(_) | Self::DynamicList(_) => Ok(4),
            Self::Record(fields) => fields.iter().try_fold(0usize, |width, (_, field)| {
                width.checked_add(field.width()?).filter(|width| *width <= MAX_WORDS).ok_or_else(limit)
            }),
            Self::List(item, count) => item.width()?.checked_mul(*count).filter(|width| *width <= MAX_WORDS).ok_or_else(limit),
            Self::String => Ok(3),
            Self::Optional(inner) => inner.width()?.checked_add(1).filter(|n| *n <= MAX_WORDS).ok_or_else(limit),
        }
    }

    fn pack(&self, value: &Value, offset: usize, words: &mut Vec<u32>, text_bytes: &mut usize) -> Result<(), String> {
        match self {
            Self::Scalar(unit) => {
                let number = value.number()?;
                if number.unit != *unit {
                    return Err(format!("expected {unit:?} shader argument"));
                }
                let scalar = super::to_f64(number.value)? as f32;
                if !scalar.is_finite() {
                    return Err("mesh shader argument is outside the finite f32 range".into());
                }
                words[offset] = scalar.to_bits();
            }
            Self::Bool => words[offset] = u32::from(value.boolean()?),
            Self::Color => {
                let Value::Color(color) = value else { return Err("expected shader Color".into()); };
                words[offset..offset + 4].copy_from_slice(&color.srgba()?.map(f32::to_bits));
            }
            Self::Record(fields) => {
                let Value::Record(record) = value else { return Err("expected shader record".into()); };
                let mut offset = offset;
                for (name, field) in fields {
                    field.pack(record.get(name).ok_or_else(|| format!("missing shader field {name}"))?, offset, words, text_bytes)?;
                    offset += field.width()?;
                }
            }
            Self::List(item, count) => {
                let list = value.list()?;
                if list.len() != *count { return Err("shader list length does not match its layout".into()); }
                let stride = item.width()?;
                for (index, value) in list.iter().enumerate() {
                    item.pack(value, offset + index * stride, words, text_bytes)?;
                }
            }
            Self::String => {
                let text = value.string()?;
                let bytes = text.as_bytes();
                *text_bytes = (*text_bytes).max(bytes.len());
                let start = append(words, bytes.len())?;
                words[offset..offset + 3].copy_from_slice(&[start as u32, bytes.len() as u32, text.chars().count() as u32]);
                for (slot, &byte) in words[start..].iter_mut().zip(bytes) {
                    *slot = u32::from(byte);
                }
            }
            Self::Optional(item) => match value {
                Value::None => {}
                Value::Some(value) => {
                    words[offset] = 1;
                    item.pack(value, offset + 1, words, text_bytes)?;
                }
                _ => return Err("expected shader Option".into()),
            },
            Self::Array(item) | Self::DynamicList(item) => {
                let (shape, values) = match (self, value) {
                    (Self::Array(_), Value::Array { shape, values, .. }) => (shape.as_slice(), values),
                    (Self::DynamicList(_), Value::List(list)) => (&[][..], &list.values),
                    _ => return Err("expected shader Array or List".into()),
                };
                let stride = item.width()?;
                let dimensions = append(words, shape.len())?;
                for (slot, &size) in words[dimensions..].iter_mut().zip(shape) {
                    *slot = u32::try_from(size).map_err(|_| "shader Array dimension exceeds u32")?;
                }
                let start = append(words, values.len().saturating_mul(stride))?;
                words[offset..offset + 4].copy_from_slice(&[start as u32,
                    u32::try_from(values.len()).map_err(|_| "shader Array length exceeds u32")?,
                    dimensions as u32, shape.len() as u32]);
                for (index, value) in values.iter().enumerate() {
                    item.pack(value, start + index * stride, words, text_bytes)?;
                }
            }
        }
        Ok(())
    }
}

fn append(words: &mut Vec<u32>, count: usize) -> Result<usize, String> {
    let start = words.len();
    let end = start.checked_add(count).filter(|count| *count <= MAX_WORDS)
        .ok_or("mesh shader arguments exceed the buffer limit")?;
    words.resize(end, 0);
    Ok(start)
}

pub type Model = [[f64; 3]; 4];
pub const IDENTITY: Model = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0.; 3]];

pub fn model(values: Option<&Value>) -> Result<Model, String> {
    values.map_or(Ok(IDENTITY), |values| {
        super::projection::read_points::<3>(values, Unit::Number)?
            .try_into().map_err(|_| "mesh model requires four vectors".to_owned())
    })
}

pub fn transform(model: &Model, position: [f64; 3]) -> panko::DVec3 {
    let [x, y, z, offset] = model.map(panko::DVec3::from_array);
    x * position[0] + y * position[1] + z * position[2] + offset
}

pub struct Mesh {
    pub vertices: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub camera: [[f32; 4]; 3],
    pub zoom: f32,
    pub weight_z: f32,
    pub clip_depth: [f32; 2],
    pub vertex: Option<Arc<Program>>,
    pub fragment: Option<Arc<Program>>,
    pub fill: crate::Paint,
}
