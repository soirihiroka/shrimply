//! Native GPU path-tracing entry point for `ika::scene_3d::Scene<Surface>`.
//! Packs all referenced mesh textures (including live 2D `SceneTexture` SVGs, raster
//! `Texture`s, and `Model3D` textures) into a GPU texture atlas for per-pixel UV sampling.

use super::{Scene, Surface};
use crate::gpu::scene::{self, DrawCommand};
use crate::gpu::{
    canvas::Bitmap,
    raytrace::{Plan, RaytraceParams, RtTriangle},
};
use panko::{Color, Mat4, Vec3};

impl Scene<Surface> {
    /// Explicit CPU readback for clients requesting a bitmap.
    pub fn render_raytraced(&self, size: [u32; 2], samples: u32) -> Result<Bitmap, String> {
        struct Draw<'a> {
            plan: std::sync::Arc<Plan>,
            textures: Vec<&'a Bitmap>,
            geometry: scene::Geometry,
        }
        impl DrawCommand for Draw<'_> {
            fn draw_command(&self) -> scene::Command<'_, Self> {
                scene::Command::Raytrace {
                    geometry: &self.geometry,
                    plan: &self.plan,
                    textures: self.textures.iter().copied().map(Into::into).collect(),
                }
            }
        }
        let (plan, textures) = self.raytrace_plan(
            size,
            samples,
            self.meshes
                .iter()
                .map(|mesh| mesh.material.texture.as_ref()),
            |bitmap| bitmap.revision(),
        )?;
        let bounds = crate::draw::rect_size(size.map(|n| n as f32));
        let draw = Draw {
            plan: std::sync::Arc::new(plan),
            textures,
            geometry: scene::Geometry {
                mesh: crate::gpu::canvas::box_mesh(bounds, None),
                outline: None,
                depth: None,
                normal: None,
                transform: panko::Affine2::IDENTITY,
                clips: Default::default(),
                brush: scene::Brush::solid(Color::WHITE),
                opacity: 1.,
                bounds,
            },
        };
        let readback =
            scene::copy_headless_frame(size, &[draw], crate::gpu::wgpu::Color::TRANSPARENT)?;
        Bitmap::new(size, readback.into_straight_pixels()?)
    }

    /// Assign one atlas slot per distinct texture while packing the triangles.
    pub fn raytrace_plan<T, K: Eq + std::hash::Hash>(
        &self,
        size: [u32; 2],
        samples: u32,
        textures: impl ExactSizeIterator<Item = Option<T>>,
        key: impl Fn(&T) -> K,
    ) -> Result<(Plan, Vec<T>), String> {
        if textures.len() != self.meshes.len() {
            return Err("ray-tracing texture slots must match mesh count".into());
        }
        let mut triangles =
            Vec::with_capacity(self.meshes.iter().map(|m| m.indices.len() / 3).sum());
        let mut slots = std::collections::HashMap::new();
        let mut atlas = Vec::new();
        for (mesh, texture) in self.meshes.iter().zip(textures) {
            let slot = texture.map(|texture| {
                *slots.entry(key(&texture)).or_insert_with(|| {
                    atlas.push(texture);
                    atlas.len() - 1
                })
            });
            let m = &mesh.material;
            let cam = Mat4::from_affine_rows(mesh.camera);
            let norm_mat = cam.normal_matrix();
            let xform_pos = |p: [f32; 3]| cam.transform_point3(Vec3::from_array(p));
            let xform_norm = |n: [f32; 3]| {
                (norm_mat * Vec3::from_array(n))
                    .try_normalize()
                    .unwrap_or(Vec3::Z)
            };

            let has_tex = if slot.is_some() { 1. } else { 0. };
            let cutoff = m.alpha_cutoff.unwrap_or(-1.0);
            let wrap_x = m.wrap[0] as f32;
            let wrap_y = m.wrap[1] as f32;

            for &tri in mesh.indices.as_chunks::<3>().0 {
                let indices = tri.map(|i| i as usize);
                let [v0, v1, v2] = indices.map(|i| xform_pos(mesh.vertices[i]));
                let face_n = (v1 - v0).cross(v2 - v0).try_normalize().unwrap_or(Vec3::Z);
                let [n0, n1, n2] = indices.map(|i| {
                    if mesh.normals[i] == [0.0; 3] {
                        face_n
                    } else {
                        xform_norm(mesh.normals[i])
                    }
                });
                let color_at = |idx: usize| {
                    m.colors
                        .get(idx)
                        .copied()
                        .map_or([0.85, 0.85, 0.85, 1.0], |c| {
                            Color::from_rgba_u32(c).to_array()
                        })
                };
                let uv_at = |idx: usize| m.uvs.get(idx).copied().unwrap_or([0.0, 0.0]);
                let [uv0, uv1, uv2] = indices.map(uv_at);
                let [c0, c1, c2] = indices.map(color_at);
                triangles.push(RtTriangle::new(
                    [v0.x, v0.y, v0.z, 0.42],
                    [v1.x, v1.y, v1.z, 0.05],
                    [v2.x, v2.y, v2.z, cutoff],
                    [n0.x, n0.y, n0.z, has_tex],
                    [n1.x, n1.y, n1.z, wrap_x],
                    [n2.x, n2.y, n2.z, wrap_y],
                    c0,
                    c1,
                    c2,
                    [uv0[0], uv0[1], uv1[0], uv1[1]],
                    [
                        uv2[0],
                        uv2[1],
                        slot.unwrap_or_default() as f32,
                        (u32::from(m.nearest) | (u32::from(!m.lit) << 1)) as f32,
                    ],
                    m.atlas,
                ));
            }
        }

        let params = RaytraceParams::new(
            size[0],
            size[1],
            samples.max(1),
            triangles.len() as u32,
            self.projection.zoom,
            self.projection.weight[0],
            self.projection.weight[1],
            size[0],
            [-0.45, 0.65, 0.75, 2.4],
            [0.35, 0.48, 0.75, 1.0],
            [0.65, 0.72, 0.82, 1.0],
        );
        Ok((Plan::new(params, triangles), atlas))
    }
}
