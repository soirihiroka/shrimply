//! Native `wgpu` hardware ray-query acceleration structure bridge (`VK_KHR_ray_query`,
//! DXR 1.1, and Metal 3 `MTLRayTracing`) for `ika-3d`'s compute path tracer.

use crate::{ObjRenderSession, obj};
use ika::gpu::wgpu;
use panko::Mat4;

/// GPU Bottom-Level and Top-Level Acceleration Structures backing `obj::WGSL_HW_RT`.
pub struct HardwareAcceleration {
    blases: Vec<wgpu::Blas>,
    pub tlas: wgpu::Tlas,
}

/// Returns true when `device` has native hardware ray queries enabled.
pub fn supports_hardware_ray_query(device: &wgpu::Device) -> bool {
    device
        .features()
        .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
}

/// Build BLASes for every unique mesh geometry and a scene TLAS on `device`, encoding
/// and submitting `CommandEncoder::build_acceleration_structures`.
///
/// Returns `None` when hardware ray queries are unavailable or the scene has no triangles.
pub fn build_hardware_acceleration(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    vertices_buffer: &wgpu::Buffer,
    session: &ObjRenderSession,
) -> Option<HardwareAcceleration> {
    if !supports_hardware_ray_query(device) {
        return None;
    }
    let geometries = session.geometries();
    let instances = session.acceleration_instances();
    if geometries.is_empty() || instances.is_empty() {
        return None;
    }
    if geometries
        .iter()
        .any(|g| g.geometry_count == 0 || g.primitive_counts[0] == 0)
    {
        return None;
    }

    let stride = size_of::<obj::ComputeVertex>() as u64;
    let mut blases = Vec::with_capacity(geometries.len());
    let mut size_lists: Vec<Vec<wgpu::BlasTriangleGeometrySizeDescriptor>> =
        Vec::with_capacity(geometries.len());

    for (gi, geom) in geometries.iter().enumerate() {
        let count = (geom.geometry_count as usize).min(2);
        let mut sizes = Vec::with_capacity(count);
        for &tri_count in geom.primitive_counts.iter().take(count) {
            if tri_count == 0 {
                continue;
            }
            sizes.push(wgpu::BlasTriangleGeometrySizeDescriptor {
                vertex_format: wgpu::VertexFormat::Float32x3,
                vertex_count: tri_count * 3,
                index_format: None,
                index_count: None,
                // Keep non-opaque with NO_DUPLICATE_ANY_HIT_INVOCATION so candidate intersections
                // execute alpha-cutout and glass shadow transmittance at most once per triangle.
                flags: wgpu::AccelerationStructureGeometryFlags::NO_DUPLICATE_ANY_HIT_INVOCATION,
            });
        }
        if sizes.is_empty() {
            return None;
        }
        let blas = device.create_blas(
            &wgpu::CreateBlasDescriptor {
                label: Some(&format!("ika-3d BLAS {gi}")),
                flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: wgpu::AccelerationStructureUpdateMode::Build,
            },
            wgpu::BlasGeometrySizeDescriptors::Triangles {
                descriptors: sizes.clone(),
            },
        );
        blases.push(blas);
        size_lists.push(sizes);
    }

    let tlas = instance_tlas(device, session, &blases)?;

    let mut geom_vecs: Vec<Vec<wgpu::BlasTriangleGeometry<'_>>> =
        Vec::with_capacity(geometries.len());
    for (geom, sizes) in geometries.iter().zip(&size_lists) {
        let mut tris = Vec::with_capacity(sizes.len());
        let mut size_idx = 0;
        let count = (geom.geometry_count as usize).min(2);
        for part in 0..count {
            if geom.primitive_counts[part] == 0 {
                continue;
            }
            tris.push(wgpu::BlasTriangleGeometry {
                size: &sizes[size_idx],
                vertex_buffer: vertices_buffer,
                first_vertex: geom.vertex_offsets[part],
                vertex_stride: stride,
                index_buffer: None,
                first_index: None,
                transform_buffer: None,
                transform_buffer_offset: None,
            });
            size_idx += 1;
        }
        geom_vecs.push(tris);
    }

    let blas_entries: Vec<wgpu::BlasBuildEntry<'_>> = blases
        .iter()
        .zip(geom_vecs)
        .map(|(blas, tris)| wgpu::BlasBuildEntry {
            blas,
            geometry: wgpu::BlasGeometries::TriangleGeometries(tris),
        })
        .collect();

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("ika-3d build BLAS/TLAS"),
    });
    encoder.build_acceleration_structures(blas_entries.iter(), std::iter::once(&tlas));
    queue.submit(std::iter::once(encoder.finish()));

    Some(HardwareAcceleration { blases, tlas })
}

fn instance_tlas(
    device: &wgpu::Device,
    session: &ObjRenderSession,
    blases: &[wgpu::Blas],
) -> Option<wgpu::Tlas> {
    let instances = session.acceleration_instances();
    let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("ika-3d scene TLAS"),
        max_instances: instances.len() as u32,
        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    });

    for (idx, inst) in instances.iter().enumerate() {
        let blas = blases.get(inst.geometry_index as usize)?;
        let [r0, r1, r2] = Mat4::from_cols_array(&inst.transform).to_affine_rows();
        let transform = [
            r0[0], r0[1], r0[2], r0[3], r1[0], r1[1], r1[2], r1[3], r2[0], r2[1], r2[2], r2[3],
        ];
        tlas[idx] = Some(wgpu::TlasInstance::new(
            blas,
            transform,
            idx as u32,
            0xFF,
            0,
            wgpu::AccelerationStructureInstanceFlags::empty(),
        ));
    }

    Some(tlas)
}

impl HardwareAcceleration {
    pub fn update_instances(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        session: &ObjRenderSession,
    ) {
        self.tlas =
            instance_tlas(device, session, &self.blases).expect("geometry matches cached BLASes");
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.build_acceleration_structures(
            std::iter::empty::<&wgpu::BlasBuildEntry<'_>>(),
            std::iter::once(&self.tlas),
        );
        queue.submit(std::iter::once(encoder.finish()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hw_rt_wgsl_passes_naga_ray_query_validation() {
        assert!(obj::WGSL_HW_RT.starts_with("enable wgpu_ray_query;"));
        assert!(obj::WGSL_HW_RT.contains("acceleration_structure"));
        assert!(obj::WGSL_HW_RT.contains("rayQueryInitialize"));
        assert!(!obj::WGSL_HW_RT.contains("SoftwareRayQuery"));
        let module = naga::front::wgsl::parse_str(obj::WGSL_HW_RT).unwrap_or_else(|e| {
            panic!(
                "parse obj_compute_hw_rt.wgsl failed:\n{}",
                e.emit_to_string(obj::WGSL_HW_RT)
            )
        });
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::RAY_QUERY,
        );
        validator.validate(&module).unwrap_or_else(|e| {
            panic!(
                "validate obj_compute_hw_rt.wgsl failed:\n{}",
                e.emit_to_string(obj::WGSL_HW_RT)
            )
        });
    }
}
