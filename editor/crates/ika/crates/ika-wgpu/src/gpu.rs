//! WebGPU helpers built on `ika_compositing::wgpu_util`, plus `ika-wgpu`-specific utilities.

pub(crate) use crate::texture_view_2d;
use bytemuck::Pod;
pub(crate) use ika_compositing::wgpu_util::{
    Stage, bg_buf, bg_entry, bg_sampler, bg_tex, bgl_buffer, bgl_entry, bgl_sampler, bgl_texture,
    bind_group, bind_group_layout, blend_component, buffer, buffer_init_bytes, color_attachment,
    color_target, compute_pipeline, depth_attachment, dispatch_compute, pipeline_layout,
    render_pass, render_pipeline, sampler, texture_binding, uniform_blend, wgsl_module,
};
use shrimply_resource_pipeline::cache::Cache;
use std::{hash::Hash, sync::Arc};

pub(crate) const QUAD_INDICES: [u32; 6] = [0, 1, 2, 2, 3, 0];

pub(crate) fn validate_wgsl(source: &str, kind: &str) -> Result<naga::Module, String> {
    let module = naga::front::wgsl::parse_str(source)
        .map_err(|error| format!("invalid {kind} shader: {}", error.emit_to_string(source)))?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::LINEAR_INTERPOLATION,
    )
    .validate(&module)
    .map_err(|error| format!("invalid {kind} shader: {}", error.emit_to_string(source)))?;
    Ok(module)
}

pub(crate) fn buffer_init<T: Pod>(
    device: &wgpu::Device,
    label: &str,
    data: &[T],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    buffer_init_bytes(device, label, bytemuck::cast_slice(data), usage)
}

pub(crate) fn rgba_bytes(size: [u32; 2]) -> Option<usize> {
    (size[0] as usize)
        .checked_mul(size[1] as usize)
        .and_then(|area| area.checked_mul(4))
}

/// Marker for zero-padding `#[repr(C)]` types safe to upload directly as bytes.
///
/// # Safety
/// Every byte in `Self` must be initialized (no uninitialized padding bytes).
pub(crate) unsafe trait UploadBytes: Copy {
    fn fallback() -> Self;
    fn as_bytes(values: &[Self]) -> &[u8];
}

unsafe impl<T: Pod> UploadBytes for T {
    fn fallback() -> Self {
        T::zeroed()
    }
    fn as_bytes(values: &[Self]) -> &[u8] {
        bytemuck::cast_slice(values)
    }
}

macro_rules! impl_reflected_upload {
    ($($ty:ty),+ $(,)?) => {
        $(
            unsafe impl UploadBytes for $ty {
                fn fallback() -> Self {
                    Self::default()
                }
                fn as_bytes(values: &[Self]) -> &[u8] {
                    unsafe {
                        std::slice::from_raw_parts(
                            values.as_ptr().cast::<u8>(),
                            std::mem::size_of_val(values),
                        )
                    }
                }
            }
        )+
    };
}

impl_reflected_upload!(
    crate::shaders::geometry::Paint,
    crate::shaders::geometry::Stop,
    crate::shaders::geometry::Clip,
);

// Each ray record consists of whole 16-byte vectors. The reflected
// layout asserts their sizes and offsets at compile time.
#[cfg(not(target_arch = "wasm32"))]
impl_reflected_upload!(
    crate::shaders::scene_raytrace::RtField,
    crate::shaders::scene_raytrace::RtFieldNode,
    crate::shaders::scene_raytrace::RtTriangle,
    crate::shaders::scene_raytrace::RtInstance,
    crate::shaders::scene_raytrace::RtBvhNode,
);

pub(crate) fn cache_try_get_or_insert<K: Eq + Hash + Clone, V, E>(
    cache: &mut Cache<K, V>,
    key: K,
    build: impl FnOnce() -> Result<(V, usize), E>,
) -> Result<Arc<V>, E> {
    if let Some(value) = cache.get(&key) {
        return Ok(value);
    }
    let (value, bytes) = build()?;
    let value = Arc::new(value);
    cache.insert(key, Arc::clone(&value), bytes);
    Ok(value)
}

pub(crate) fn u32_vec2(v: [u32; 2]) -> panko::Vec2 {
    panko::Vec2::new(v[0] as f32, v[1] as f32)
}

pub(crate) use ika_2d::rect_corners;

pub(crate) fn transformed_corners(
    bounds: ika_2d::Rect,
    transform: panko::Affine2,
) -> [panko::Vec2; 4] {
    rect_corners(bounds).map(|p| transform.transform_point2(panko::Vec2::from_array(p)))
}
