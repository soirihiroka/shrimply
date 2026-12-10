//! Component layout backed by Ika's flex engine.
pub use nori::adaptive::{Item, ResolvedSidebar, Sidebar, aligned_row, column, row, stack};
use panko_geometry::Rect;

#[derive(Clone, Copy)]
pub enum Direction {
    Row,
    Column,
}

pub struct Stack {
    direction: Direction,
    spacing: f32,
}

impl Stack {
    pub fn new(direction: Direction) -> Self {
        Self {
            direction,
            spacing: 0.0,
        }
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    pub fn resolve<const N: usize>(self, bounds: Rect, items: [Item; N]) -> [Rect; N] {
        match self.direction {
            Direction::Row => row(bounds, self.spacing, items),
            Direction::Column => column(bounds, self.spacing, items),
        }
    }
}
