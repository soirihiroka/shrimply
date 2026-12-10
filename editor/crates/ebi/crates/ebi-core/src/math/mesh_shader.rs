//! Host-side interface for programmable mesh draws.
use super::texture::Texture;
use crate::{Fraction, List, Number, Type, Unit, Value};
use imbl::OrdMap;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const MAX_SOURCE_BYTES: usize = 64 * 1024;
pub const MAX_WORDS: usize = 64 * 1024;
/// A descriptor with this bit set points into the vertex arguments, even in a fragment.
pub const VERTEX_ADDRESS: u32 = 1 << 30;
pub const VARYING_COMPONENTS: usize = 8;
const MAX_TEXTURES: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    Vertex,
    Fragment,
    GenerateVertices,
    GenerateTriangles,
}

impl Stage {
    pub const ALL: [Self; 4] = [
        Self::Vertex,
        Self::Fragment,
        Self::GenerateVertices,
        Self::GenerateTriangles,
    ];

    pub fn parameter(self) -> &'static str {
        match self {
            Self::Vertex => "vertex",
            Self::Fragment => "fragment",
            Self::GenerateVertices => "generate_vertex",
            Self::GenerateTriangles => "generate_triangle",
        }
    }

    pub fn generated(self) -> bool {
        matches!(self, Self::GenerateVertices | Self::GenerateTriangles)
    }

    pub fn declaration(self) -> (&'static str, &'static str) {
        match self {
            Self::Vertex => (
                "mesh.vertex",
                "Compile a function that moves Mesh3D vertices in object space.",
            ),
            Self::Fragment => (
                "mesh.fragment",
                "Compile a function that shades Mesh3D fragments.",
            ),
            Self::GenerateVertices => {
                ("mesh.generate_vertex", "Generate a mesh vertex on the GPU.")
            }
            Self::GenerateTriangles => (
                "mesh.generate_triangle",
                "Generate a mesh triangle on the GPU.",
            ),
        }
    }

    pub fn ty(self) -> Type {
        self.program_type(true)
    }

    fn program_type(self, textured: bool) -> Type {
        let mut fields = vec![
            Type::String,
            super::projection::list_type(Type::Numeric(Unit::Number)),
            Type::Numeric(Unit::Number),
            Type::String,
            super::projection::vector_type(Type::Numeric(Unit::Number), 2),
        ];
        if textured {
            fields.push(super::projection::list_type(Type::Texture));
        }
        Type::Enum {
            name: self.declaration().0.into(),
            variants: [("program".into(), fields)].into(),
        }
    }

    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        (
            vec![
                ("wgsl", Type::String, true),
                ("layout", Type::String, true),
                ("inputs", Type::Unknown, true),
                ("work", Type::Numeric(Unit::Number), true),
                ("text_ops", Type::Numeric(Unit::Number), true),
                ("literals", Type::String, true),
                ("varying", Type::String, true),
            ],
            self.ty(),
        )
    }

    pub fn compile(self, args: &OrdMap<String, Value>) -> Result<Value, String> {
        let get = |key| args.get(key).ok_or_else(|| format!("missing shader {key}"));
        let source = get("wgsl")?;
        validate_source(source.string()?)?;
        let layout: Vec<(String, Input)> =
            serde_json::from_str(get("layout")?.string()?).map_err(|error| error.to_string())?;
        if self != Self::Fragment && layout.iter().any(|(_, input)| input.has_texture()) {
            return Err("texture inputs require a mesh fragment function".into());
        }
        let Value::Record(inputs) = get("inputs")? else {
            return Err("expected a record of shader inputs".into());
        };
        let slots = layout.iter().try_fold(1usize, |slots, (_, input)| {
            slots
                .checked_add(input.width()?)
                .filter(|n| *n <= MAX_WORDS)
                .ok_or_else(|| "mesh shader arguments exceed the buffer limit".to_owned())
        })?;
        let literals = get("literals")?.string()?;
        let mut buffer = ArgumentBuffer {
            words: vec![0; slots],
            address_tag: if self == Self::Vertex {
                VERTEX_ADDRESS
            } else {
                0
            },
            text_bytes: 0,
            textures: Vec::new(),
        };
        let address = buffer.text(literals)?;
        buffer.words[0] = address;
        let mut offset = 1;
        for (name, input) in layout {
            let value = inputs
                .get(&name)
                .ok_or_else(|| format!("missing shader argument {name}"))?;
            input.pack(value, offset, &mut buffer)?;
            offset += input.width()?;
        }
        let varying = get("varying")?.string()?;
        read_varying(varying)?;
        Ok(self.program_value(&Program {
            source: source.string()?.into(),
            words: buffer.words.into(),
            instructions: get("work")?.number()?.usize()?.max(1),
            varying: varying.into(),
            text: [get("text_ops")?.number()?.usize()?, buffer.text_bytes],
            textures: buffer.textures.into(),
        }))
    }

    pub fn value(self, program: Option<&Program>) -> Value {
        program.map_or(Value::None, |program| {
            Value::Some(Arc::new(self.program_value(program)))
        })
    }

    fn program_value(self, program: &Program) -> Value {
        let number = |word: u64| {
            Value::Number(Number {
                unit: Unit::Number,
                value: Fraction::from(word),
            })
        };
        let words = program
            .words
            .iter()
            .map(|&word| number(u64::from(word)))
            .collect();
        Value::Variant {
            ty: Arc::new(self.ty()),
            tag: "program".into(),
            fields: vec![
                Value::String(program.source.clone()),
                Value::List(List::typed(Type::Numeric(Unit::Number), words)),
                number(program.instructions as u64),
                Value::String(program.varying.clone()),
                Value::List(program.text.map(|n| number(n as u64)).to_vec().into()),
                Value::List(List::typed(
                    Type::Texture,
                    program
                        .textures
                        .iter()
                        .cloned()
                        .map(Value::Texture)
                        .collect(),
                )),
            ]
            .into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Program {
    pub source: Arc<str>,
    pub words: Arc<[u32]>,
    instructions: usize,
    pub varying: Arc<str>,
    pub text: [usize; 2],
    #[serde(default)]
    pub textures: Arc<[Arc<Texture>]>,
}

impl Program {
    pub fn work(&self, passed_text_bytes: usize) -> usize {
        self.instructions
            .saturating_add(self.text[0].saturating_mul(self.text[1].max(passed_text_bytes)))
    }

    pub fn bytes(&self) -> usize {
        self.source.len()
            + self.varying.len()
            + std::mem::size_of_val(self.words.as_ref())
            + self
                .textures
                .iter()
                .map(|texture| texture.retained_bytes())
                .sum::<usize>()
    }

    pub fn read(stage: Stage, value: &Value) -> Result<Self, String> {
        let Value::Variant { ty, tag, fields } = value else {
            return Err(format!("expected {}", stage.declaration().0));
        };
        let [
            Value::String(source),
            Value::List(words),
            work,
            Value::String(varying),
            Value::List(text),
            resources @ ..,
        ] = fields.as_ref()
        else {
            return Err("invalid mesh shader program".into());
        };
        validate_source(source)?;
        read_varying(varying)?;
        if **ty != stage.program_type(!resources.is_empty())
            || tag != "program"
            || !(1..=MAX_WORDS).contains(&words.len())
        {
            return Err("invalid mesh shader stage or argument buffer".into());
        }
        let textures = match resources {
            [] => Vec::new(),
            [Value::List(list)]
                if list.is_empty() || stage == Stage::Fragment && list.len() <= MAX_TEXTURES =>
            {
                list.iter()
                    .map(|value| match value {
                        Value::Texture(texture) => Ok(texture.clone()),
                        _ => Err("invalid mesh shader texture"),
                    })
                    .collect::<Result<Vec<_>, _>>()?
            }
            _ => return Err("invalid mesh shader texture list".into()),
        };
        let words = words
            .iter()
            .map(|value| {
                u32::try_from(value.number()?.usize()?)
                    .map_err(|_| "mesh shader word is outside u32".into())
            })
            .collect::<Result<Vec<_>, String>>()?;
        let (Some(operations), Some(bytes), 2) = (text.get(0), text.get(1), text.len()) else {
            return Err("invalid mesh shader string work budget".into());
        };
        Ok(Self {
            source: source.clone(),
            words: words.into(),
            instructions: work.number()?.usize()?.max(1),
            text: [operations.number()?.usize()?, bytes.number()?.usize()?],
            varying: varying.clone(),
            textures: textures.into(),
        })
    }
}

fn read_varying(source: &str) -> Result<(), String> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err("mesh shader varying layout exceeds the size limit".into());
    }
    let layout = serde_json::from_str::<Option<Input>>(source)
        .map_err(|error| format!("invalid mesh shader varying layout: {error}"))?;
    if layout.is_some_and(|input| input.has_texture()) {
        return Err("mesh shader varyings cannot carry textures".into());
    }
    Ok(())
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
    Texture,
}

impl Input {
    pub fn has_texture(&self) -> bool {
        match self {
            Self::Texture => true,
            Self::List(item, _)
            | Self::DynamicList(item)
            | Self::Array(item)
            | Self::Optional(item) => item.has_texture(),
            Self::Record(fields) => fields.iter().any(|(_, field)| field.has_texture()),
            _ => false,
        }
    }

    pub fn width(&self) -> Result<usize, String> {
        let limit = || "mesh shader argument exceeds the buffer limit".to_owned();
        match self {
            Self::Scalar(_) | Self::Bool | Self::Texture => Ok(1),
            Self::Color | Self::Array(_) | Self::DynamicList(_) => Ok(4),
            Self::Record(fields) => fields.iter().try_fold(0usize, |width, (_, field)| {
                width
                    .checked_add(field.width()?)
                    .filter(|width| *width <= MAX_WORDS)
                    .ok_or_else(limit)
            }),
            Self::List(item, count) => item
                .width()?
                .checked_mul(*count)
                .filter(|width| *width <= MAX_WORDS)
                .ok_or_else(limit),
            Self::String => Ok(3),
            Self::Optional(inner) => inner
                .width()?
                .checked_add(1)
                .filter(|n| *n <= MAX_WORDS)
                .ok_or_else(limit),
        }
    }

    fn pack(
        &self,
        value: &Value,
        offset: usize,
        buffer: &mut ArgumentBuffer,
    ) -> Result<(), String> {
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
                buffer.words[offset] = scalar.to_bits();
            }
            Self::Bool => buffer.words[offset] = u32::from(value.boolean()?),
            Self::Texture => {
                let Value::Texture(texture) = value else {
                    return Err("expected shader Texture".into());
                };
                let index = buffer
                    .textures
                    .iter()
                    .position(|item| item.revision() == texture.revision());
                let index = if let Some(index) = index {
                    index
                } else {
                    if buffer.textures.len() >= MAX_TEXTURES {
                        return Err(format!(
                            "a mesh fragment function accepts up to {MAX_TEXTURES} textures"
                        ));
                    }
                    buffer.textures.push(texture.clone());
                    buffer.textures.len() - 1
                };
                buffer.words[offset] = index as u32;
            }
            Self::Color => {
                let Value::Color(color) = value else {
                    return Err("expected shader Color".into());
                };
                buffer.words[offset..offset + 4].copy_from_slice(&color.srgba()?.map(f32::to_bits));
            }
            Self::Record(fields) => {
                let Value::Record(record) = value else {
                    return Err("expected shader record".into());
                };
                let mut offset = offset;
                for (name, field) in fields {
                    field.pack(
                        record
                            .get(name)
                            .ok_or_else(|| format!("missing shader field {name}"))?,
                        offset,
                        buffer,
                    )?;
                    offset += field.width()?;
                }
            }
            Self::List(item, count) => {
                let list = value.list()?;
                if list.len() != *count {
                    return Err("shader list length does not match its layout".into());
                }
                let stride = item.width()?;
                for (index, value) in list.iter().enumerate() {
                    item.pack(value, offset + index * stride, buffer)?;
                }
            }
            Self::String => {
                let text = value.string()?;
                let address = buffer.text(text)?;
                buffer.words[offset..offset + 3].copy_from_slice(&[
                    address,
                    text.len() as u32,
                    text.chars().count() as u32,
                ]);
            }
            Self::Optional(item) => match value {
                Value::None => {}
                Value::Some(value) => {
                    buffer.words[offset] = 1;
                    item.pack(value, offset + 1, buffer)?;
                }
                _ => return Err("expected shader Option".into()),
            },
            Self::Array(item) | Self::DynamicList(item) => {
                let (shape, values) = match (self, value) {
                    (Self::Array(_), Value::Array { shape, values, .. }) => {
                        (shape.as_slice(), values)
                    }
                    (Self::DynamicList(_), Value::List(list)) => (&[][..], &list.values),
                    _ => return Err("expected shader Array or List".into()),
                };
                let stride = item.width()?;
                let dimensions = buffer.append(shape.len())?;
                for (slot, &size) in buffer.words[dimensions..].iter_mut().zip(shape) {
                    *slot = (size as f32).to_bits();
                }
                let start = buffer.append(values.len().saturating_mul(stride))?;
                let [start_address, shape_address] =
                    [buffer.address(start), buffer.address(dimensions)];
                buffer.words[offset..offset + 4].copy_from_slice(&[
                    start_address,
                    u32::try_from(values.len()).map_err(|_| "shader Array length exceeds u32")?,
                    shape_address,
                    shape.len() as u32,
                ]);
                for (index, value) in values.iter().enumerate() {
                    item.pack(value, start + index * stride, buffer)?;
                }
            }
        }
        Ok(())
    }
}

struct ArgumentBuffer {
    words: Vec<u32>,
    address_tag: u32,
    text_bytes: usize,
    textures: Vec<Arc<Texture>>,
}

impl ArgumentBuffer {
    fn address(&self, offset: usize) -> u32 {
        offset as u32 | self.address_tag
    }

    fn append(&mut self, count: usize) -> Result<usize, String> {
        let start = self.words.len();
        let end = start
            .checked_add(count)
            .filter(|count| *count <= MAX_WORDS)
            .ok_or("mesh shader arguments exceed the buffer limit")?;
        self.words.resize(end, 0);
        Ok(start)
    }

    fn text(&mut self, text: &str) -> Result<u32, String> {
        let start = self.append(text.len())?;
        self.text_bytes = self.text_bytes.max(text.len());
        for (slot, byte) in self.words[start..].iter_mut().zip(text.bytes()) {
            *slot = u32::from(byte);
        }
        Ok(self.address(start))
    }
}

pub type Model = [[f64; 3]; 4];
pub const IDENTITY: Model = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.], [0.; 3]];

pub fn model(values: Option<&Value>) -> Result<Model, String> {
    values.map_or(Ok(IDENTITY), |values| {
        super::projection::read_points::<3>(values, Unit::Number)?
            .try_into()
            .map_err(|_| "mesh model requires four vectors".to_owned())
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
    pub lit: bool,
    pub opaque: bool,
    pub generator: Option<Arc<Generator>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Generator {
    pub vertex_count: u32,
    pub triangle_count: u32,
    pub vertices: Program,
    pub triangles: Program,
}

impl Generator {
    pub const COUNTS: [&str; 2] = ["vertex_count", "triangle_count"];
    const MAX_VERTICES: usize = u16::MAX as usize + 1;
    const MAX_TRIANGLES: usize = 2 * Self::MAX_VERTICES;

    pub fn ty() -> Type {
        Type::Record(
            [
                (Self::COUNTS[0].into(), Type::Numeric(Unit::Number)),
                (Self::COUNTS[1].into(), Type::Numeric(Unit::Number)),
                (
                    Stage::GenerateVertices.parameter().into(),
                    Stage::GenerateVertices.ty(),
                ),
                (
                    Stage::GenerateTriangles.parameter().into(),
                    Stage::GenerateTriangles.ty(),
                ),
            ]
            .into(),
        )
    }

    pub fn read(value: &Value) -> Result<Self, String> {
        let Value::Record(fields) = value else {
            return Err(
                "mesh generator requires output counts and both generation functions".into(),
            );
        };
        let get = |name| {
            fields
                .get(name)
                .ok_or_else(|| format!("mesh generator missing {name}"))
        };
        let count = |name, minimum, maximum| {
            let count = get(name)?.number()?.usize()?;
            if (minimum..=maximum).contains(&count) {
                Ok(count as u32)
            } else {
                Err(format!(
                    "mesh generator {name} must be between {minimum} and {maximum}"
                ))
            }
        };
        Ok(Self {
            vertex_count: count(Self::COUNTS[0], 3, Self::MAX_VERTICES)?,
            triangle_count: count(Self::COUNTS[1], 1, Self::MAX_TRIANGLES)?,
            vertices: Program::read(
                Stage::GenerateVertices,
                get(Stage::GenerateVertices.parameter())?,
            )?,
            triangles: Program::read(
                Stage::GenerateTriangles,
                get(Stage::GenerateTriangles.parameter())?,
            )?,
        })
    }

    pub fn value(&self) -> Value {
        let size = |n| {
            Value::Number(Number {
                unit: Unit::Number,
                value: Fraction::from(u64::from(n)),
            })
        };
        let program = |stage: Stage, program: &Program| {
            (stage.parameter().to_owned(), stage.program_value(program))
        };
        Value::Record(
            [
                (Self::COUNTS[0].into(), size(self.vertex_count)),
                (Self::COUNTS[1].into(), size(self.triangle_count)),
                program(Stage::GenerateVertices, &self.vertices),
                program(Stage::GenerateTriangles, &self.triangles),
            ]
            .into_iter()
            .collect(),
        )
    }
}
