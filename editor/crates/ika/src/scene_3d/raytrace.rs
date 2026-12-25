//! Native GPU path-tracing entry point for `ika::scene_3d::Scene<Surface>`.
//! Packs all referenced mesh textures (including live 2D `SceneTexture` SVGs, raster
//! `Texture`s, and `Model3D` textures) into a GPU texture atlas for per-pixel UV sampling.

use super::{Scene, Surface};
use crate::gpu::{
    canvas::Bitmap,
    raytrace::{RaytraceParams, RtTriangle, render_triangles},
};
use panko::{Color, Mat4, Vec3};
use std::collections::HashMap;

/// Horizontal strip atlas packing distinct `Bitmap`s (keyed by revision) with 1px safety.
fn pack_texture_atlas(bitmaps: &[&Bitmap]) -> ([u32; 2], Vec<u8>, HashMap<u64, [f32; 4]>) {
    let mut unique: Vec<&Bitmap> = Vec::new();
    let mut seen = HashMap::new();
    for bm in bitmaps {
        if bm.size()[0] > 0
            && bm.size()[1] > 0
            && seen.insert(bm.revision(), unique.len()).is_none()
        {
            unique.push(bm);
        }
    }
    if unique.is_empty() {
        return ([1, 1], vec![255, 255, 255, 255], HashMap::new());
    }
    let total_w: u32 = unique.iter().map(|b| b.size()[0]).sum::<u32>().max(1);
    let max_h: u32 = unique.iter().map(|b| b.size()[1]).max().unwrap_or(1).max(1);
    let mut pixels = vec![0u8; (total_w as usize) * (max_h as usize) * 4];
    let mut rects = HashMap::with_capacity(unique.len());
    let mut x_off = 0u32;
    for bm in unique {
        let [bw, bh] = bm.size();
        let src = bm.pixels();
        for y in 0..bh {
            let src_row = (y as usize) * (bw as usize) * 4;
            let dst_row = ((y as usize) * (total_w as usize) + (x_off as usize)) * 4;
            pixels[dst_row..dst_row + (bw as usize) * 4]
                .copy_from_slice(&src[src_row..src_row + (bw as usize) * 4]);
        }
        rects.insert(
            bm.revision(),
            [
                x_off as f32 / total_w as f32,
                0.0,
                bw as f32 / total_w as f32,
                bh as f32 / max_h as f32,
            ],
        );
        x_off += bw;
    }
    ([total_w, max_h], pixels, rects)
}

impl Scene<Surface> {
    /// Path-trace this 3D scene on the GPU using native `wgpu_ray_query` hardware BLAS/TLAS
    /// acceleration structures when supported, with automatic GPU compute BVH fallback.
    pub fn render_raytraced(&self, size: [u32; 2], samples: u32) -> Result<Bitmap, String> {
        let tex_refs: Vec<&Bitmap> = self
            .meshes
            .iter()
            .filter_map(|m| m.material.texture.as_ref())
            .collect();
        let (atlas_size, atlas_rgba, atlas_rects) = pack_texture_atlas(&tex_refs);

        let mut triangles = Vec::new();
        for mesh in &self.meshes {
            let m = &mesh.material;
            let cam = Mat4::from_affine_rows(mesh.camera);
            let norm_mat = cam.normal_matrix();
            let xform_pos = |p: [f32; 3]| cam.transform_point3(Vec3::from_array(p));
            let xform_norm = |n: [f32; 3]| {
                (norm_mat * Vec3::from_array(n))
                    .try_normalize()
                    .unwrap_or(Vec3::Z)
            };

            let (has_tex, atlas_rect) = match m
                .texture
                .as_ref()
                .and_then(|b| atlas_rects.get(&b.revision()))
            {
                Some(&rect) => {
                    // Combine packed strip rect with any sub-atlas rect on the surface.
                    let sub = m.atlas;
                    (
                        1.0f32,
                        [
                            rect[0] + sub[0] * rect[2],
                            rect[1] + sub[1] * rect[3],
                            sub[2] * rect[2],
                            sub[3] * rect[3],
                        ],
                    )
                }
                None => (0.0f32, [0.0, 0.0, 1.0, 1.0]),
            };
            let cutoff = m.alpha_cutoff.unwrap_or(-1.0);
            let wrap_x = m.wrap[0] as f32;
            let wrap_y = m.wrap[1] as f32;

            for &tri in mesh.indices.as_chunks::<3>().0 {
                let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                let v0 = xform_pos(mesh.vertices[i0]);
                let v1 = xform_pos(mesh.vertices[i1]);
                let v2 = xform_pos(mesh.vertices[i2]);
                let face_n = (v1 - v0).cross(v2 - v0).try_normalize().unwrap_or(Vec3::Z);
                let n0 = if mesh.normals[i0] == [0.0; 3] {
                    face_n
                } else {
                    xform_norm(mesh.normals[i0])
                };
                let n1 = if mesh.normals[i1] == [0.0; 3] {
                    face_n
                } else {
                    xform_norm(mesh.normals[i1])
                };
                let n2 = if mesh.normals[i2] == [0.0; 3] {
                    face_n
                } else {
                    xform_norm(mesh.normals[i2])
                };
                let color_at = |idx: usize| {
                    m.colors
                        .get(idx)
                        .copied()
                        .map_or([0.85, 0.85, 0.85, 1.0], |c| {
                            Color::from_rgba_u32(c).to_array()
                        })
                };
                let uv_at = |idx: usize| m.uvs.get(idx).copied().unwrap_or([0.0, 0.0]);
                let (uv0, uv1, uv2) = (uv_at(i0), uv_at(i1), uv_at(i2));
                triangles.push(RtTriangle::new(
                    [v0.x, v0.y, v0.z, 0.42],
                    [v1.x, v1.y, v1.z, 0.05],
                    [v2.x, v2.y, v2.z, cutoff],
                    [n0.x, n0.y, n0.z, has_tex],
                    [n1.x, n1.y, n1.z, wrap_x],
                    [n2.x, n2.y, n2.z, wrap_y],
                    color_at(i0),
                    color_at(i1),
                    color_at(i2),
                    [uv0[0], uv0[1], uv1[0], uv1[1]],
                    [uv2[0], uv2[1], 0.0, 0.0],
                    atlas_rect,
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
            0.0,
            [-0.45, 0.65, 0.75, 2.4],
            [0.35, 0.48, 0.75, 1.0],
            [0.65, 0.72, 0.82, 1.0],
        );
        render_triangles(size, params, triangles, atlas_size, &atlas_rgba)
    }
}
