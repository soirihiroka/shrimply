//! Inochi2D puppet data shared by the Ebi timeline and offline capture.
mod math;
mod render;

use ika::gpu::canvas::Bitmap;
use panko::Vec2;
use serde::Deserialize;
use std::{collections::HashMap, io::Cursor, sync::Arc};

pub use math::{Pose, Simulation};
pub const PHYSICS_HZ: u64 = 120;

#[derive(Deserialize)]
struct Document {
    nodes: Node,
    param: Box<[Parameter]>,
    physics: Physics,
}
#[derive(Deserialize)]
struct Physics {
    #[serde(rename = "pixelsPerMeter")]
    pixels_per_meter: f32,
    gravity: f32,
}

#[derive(Deserialize)]
pub struct Parameter {
    uuid: u32,
    pub name: Box<str>,
    pub defaults: Vec2,
    pub min: Vec2,
    pub max: Vec2,
    axis_points: [Box<[f32]>; 2],
    bindings: Box<[Binding]>,
}

#[derive(Deserialize)]
struct Binding {
    node: usize,
    param_name: Box<str>,
    values: Vec<Vec<Sample>>,
    #[serde(default)]
    interpolate_mode: Box<str>,
}
#[derive(Deserialize)]
#[serde(try_from = "serde_json::Value")]
enum Sample {
    Value(f32),
    Deform(Box<[Vec2]>),
}

// Ebi enables serde_json arbitrary precision. Untagged deserialization
// would buffer decimals as maps before the numeric variant can read them.
impl TryFrom<serde_json::Value> for Sample {
    type Error = serde_json::Error;
    fn try_from(value: serde_json::Value) -> Result<Self, Self::Error> {
        if value.is_array() {
            serde_json::from_value(value).map(Self::Deform)
        } else {
            serde_json::from_value(value).map(Self::Value)
        }
    }
}

#[derive(Deserialize, Clone, Copy)]
struct Transform {
    trans: [f32; 3],
    rot: [f32; 3],
    scale: Vec2,
}

#[derive(Deserialize)]
struct Mask {
    source: usize,
    mode: Box<str>,
}

#[derive(Deserialize)]
struct Mesh {
    verts: Box<[f32]>,
    uvs: Box<[f32]>,
    indices: Vec<u32>,
    #[serde(default)]
    origin: Vec2,
    #[serde(skip)]
    uv: Arc<[[f32; 2]]>,
}

#[derive(Deserialize)]
struct Node {
    uuid: u32,
    name: Box<str>,
    #[serde(rename = "type")]
    kind: Box<str>,
    enabled: bool,
    transform: Transform,
    zsort: f32,
    #[serde(default, rename = "lockToRoot")]
    root: bool,
    #[serde(default)]
    children: Vec<Node>,
    #[serde(skip)]
    parent: Option<usize>,
    #[serde(skip)]
    composite: Option<usize>,
    mesh: Option<Mesh>,
    #[serde(default)]
    textures: Vec<usize>,
    #[serde(default)]
    blend_mode: Box<str>,
    #[serde(default)]
    masks: Vec<Mask>,
    mask_threshold: Option<f32>,
    opacity: Option<f32>,
    tint: Option<[f32; 3]>,
    #[serde(rename = "screenTint")]
    screen: Option<[f32; 3]>,
    #[serde(flatten, deserialize_with = "driver")]
    driver: Option<Driver>,
}

fn driver<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Driver>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    if value.get("model_type").is_none() {
        return Ok(None);
    }
    serde_json::from_value(value)
        .map(Some)
        .map_err(serde::de::Error::custom)
}

#[derive(Deserialize)]
struct Driver {
    param: u32,
    model_type: Box<str>,
    map_mode: Box<str>,
    gravity: f32,
    length: f32,
    frequency: f32,
    angle_damping: f32,
    length_damping: f32,
    output_scale: Vec2,
    #[serde(default)]
    local_only: bool,
}

pub struct Puppet {
    nodes: Vec<Node>,
    textures: Vec<Bitmap>,
    pub parameters: Box<[Parameter]>,
    drivers: Vec<(usize, usize)>,
    gravity: f32,
    pub center: Vec2,
    pub size: Vec2,
    pub bytes: usize,
}

fn take<'a>(bytes: &mut &'a [u8], len: usize) -> Result<&'a [u8], String> {
    bytes
        .split_off(..len)
        .ok_or_else(|| "Truncated Inochi2D puppet".into())
}

fn length(bytes: &mut &[u8]) -> Result<usize, String> {
    Ok(u32::from_be_bytes(take(bytes, 4)?.try_into().unwrap()) as usize)
}

impl Puppet {
    pub fn load(mut bytes: &[u8]) -> Result<Self, String> {
        let encoded = bytes.len();
        if take(&mut bytes, 8)? != b"TRNSRTS\0" {
            return Err("Expected an Inochi2D .inp or .inx file".into());
        }
        let len = length(&mut bytes)?;
        let doc: Document = serde_json::from_slice(take(&mut bytes, len)?)
            .map_err(|e| format!("Inochi2D model: {e}"))?;
        if take(&mut bytes, 8)? != b"TEX_SECT" {
            return Err("Missing Inochi2D textures".into());
        }
        let mut textures = Vec::new();
        let mut remaining = 512usize << 20;
        for _ in 0..length(&mut bytes)? {
            let len = length(&mut bytes)?;
            let format = match take(&mut bytes, 1)?[0] {
                0 => image::ImageFormat::Png,
                1 => image::ImageFormat::Tga,
                other => return Err(format!("Unsupported Inochi2D texture format {other}")),
            };
            let mut reader =
                image::ImageReader::with_format(Cursor::new(take(&mut bytes, len)?), format);
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(remaining as u64);
            reader.limits(limits);
            let rgba = reader
                .decode()
                .map_err(|e| format!("Inochi2D texture: {e}"))?
                .into_rgba8();
            remaining = remaining
                .checked_sub(rgba.len())
                .ok_or("Inochi2D textures exceed 512 MiB")?;
            textures.push(Bitmap::new([rgba.width(), rgba.height()], rgba.into_raw())?);
        }
        let mut puppet = Self {
            nodes: Vec::new(),
            textures,
            parameters: doc.param,
            drivers: Vec::new(),
            gravity: doc.physics.pixels_per_meter * doc.physics.gravity,
            center: Vec2::ZERO,
            size: Vec2::ZERO,
            bytes: encoded + (512usize << 20) - remaining,
        };
        puppet.add(doc.nodes, None, None)?;
        let ids: HashMap<_, _> = puppet
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.uuid as usize, i))
            .collect();
        if ids.len() != puppet.nodes.len() {
            return Err("Duplicate Inochi2D node".into());
        }
        for node in &mut puppet.nodes {
            render::blend_effect(&node.blend_mode)?;
            for mask in &mut node.masks {
                if !matches!(mask.mode.as_ref(), "Mask" | "DodgeMask") {
                    return Err(format!("Unsupported mask mode {}", mask.mode));
                }
                mask.source = *ids
                    .get(&mask.source)
                    .ok_or("Unknown Inochi2D mask source")?;
            }
        }
        if puppet
            .nodes
            .iter()
            .flat_map(|n| &n.masks)
            .any(|mask| puppet.nodes[mask.source].kind.as_ref() != "Part")
        {
            return Err("Expected an Inochi2D part as mask source".into());
        }
        for param in &mut puppet.parameters {
            for axis in &param.axis_points {
                if axis.is_empty() || axis.windows(2).any(|x| x[0] >= x[1]) {
                    return Err(format!("Invalid axes for {}", param.name));
                }
            }
            for binding in &mut param.bindings {
                binding.node = *ids
                    .get(&binding.node)
                    .ok_or("Unknown Inochi2D binding target")?;
                let node = &puppet.nodes[binding.node];
                if !matches!(
                    binding.interpolate_mode.as_ref(),
                    "" | "Nearest" | "Linear" | "Cubic"
                ) || !matches!(
                    binding.param_name.as_ref(),
                    "transform.t.x"
                        | "transform.t.y"
                        | "transform.r.x"
                        | "transform.r.y"
                        | "transform.r.z"
                        | "transform.s.x"
                        | "transform.s.y"
                        | "zSort"
                        | "opacity"
                        | "deform"
                ) {
                    return Err(format!(
                        "Unsupported {} binding {} on {}",
                        binding.interpolate_mode, binding.param_name, node.name
                    ));
                }
                let valid = |sample: &Sample| match sample {
                    Sample::Value(_) => binding.param_name.as_ref() != "deform",
                    Sample::Deform(v) => {
                        binding.param_name.as_ref() == "deform"
                            && node
                                .mesh
                                .as_ref()
                                .is_some_and(|m| v.len() * 2 == m.verts.len())
                    }
                };
                if binding.values.len() != param.axis_points[0].len()
                    || binding.values.iter().any(|row| {
                        row.len() != param.axis_points[1].len() || !row.iter().all(valid)
                    })
                {
                    return Err(format!(
                        "Invalid parameter grid for {} on {}",
                        param.name, node.name
                    ));
                }
            }
        }
        let parts = puppet.parts(&puppet.defaults());
        let mut min = Vec2::splat(f32::INFINITY);
        let mut max = -min;
        for (_, mesh) in parts.iter().filter_map(|part| part.mesh.as_ref()) {
            for &point in &mesh.vertices {
                min = min.min(point.into());
                max = max.max(point.into());
            }
        }
        puppet.size = max - min;
        puppet.center = (max + min) * 0.5;
        if !puppet.size.is_finite() || puppet.size.min_element() <= 0. {
            return Err("Inochi2D puppet has no visible geometry".into());
        }
        Ok(puppet)
    }

    fn add(
        &mut self,
        mut node: Node,
        parent: Option<usize>,
        composite: Option<usize>,
    ) -> Result<(), String> {
        let i = self.nodes.len();
        node.parent = if node.root && parent.is_some() {
            Some(0)
        } else {
            parent
        };
        node.composite = composite;
        let group = match node.kind.as_ref() {
            "Composite" => Some(i),
            "SimplePhysics" => {
                let d = node
                    .driver
                    .as_ref()
                    .ok_or_else(|| format!("Invalid physics node {}", node.name))?;
                if d.length <= 0.
                    || !matches!(
                        d.model_type.as_ref(),
                        "Pendulum" | "RigidPendulum" | "SpringPendulum"
                    )
                    || !matches!(
                        d.map_mode.as_ref(),
                        "XY" | "YX" | "AngleLength" | "LengthAngle"
                    )
                {
                    return Err(format!("Unsupported physics on {}", node.name));
                }
                let index = self
                    .parameters
                    .iter()
                    .position(|p| p.uuid == d.param)
                    .ok_or("Unknown Inochi2D physics parameter")?;
                self.drivers.push((i, index));
                composite
            }
            "Part" | "MeshGroup" => {
                let mesh = node.mesh.as_mut().ok_or("Missing Inochi2D mesh")?;
                if !mesh.indices.len().is_multiple_of(3)
                    || !mesh.verts.len().is_multiple_of(2)
                    || mesh
                        .indices
                        .iter()
                        .any(|&i| i as usize >= mesh.verts.len() / 2)
                {
                    return Err("Invalid Inochi2D mesh".into());
                }
                if node.kind.as_ref() == "Part" {
                    if mesh.uvs.len() != mesh.verts.len()
                        || node
                            .textures
                            .first()
                            .is_none_or(|&t| t >= self.textures.len())
                    {
                        return Err(format!("Missing texture or UVs on {}", node.name));
                    }
                    mesh.uv = mesh.uvs.as_chunks::<2>().0.into();
                    mesh.uvs = Box::default();
                }
                composite
            }
            "Node" => composite,
            other => return Err(format!("Unsupported Inochi2D node {other}")),
        };
        let children = std::mem::take(&mut node.children);
        self.nodes.push(node);
        for child in children {
            self.add(child, Some(i), group)?;
        }
        Ok(())
    }
    pub fn defaults(&self) -> Pose {
        self.parameters.iter().map(|p| p.defaults).collect()
    }

    pub fn drivers(&self) -> impl Iterator<Item = &str> {
        self.drivers
            .iter()
            .map(|&(i, _)| self.nodes[i].name.as_ref())
    }
}
