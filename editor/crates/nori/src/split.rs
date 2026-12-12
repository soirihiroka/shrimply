//! Two-pane layout and divider dragging in logical coordinates.

use crate::{Rect, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

pub struct Split {
    pub axis: Axis,
    pub leading: Rect,
    pub divider: Rect,
    pub trailing: Rect,
}

impl Split {
    pub fn bounds(&self) -> Rect {
        Rect::from_min_max(self.leading.min, self.trailing.max)
    }

    pub fn begin_drag(&self, pointer: Vec2) -> Drag {
        Drag {
            axis: self.axis,
            offset: self.axis.coordinate(pointer - self.divider.min),
        }
    }

    // Following GtkPaned, grow the input region by six logical pixels on
    // each side. The handle is an overlay and consumes no layout space.
    pub fn hit_bounds(&self) -> Rect {
        self.divider.outset(if self.axis == Axis::Horizontal {
            Vec2::new(6.0, 0.0)
        } else {
            Vec2::new(0.0, 6.0)
        })
    }
}

impl Axis {
    pub fn coordinate(self, point: Vec2) -> f32 {
        match self {
            Self::Horizontal => point.x,
            Self::Vertical => point.y,
        }
    }

    fn vector(self, along: f32, across: f32) -> Vec2 {
        match self {
            Self::Horizontal => Vec2::new(along, across),
            Self::Vertical => Vec2::new(across, along),
        }
    }

    pub fn available(self, bounds: Rect) -> f32 {
        self.coordinate(bounds.size()).max(0.0)
    }

    /// Reveal a pane from the right or bottom while keeping the opposite
    /// edge fixed. Both children share a pixel boundary at every frame.
    pub fn reveal_trailing(self, bounds: Rect, extent: f32, progress: f32) -> Split {
        let space = self.available(bounds);
        self.split(
            bounds,
            space - (extent * progress.clamp(0., 1.)).round(),
            [0.; 2],
        )
    }

    pub fn split(self, bounds: Rect, leading: f32, minimum: [f32; 2]) -> Split {
        let available = self.available(bounds);
        let trailing_min = minimum[1].min(available);
        let leading = leading.clamp(
            minimum[0].min(available - trailing_min),
            available - trailing_min,
        );
        let handle_start = bounds.min + self.vector(leading, 0.0);
        let across = match self {
            Self::Horizontal => Vec2::new(0.0, bounds.height()),
            Self::Vertical => Vec2::new(bounds.width(), 0.0),
        };
        Split {
            axis: self,
            leading: Rect::from_min_max(bounds.min, handle_start + across),
            divider: Rect::from_min_max(handle_start, handle_start + across),
            trailing: Rect::from_min_max(handle_start, bounds.max),
        }
    }
}

pub struct Drag {
    axis: Axis,
    offset: f32,
}

impl Drag {
    pub fn position(&self, bounds: Rect, pointer: Vec2) -> f32 {
        self.axis.coordinate(pointer - bounds.min) - self.offset
    }
}
