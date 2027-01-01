//! Adapt the same instance ranges and material atlas used by ray traversal.
use crate::{
    PreparedFrame,
    math::{point3, raster_light},
};
use ika::{
    gpu::canvas::Bitmap,
    scene_3d::{Mesh, Scene, Surface},
};
use panko::{Color, Mat4};

impl PreparedFrame {
    pub fn raster_scene(&self) -> Result<Scene<Surface>, String> {
        if !shrimply_scene_3d::supports_rasterization(self.params.scene.camera.projection) {
            return Err("Rasterization requires a perspective or orthographic camera".into());
        }
        let mut scene = Scene::new(self.projection)?;
        let session = &self.session;
        let source = session.mesh();
        let view = Mat4::from_cols_array(&self.uniforms.camera_world).inverse();
        let model = Mat4::from_cols_array(&self.uniforms.model);
        for (instance, acceleration) in session
            .mesh_instances()
            .iter()
            .zip(&session.acceleration_instances)
        {
            let geometry = session.geometries[acceleration.geometry_index as usize];
            let world = model * Mat4::from_cols_array(&instance.model);
            let normal = world.inverse().transpose();
            let [x, y, z, _] = (view * world).transpose().to_cols_array_2d();
            for part in 0..geometry.geometry_count as usize {
                let first = geometry.vertex_offsets[part] as usize;
                let offset = instance.geometry_offsets[2 * part + 1] as usize;
                let count = geometry.primitive_counts[part] as usize;
                let materials = &session.materials()[offset..offset + count];
                let mut start = 0;
                while start < count {
                    let m = &materials[start];
                    let mapping = &m.base_color_texture;
                    let mode = m.flags[1];
                    let cutoff = m.metallic_roughness_normal_alpha[3];
                    // Per-vertex colors allow different triangle colors in one draw.
                    let mut end = start + 1;
                    while end < count {
                        let next = &materials[end];
                        let t = &next.base_color_texture;
                        if next.flags[1] != mode
                            || (mode == 1 && next.metallic_roughness_normal_alpha[3] != cutoff)
                            || t.atlas != mapping.atlas
                            || t.settings != mapping.settings
                            || t.rotation_filter[1] != mapping.rotation_filter[1]
                        {
                            break;
                        }
                        end += 1;
                    }
                    let textured = mapping.settings[0] != 0;
                    let texture = if textured {
                        Some(
                            session
                                .raster_atlas
                                .get_or_init(|| {
                                    let a = session.texture_atlas();
                                    let pixels: Vec<_> =
                                        a.pixels.iter().flat_map(|p| p.to_array()).collect();
                                    Bitmap::new([a.width, a.height], pixels)
                                })
                                .clone()?,
                        )
                    } else {
                        None
                    };
                    let n = (end - start) * 3;
                    let mut vertices = Vec::with_capacity(n);
                    let mut normals = Vec::with_capacity(n);
                    let mut colors = Vec::with_capacity(n);
                    let mut uvs = if textured {
                        Vec::with_capacity(n)
                    } else {
                        Vec::new()
                    };
                    for (j, material) in materials[start..end].iter().enumerate() {
                        let map = &material.base_color_texture;
                        let uv = textured.then(|| {
                            ika_3d_core::math::mapped_uv(
                                map.settings[1],
                                map.transform,
                                map.rotation_filter[0],
                            )
                        });
                        let base = first + 3 * (start + j);
                        for i in base..base + 3 {
                            let position = point3(source.positions[i]);
                            let direction = (normal * point3(source.normals[i]).extend(0.))
                                .truncate()
                                .normalize_or_zero();
                            let light = raster_light(
                                &self.uniforms,
                                world.transform_point3(position),
                                direction,
                            );
                            let color = Color::from(material.base_color) * source.colors[i] * light;
                            colors.push(color.to_rgba_u32());
                            vertices.push(position.to_array());
                            normals.push(direction.to_array());
                            if let Some(uv) = &uv {
                                uvs.push(uv([source.tex_coords_0[i], source.tex_coords_1[i]]
                                    .map(|[u, v, _, _]| [u, v])));
                            }
                        }
                    }
                    scene.push(Mesh {
                        vertices,
                        normals,
                        indices: (0..u32::try_from(n).map_err(|_| "Too many raster vertices")?)
                            .collect(),
                        camera: [x, y, z],
                        instances: Vec::new(),
                        tints: Vec::new(),
                        material: Surface {
                            colors,
                            uvs,
                            atlas: mapping.atlas,
                            wrap: [mapping.settings[2], mapping.settings[3]],
                            texture,
                            nearest: mapping.rotation_filter[1] != 0.,
                            lit: false,
                            alpha_cutoff: match mode {
                                0 => Some(0.),
                                1 => Some(cutoff),
                                _ => None,
                            },
                            ..Surface::default()
                        },
                    })?;
                    start = end;
                }
            }
        }
        Ok(scene)
    }
}
