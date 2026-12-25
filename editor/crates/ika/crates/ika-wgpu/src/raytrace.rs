//! Unified GPU path tracer for `ika::scene_3d::Scene`:
//! uses native `wgpu::Features::EXPERIMENTAL_RAY_QUERY` (hardware BLAS/TLAS on Vulkan,
//! DX12, and Metal 3) whenever supported, with an automatic GPU compute BVH fallback.

#[cfg(not(target_arch = "wasm32"))]
use crate::{canvas::Bitmap, scene::headless::headless_device, shaders::scene_raytrace as shader};
#[cfg(not(target_arch = "wasm32"))]
use ika_compositing::wgpu_util::{self, Stage};
#[cfg(not(target_arch = "wasm32"))]
use panko::Vec3;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, OnceLock};

#[cfg(not(target_arch = "wasm32"))]
pub use crate::shaders::scene_raytrace::{RaytraceParams, RtBvhNode, RtTriangle};

#[cfg(not(target_arch = "wasm32"))]
struct RaytracePipelines {
    device: wgpu::Device,
    queue: wgpu::Queue,
    sw: Stage<wgpu::ComputePipeline>,
    hw: Option<Stage<wgpu::ComputePipeline>>,
    sampler: wgpu::Sampler,
}

#[cfg(not(target_arch = "wasm32"))]
fn pipelines() -> Result<&'static Mutex<RaytracePipelines>, String> {
    static STATE: OnceLock<Result<Mutex<RaytracePipelines>, String>> = OnceLock::new();
    STATE
        .get_or_init(|| {
            let (device, queue) = headless_device()?;
            let sw_mod = wgpu_util::wgsl_module(&device, "Ika scene raytrace SW", shader::WGSL);
            let sw = Stage::compute(&device, &sw_mod, shader::RAYTRACE_MAIN_ENTRY, 0);
            let hw = device
                .features()
                .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
                .then(|| {
                    let hw_mod = wgpu_util::wgsl_module(
                        &device,
                        "Ika scene raytrace HW-RT",
                        shader::WGSL_HW_RT,
                    );
                    Stage::compute(&device, &hw_mod, shader::RAYTRACE_MAIN_ENTRY, 0)
                });
            let sampler = wgpu_util::sampler(
                &device,
                "Ika RT atlas sampler",
                true,
                true,
                [wgpu::AddressMode::ClampToEdge; 2],
            );
            Ok(Mutex::new(RaytracePipelines {
                device,
                queue,
                sw,
                hw,
                sampler,
            }))
        })
        .as_ref()
        .map_err(Clone::clone)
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
fn flatten_as_bytes<T>(items: &[T], as_bytes: fn(&T) -> &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(std::mem::size_of_val(items));
    for item in items {
        buf.extend_from_slice(as_bytes(item));
    }
    buf
}

/// Path-trace camera-space triangles (with optional packed sRGB RGBA8 texture atlas)
/// on the GPU into an RGBA8 `Bitmap`.
/// Uses native hardware `wgpu_ray_query` BLAS/TLAS when supported, else GPU compute BVH.
#[cfg(not(target_arch = "wasm32"))]
pub fn render_triangles(
    size: [u32; 2],
    params: RaytraceParams,
    mut triangles: Vec<RtTriangle>,
    atlas_size: [u32; 2],
    atlas_rgba8: &[u8],
) -> Result<Bitmap, String> {
    use wgpu::util::DeviceExt;

    let [width, height] = size;
    if width == 0 || height == 0 {
        return Err("ray-tracing viewport dimensions must be nonzero".into());
    }
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or("ray-tracing output dimensions overflow")?;
    let out_bytes = (pixel_count * 4) as u64;

    let guard = pipelines()?
        .lock()
        .map_err(|_| "Ika ray-tracing pipeline lock poisoned".to_string())?;
    let device = &guard.device;
    let queue = &guard.queue;

    let has_tris = !triangles.is_empty();
    let use_hw = guard.hw.is_some() && has_tris;
    let bvh_nodes = if !use_hw {
        Some(build_linear_bvh(&mut triangles))
    } else {
        None
    };

    let mut tri_upload = triangles;
    if tri_upload.is_empty() {
        tri_upload.push(RtTriangle::new(
            [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4],
            [0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4],
        ));
    }

    let (aw, ah, tex_bytes): (u32, u32, &[u8]) =
        if atlas_size[0] > 0 && atlas_size[1] > 0 && !atlas_rgba8.is_empty() {
            (atlas_size[0], atlas_size[1], atlas_rgba8)
        } else {
            (1, 1, &[255, 255, 255, 255])
        };
    let atlas_tex = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("Ika RT atlas"),
            size: wgpu::Extent3d {
                width: aw,
                height: ah,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        tex_bytes,
    );
    let atlas_view = atlas_tex.create_view(&Default::default());

    let params_buf = wgpu_util::buffer_init_bytes(
        device,
        "Ika RT params",
        params.as_bytes(),
        wgpu::BufferUsages::UNIFORM,
    );
    let tri_bytes = flatten_as_bytes(&tri_upload, RtTriangle::as_bytes);
    let tri_buf = wgpu_util::buffer_init_bytes(
        device,
        "Ika RT triangles",
        &tri_bytes,
        wgpu::BufferUsages::STORAGE,
    );
    let out_buf = wgpu_util::buffer(
        device,
        "Ika RT output",
        out_bytes,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    );
    let readback = wgpu_util::buffer(
        device,
        "Ika RT readback",
        out_bytes,
        wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
    );

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Ika scene raytrace"),
    });

    let (_blas_keepalive, tlas_opt) = if use_hw {
        let mut verts: Vec<[f32; 3]> = Vec::with_capacity(tri_upload.len() * 3);
        for t in &tri_upload {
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
            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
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
        let identity_3x4: [f32; 12] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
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
            geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                size: &size_desc,
                vertex_buffer: &blas_vbuf,
                first_vertex: 0,
                vertex_stride: 12,
                index_buffer: None,
                first_index: None,
                transform_buffer: None,
                transform_buffer_offset: None,
            }]),
        };
        encoder
            .build_acceleration_structures(std::iter::once(&build_entry), std::iter::once(&tlas));
        (Some((blas, blas_vbuf)), Some(tlas))
    } else {
        (None, None)
    };

    let (stage, bg) = match (&guard.hw, &tlas_opt) {
        (Some(hw_stage), Some(tlas)) => (
            hw_stage,
            wgpu_util::bind_group(
                device,
                "Ika RT HW bind group",
                &hw_stage.layout,
                &[
                    wgpu_util::bg_buf(shader::PARAMS_BINDING, &params_buf),
                    wgpu_util::bg_buf(shader::TRIANGLES_BINDING, &tri_buf),
                    wgpu_util::bg_tlas(shader::SCENE_TLAS_BINDING, tlas),
                    wgpu_util::bg_tex(shader::ATLAS_TEXTURE_BINDING, &atlas_view),
                    wgpu_util::bg_sampler(shader::ATLAS_SAMPLER_BINDING, &guard.sampler),
                    wgpu_util::bg_buf(shader::OUTPUT_PIXELS_BINDING, &out_buf),
                ],
            ),
        ),
        _ => {
            let bvh_bytes = flatten_as_bytes(
                bvh_nodes.as_deref().expect("SW BVH nodes"),
                RtBvhNode::as_bytes,
            );
            let bvh_buf = wgpu_util::buffer_init_bytes(
                device,
                "Ika RT BVH",
                &bvh_bytes,
                wgpu::BufferUsages::STORAGE,
            );
            (
                &guard.sw,
                wgpu_util::bind_group(
                    device,
                    "Ika RT SW bind group",
                    &guard.sw.layout,
                    &[
                        wgpu_util::bg_buf(shader::PARAMS_BINDING, &params_buf),
                        wgpu_util::bg_buf(shader::TRIANGLES_BINDING, &tri_buf),
                        wgpu_util::bg_buf(shader::BVH_NODES_BINDING, &bvh_buf),
                        wgpu_util::bg_tex(shader::ATLAS_TEXTURE_BINDING, &atlas_view),
                        wgpu_util::bg_sampler(shader::ATLAS_SAMPLER_BINDING, &guard.sampler),
                        wgpu_util::bg_buf(shader::OUTPUT_PIXELS_BINDING, &out_buf),
                    ],
                ),
            )
        }
    };

    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&stage.pipeline);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1);
    }
    encoder.copy_buffer_to_buffer(&out_buf, 0, &readback, 0, out_bytes);
    let sub = queue.submit(std::iter::once(encoder.finish()));

    wgpu_util::map_buffer_sync(device, &readback, sub)?;
    let mapped = readback
        .slice(..)
        .get_mapped_range()
        .map_err(|e| format!("read Ika ray-tracing pixels: {e}"))?;
    let rgba = mapped.to_vec();
    drop(mapped);
    readback.unmap();
    Bitmap::new(size, rgba)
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
