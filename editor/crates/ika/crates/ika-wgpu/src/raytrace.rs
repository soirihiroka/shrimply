//! Unified GPU path tracer for `ika::scene_3d::Scene`:
//! uses native `wgpu::Features::EXPERIMENTAL_RAY_QUERY` (hardware BLAS/TLAS on Vulkan,
//! DX12, and Metal 3) whenever supported, with an automatic GPU compute BVH fallback.

#[cfg(not(target_arch = "wasm32"))]
use crate::shaders::scene_raytrace as shader;
#[cfg(not(target_arch = "wasm32"))]
use ika_compositing::wgpu_util::{self, Stage};
#[cfg(not(target_arch = "wasm32"))]
use panko::Vec3;

#[cfg(not(target_arch = "wasm32"))]
pub use crate::shaders::scene_raytrace::{RaytraceParams, RtBvhNode, RtTriangle};

#[cfg(not(target_arch = "wasm32"))]
pub struct Plan {
    pub(crate) params: RaytraceParams,
    triangles: Vec<RtTriangle>,
    revision: u64,
}

#[cfg(not(target_arch = "wasm32"))]
impl Plan {
    pub fn new(params: RaytraceParams, triangles: Vec<RtTriangle>) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            params,
            triangles,
            revision: NEXT.fetch_add(1, Ordering::Relaxed),
        }
    }

    pub(crate) fn output_revision<C>(&self, textures: &[crate::scene::MeshTexture<'_, C>]) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        if textures.is_empty() {
            return self.revision;
        }
        // Live scene textures can change without rebuilding the geometry plan.
        let mut hash = DefaultHasher::new();
        self.revision.hash(&mut hash);
        for texture in textures {
            texture.revision.hash(&mut hash);
            texture.size.hash(&mut hash);
            std::mem::discriminant(&texture.pixels).hash(&mut hash);
        }
        hash.finish()
    }

    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(self.triangles.as_slice())
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct RaytracePipelines {
    sw: std::cell::OnceCell<Stage<wgpu::ComputePipeline>>,
    hw: std::cell::OnceCell<Stage<wgpu::ComputePipeline>>,
    sampler: wgpu::Sampler,
}

#[cfg(not(target_arch = "wasm32"))]
impl RaytracePipelines {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let sampler = wgpu_util::sampler(
            device,
            "Ika RT atlas sampler",
            true,
            true,
            [wgpu::AddressMode::ClampToEdge; 2],
        );
        Self {
            sw: Default::default(),
            hw: Default::default(),
            sampler,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn build_linear_bvh(tris: &mut [RtTriangle]) -> Vec<RtBvhNode> {
    if tris.is_empty() {
        return vec![RtBvhNode::new([0.0; 4], [0.0; 4], [0, 0, 0, 0])];
    }
    let mut nodes = Vec::with_capacity(tris.len().min(65536));
    fn recurse(tris: &mut [RtTriangle], offset: u32, nodes: &mut Vec<RtBvhNode>) {
        let node_idx = nodes.len();
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        let mut cmin = Vec3::splat(f32::INFINITY);
        let mut cmax = Vec3::splat(f32::NEG_INFINITY);
        for t in tris.iter() {
            let v0 = Vec3::new(t.v0[0], t.v0[1], t.v0[2]);
            let v1 = Vec3::new(t.v1[0], t.v1[1], t.v1[2]);
            let v2 = Vec3::new(t.v2[0], t.v2[1], t.v2[2]);
            bmin = bmin.min(v0).min(v1).min(v2);
            bmax = bmax.max(v0).max(v1).max(v2);
            let c = (v0 + v1 + v2) * (1.0 / 3.0);
            cmin = cmin.min(c);
            cmax = cmax.max(c);
        }
        nodes.push(RtBvhNode::new(
            [bmin.x, bmin.y, bmin.z, 0.0],
            [bmax.x, bmax.y, bmax.z, 0.0],
            [offset, 0, 0, 0],
        ));
        if tris.len() <= 4 {
            nodes[node_idx].range = [offset, tris.len() as u32, (node_idx + 1) as u32, 0];
            return;
        }
        let extent = cmax - cmin;
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };
        let mid = tris.len() / 2;
        tris.select_nth_unstable_by(mid, |a, b| {
            let ca = a.v0[axis] + a.v1[axis] + a.v2[axis];
            let cb = b.v0[axis] + b.v1[axis] + b.v2[axis];
            ca.total_cmp(&cb)
        });
        let (left, right) = tris.split_at_mut(mid);
        recurse(left, offset, nodes);
        recurse(right, offset + mid as u32, nodes);
        let next_idx = nodes.len() as u32;
        nodes[node_idx].range[2] = next_idx;
    }
    recurse(tris, 0, &mut nodes);
    nodes
}

#[cfg(not(target_arch = "wasm32"))]
fn storage_buffer<T>(
    device: &wgpu::Device,
    label: &str,
    items: &[T],
    as_bytes: fn(&T) -> &[u8],
) -> Result<wgpu::Buffer, String> {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: std::mem::size_of_val(items) as u64,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: true,
    });
    {
        let mut bytes = buffer
            .slice(..)
            .get_mapped_range_mut()
            .map_err(|e| format!("map {label}: {e}"))?;
        let mut offset = 0;
        for item in items {
            let data = as_bytes(item);
            bytes
                .slice(offset..offset + data.len())
                .copy_from_slice(data);
            offset += data.len();
        }
    }
    buffer.unmap();
    Ok(buffer)
}

#[cfg(not(target_arch = "wasm32"))]
impl RaytracePipelines {
    pub(crate) fn encode(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        plan: &Plan,
        (atlas_view, premultiplied): &(wgpu::TextureView, bool),
        layout: &panko::math::atlas::Atlas,
        target: &wgpu::Texture,
    ) -> Result<(), String> {
        let mut params = plan.params;
        let (width, height) = (params.width, params.height);
        let row_bytes = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        params.row_stride = row_bytes / 4;
        let out_bytes = u64::from(row_bytes) * u64::from(height);
        let limits = device.limits();
        let max_bytes = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        if out_bytes.max(plan.bytes() as u64) > max_bytes {
            return Err("ray-tracing storage exceeds device limits".into());
        }
        let use_hw = !plan.triangles.is_empty()
            && device
                .features()
                .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY);
        let mut tri_upload = std::borrow::Cow::Borrowed(plan.triangles.as_slice());
        // Patch atlas coordinates only when needed. The software BVH also
        // needs a private copy to sort triangles without mutating the plan.
        if !layout.tiles.is_empty() {
            for tri in tri_upload.to_mut() {
                if tri.n0[3] > 0.5 {
                    let index = tri.uv2_pad[2] as usize;
                    if index >= layout.tiles.len() {
                        return Err("invalid ray-tracing texture index".into());
                    }
                    tri.atlas = layout.region(index, tri.atlas);
                    tri.n0[3] = if *premultiplied { 2. } else { 1. };
                }
            }
        } else if tri_upload.iter().any(|tri| tri.n0[3] > 0.5) {
            return Err("missing ray-tracing texture".into());
        }
        let bvh_nodes = (!use_hw).then(|| build_linear_bvh(tri_upload.to_mut()));
        if tri_upload.is_empty() {
            tri_upload.to_mut().push(RtTriangle::new(
                [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4],
                [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4],
            ));
        }

        let params_buf = wgpu_util::buffer_init_bytes(
            device,
            "Ika RT params",
            params.as_bytes(),
            wgpu::BufferUsages::UNIFORM,
        );
        let tri_buf = storage_buffer(
            device,
            "Ika RT triangles",
            &tri_upload,
            RtTriangle::as_bytes,
        )?;
        let out_buf = wgpu_util::buffer(
            device,
            "Ika RT output",
            out_bytes,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        );
        let (_blas_keepalive, tlas_opt) = if use_hw {
            let mut verts: Vec<[f32; 3]> = Vec::with_capacity(tri_upload.len() * 3);
            for t in tri_upload.iter() {
                verts.push([t.v0[0], t.v0[1], t.v0[2]]);
                verts.push([t.v1[0], t.v1[1], t.v1[2]]);
                verts.push([t.v2[0], t.v2[1], t.v2[2]]);
            }
            let blas_vbuf = wgpu_util::buffer_init_bytes(
                device,
                "Ika RT BLAS vertices",
                bytemuck::cast_slice(&verts),
                wgpu::BufferUsages::BLAS_INPUT,
            );
            let size_desc = wgpu::BlasTriangleGeometrySizeDescriptor {
                vertex_format: wgpu::VertexFormat::Float32x3,
                vertex_count: verts.len() as u32,
                index_format: None,
                index_count: None,
                flags: wgpu::AccelerationStructureGeometryFlags::NO_DUPLICATE_ANY_HIT_INVOCATION,
            };
            let blas = device.create_blas(
                &wgpu::CreateBlasDescriptor {
                    label: Some("Ika RT BLAS"),
                    flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                    update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                },
                wgpu::BlasGeometrySizeDescriptors::Triangles {
                    descriptors: vec![size_desc.clone()],
                },
            );
            let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
                label: Some("Ika RT TLAS"),
                max_instances: 1,
                flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: wgpu::AccelerationStructureUpdateMode::Build,
            });
            let identity_3x4: [f32; 12] =
                [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
            tlas[0] = Some(wgpu::TlasInstance::new(
                &blas,
                identity_3x4,
                0,
                0xFF,
                0,
                wgpu::AccelerationStructureInstanceFlags::empty(),
            ));
            let build_entry = wgpu::BlasBuildEntry {
                blas: &blas,
                geometry: wgpu::BlasGeometries::TriangleGeometries(vec![
                    wgpu::BlasTriangleGeometry {
                        size: &size_desc,
                        vertex_buffer: &blas_vbuf,
                        first_vertex: 0,
                        vertex_stride: 12,
                        index_buffer: None,
                        first_index: None,
                        transform_buffer: None,
                        transform_buffer_offset: None,
                    },
                ]),
            };
            encoder.build_acceleration_structures(
                std::iter::once(&build_entry),
                std::iter::once(&tlas),
            );
            (Some((blas, blas_vbuf)), Some(tlas))
        } else {
            (None, None)
        };

        let (pipeline, source) = if use_hw {
            (&self.hw, shader::WGSL_HW_RT)
        } else {
            (&self.sw, shader::WGSL)
        };
        let stage = pipeline.get_or_init(|| {
            let module = wgpu_util::wgsl_module(device, "Ika scene raytrace", source);
            Stage::compute(device, &module, shader::RAYTRACE_MAIN_ENTRY, 0)
        });
        let bvh_buf;
        let acceleration = if let Some(tlas) = &tlas_opt {
            wgpu_util::bg_tlas(shader::SCENE_TLAS_BINDING, tlas)
        } else {
            bvh_buf = storage_buffer(
                device,
                "Ika RT BVH",
                bvh_nodes.as_deref().expect("SW BVH nodes"),
                RtBvhNode::as_bytes,
            )?;
            wgpu_util::bg_buf(shader::BVH_NODES_BINDING, &bvh_buf)
        };
        let bg = wgpu_util::bind_group(
            device,
            "Ika RT bind group",
            &stage.layout,
            &[
                wgpu_util::bg_buf(shader::PARAMS_BINDING, &params_buf),
                wgpu_util::bg_buf(shader::TRIANGLES_BINDING, &tri_buf),
                acceleration,
                wgpu_util::bg_tex(shader::ATLAS_TEXTURE_BINDING, atlas_view),
                wgpu_util::bg_sampler(shader::ATLAS_SAMPLER_BINDING, &self.sampler),
                wgpu_util::bg_buf(shader::OUTPUT_PIXELS_BINDING, &out_buf),
            ],
        );

        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&stage.pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
        }
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: &out_buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes),
                    rows_per_image: Some(height),
                },
            },
            target.as_image_copy(),
            target.size(),
        );
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn scene_raytrace_hw_rt_wgsl_passes_naga_validation() {
        assert!(shader::WGSL_HW_RT.starts_with("enable wgpu_ray_query;"));
        let module = naga::front::wgsl::parse_str(shader::WGSL_HW_RT).unwrap_or_else(|e| {
            panic!(
                "parse scene_raytrace_hw_rt.wgsl failed:\n{}",
                e.emit_to_string(shader::WGSL_HW_RT)
            )
        });
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::RAY_QUERY,
        );
        validator.validate(&module).unwrap_or_else(|e| {
            panic!(
                "validate scene_raytrace_hw_rt.wgsl failed:\n{}",
                e.emit_to_string(shader::WGSL_HW_RT)
            )
        });
    }
}
