//! Native GPU path-tracing entry point for `ika::scene_3d::Scene<Surface>`.
//! Packs all referenced mesh textures (including live 2D `SceneTexture` SVGs, raster
//! `Texture`s, and `Model3D` textures) into a GPU texture atlas for per-pixel UV sampling.

use super::{Scene, Surface};
use crate::gpu::scene::{self, DrawCommand};
use crate::gpu::{
    canvas::Bitmap,
    raytrace::{Batch, Plan, RaytraceParams, RtTriangle},
};
use panko::{Color, Vec3};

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
        let count = self
            .meshes
            .iter()
            .try_fold(0usize, |n, m| n.checked_add(m.indices.len() / 3))
            .ok_or("too many ray-tracing triangles")?;
        if count > (128 << 20) / size_of::<RtTriangle>() {
            return Err("ray-tracing geometry exceeds the WebGPU storage buffer budget".into());
        }
        let mut triangles = Vec::with_capacity(count);
        let mut batches = Vec::new();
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
            if mesh.indices.is_empty() {
                continue;
            }
            batches.push(Batch {
                tints: mesh.tints.clone(),
                triangles: triangles.len()..triangles.len() + mesh.indices.len() / 3,
                transforms: std::iter::once(mesh.camera)
                    .chain(mesh.instances.iter().copied())
                    .collect(),
            });
            let has_tex = if slot.is_some() { 1. } else { 0. };
            let cutoff = m.alpha_cutoff.unwrap_or(-1.0);
            let wrap_x = m.wrap[0] as f32;
            let wrap_y = m.wrap[1] as f32;
            // Object-space materials reuse the triangle's UV slots for relief and grain.
            let object_space =
                m.ray_triplanar.is_some() || (slot.is_none() && m.ray_grain.is_some());
            let grain = m
                .ray_grain
                .map_or([0.; 2], |[scale, depth]| [1. / scale, depth / scale]);
            let flags = u32::from(m.nearest)
                | (u32::from(!m.lit) << 1)
                | (u32::from(object_space) << 2)
                | (((m.ray_transmission.clamp(0., 1.) * 255.).round() as u32) << 3);

            for &tri in mesh.indices.as_chunks::<3>().0 {
                let indices = tri.map(|i| i as usize);
                let [v0, v1, v2] = indices.map(|i| Vec3::from_array(mesh.vertices[i]));
                let face_n = (v1 - v0).cross(v2 - v0).try_normalize().unwrap_or(Vec3::Z);
                let [n0, n1, n2] = indices.map(|i| {
                    if mesh.normals[i] == [0.0; 3] {
                        face_n
                    } else {
                        Vec3::from_array(mesh.normals[i])
                            .try_normalize()
                            .unwrap_or(face_n)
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
                let [uv0, uv1, uv2] = if object_space {
                    [[0.; 2], [0.; 2], grain]
                } else {
                    indices.map(uv_at)
                };
                let [c0, c1, c2] = indices.map(color_at);
                triangles.push(RtTriangle::new(
                    [v0.x, v0.y, v0.z, 0.42],
                    [
                        v1.x,
                        v1.y,
                        v1.z,
                        if m.ray_subsurface > 0. {
                            -m.ray_subsurface
                        } else {
                            m.ray_ior
                        },
                    ],
                    [v2.x, v2.y, v2.z, cutoff],
                    [n0.x, n0.y, n0.z, has_tex],
                    [n1.x, n1.y, n1.z, wrap_x],
                    [n2.x, n2.y, n2.z, wrap_y],
                    c0,
                    c1,
                    c2,
                    match m.ray_triplanar {
                        Some([size, height]) => {
                            [1. / size, height / size, u8::from(m.ray_pbr) as f32, 0.]
                        }
                        None => [uv0[0], uv0[1], uv1[0], uv1[1]],
                    },
                    [
                        uv2[0],
                        uv2[1],
                        slot.unwrap_or_default() as f32,
                        flags as f32,
                    ],
                    m.atlas,
                ));
            }
        }
        let params = RaytraceParams {
            width: size[0],
            height: size[1],
            samples: samples.max(1),
            tri_count: triangles.len() as u32,
            zoom: self.projection.zoom,
            weight_z: self.projection.weight[0],
            weight_w: self.projection.weight[1],
            row_stride: size[0],
            light_dir: [-0.45, 0.65, 0.75, 2.4],
            sky_top: [0.35, 0.48, 0.75, 1.0],
            sky_horizon: [0.65, 0.72, 0.82, 1.0],
            sun: [1., 1., 1., 0.],
            sampling: [0.00465, 1., 0., 2.],
            ..Default::default()
        };
        Ok((Plan::from_batches(params, triangles, batches)?, atlas))
    }
}
