use panko_geometry::Vec2;
use winit::window::ResizeDirection;

/// Hit geometry in logical pixels. The same bands drive the cursor and drag.
#[derive(Clone, Copy)]
pub struct ResizeBorder {
    width: f32,
    corner_extent: f32,
}

impl ResizeBorder {
    pub fn new(width: f32) -> Self {
        assert!(
            width.is_finite() && width > 0.0,
            "Resize border must have a positive width"
        );
        Self {
            width,
            corner_extent: width,
        }
    }

    pub fn corner_extent(mut self, extent: f32) -> Self {
        assert!(extent.is_finite(), "Resize corner extent must be finite");
        self.corner_extent = extent.max(self.width);
        self
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn width(self) -> f32 {
        self.width
    }

    pub fn direction(self, point: Vec2, content: Vec2, gutter: f32) -> Option<ResizeDirection> {
        use ResizeDirection::*;
        let gutter = gutter.min(self.width);
        let far = content - point;
        if point.min_element() < -gutter || far.min_element() < -gutter {
            return None;
        }
        let edge = (self.width - gutter).max(0.0);
        let corner = self.corner_extent;
        Some(if point.x < edge {
            if point.y < corner {
                NorthWest
            } else if far.y <= corner {
                SouthWest
            } else {
                West
            }
        } else if far.x <= edge {
            if point.y < corner {
                NorthEast
            } else if far.y <= corner {
                SouthEast
            } else {
                East
            }
        } else if point.y < edge {
            if point.x < corner {
                NorthWest
            } else if far.x <= corner {
                NorthEast
            } else {
                North
            }
        } else if far.y <= edge {
            if point.x < corner {
                SouthWest
            } else if far.x <= corner {
                SouthEast
            } else {
                South
            }
        } else {
            return None;
        })
    }
}
