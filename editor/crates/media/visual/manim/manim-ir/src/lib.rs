use hashbrown::HashMap;
use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};

use panko::{Color, deserialize_array, serialize_array};
use panko::{Mat4, Vec3};
use panko_core::{Fraction, deserialize_fraction, fraction_is_finite, serialize_fraction};
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u16 = 11;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneHeader {
    pub scene: String,
    pub scenes: Vec<String>,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    #[serde(
        deserialize_with = "deserialize_fraction",
        serialize_with = "serialize_fraction"
    )]
    pub fps: Fraction,
    #[serde(
        deserialize_with = "deserialize_fraction",
        serialize_with = "serialize_fraction"
    )]
    pub duration: Fraction,
    pub frame_count: u64,
    pub complete: bool,
    pub render_is_current: bool,
    #[serde(with = "serde_bytes")]
    pub parameters: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StencilOperation {
    Keep,
    Zero,
    IncrementWrap,
    DecrementWrap,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CompareFunction {
    Always,
    Equal,
    NotEqual,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct StencilFaceState(
    pub StencilOperation,
    pub StencilOperation,
    pub StencilOperation,
);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct PipelineState {
    pub depth_test: bool,
    pub depth_write: bool,
    pub color_write: bool,
    pub stencil_compare: CompareFunction,
    pub stencil_front: StencilFaceState,
    pub stencil_back: StencilFaceState,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct PipelineResource {
    pub id: u32,
    pub source: String,
    pub state: PipelineState,
    pub texture_names: Vec<String>,
    pub texture_kinds: Vec<TextureKind>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct GeometryResource {
    pub id: u32,
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureFormat {
    Rgba8,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum TextureKind {
    #[serde(rename = "2d")]
    D2,
    #[serde(rename = "2d-array")]
    D2Array,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureFilter {
    Nearest,
    Linear,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureAddress {
    Clamp,
    Repeat,
    Mirror,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct TextureResource {
    pub id: u32,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub kind: TextureKind,
    pub format: TextureFormat,
    pub filter: TextureFilter,
    pub address: TextureAddress,
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct UniformBlock {
    pub id: u32,
    #[serde(with = "serde_bytes")]
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResourceBatch {
    pub pipelines: Vec<PipelineResource>,
    pub geometry: Vec<GeometryResource>,
    pub textures: Vec<TextureResource>,
    pub uniforms: Vec<UniformBlock>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraState {
    pub view: Mat4,
    pub frame_scale: f32,
    pub frame_rescale_factors: Vec3,
    pub pixel_size: f32,
    pub camera_position: Vec3,
    pub light_position: Vec3,
    #[serde(
        deserialize_with = "deserialize_array",
        serialize_with = "serialize_array"
    )]
    pub background_rgba: Color,
    #[serde(with = "serde_bytes")]
    pub uniforms: Vec<u8>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct TextureBinding {
    pub binding: u16,
    pub name: String,
    pub texture: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawCall {
    pub pipeline: u32,
    pub geometry: u32,
    pub uniforms: u32,
    pub vertex_count: u32,
    pub indices: Vec<u32>,
    pub textures: Vec<TextureBinding>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub index: u64,
    #[serde(
        deserialize_with = "deserialize_fraction",
        serialize_with = "serialize_fraction"
    )]
    pub time: Fraction,
    pub camera: CameraState,
    pub draws: Vec<DrawCall>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameBatch {
    pub frames: Vec<Frame>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressStage {
    PreparingEnvironment,
    LoadingScene,
    StreamingFrames,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub stage: ProgressStage,
    pub completed: u64,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub enum PacketBody {
    Scene(SceneHeader),
    Resources(ResourceBatch),
    Frames(FrameBatch),
    Progress(Progress),
    Finished,
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Packet {
    pub schema_version: u16,
    pub body: PacketBody,
}

impl Packet {
    pub fn validate(&self) -> Result<(), Error> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(Error::message(format!(
                "unsupported Manim IR schema {}, expected {SCHEMA_VERSION}",
                self.schema_version
            )));
        }
        if let PacketBody::Scene(scene) = &self.body {
            if scene.width == 0 || scene.height == 0 {
                return Err(Error::message("Manim IR scene dimensions are zero"));
            }
            if !fraction_is_finite(scene.fps) || !fraction_is_finite(scene.duration) {
                return Err(Error::message("Manim IR time is not finite"));
            }
        }
        Ok(())
    }
}

pub fn decode_packet(bytes: &[u8]) -> Result<Packet, Error> {
    let packet: Packet = rmp_serde::from_slice(bytes)
        .map_err(|error| Error::message(format!("decode Manim IR packet: {error}")))?;
    packet.validate()?;
    Ok(packet)
}

#[derive(Clone, Debug)]
pub struct CompiledAnimation {
    scene: SceneHeader,
    pipelines: HashMap<u32, PipelineResource>,
    geometry: HashMap<u32, GeometryResource>,
    textures: HashMap<u32, TextureResource>,
    uniforms: HashMap<u32, UniformBlock>,
    frames: Vec<Frame>,
}

impl CompiledAnimation {
    pub fn scene(&self) -> &SceneHeader {
        &self.scene
    }

    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    pub fn pipeline(&self, id: u32) -> Option<&PipelineResource> {
        self.pipelines.get(&id)
    }

    pub fn geometry_resource(&self, id: u32) -> Option<&GeometryResource> {
        self.geometry.get(&id)
    }

    pub fn texture(&self, id: u32) -> Option<&TextureResource> {
        self.textures.get(&id)
    }

    pub fn uniform_block(&self, id: u32) -> Option<&UniformBlock> {
        self.uniforms.get(&id)
    }
}

trait Resource {
    fn id(&self) -> u32;
    fn content_hash(&self) -> u64;
    fn content_eq(&self, other: &Self) -> bool;
}

macro_rules! impl_resource {
    ($ty:ty, $($field:ident),+) => {
        impl Resource for $ty {
            fn id(&self) -> u32 {
                self.id
            }
            fn content_hash(&self) -> u64 {
                content_hash(&($(&self.$field,)+))
            }
            fn content_eq(&self, other: &Self) -> bool {
                $(self.$field == other.$field)&&+
            }
        }
    };
}

impl_resource!(
    PipelineResource,
    source,
    state,
    texture_names,
    texture_kinds
);
impl_resource!(GeometryResource, bytes);
impl_resource!(
    TextureResource,
    width,
    height,
    layers,
    kind,
    format,
    filter,
    address,
    bytes
);
impl_resource!(UniformBlock, bytes);

struct ResourceTable<T> {
    items: HashMap<u32, T>,
    candidates: HashMap<u64, Vec<u32>>,
    ids: HashMap<u32, u32>,
}

impl<T> Default for ResourceTable<T> {
    fn default() -> Self {
        Self {
            items: HashMap::new(),
            candidates: HashMap::new(),
            ids: HashMap::new(),
        }
    }
}

impl<T: Resource> ResourceTable<T> {
    fn ingest_all(&mut self, incoming_items: Vec<T>, label: &str) -> Result<(), Error> {
        for item in incoming_items {
            let incoming = item.id();
            let hash = item.content_hash();
            let canonical = self
                .candidates
                .get(&hash)
                .and_then(|ids| {
                    ids.iter()
                        .copied()
                        .find(|id| self.items[id].content_eq(&item))
                })
                .unwrap_or_else(|| {
                    self.candidates.entry(hash).or_default().push(incoming);
                    self.items.insert(incoming, item);
                    incoming
                });
            if self.ids.insert(incoming, canonical).is_some() {
                return Err(Error::message(format!(
                    "duplicate incoming Manim {label} {incoming}"
                )));
            }
        }
        Ok(())
    }

    fn remap(&self, id: u32, frame: u64, label: &str) -> Result<u32, Error> {
        self.ids.get(&id).copied().ok_or_else(|| {
            Error::message(format!(
                "Manim frame {frame} references unknown incoming {label} {id}"
            ))
        })
    }

    fn require(&self, id: u32, frame: u64, label: &str) -> Result<(), Error> {
        self.items.contains_key(&id).then_some(()).ok_or_else(|| {
            Error::message(format!(
                "Manim frame {frame} references missing {label} {id}"
            ))
        })
    }
}

#[derive(Default)]
pub struct CompiledAnimationBuilder {
    scene: Option<SceneHeader>,
    pipelines: ResourceTable<PipelineResource>,
    geometry: ResourceTable<GeometryResource>,
    textures: ResourceTable<TextureResource>,
    uniforms: ResourceTable<UniformBlock>,
    frames: Vec<Frame>,
    finished: bool,
}

impl CompiledAnimationBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ingest(&mut self, packet: Packet) -> Result<(), Error> {
        if self.finished {
            return Err(Error::message("Manim IR packet follows Finished"));
        }
        match packet.body {
            PacketBody::Scene(scene) => {
                if self.scene.replace(scene).is_some() {
                    return Err(Error::message("Manim IR contains multiple scene headers"));
                }
            }
            PacketBody::Resources(resources) => {
                self.pipelines.ingest_all(resources.pipelines, "pipeline")?;
                self.geometry.ingest_all(resources.geometry, "geometry")?;
                self.textures.ingest_all(resources.textures, "texture")?;
                self.uniforms.ingest_all(resources.uniforms, "uniforms")?;
            }
            PacketBody::Frames(batch) => {
                for mut frame in batch.frames {
                    for draw in &mut frame.draws {
                        draw.pipeline =
                            self.pipelines
                                .remap(draw.pipeline, frame.index, "pipeline")?;
                        draw.geometry =
                            self.geometry
                                .remap(draw.geometry, frame.index, "geometry")?;
                        draw.uniforms =
                            self.uniforms
                                .remap(draw.uniforms, frame.index, "uniforms")?;
                        for binding in &mut draw.textures {
                            binding.texture =
                                self.textures
                                    .remap(binding.texture, frame.index, "texture")?;
                        }
                    }
                    self.frames.push(frame);
                }
            }
            PacketBody::Progress(_) => {}
            PacketBody::Finished => self.finished = true,
            PacketBody::Error(error) => return Err(Error::message(error)),
        }
        Ok(())
    }

    pub fn finish(self) -> Result<CompiledAnimation, Error> {
        if !self.finished {
            return Err(Error::message("Manim IR ended before Finished"));
        }
        let scene = self
            .scene
            .ok_or_else(|| Error::message("Manim IR has no scene header"))?;
        if !scene.complete {
            return Err(Error::message("Manim IR scene is incomplete"));
        }
        if scene.frame_count != self.frames.len() as u64 {
            return Err(Error::message(format!(
                "Manim IR declares {} frames but contains {}",
                scene.frame_count,
                self.frames.len()
            )));
        }
        for (index, frame) in self.frames.iter().enumerate() {
            if frame.index != index as u64 {
                return Err(Error::message(format!(
                    "Manim IR frame {} has index {}",
                    index, frame.index
                )));
            }
            for draw in &frame.draws {
                self.pipelines
                    .require(draw.pipeline, frame.index, "pipeline")?;
                self.geometry
                    .require(draw.geometry, frame.index, "geometry")?;
                self.uniforms
                    .require(draw.uniforms, frame.index, "uniforms")?;
                if draw.vertex_count == 0 {
                    return Err(Error::message(format!(
                        "Manim frame {} contains an empty draw",
                        frame.index
                    )));
                }
                for binding in &draw.textures {
                    self.textures
                        .require(binding.texture, frame.index, "texture")?;
                }
            }
        }
        Ok(CompiledAnimation {
            scene,
            pipelines: self.pipelines.items,
            geometry: self.geometry.items,
            textures: self.textures.items,
            uniforms: self.uniforms.items,
            frames: self.frames,
        })
    }
}

fn content_hash(value: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error(String);

impl Error {
    fn message(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
