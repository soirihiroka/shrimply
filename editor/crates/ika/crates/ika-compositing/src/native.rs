//! Reflected host inputs and layer selection for the native compositor.

pub use crate::{Region, RetainedLayers};
use panko::{LayerBlendMode, Mat3, Vec2};

include!(concat!(env!("OUT_DIR"), "/abi.rs"));

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct TransitionMask {
    pub kind: VisualTransitionMaskKind,
    pub visibility: f32,
    pub angle_degrees: f32,
    pub softness: f32,
    pub center: panko::Vec2,
    pub normalized_center: bool,
    pub grain_size: u32,
    pub line_variation: f32,
    pub grid_direction: panko::Vec2,
    pub grid_midpoint_radius: f32,
    pub grid_shape: shrimply_project_types::GridShape,
}

/// A normal layer with no addressing, motion sampling, or crop effects.
pub fn normal_texel_layer(p: &Nv12LayerParams) -> bool {
    p.clip_to_base == 0
        && p.crop == [0.0; 4]
        && p.padding == [0.0; 4]
        && p.motion_sample_count == 0
        && p.motion_transform_count == 0
        && p.address_mode == TextureAddressMode::Transparent
        && matches!(
            p.blend_mode,
            LayerBlendMode::Normal | LayerBlendMode::PassThrough
        )
}

pub fn place_canvas_region(p: &mut Nv12LayerParams, region: Region) {
    let Region { origin, size } = region;
    if origin == [0; 2] && size == [p.source_width, p.source_height] {
        return;
    }
    [p.source_width, p.source_height] = size;
    if p.inverse == Mat3::IDENTITY {
        p.sample_method = crate::VideoSampleMethod::Nearest;
    }
    // Convert canvas coordinates to the cropped buffer after undoing the layer transform.
    let offset = Vec2::from_array(origin.map(|value| value as f32));
    p.inverse = Mat3::from_translation(-offset) * p.inverse;
}

/// The composited rectangle of a normal one-texel-per-pixel layer.
pub fn aligned_rgba_region(p: &Nv12LayerParams, target: [u32; 2]) -> Option<Region> {
    if !normal_rgba_layer(p) {
        return None;
    }
    Region::from_inverse_translation(p.inverse, [p.source_width, p.source_height], target)
}

pub fn normal_rgba_layer(p: &Nv12LayerParams) -> bool {
    matches!(p.kind, LayerKind::Rgba | LayerKind::RgbaOpaque)
        && normal_texel_layer(p)
        && p.sample_method.samples_texel_centers_exactly()
}
