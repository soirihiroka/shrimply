//! Reflected host inputs and layer selection for the native compositor.

use crate::{Region, VideoSampleMethod};
use panko::{Mat3, Vec2};

include!(concat!(env!("OUT_DIR"), "/abi.rs"));

#[cfg(all(feature = "cuda", windows))]
unsafe impl shrimply_gpu_cuda::DeviceCopy for ConvolutionTerm {}

/// A normal layer with no addressing, motion sampling, or crop effects.
pub fn normal_texel_layer(p: &Nv12LayerParams) -> bool {
    p.crop == [0.0; 4]
        && p.padding == [0.0; 4]
        && p.motion_sample_count == 0
        && p.motion_transform_count == 0
        && p.address_mode == TextureAddressMode::Transparent
        && matches!(
            p.blend_mode,
            panko::LayerBlendMode::Normal | panko::LayerBlendMode::PassThrough
        )
}

pub fn place_canvas_region(
    p: &mut Nv12LayerParams,
    region: Region,
) {
    let Region { origin, size } = region;
    if origin == [0; 2] && size == [p.source_width, p.source_height] {
        return;
    }
    [p.source_width, p.source_height] = size;
    p.inverse = Mat3::from_translation(-Vec2::from_array(origin.map(|value| value as f32)));
    p.sample_method = crate::VideoSampleMethod::Nearest;
}

/// The composited rectangle of a normal one-texel-per-pixel layer.
pub fn aligned_rgba_region(
    p: &Nv12LayerParams,
    target: [u32; 2],
) -> Option<Region> {
    if !matches!(
        p.kind,
        LayerKind::Rgba | LayerKind::RgbaOpaque
    ) || !normal_texel_layer(p)
        || !p.sample_method.samples_texel_centers_exactly()
    {
        return None;
    }
    Region::from_inverse_translation(
        p.inverse,
        [p.source_width, p.source_height],
        target,
    )
}

