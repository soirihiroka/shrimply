pub mod audio;

use num_traits::Float;

pub use panko::Color;
pub use panko_geometry::{Mat3, Vec2, try_inverse as inverse_affine};

#[inline(always)]
pub fn lerp<T: Float>(left: T, right: T, amount: T) -> T {
    left + (right - left) * amount
}

#[inline(always)]
pub fn polar_degrees(distance: f32, direction_degrees: f32) -> Vec2 {
    Vec2::from_angle(direction_degrees.to_radians()) * distance
}

#[inline(always)]
pub fn rotate_degrees(value: Vec2, degrees: f32) -> Vec2 {
    value.rotate(Vec2::from_angle(degrees.to_radians()))
}

#[inline(always)]
pub fn closest_point_on_segment(point: Vec2, start: Vec2, end: Vec2) -> Vec2 {
    let segment = end - start;
    let length_squared = segment.length_squared();
    if length_squared <= f32::EPSILON {
        start
    } else {
        start + segment * ((point - start).dot(segment) / length_squared).clamp(0.0, 1.0)
    }
}

pub fn point_in_polygon(point: Vec2, vertices: &[Vec2]) -> bool {
    if vertices.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut previous = vertices[vertices.len() - 1];
    for &current in vertices {
        if (previous.y > point.y) != (current.y > point.y)
            && point.x
                < (current.x - previous.x) * (point.y - previous.y) / (current.y - previous.y)
                    + previous.x
        {
            inside = !inside;
        }
        previous = current;
    }
    inside
}

#[inline(always)]
pub fn decoration_outset(
    outline_width: f32,
    shadow_offset: Vec2,
    shadow_width: f32,
    shadow_sigma: f32,
) -> [f32; 4] {
    let outline = (outline_width * 0.5).max(0.0);
    let shadow = (shadow_width * 0.5).max(0.0) + shadow_sigma.max(0.0) * 3.0;
    [
        outline.max(shadow - shadow_offset.y).max(0.0),
        outline.max(shadow + shadow_offset.x).max(0.0),
        outline.max(shadow + shadow_offset.y).max(0.0),
        outline.max(shadow - shadow_offset.x).max(0.0),
    ]
}

#[inline(always)]
fn normalized_crop(mut crop: [f32; 4]) -> [f32; 4] {
    crop = crop.map(|edge| edge.clamp(0.0, 0.999_99));
    for (a, b) in [(0, 2), (1, 3)] {
        if crop[a] + crop[b] >= 1.0 {
            crop[b] = (0.999_99 - crop[a]).max(0.0);
        }
    }
    crop
}

#[inline(always)]
pub fn compose_fractional_crop(
    current_fraction: [f32; 4],
    current_pixels: [f32; 4],
    added: [f32; 4],
) -> ([f32; 4], [f32; 4]) {
    let added = normalized_crop(added);
    let span_frac = [
        (1.0 - current_fraction[0] - current_fraction[2]).max(0.0),
        (1.0 - current_fraction[1] - current_fraction[3]).max(0.0),
    ];
    let span_px = [
        -(current_pixels[0] + current_pixels[2]),
        -(current_pixels[1] + current_pixels[3]),
    ];
    (
        std::array::from_fn(|i| current_fraction[i] + added[i] * span_frac[i % 2]),
        std::array::from_fn(|i| current_pixels[i] + added[i] * span_px[i % 2]),
    )
}

#[inline(always)]
pub fn signed_edges_bounds(
    edges: [f32; 4],
    modifier_crop: [f32; 4],
    modifier_crop_pixels: [f32; 4],
    source_size: Vec2,
) -> ([f32; 4], [f32; 4]) {
    let source_size = source_size.max(Vec2::ONE);
    let axis_size = [source_size.y, source_size.x];
    let base = normalized_crop(std::array::from_fn(|i| {
        (-edges[i]).max(0.0) / axis_size[i % 2]
    }));
    let span = [
        (1.0 - base[0] - base[2]).max(0.0),
        (1.0 - base[1] - base[3]).max(0.0),
    ];
    let crop = normalized_crop(std::array::from_fn(|i| {
        base[i] + modifier_crop[i] * span[i % 2] + modifier_crop_pixels[i] / axis_size[i % 2]
    }));
    (crop, edges.map(|edge| edge.max(0.0)))
}

/// A nonempty rectangular tile whose pixel count fits the supplied allocation budget.
pub fn bounded_tile_extent(size: (u32, u32), max_pixels: usize) -> Option<(u32, u32)> {
    if size.0 == 0 || size.1 == 0 || max_pixels == 0 {
        return None;
    }
    let width = (size.0 as usize).min(max_pixels);
    let height = (size.1 as usize).min(max_pixels / width);
    Some((width as u32, height as u32))
}
