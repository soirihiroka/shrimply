//! Triangle and material data shared by generated and imported meshes.
use panko::{Color, Vec3};

#[derive(Clone, Debug)]
pub struct ObjMesh {
    pub positions: Vec<[f32; 4]>,
    pub normals: Vec<[f32; 4]>,
    pub tangents: Vec<[f32; 4]>,
    pub tex_coords_0: Vec<[f32; 4]>,
    pub tex_coords_1: Vec<[f32; 4]>,
    pub colors: Vec<Color>,
    pub materials: Vec<MeshMaterial>,
    pub texture_atlas: TextureAtlas,
    pub face_normals: Vec<[f32; 4]>,
    pub triangles: Vec<[u32; 4]>,
    pub source_center: Vec3,
    pub source_radius: f32,
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct MeshMaterial {
    pub base_color_factor: Color,
    pub metallic_roughness_normal_alpha: [f32; 4],
    pub flags: [u32; 4],
    pub base_color_texture: TextureMapping,
    pub metallic_roughness_texture: TextureMapping,
    pub normal_texture: TextureMapping,
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct TextureMapping {
    pub atlas: [f32; 4],
    pub transform: [f32; 4],
    pub settings: [u32; 4],
    pub rotation_filter: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct TextureAtlas {
    pub pixels: Vec<Color<u8>>,
    pub width: u32,
    pub height: u32,
}

impl Default for TextureAtlas {
    fn default() -> Self {
        Self {
            pixels: vec![Color::WHITE],
            width: 1,
            height: 1,
        }
    }
}

impl Default for MeshMaterial {
    fn default() -> Self {
        Self {
            base_color_factor: Color::WHITE,
            metallic_roughness_normal_alpha: [1.0, 1.0, 1.0, 0.0],
            flags: [0; 4],
            base_color_texture: TextureMapping::default(),
            metallic_roughness_texture: TextureMapping::default(),
            normal_texture: TextureMapping::default(),
        }
    }
}
