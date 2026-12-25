use super::{Mesh, Projection, Scene};
use crate::gpu::{
    scene::{self, DrawCommand, Geometry, MeshPixels, MeshTexture, Region},
    wgpu,
};

pub use scene::MeshSurface as Surface;

enum Draw<'a> {
    Group(Region, Vec<Self>),
    Mesh(&'a Mesh<Surface>, Projection, &'a Geometry),
}

impl DrawCommand for Draw<'_> {
    fn draw_command(&self) -> scene::Command<'_, Self> {
        match self {
            Self::Group(region, commands) => scene::Command::Layer {
                depth: true,
                commands,
                region: *region,
                opacity: 1.,
                effect: scene::LayerEffect::Normal,
            },
            Self::Mesh(mesh, projection, geometry) => {
                let m = &mesh.material;
                let mut draw = mesh.draw(*projection, m.alpha_cutoff.is_some());
                if let Some(texture) = &m.texture {
                    draw.textures.push(MeshTexture {
                        revision: texture.revision(),
                        size: texture.size(),
                        pixels: MeshPixels::Srgb8(texture.pixels()),
                    });
                }
                draw.surface = Some(m);
                scene::Command::Mesh {
                    geometry,
                    mesh: draw,
                }
            }
        }
    }
}

impl Scene<Surface> {
    pub fn render(
        &self,
        renderer: &mut scene::GpuRenderer,
        size: [u32; 2],
        target: &wgpu::TextureView,
    ) -> Result<(), String> {
        let [width, height] = size.map(|v| v as f32);
        let geometry = Geometry {
            mesh: Default::default(),
            outline: None,
            depth: None,
            normal: None,
            transform: panko::Affine2::from_translation(panko::Vec2::new(width, height) * 0.5),
            clips: Default::default(),
            brush: scene::Brush::solid(panko::Color::WHITE),
            opacity: 1.,
            bounds: crate::draw::rect([0., 0., width, height]),
        };
        let commands = self
            .meshes
            .iter()
            .map(|mesh| Draw::Mesh(mesh, self.projection, &geometry))
            .collect();
        renderer.render(
            size,
            &[Draw::Group(Region::full(size), commands)],
            target,
            wgpu::Color::TRANSPARENT,
        )?;
        Ok(())
    }
}

#[cfg(feature = "scene-3d-core")]
impl Scene<Surface> {
    /// Push a canonical Z-up `ika_3d_core::SceneAsset` (optionally deformed by a KineFX or
    /// Rapier3D active-ragdoll `Pose`) into this unified `ika::scene_3d::Scene` (consumed by
    /// both GPU rasterization and GPU ray tracing) with per-primitive textures, skinning,
    /// morph targets, and object-space normals.
    pub fn push_scene_asset(
        &mut self,
        asset: &ika_3d_core::SceneAsset,
        pose: Option<&ika_3d_core::Pose>,
        view: &super::View,
        model_to_world: panko::Mat4,
        depth_scale: f64,
        use_dual_quat: bool,
    ) -> Result<(), String> {
        use crate::gpu::canvas::Bitmap;
        use ika_3d_core::asset::{AlphaMode, WrapMode};
        use ika_3d_core::pose::evaluate_scene_primitives;
        use panko::{Color, Vec3};

        let mut bitmaps: Vec<Option<Bitmap>> = vec![None; asset.textures.len()];
        for (i, tex) in asset.textures.iter().enumerate() {
            if tex.width > 0
                && tex.height > 0
                && !tex.rgba8.is_empty()
                && let Ok(bm) = Bitmap::new([tex.width, tex.height], tex.rgba8.to_vec())
            {
                bitmaps[i] = Some(bm);
            }
        }

        for eval in evaluate_scene_primitives(asset, pose, use_dual_quat) {
            let world = model_to_world * eval.node_world;
            let camera = view.camera_matrix(world.as_dmat4(), depth_scale);

            let prim = eval.primitive;
            let positions: Vec<[f32; 3]> = eval.positions().iter().map(|p| p.to_array()).collect();
            // Keep normals in object space: both `mesh_geometry.slang` and `raytrace.rs`
            // transform object-space normals into camera space using the cofactor of `mesh.camera`.
            let normals: Vec<[f32; 3]> = eval
                .normals()
                .iter()
                .map(|&n| n.try_normalize().unwrap_or(Vec3::Z).to_array())
                .collect();
            let mat = prim.material.and_then(|mi| asset.materials.get(mi));
            let base_color = mat.map_or(Color::WHITE, |m| m.base_color);
            let colors: Vec<u32> = (0..positions.len())
                .map(|i| {
                    let vc = prim.colors.get(i).copied().unwrap_or(Color::WHITE);
                    (base_color * vc).to_rgba_u32()
                })
                .collect();
            let uvs: Vec<[f32; 2]> = if prim.uv0.len() == positions.len() {
                prim.uv0.iter().map(|uv| uv.to_array()).collect()
            } else {
                vec![[0.0, 0.0]; positions.len()]
            };
            let (texture, wrap, nearest) = mat
                .and_then(|m| m.base_color_texture)
                .map(|tr| {
                    let map_w = |w: WrapMode| match w {
                        WrapMode::ClampToEdge => 0u32,
                        WrapMode::MirroredRepeat => 1,
                        WrapMode::Repeat => 2,
                    };
                    (
                        bitmaps.get(tr.texture).and_then(|b| b.clone()),
                        [map_w(tr.wrap_u), map_w(tr.wrap_v)],
                        tr.nearest,
                    )
                })
                .unwrap_or((None, [0, 0], false));
            // Match `Scene::render` and `ika-3d`: Opaque => Some(0.0), Mask => Some(cutoff), Blend => None.
            let alpha_cutoff = match mat.map_or(AlphaMode::Opaque, |m| m.alpha_mode) {
                AlphaMode::Opaque => Some(0.0),
                AlphaMode::Mask => Some(mat.map_or(0.5, |m| m.alpha_cutoff)),
                AlphaMode::Blend => None,
            };
            let lit = mat.is_none_or(|m| !m.unlit);

            self.push(Mesh {
                vertices: positions,
                normals,
                indices: prim.indices.to_vec(),
                camera,
                material: Surface {
                    colors,
                    uvs,
                    atlas: [0.0, 0.0, 1.0, 1.0],
                    wrap,
                    alpha_cutoff,
                    nearest,
                    lit,
                    texture,
                },
            })?;
        }
        Ok(())
    }
}
