//! Two-pane layout and divider dragging in logical coordinates.

use crate::{Rect, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

pub struct Split {
    pub leading: Rect,
    pub divider: Rect,
    pub trailing: Rect,
}

const HANDLE: f32 = 8.0;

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
        (self.coordinate(bounds.size()) - HANDLE).max(0.0)
    }

    pub fn split(self, bounds: Rect, leading: f32, minimum: [f32; 2]) -> Split {
        let available = self.available(bounds);
        let trailing_min = minimum[1].min(available);
        let leading = leading.clamp(
            minimum[0].min(available - trailing_min),
            available - trailing_min,
        );
        let handle_start = bounds.min + self.vector(leading, 0.0);
        let handle_end =
            bounds.min + self.vector(leading + HANDLE.min(self.coordinate(bounds.size())), 0.0);
        let across = match self {
            Self::Horizontal => Vec2::new(0.0, bounds.height()),
            Self::Vertical => Vec2::new(bounds.width(), 0.0),
        };
        Split {
            leading: Rect::from_min_max(bounds.min, handle_start + across),
            divider: Rect::from_min_max(handle_start, handle_end + across),
            trailing: Rect::from_min_max(handle_end, bounds.max),
        }
    }
}

pub struct Drag {
    axis: Axis,
    offset: f32,
}

impl Drag {
    pub fn begin(axis: Axis, split: &Split, pointer: Vec2) -> Self {
        Self {
            axis,
            offset: axis.coordinate(pointer - split.divider.min),
        }
    }

    pub fn position(&self, bounds: Rect, pointer: Vec2) -> f32 {
        self.axis.coordinate(pointer - bounds.min) - self.offset
    }
}
