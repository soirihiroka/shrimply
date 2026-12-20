pub mod audio;

use num_traits::Float;

pub use panko::Color;
pub use panko_geometry::{Mat3, Vec2, try_inverse as inverse_affine};

#[inline(always)]
pub fn lerp<T: Float>(left: T, right: T, amount: T) -> T {
    left + (right - left) * amount
}

pub fn scale_around_center(scale: Vec2, rotation_radians: f32, center: Vec2) -> Mat3 {
    Mat3::from_scale_angle_translation(scale, rotation_radians, center)
        * Mat3::from_translation(-center)
}

/// Uniform scale needed to keep the corners of the frame covered during rotation.
pub fn rotation_cover(size: Vec2, radians: f32) -> f32 {
    let (sin, cos) = radians.sin_cos();
    cos.abs() + sin.abs() * size.max_element() / size.min_element()
}

/// A common interval count divisible by both the four tone and six hue
/// segments puts every handle exactly on a lookup-table sample.
pub const CURVE_INTERVALS: usize = 240;

pub fn color_curve(
    values: &[f32],
    cyclic: bool,
) -> Result<impl Iterator<Item = f32> + use<>, String> {
    let count = values.len();
    // Pad hue with adjacent knots so the red seam has a continuous derivative.
    let pad = usize::from(cyclic);
    let steps = CURVE_INTERVALS / (count - 1 + pad);
    let points: Vec<_> = (0..count + 3 * pad)
        .map(|i| [i as f64, f64::from(values[(i + count - pad) % count])])
        .collect();
    Ok(
        panko_interpolation::plot::curve(&points, "monotone", steps)?
            .into_iter()
            .skip(pad * steps)
            .take(CURVE_INTERVALS + 1)
            .map(|[_, y]| y as f32),
    )
}

/// Use the same overscan over the whole shake, so the framing never pumps
/// as the sampled offset or angle changes.
pub fn camera_shake(
    size: Vec2,
    amplitude: Vec2,
    rotation: f32,
    sample: [f32; 3],
    auto_zoom: bool,
) -> panko_geometry::ComposedTransform2D {
    let [x, y, roll] = sample;
    let offset = amplitude * Vec2::new(x, y);
    let scale = if auto_zoom {
        rotation_cover(size, rotation) + 2.0 * amplitude.length() / size.min_element()
    } else {
        1.0
    };
    panko_geometry::ComposedTransform2D {
        matrix: Mat3::from_translation(offset)
            * scale_around_center(Vec2::splat(scale), roll * rotation, size * 0.5),
    }
}

/// Project the front face of a card turning around its vertical center line.
pub fn flip_corners(visible: f32, perspective: f32) -> [Vec2; 4] {
    let (depth, width) = ((1.0 - visible) * std::f32::consts::FRAC_PI_2).sin_cos();
    let center = Vec2::splat(0.5);
    panko_geometry::UNIT_QUAD.map(|corner| {
        let p = corner - center;
        center + Vec2::new(p.x * width, p.y) / (1.0 + p.x * depth * perspective)
    })
}

pub fn tv_power_scale(visibility: f32, line_height: f32) -> Vec2 {
    // The first third opens a horizontal line, then the picture expands vertically.
    let width = super::smooth_unit((visibility * 3.0).clamp(0.0, 1.0));
    let open = super::smooth_unit(((visibility * 3.0 - 1.0) * 0.5).clamp(0.0, 1.0));
    Vec2::new(width, lerp(line_height, 1.0, open))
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
