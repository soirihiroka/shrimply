//! Host-side interface for programmable mesh draws.
use super::scene_texture::MeshTextureRef;
use crate::args::Args;
use crate::{List, Type, Unit, Value};
use imbl::OrdMap;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

pub const MAX_SOURCE_BYTES: usize = 64 * 1024;
pub const MAX_WORDS: usize = 64 * 1024;
/// A descriptor with this bit set points into the vertex arguments, even in a fragment.
pub const VERTEX_ADDRESS: u32 = 1 << 30;
pub const VARYING_COMPONENTS: usize = 8;
const MAX_TEXTURES: usize = 4;

define_native_ops! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub enum Stage {
        Vertex => ("mesh.vertex", "Compile a function that moves Mesh3D vertices in object space."),
        Fragment => ("mesh.fragment", "Compile a function that shades Mesh3D fragments."),
        GenerateVertices => ("mesh.generate_vertex", "Generate a mesh vertex on the GPU."),
        GenerateTriangles => ("mesh.generate_triangle", "Generate a mesh triangle on the GPU."),
    }
}

fn check_words(n: Option<usize>) -> Result<usize, String> {
    n.filter(|&w| w <= MAX_WORDS)
        .ok_or_else(|| "mesh shader arguments exceed the buffer limit".to_owned())
}

impl Stage {
    pub fn parameter(self) -> &'static str {
        self.name().strip_prefix("mesh.").unwrap()
    }

    pub fn generated(self) -> bool {
        matches!(self, Self::GenerateVertices | Self::GenerateTriangles)
    }

    pub fn ty(self) -> Type {
        self.program_type(true)
    }

    fn program_type_arc(self, textured: bool) -> &'static Arc<Type> {
        static CACHE: OnceLock<[Arc<Type>; 8]> = OnceLock::new();
        let types = CACHE.get_or_init(|| {
            let build = |stage: Stage, with_textures: bool| {
                let mut fields = vec![
                    Type::String,
                    Type::list(Type::number()),
                    Type::number(),
                    Type::String,
                    Type::vec(Type::number(), 2),
                ];
                if with_textures {
                    fields.push(Type::list(MeshTextureRef::ty()));
                }
                Arc::new(Type::Enum {
                    name: stage.name().into(),
                    variants: [("program".into(), fields)].into(),
                })
            };
            [
                build(Stage::Vertex, false),
                build(Stage::Vertex, true),
                build(Stage::Fragment, false),
                build(Stage::Fragment, true),
                build(Stage::GenerateVertices, false),
                build(Stage::GenerateVertices, true),
                build(Stage::GenerateTriangles, false),
                build(Stage::GenerateTriangles, true),
            ]
        });
        let index = match self {
            Self::Vertex => 0,
            Self::Fragment => 2,
            Self::GenerateVertices => 4,
            Self::GenerateTriangles => 6,
        } + usize::from(textured);
        &types[index]
    }

    fn program_type(self, textured: bool) -> Type {
        (**self.program_type_arc(textured)).clone()
    }

    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        (
            vec![
                ("wgsl", Type::String, true),
                ("layout", Type::String, true),
                ("inputs", Type::Unknown, true),
                ("work", Type::number(), true),
                ("text_ops", Type::number(), true),
                ("literals", Type::String, true),
                ("varying", Type::String, true),
            ],
            self.ty(),
        )
    }

    pub fn compile(self, args: &OrdMap<String, Value>) -> Result<Value, String> {
        let a = Args::named(args, "shader");
        let source = a.str("wgsl")?;
        validate_source(source)?;
        let layout = parse_layout(a.str("layout")?)?;
        if self != Self::Fragment && layout.iter().any(|(_, i)| i.has_texture()) {
            return Err("texture inputs require a mesh fragment function".into());
        }
        let inputs = a.fields("inputs")?;
        let slots = layout
            .iter()
            .try_fold(1usize, |s, (_, i)| check_words(s.checked_add(i.width()?)))?;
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
        buffer.words[0] = buffer.text(a.str("literals")?)?;
        let mut offset = 1;
        for (name, input) in layout.iter() {
            let value = inputs
                .get(name)
                .ok_or_else(|| format!("missing shader argument {name}"))?;
            input.pack(value, offset, &mut buffer)?;
            offset += input.width()?;
        }
        let varying = a.str("varying")?;
        read_varying(varying)?;
        Ok(self.program_value(&Program {
            source: source.into(),
            words: buffer.words.into(),
            instructions: a.usize("work")?.max(1),
            varying: varying.into(),
            text: [a.usize("text_ops")?, buffer.text_bytes],
            textures: buffer.textures.into(),
        }))
    }

    pub fn value(self, program: Option<&Program>) -> Value {
        Value::opt(program.map(|p| self.program_value(p)))
    }

    fn program_value(self, p: &Program) -> Value {
        Value::Variant {
            ty: self.program_type_arc(true).clone(),
            tag: "program".into(),
            fields: vec![
                Value::String(p.source.clone()),
                Value::List(List::typed(
                    Type::number(),
                    p.words
                        .iter()
                        .map(|&w| Value::scalar(u64::from(w)))
                        .collect(),
                )),
                Value::scalar(p.instructions as u64),
                Value::String(p.varying.clone()),
                Value::List(p.text.map(|n| Value::scalar(n as u64)).to_vec().into()),
                Value::List(List::typed(
                    MeshTextureRef::ty(),
                    p.textures.iter().map(MeshTextureRef::value).collect(),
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
    pub textures: Arc<[MeshTextureRef]>,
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
                .map(|t| t.retained_bytes())
                .sum::<usize>()
    }

    pub(crate) fn validate_reactive_budget(
        value: &Value,
        max_bytes: usize,
        max_items: usize,
    ) -> Result<(), String> {
        let Value::Variant { fields, .. } = value else {
            return Err("expected mesh shader program variant".into());
        };
        let [
            Value::String(source),
            Value::List(words),
            _,
            Value::String(varying),
            Value::List(text),
            resources @ ..,
        ] = fields.as_ref()
        else {
            return Err("invalid mesh shader program".into());
        };
        let mut items = 1usize
            .saturating_add(fields.len())
            .saturating_add(words.len())
            .saturating_add(text.len());
        let mut bytes = std::mem::size_of::<Value>()
            .saturating_mul(items)
            .saturating_add(source.len())
            .saturating_add(varying.len());
        if let [Value::List(textures)] = resources {
            items = items.saturating_add(textures.len());
            for texture in textures.iter() {
                let tex = MeshTextureRef::from_value(texture)?;
                bytes = bytes.saturating_add(tex.retained_bytes());
            }
        }
        if items > max_items || bytes > max_bytes {
            return Err("mesh shader program exceeds the retained value budget".into());
        }
        Ok(())
    }

    pub fn read(stage: Stage, value: &Value) -> Result<Self, String> {
        let Value::Variant { ty, tag, fields } = value else {
            return Err(format!("expected {}", stage.name()));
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
        let expected_ty = stage.program_type_arc(!resources.is_empty());
        if (!Arc::ptr_eq(ty, expected_ty) && **ty != **expected_ty)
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
                    .map(MeshTextureRef::from_value)
                    .collect::<Result<Vec<_>, _>>()?
            }
            _ => return Err("invalid mesh shader texture list".into()),
        };
        let words = words
            .iter()
            .map(|v| {
                u32::try_from(v.number()?.usize()?)
                    .map_err(|_| "mesh shader word is outside u32".into())
            })
            .collect::<Result<Vec<_>, String>>()?;
        let (Some(ops), Some(bytes), 2) = (text.get(0), text.get(1), text.len()) else {
            return Err("invalid mesh shader string work budget".into());
        };
        Ok(Self {
            source: source.clone(),
            words: words.into(),
            instructions: work.number()?.usize()?.max(1),
            text: [ops.number()?.usize()?, bytes.number()?.usize()?],
            varying: varying.clone(),
            textures: textures.into(),
        })
    }
}

type LayoutEntries = Arc<[(String, Input)]>;

fn parse_layout(source: &str) -> Result<LayoutEntries, String> {
    static CACHE: OnceLock<Mutex<HashMap<String, LayoutEntries>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(parsed) = cache
        .lock()
        .expect("mesh layout cache")
        .get(source)
        .cloned()
    {
        return Ok(parsed);
    }
    let parsed: Arc<[(String, Input)]> = serde_json::from_str::<Vec<(String, Input)>>(source)
        .map_err(|e| e.to_string())?
        .into();
    let mut guard = cache.lock().expect("mesh layout cache");
    if guard.len() >= 128 {
        guard.clear();
    }
    guard.insert(source.to_owned(), parsed.clone());
    Ok(parsed)
}

fn read_varying(source: &str) -> Result<(), String> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err("mesh shader varying layout exceeds the size limit".into());
    }
    static CACHE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashSet::new()));
    if cache.lock().expect("mesh varying cache").contains(source) {
        return Ok(());
    }
    let layout = serde_json::from_str::<Option<Input>>(source)
        .map_err(|e| format!("invalid mesh shader varying layout: {e}"))?;
    if layout.is_some_and(|i| i.has_texture()) {
        return Err("mesh shader varyings cannot carry textures".into());
    }
    let mut guard = cache.lock().expect("mesh varying cache");
    if guard.len() >= 128 {
        guard.clear();
    }
    guard.insert(source.to_owned());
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
    SceneTexture,
}

impl Input {
    pub fn has_texture(&self) -> bool {
        match self {
            Self::Texture | Self::SceneTexture => true,
            Self::List(item, _)
            | Self::DynamicList(item)
            | Self::Array(item)
            | Self::Optional(item) => item.has_texture(),
            Self::Record(fields) => fields.iter().any(|(_, f)| f.has_texture()),
            _ => false,
        }
    }

    pub fn width(&self) -> Result<usize, String> {
        match self {
            Self::Scalar(_) | Self::Bool | Self::Texture | Self::SceneTexture => Ok(1),
            Self::String => Ok(3),
            Self::Color | Self::Array(_) | Self::DynamicList(_) => Ok(4),
            Self::Record(fields) => fields
                .iter()
                .try_fold(0usize, |w, (_, f)| check_words(w.checked_add(f.width()?))),
            Self::List(item, count) => check_words(item.width()?.checked_mul(*count)),
            Self::Optional(inner) => check_words(inner.width()?.checked_add(1)),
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
                let n = value.number()?;
                if n.unit != *unit {
                    return Err(format!("expected {unit:?} shader argument"));
                }
                let scalar = super::to_f64(n.value)? as f32;
                if !scalar.is_finite() {
                    return Err("mesh shader argument is outside the finite f32 range".into());
                }
                buffer.words[offset] = scalar.to_bits();
            }
            Self::Bool => buffer.words[offset] = u32::from(value.boolean()?),
            Self::Texture | Self::SceneTexture => {
                let tex = match self {
                    Self::Texture => MeshTextureRef::Raster(value.texture()?.clone()),
                    Self::SceneTexture => MeshTextureRef::Scene(value.scene_texture()?.clone()),
                    _ => unreachable!(),
                };
                let key = tex.key();
                let index = match buffer.textures.iter().position(|t| t.key() == key) {
                    Some(i) => i,
                    None => {
                        if buffer.textures.len() >= MAX_TEXTURES {
                            return Err(format!(
                                "a mesh fragment function accepts up to {MAX_TEXTURES} textures"
                            ));
                        }
                        buffer.textures.push(tex);
                        buffer.textures.len() - 1
                    }
                };
                buffer.words[offset] = index as u32;
            }
            Self::Color => buffer.words[offset..offset + 4]
                .copy_from_slice(&value.color()?.srgba()?.map(f32::to_bits)),
            Self::Record(fields) => {
                let record = value.fields()?;
                let mut offset = offset;
                for (name, field) in fields {
                    let v = record
                        .get(name)
                        .ok_or_else(|| format!("missing shader field {name}"))?;
                    field.pack(v, offset, buffer)?;
                    offset += field.width()?;
                }
            }
            Self::List(item, count) => {
                let list = value.list()?;
                if list.len() != *count {
                    return Err("shader list length does not match its layout".into());
                }
                item.pack_seq(list.iter(), offset, buffer)?;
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
                Value::Some(v) => {
                    buffer.words[offset] = 1;
                    item.pack(v, offset + 1, buffer)?;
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
                let dims = buffer.append(shape.len())?;
                for (slot, &size) in buffer.words[dims..].iter_mut().zip(shape) {
                    *slot = (size as f32).to_bits();
                }
                let start = buffer.append(values.len().saturating_mul(item.width()?))?;
                let start_addr = buffer.address(start);
                let dims_addr = buffer.address(dims);
                buffer.words[offset..offset + 4].copy_from_slice(&[
                    start_addr,
                    u32::try_from(values.len()).map_err(|_| "shader Array length exceeds u32")?,
                    dims_addr,
                    shape.len() as u32,
                ]);
                item.pack_seq(values.iter(), start, buffer)?;
            }
        }
        Ok(())
    }

    fn pack_seq<'a>(
        &self,
        items: impl Iterator<Item = &'a Value>,
        offset: usize,
        buffer: &mut ArgumentBuffer,
    ) -> Result<(), String> {
        let stride = self.width()?;
        for (i, v) in items.enumerate() {
            self.pack(v, offset + i * stride, buffer)?;
        }
        Ok(())
    }
}

struct ArgumentBuffer {
    words: Vec<u32>,
    address_tag: u32,
    text_bytes: usize,
    textures: Vec<MeshTextureRef>,
}

impl ArgumentBuffer {
    fn address(&self, offset: usize) -> u32 {
        offset as u32 | self.address_tag
    }

    fn append(&mut self, count: usize) -> Result<usize, String> {
        let start = self.words.len();
        let end = check_words(start.checked_add(count))?;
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

pub type Model = panko::DMat4;
pub const IDENTITY: Model = panko::DMat4::IDENTITY;

pub fn model(values: Option<&Value>) -> Result<Model, String> {
    values.map_or(Ok(IDENTITY), |v| {
        let columns = v.list()?;
        if columns.len() != 4 {
            return Err("mesh model requires four vectors".into());
        }
        let col = |i: usize| {
            super::projection::read_vector(&columns[i], Unit::Number).map(panko::DVec3::from_array)
        };
        Ok(Model::from_cols(
            col(0)?.extend(0.),
            col(1)?.extend(0.),
            col(2)?.extend(0.),
            col(3)?.extend(1.),
        ))
    })
}

pub fn instance_models(fields: &imbl::OrdMap<String, Value>) -> Result<Vec<Model>, String> {
    let Some(values) = fields.get("instance_models") else {
        return Ok(Vec::new());
    };
    let items = values.list()?;
    if items.len() >= super::chart::plot::MAX_POINTS {
        return Err("too many instances".into());
    }
    items.iter().map(|v| model(Some(v))).collect()
}

pub fn models_value(matrices: &[Model]) -> Result<Value, String> {
    // Translation-only arrays share their three immutable basis vectors.
    let mut previous = None;
    let mut axes = Vec::with_capacity(3);
    let mut rows = Vec::with_capacity(matrices.len());
    for m in matrices {
        let basis = [m.x_axis, m.y_axis, m.z_axis];
        if previous != Some(basis) {
            axes.clear();
            for axis in basis {
                axes.push(super::projection::output_vector(
                    axis.truncate().to_array(),
                    Unit::Number,
                )?);
            }
            previous = Some(basis);
        }
        let mut row = Vec::with_capacity(4);
        row.extend_from_slice(&axes);
        row.push(super::projection::output_vector(
            m.w_axis.truncate().to_array(),
            Unit::Number,
        )?);
        rows.push(Value::List(row.into()));
    }
    Ok(Value::List(rows.into()))
}

pub fn model_value(model: &Model) -> Result<Value, String> {
    let cols =
        [model.x_axis, model.y_axis, model.z_axis, model.w_axis].map(|c| c.truncate().to_array());
    super::projection::vector_list(&cols, Unit::Number)
}

pub struct Material {
    pub vertex: Option<Arc<Program>>,
    pub fragment: Option<Arc<Program>>,
    pub fill: crate::Paint,
    pub ray_triplanar: Option<[f32; 2]>,
    pub ray_grain: Option<[f32; 2]>,
    pub ray_pbr: bool,
    pub ray_subsurface: f32,
    pub ray_ior: f32,
    pub ray_transmission: f32,
    pub lit: bool,
    pub opaque: bool,
    pub generator: Option<Arc<Generator>>,
    pub surface_texture: Option<MeshTextureRef>,
    pub uvs: Vec<[f32; 2]>,
    pub wrap: [u32; 2],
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
    pub const STAGES: [Stage; 2] = [Stage::GenerateVertices, Stage::GenerateTriangles];
    const MAX_VERTICES: usize = u16::MAX as usize + 1;
    const MAX_TRIANGLES: usize = 2 * Self::MAX_VERTICES;

    pub fn ty() -> Type {
        Type::record(
            Self::COUNTS
                .map(|k| (k, Type::number()))
                .into_iter()
                .chain(Self::STAGES.map(|s| (s.parameter(), s.ty()))),
        )
    }

    pub fn read(value: &Value) -> Result<Self, String> {
        let fields = value.fields().map_err(|_| {
            "mesh generator requires output counts and both generation functions".to_owned()
        })?;
        let a = Args::named(fields, "mesh generator");
        let count = |name, min, max| {
            let n = a.usize(name)?;
            (min..=max)
                .contains(&n)
                .then_some(n as u32)
                .ok_or_else(|| format!("mesh generator {name} must be between {min} and {max}"))
        };
        Ok(Self {
            vertex_count: count(Self::COUNTS[0], 3, Self::MAX_VERTICES)?,
            triangle_count: count(Self::COUNTS[1], 1, Self::MAX_TRIANGLES)?,
            vertices: Program::read(Self::STAGES[0], a.req(Self::STAGES[0].parameter())?)?,
            triangles: Program::read(Self::STAGES[1], a.req(Self::STAGES[1].parameter())?)?,
        })
    }

    pub fn value(&self) -> Value {
        Value::record([
            (Self::COUNTS[0], Value::scalar(u64::from(self.vertex_count))),
            (
                Self::COUNTS[1],
                Value::scalar(u64::from(self.triangle_count)),
            ),
            (
                Self::STAGES[0].parameter(),
                Self::STAGES[0].program_value(&self.vertices),
            ),
            (
                Self::STAGES[1].parameter(),
                Self::STAGES[1].program_value(&self.triangles),
            ),
        ])
    }
}
