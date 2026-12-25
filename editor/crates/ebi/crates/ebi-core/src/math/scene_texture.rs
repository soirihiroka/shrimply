//! Live GPU-rendered 2D scene textures for 3D meshes with dynamic camera-adaptive sizing.
use crate::args::Args;
use crate::code::values::NativeCost as Cost;
use crate::math::texture::{MAX_TEXTURE_DIMENSION, Texture};
use crate::{Color, Element, Type, Value};
use serde::{Deserialize, Deserializer, Serialize};
use std::sync::{Arc, atomic::AtomicU64};

pub const DEFAULT_MAX_SIZE: u32 = 2048;
pub const MIN_DYNAMIC_SIZE: u32 = 64;
const DYNAMIC_BUCKETS: [u32; 12] = [
    64, 128, 192, 256, 384, 512, 768, 1024, 1536, 2048, 3072, 4096,
];

fn next_scene_revision() -> u64 {
    static NEXT_REVISION: AtomicU64 = AtomicU64::new(0);
    crate::next_revision(&NEXT_REVISION)
}

/// Immutable 2D Element source rendered directly on the GPU into a mipmapped linear texture.
#[derive(Clone, Debug, Serialize)]
pub struct SceneTexture {
    pub content: Arc<Element>,
    pub size: Option<[u32; 2]>,
    pub max_size: u32,
    pub scale: f32,
    pub background: Color,
    #[serde(skip)]
    revision: u64,
}

impl SceneTexture {
    pub fn new(
        content: Arc<Element>,
        size: Option<[u32; 2]>,
        max_size: u32,
        scale: f32,
        background: Color,
    ) -> Result<Self, String> {
        if let Some([w, h]) = size
            && (w == 0 || h == 0 || w > MAX_TEXTURE_DIMENSION || h > MAX_TEXTURE_DIMENSION)
        {
            return Err(format!(
                "SceneTexture size must be between 1 and {MAX_TEXTURE_DIMENSION} pixels"
            ));
        }
        if !(MIN_DYNAMIC_SIZE..=MAX_TEXTURE_DIMENSION).contains(&max_size) {
            return Err(format!(
                "SceneTexture max_size must be between {MIN_DYNAMIC_SIZE} and {MAX_TEXTURE_DIMENSION}"
            ));
        }
        if !scale.is_finite() || !(0.25..=4.0).contains(&scale) {
            return Err("SceneTexture scale must be finite and between 0.25 and 4".into());
        }
        Ok(Self {
            content,
            size,
            max_size,
            scale,
            background,
            revision: next_scene_revision(),
        })
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Resolve the GPU render target dimensions from either the explicit override or
    /// the projected 3D screen-space footprint, snapped to cache buckets to avoid thrashing.
    pub fn resolve_size(&self, screen_extent: [f32; 2], aspect: f32) -> [u32; 2] {
        if let Some(explicit) = self.size {
            return explicit;
        }
        let aspect = if aspect.is_finite() && aspect > 0.0 {
            aspect.clamp(1.0 / 64.0, 64.0)
        } else {
            1.0
        };
        let demand = (screen_extent[0]
            .max(screen_extent[1])
            .max(MIN_DYNAMIC_SIZE as f32)
            * self.scale)
            .min(self.max_size as f32);
        let major = DYNAMIC_BUCKETS
            .into_iter()
            .find(|&b| (b as f32) >= demand)
            .unwrap_or(self.max_size)
            .min(self.max_size);
        let (w, h) = if aspect >= 1.0 {
            (
                major,
                ((major as f32 / aspect).round() as u32).clamp(1, major),
            )
        } else {
            (
                ((major as f32 * aspect).round() as u32).clamp(1, major),
                major,
            )
        };
        [w.max(1), h.max(1)]
    }
}

impl PartialEq for SceneTexture {
    fn eq(&self, other: &Self) -> bool {
        (self.revision != 0 && self.revision == other.revision)
            || (self.size == other.size
                && self.max_size == other.max_size
                && self.scale.to_bits() == other.scale.to_bits()
                && self.background == other.background
                && self.content == other.content)
    }
}

impl<'de> Deserialize<'de> for SceneTexture {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            content: Arc<Element>,
            size: Option<[u32; 2]>,
            max_size: u32,
            scale: f32,
            background: Color,
        }
        let raw = Raw::deserialize(deserializer)?;
        Self::new(
            raw.content,
            raw.size,
            raw.max_size,
            raw.scale,
            raw.background,
        )
        .map_err(serde::de::Error::custom)
    }
}

/// Shared reference to either a raster Texture or a live GPU SceneTexture bound to a 3D mesh.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MeshTextureRef {
    Raster(Arc<Texture>),
    Scene(Arc<SceneTexture>),
}

impl MeshTextureRef {
    pub fn ty() -> Type {
        Type::union_of([Type::Texture, Type::SceneTexture])
    }

    pub fn from_value(value: &Value) -> Result<Self, String> {
        match value {
            Value::Texture(t) => Ok(Self::Raster(t.clone())),
            Value::SceneTexture(s) => Ok(Self::Scene(s.clone())),
            _ => Err("expected Texture or SceneTexture".into()),
        }
    }

    pub fn value(&self) -> Value {
        match self {
            Self::Raster(t) => Value::Texture(t.clone()),
            Self::Scene(s) => Value::SceneTexture(s.clone()),
        }
    }

    pub fn key(&self) -> (bool, u64) {
        match self {
            Self::Raster(t) => (false, t.revision()),
            Self::Scene(s) => (true, s.revision()),
        }
    }

    pub fn retained_bytes(&self) -> usize {
        match self {
            Self::Raster(t) => t.retained_bytes(),
            Self::Scene(s) => std::mem::size_of_val(s.as_ref()),
        }
    }
}

type Arguments = imbl::OrdMap<String, Value>;
type Signature = Vec<(&'static str, Type, bool)>;

define_native_ops! {
    #[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
    pub enum Op {
        SceneTexture => ("SceneTexture", "Render any 2D Element or Scene2D directly on the GPU as a mipmapped, anisotropically filtered 3D texture. Resolution adapts dynamically to the 3D camera unless size is specified."),
        Sample => ("SceneTexture.sample", "Sample linear RGBA channels with hardware anisotropic filtering inside a Mesh3D fragment shader."),
    }
}

impl Op {
    pub fn signature(self) -> (Signature, Type) {
        let pair = Type::vec(Type::number(), 2);
        let n = Type::number();
        match self {
            Self::SceneTexture => (
                vec![
                    ("content", Type::Element, true),
                    ("size", pair, false),
                    ("max_size", n.clone(), false),
                    ("scale", n, false),
                    ("background", Type::Color, false),
                ],
                Type::SceneTexture,
            ),
            Self::Sample => (
                vec![
                    ("texture", Type::SceneTexture, true),
                    ("uv", pair, true),
                    ("repeat_x", Type::Bool, false),
                    ("repeat_y", Type::Bool, false),
                ],
                Type::vec(n, 4),
            ),
        }
    }

    pub fn evaluate(
        self,
        args: &Arguments,
        mut reserve: impl FnMut(Cost) -> Result<(), String>,
    ) -> Result<Value, String> {
        match self {
            Self::SceneTexture => {
                let a = Args::named(args, "SceneTexture");
                let content = a.element("content")?.clone();
                let size =
                    args.get("size")
                        .map(|v| {
                            let list = v.list()?;
                            if list.len() != 2 {
                                return Err("SceneTexture size requires two integer values [w,h]"
                                    .to_owned());
                            }
                            let dim = |item: &Value| {
                                u32::try_from(item.number()?.usize()?)
                                    .map_err(|_| "SceneTexture dimension exceeds u32".to_string())
                            };
                            Ok([dim(&list[0])?, dim(&list[1])?])
                        })
                        .transpose()?;
                let max_size = match args.get("max_size") {
                    Some(v) => u32::try_from(v.number()?.usize()?)
                        .map_err(|_| "SceneTexture max_size exceeds u32".to_string())?,
                    None => DEFAULT_MAX_SIZE,
                };
                let scale = a.f64_or("scale", 1.0)? as f32;
                let background = match args.get("background") {
                    Some(v) => v.color()?.clone(),
                    None => Color::parse("transparent")?,
                };
                reserve(Cost {
                    work: 1,
                    bytes: std::mem::size_of::<SceneTexture>(),
                    output_bytes: std::mem::size_of::<SceneTexture>(),
                })?;
                Ok(Value::SceneTexture(Arc::new(SceneTexture::new(
                    content, size, max_size, scale, background,
                )?)))
            }
            Self::Sample => Err(
                "SceneTexture.sample is evaluated on the GPU inside a Mesh3D fragment shader"
                    .into(),
            ),
        }
    }
}
