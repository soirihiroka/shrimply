use super::{Mesh, Projection, Scene};
use crate::gpu::{
    scene::{self, DrawCommand, Geometry, Region},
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
                    draw.textures.push(texture.into());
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
        let textures = Self::model_textures(asset)?;
        self.push_scene_asset_with_textures(
            (asset, Some(&textures)),
            pose,
            view,
            (model_to_world, &[]),
            depth_scale,
            use_dual_quat,
        )
    }

    pub fn model_textures(
        asset: &ika_3d_core::SceneAsset,
    ) -> Result<Vec<crate::gpu::canvas::Bitmap>, String> {
        asset
            .textures
            .iter()
            .map(|tex| crate::gpu::canvas::Bitmap::new([tex.width, tex.height], tex.rgba8.clone()))
            .collect()
    }

    /// Pass None for an explicit replacement texture using the raw primary UV stream.
    pub fn push_scene_asset_with_textures(
        &mut self,
        (asset, bitmaps): (
            &ika_3d_core::SceneAsset,
            Option<&[crate::gpu::canvas::Bitmap]>,
        ),
        pose: Option<&ika_3d_core::Pose>,
        view: &super::View,
        (model_to_world, instances): (panko::Mat4, &[panko::DMat4]),
        depth_scale: f64,
        use_dual_quat: bool,
    ) -> Result<(), String> {
        use ika_3d_core::asset::AlphaMode;
        use ika_3d_core::pose::evaluate_scene_primitives;
        use panko::{Color, Vec3};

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
            let mapping = mat.and_then(|m| m.base_color_texture);
            let (uvs, texture, wrap, nearest) = if let (Some(textures), Some(tr)) =
                (bitmaps, mapping)
            {
                let map =
                    ika_3d_core::math::mapped_uv(tr.uv_set.into(), tr.transform(), tr.rotation);
                let uvs = (0..positions.len())
                    .map(|i| {
                        map([&prim.uv0, &prim.uv1]
                            .map(|coords| coords.get(i).copied().unwrap_or_default().to_array()))
                    })
                    .collect();
                let bitmap = textures
                    .get(tr.texture)
                    .ok_or("invalid model texture index")?;
                (uvs, Some(bitmap.clone()), tr.wrap(), tr.nearest)
            } else {
                let uvs = if prim.uv0.len() == positions.len() {
                    prim.uv0.iter().map(|uv| uv.to_array()).collect()
                } else {
                    vec![[0.0, 0.0]; positions.len()]
                };
                (uvs, None, [0, 0], false)
            };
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
                tints: Vec::new(),
                instances: instances
                    .iter()
                    .map(|&m| view.camera_matrix(m * eval.node_world.as_dmat4(), depth_scale))
                    .collect(),
                material: Surface {
                    colors,
                    uvs,
                    atlas: [0.0, 0.0, 1.0, 1.0],
                    wrap,
                    alpha_cutoff,
                    nearest,
                    lit,
                    texture,
                    ..Surface::default()
                },
            })?;
        }
        Ok(())
    }
}
