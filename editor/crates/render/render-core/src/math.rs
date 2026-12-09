pub use panko_media::math::*;

/// Ordinary image quads; custom addressing, filters and motion keep the general sampler.
#[cfg(feature = "shaders")]
pub fn rgba_quad(p: &crate::Nv12LayerParams) -> Option<(Mat3, [f32; 4])> {
    use crate::{LayerBlendMode, LayerKind, TextureAddressMode, VideoSampleMethod};
    if p.source_width == 0
        || p.source_height == 0
        || p.motion_sample_count != 0
        || p.motion_transform_count != 0
        || p.padding != [0.; 4]
        || p.address_mode != TextureAddressMode::Transparent
        || !matches!(
            p.blend_mode,
            LayerBlendMode::Normal | LayerBlendMode::PassThrough
        )
        || !(p.sample_method == VideoSampleMethod::Nearest
            || p.kind == LayerKind::RgbaOpaque
                && p.crop == [0.; 4]
                && matches!(
                    p.sample_method,
                    VideoSampleMethod::Bilinear | VideoSampleMethod::Bicubic
                ))
        || p.crop.iter().any(|edge| !edge.is_finite())
    {
        return None;
    }
    let width = p.source_width as f32;
    let height = p.source_height as f32;
    // Intersect sample_layer's geometric crop with address_index's texel centers.
    let axis = |size: f32, start: f32, end: f32| {
        let first = (start - 0.5).ceil().clamp(0., size - 1.);
        let last = (end - 0.5).floor().clamp(first, size - 1.);
        (start.max(first), end.min(last + 1.))
    };
    let (left, right) = axis(width, width * p.crop[3], width * (1. - p.crop[1]));
    let (top, bottom) = axis(height, height * p.crop[0], height * (1. - p.crop[2]));
    Some((inverse_affine(p.inverse)?, [left, top, right, bottom]))
}

#[inline(always)]
#[cfg(feature = "shaders")]
pub fn shape_alpha_mask_amount(point: panko::Vec2, params: &crate::ShapeAlphaMaskParams) -> f32 {
    let center = params.center;
    let size = params.size;
    let half_size = size.max(panko::Vec2::ZERO) * 0.5;
    let mut amount = if half_size.min_element() <= f32::EPSILON {
        0.0
    } else {
        let point = rotate_degrees(point - center, -params.rotation_degrees);
        let distance = match params.shape {
            crate::ShapeAlphaMaskKind::Rectangle => {
                rounded_rectangle_distance(point, half_size, params.rounding)
            }
            crate::ShapeAlphaMaskKind::Ellipse => {
                ((point / half_size).length() - 1.0) * half_size.min_element()
            }
            crate::ShapeAlphaMaskKind::Polygon => {
                polygon_signed_distance(point, params.vertices, params.vertex_count)
            }
        };
        let softness = shape_alpha_mask_feather_half_width(size, params.feather) * 2.0;
        if softness <= f32::EPSILON {
            (distance <= 0.0) as u8 as f32
        } else {
            let value = (0.5 - distance / softness).clamp(0.0, 1.0);
            value * value * (3.0 - 2.0 * value)
        }
    };
    if params.invert {
        amount = 1.0 - amount;
    }
    amount
}

#[inline(always)]
#[cfg(feature = "shaders")]
fn polygon_signed_distance(
    point: panko::Vec2,
    vertices: *const panko::Vec2,
    vertex_count: u32,
) -> f32 {
    if vertices.is_null() || vertex_count < 3 {
        return f32::MAX;
    }
    let mut inside = false;
    let mut distance_squared = f32::MAX;
    let mut previous = unsafe { *vertices.add(vertex_count as usize - 1) };
    let mut index = 0;
    while index < vertex_count {
        let current = unsafe { *vertices.add(index as usize) };
        let nearest = closest_point_on_segment(point, previous, current);
        distance_squared = distance_squared.min((point - nearest).length_squared());
        if (previous.y > point.y) != (current.y > point.y)
            && point.x
                < (current.x - previous.x) * (point.y - previous.y) / (current.y - previous.y)
                    + previous.x
        {
            inside = !inside;
        }
        previous = current;
        index += 1;
    }
    let distance = distance_squared.sqrt();
    if inside { -distance } else { distance }
}
