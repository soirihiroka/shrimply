//! Axis and grid strokes in logical graph coordinates.

#[derive(Clone, Copy)]
pub enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    pub fn point(self, along: f64, across: f64) -> [f64; 2] {
        match self {
            Self::Horizontal => [along, across],
            Self::Vertical => [across, along],
        }
    }

    pub fn line(self, span: [f64; 2], across: f64) -> [[f64; 2]; 2] {
        span.map(|along| self.point(along, across))
    }

    pub fn mark(self, along: f64, extent: [f64; 2]) -> [[f64; 2]; 2] {
        extent.map(|across| self.point(along, across))
    }
}
