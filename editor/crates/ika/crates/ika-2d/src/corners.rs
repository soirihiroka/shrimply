//! Box outlines with circular or continuous corners.

use lyon_path::{
    Path,
    math::{Vector, point, vector},
};
use std::sync::OnceLock;

use crate::{Rect, rounded_rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corners {
    /// Circular corners.
    Round(f32),
    /// Quarter superellipses that join the straight edges tangentially.
    Continuous(f32),
}

impl From<f32> for Corners {
    fn from(radius: f32) -> Self {
        Self::Round(radius)
    }
}

impl Corners {
    pub const SQUARE: Self = Self::Round(0.);

    /// Convert a design radius to the extent of a continuous curve.
    /// Match the diagonal inset of a circular corner: r(1−2⁻¹ᐟ²)
    /// equals extent(1−2⁻¹ᐟ⁴). Retain true circles and capsules.
    pub fn smooth(radius: f32, short_side: f32) -> Self {
        let limit = short_side * 0.5;
        if radius <= 0. || radius >= limit {
            return Self::Round(radius);
        }
        let extent = radius * (1. + std::f32::consts::FRAC_1_SQRT_2.sqrt());
        Self::Continuous(extent.min(limit))
    }

    pub fn with_radius(self, radius: f32) -> Self {
        match self {
            Self::Round(_) => Self::Round(radius),
            Self::Continuous(_) => Self::Continuous(radius),
        }
    }

    /// Zero radius selects hard scissoring in the GPU clip format.
    pub fn antialiased(self) -> Self {
        self.with_radius(self.radius().max(f32::EPSILON))
    }

    /// Expand curved corners with the edge while retaining square joins.
    pub fn outset(self, delta: f32) -> Self {
        if self.radius() > f32::EPSILON {
            self.with_radius((self.radius() + delta).max(0.))
        } else {
            self
        }
    }

    /// The shader encodes subtraction with a negative radius, so a square
    /// hole still needs a nonzero radius.
    pub fn inset(self, bounds: Rect, width: f32) -> Option<(Rect, Self)> {
        let inner = bounds.inflate(-width, -width);
        (!inner.is_empty()).then(|| {
            (
                inner,
                self.with_radius(self.fitted_radius(bounds) - width)
                    .antialiased(),
            )
        })
    }

    pub const fn radius(self) -> f32 {
        match self {
            Self::Round(radius) | Self::Continuous(radius) => radius,
        }
    }

    pub fn fitted_radius(self, bounds: Rect) -> f32 {
        self.radius()
            .max(0.)
            .min(bounds.width().min(bounds.height()).max(0.) * 0.5)
    }
}

/// Build the outline, approximating continuous corners with cubic segments.
pub fn box_path(bounds: Rect, corners: Corners) -> Path {
    let radius = match corners {
        Corners::Round(radius) => return rounded_rect(bounds, radius),
        Corners::Continuous(_) => corners.fitted_radius(bounds),
    };
    if radius == 0. {
        return rounded_rect(bounds, 0.);
    }

    let (left, top) = (bounds.min.x, bounds.min.y);
    let (right, bottom) = (bounds.max.x, bounds.max.y);
    let x = vector(1., 0.);
    let y = vector(0., 1.);
    let corners = [
        (point(right - radius, top + radius), -y, x),
        (point(right - radius, bottom - radius), x, y),
        (point(left + radius, bottom - radius), y, -x),
        (point(left + radius, top + radius), -x, -y),
    ];
    let quarter = continuous_quarter();
    let mut path = Path::builder();
    path.begin(point(left + radius, top));
    for (center, start, end) in corners {
        let orient = |v: Vector| center + (start * v.x + end * v.y) * radius;
        path.line_to(center + start * radius);
        for &[first, second, endpoint] in quarter {
            path.cubic_bezier_to(orient(first), orient(second), orient(endpoint));
        }
    }
    path.close();
    path.build()
}

/// Test the analytical corner curve in the same coordinate system as `box_path`.
pub fn box_contains(bounds: Rect, corners: Corners, [x, y]: [f32; 2]) -> bool {
    if bounds.is_empty()
        || !(bounds.min.x..=bounds.max.x).contains(&x)
        || !(bounds.min.y..=bounds.max.y).contains(&y)
    {
        return false;
    }

    let radius = corners.fitted_radius(bounds);
    if radius == 0. {
        return true;
    }
    let inset = |v: f32, min: f32, max: f32| (min + radius - v).max(v - (max - radius)).max(0.);
    let dx = inset(x, bounds.min.x, bounds.max.x);
    let dy = inset(y, bounds.min.y, bounds.max.y);
    match corners {
        Corners::Round(_) => dx * dx + dy * dy <= radius * radius,
        Corners::Continuous(_) => fourth_power_sum(dx / radius, dy / radius) <= 1.,
    }
}

fn fourth_power_sum(x: f32, y: f32) -> f32 {
    let (xx, yy) = (x * x, y * y);
    xx * xx + yy * yy
}

const QUARTER_SEGMENTS: usize = 8;

fn continuous_quarter() -> &'static [[Vector; 3]; QUARTER_SEGMENTS] {
    static QUARTER: OnceLock<[[Vector; 3]; QUARTER_SEGMENTS]> = OnceLock::new();
    QUARTER.get_or_init(|| {
        // Normalize the line between the two axes onto the unit superellipse.
        // The exact tangents give each cubic segment a continuous join.
        let sample = |t: f32| {
            let a = 1. - t;
            let norm = fourth_power_sum(a, t).sqrt().sqrt();
            let slope = (t * t * t - a * a * a) / (norm * norm * norm);
            let position = vector(a, t) / norm;
            let tangent = (vector(-1., 1.) - position * slope) / norm;
            (position, tangent)
        };
        let step = 1. / QUARTER_SEGMENTS as f32;
        let handle = step / 3.;
        let mut start = sample(0.);
        std::array::from_fn(|index| {
            let end = sample((index + 1) as f32 * step);
            let controls = [start.0 + start.1 * handle, end.0 - end.1 * handle, end.0];
            start = end;
            controls
        })
    })
}
