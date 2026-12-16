//! Two-pane layout and divider dragging in logical coordinates.

use crate::{Rect, Vec2};

pub use panko_geometry::Axis;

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
        self.divider.outset(self.axis.vector(6., 0.))
    }

    /// Reveal a pane from the right or bottom while keeping the opposite
    /// edge fixed. Both children share a pixel boundary at every frame.
    pub fn reveal_trailing(axis: Axis, bounds: Rect, extent: f32, progress: f32) -> Split {
        let space = axis.available(bounds);
        Self::new(
            axis,
            bounds,
            space - (extent * progress.clamp(0., 1.)).round(),
            [0.; 2],
        )
    }

    pub fn new(axis: Axis, bounds: Rect, leading: f32, minimum: [f32; 2]) -> Split {
        let available = axis.available(bounds);
        let trailing_min = minimum[1].min(available);
        let leading = leading.clamp(
            minimum[0].min(available - trailing_min),
            available - trailing_min,
        );
        let handle_start = bounds.min + axis.vector(leading, 0.);
        let across = axis.vector(0., axis.perp().coordinate(bounds.size()));
        Self {
            axis,
            leading: Rect::from_min_max(bounds.min, handle_start + across),
            divider: Rect::from_min_max(handle_start, handle_start + across),
            trailing: Rect::from_min_max(handle_start, bounds.max),
        }
    }
}

pub struct Drag {
    pub axis: Axis,
    offset: f32,
}

impl Drag {
    pub fn position(&self, bounds: Rect, pointer: Vec2) -> f32 {
        self.axis.coordinate(pointer - bounds.min) - self.offset
    }
}
