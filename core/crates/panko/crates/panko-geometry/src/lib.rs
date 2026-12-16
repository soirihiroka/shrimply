mod camera_reconstruction;
mod ellipse;
mod morph;
pub mod optical_flow;
mod projective;
mod shapes;
pub mod snap;
mod stabilization;
mod transform;

pub use camera_reconstruction::*;
pub use ellipse::{EllipseSegment, ellipse_segment};
pub use morph::*;
pub use panko::{DVec2, IVec2, Mat3, UVec2, Vec2, Vec3, vec2, vec3};
pub use projective::*;
use serde::{Deserialize, Serialize};
pub use shapes::*;
pub use stabilization::*;
pub use transform::*;

/// One coordinate of a two-dimensional layout, and its perpendicular.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn perp(self) -> Self {
        match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        }
    }

    pub fn coordinate(self, point: Vec2) -> f32 {
        point[self.index()]
    }

    pub fn vector(self, along: f32, across: f32) -> Vec2 {
        match self {
            Self::Horizontal => Vec2::new(along, across),
            Self::Vertical => Vec2::new(across, along),
        }
    }

    pub fn available(self, bounds: Rect) -> f32 {
        self.coordinate(bounds.size()).max(0.0)
    }
}

/// Fit a nonempty raster into a square pixel bound, preserving its aspect ratio.
pub fn fit_pixel_dimensions(size: [u32; 2], max_edge: u32) -> [u32; 2] {
    assert!(
        max_edge > 0 && size.iter().all(|side| *side > 0),
        "pixel dimensions must be positive"
    );
    let longest = u64::from(size[0].max(size[1]));
    let limit = longest.min(u64::from(max_edge));
    size.map(|side| (u64::from(side) * limit / longest).max(1) as u32)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub min: Vec2,
    pub max: Vec2,
}

impl Rect {
    pub fn from_xywh(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self::from_min_size(Vec2::new(x, y), Vec2::new(width, height))
    }

    pub fn from_min_size(min: Vec2, size: Vec2) -> Self {
        Self {
            min,
            max: min + size.max(Vec2::ZERO),
        }
    }

    pub fn from_center_size(center: Vec2, size: Vec2) -> Self {
        Self::from_min_size(center - size.max(Vec2::ZERO) * 0.5, size)
    }

    pub const fn from_min_max(min: Vec2, max: Vec2) -> Self {
        Self { min, max }
    }

    pub fn size(self) -> Vec2 {
        (self.max - self.min).max(Vec2::ZERO)
    }

    pub fn center(self) -> Vec2 {
        (self.min + self.max) * 0.5
    }

    pub fn contains(self, point: Vec2) -> bool {
        point.cmpge(self.min).all() && point.cmple(self.max).all()
    }

    pub fn wrap_point(self, point: Vec2) -> Vec2 {
        let size = self.size();
        let wrap = |value: f32, min: f32, span: f32| {
            if span > 0.0 {
                min + (value - min).rem_euclid(span)
            } else {
                min
            }
        };
        Vec2::new(
            wrap(point.x, self.min.x, size.x),
            wrap(point.y, self.min.y, size.y),
        )
    }

    pub fn expand(self, amount: f32) -> Self {
        self.outset(Vec2::splat(amount))
    }

    pub fn outset(self, amount: Vec2) -> Self {
        Self {
            min: self.min - amount,
            max: self.max + amount,
        }
    }

    pub fn translated(self, offset: Vec2) -> Self {
        Self {
            min: self.min + offset,
            max: self.max + offset,
        }
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    pub fn width(self) -> f32 {
        self.size().x
    }

    pub fn height(self) -> f32 {
        self.size().y
    }

    pub fn left(self) -> f32 {
        self.min.x
    }

    pub fn right(self) -> f32 {
        self.max.x
    }

    pub fn top(self) -> f32 {
        self.min.y
    }

    pub fn bottom(self) -> f32 {
        self.max.y
    }
}

macro_rules! distance_to_segment_fn {
    ($name:ident, $vec:ident, $scalar:ident) => {
        pub fn $name(point: $vec, start: $vec, end: $vec) -> $scalar {
            let segment = end - start;
            let len_sq = segment.length_squared();
            if len_sq <= $scalar::EPSILON {
                return point.distance(start);
            }
            let amount = ((point - start).dot(segment) / len_sq).clamp(0.0, 1.0);
            point.distance(start + segment * amount)
        }
    };
}

distance_to_segment_fn!(distance_to_segment, Vec2, f32);
distance_to_segment_fn!(distance_to_dsegment, DVec2, f64);

pub fn regular_polygon_vertices(sides: u32, rotation: f32) -> Vec<Vec2> {
    (0..sides)
        .map(|i| Vec2::from_angle(rotation + std::f32::consts::TAU * i as f32 / sides as f32))
        .collect()
}

pub fn star_vertices(points: u32, inner_radius: f32, rotation: f32) -> Vec<Vec2> {
    (0..points * 2)
        .map(|i| {
            let angle = rotation + std::f32::consts::PI * i as f32 / points as f32;
            let radius = if i % 2 == 0 { 1.0 } else { inner_radius };
            Vec2::from_angle(angle) * radius
        })
        .collect()
}

pub fn fit_vertices(mut vertices: Vec<Vec2>, origin: Vec2, size: Vec2) -> Vec<Vec2> {
    let (mut minimum, mut maximum) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for &vertex in &vertices {
        minimum = minimum.min(vertex);
        maximum = maximum.max(vertex);
    }
    let extent = (maximum - minimum).max(Vec2::splat(f32::EPSILON));
    for vertex in &mut vertices {
        *vertex = origin + (*vertex - minimum) / extent * size;
    }
    vertices
}

pub fn arrow_vertices(size: Vec2, shaft_width: f32, head_length: f32) -> Vec<Vec2> {
    let cy = size.y * 0.5;
    let half = size.y * shaft_width * 0.5;
    let head_x = size.x * (1.0 - head_length);
    vec![
        vec2(0.0, cy - half),
        vec2(head_x, cy - half),
        vec2(head_x, 0.0),
        vec2(size.x, cy),
        vec2(head_x, size.y),
        vec2(head_x, cy + half),
        vec2(0.0, cy + half),
    ]
}

pub fn cross_vertices(size: Vec2, arm_thickness: f32) -> Vec<Vec2> {
    let (hx, vy) = (
        size.x * (1.0 - arm_thickness) * 0.5,
        size.y * (1.0 - arm_thickness) * 0.5,
    );
    let (rx, by) = (size.x - hx, size.y - vy);
    vec![
        vec2(hx, 0.0),
        vec2(rx, 0.0),
        vec2(rx, vy),
        vec2(size.x, vy),
        vec2(size.x, by),
        vec2(rx, by),
        vec2(rx, size.y),
        vec2(hx, size.y),
        vec2(hx, by),
        vec2(0.0, by),
        vec2(0.0, vy),
        vec2(hx, vy),
    ]
}
