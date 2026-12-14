//! Vertical rail of square tool buttons and horizontal section dividers.
use crate::{Button, ButtonStyle, Frame, Theme, canvas::Rect};
use std::hash::Hash;

#[derive(Clone, Copy, Debug)]
pub struct ToolRail {
    x: f32,
    top: f32,
    y: f32,
}

impl ToolRail {
    pub const BUTTON: f32 = 32.0;
    pub const GAP: f32 = 4.0;
    pub const DIVIDER: f32 = 1.0;
    pub const WIDTH: f32 = Self::BUTTON + 2.0 * Self::GAP;

    /// Anchor to the trailing edge so reveal animations slide instead of squishing.
    pub fn new(bounds: Rect) -> Self {
        Self::section(bounds, false)
    }

    /// Start a continuation section immediately after a previous section's trailing gap.
    pub fn section(bounds: Rect, divider: bool) -> Self {
        Self {
            x: Self::column_x(bounds),
            top: bounds.top(),
            y: bounds.top() + if divider { 0.0 } else { Self::GAP },
        }
    }

    pub const fn height_for(slots: usize, dividers: usize) -> f32 {
        Self::GAP
            + (Self::BUTTON + Self::GAP) * slots as f32
            + (Self::DIVIDER + Self::GAP) * dividers as f32
    }

    pub const fn section_height(count: usize, divider: bool) -> f32 {
        if divider {
            Self::height_for(count, 1) - Self::GAP
        } else {
            Self::height_for(count, 0)
        }
    }

    pub fn button<'a, A>(label: &'a str, action: A) -> Button<'a, A> {
        Button::new(label, action)
            .tooltip(label)
            .style(ButtonStyle::TOOL)
    }

    pub fn slot_at(bounds: Rect, y: f32) -> Rect {
        Rect::from_xywh(
            Self::column_x(bounds),
            bounds.top() + y,
            Self::BUTTON,
            Self::BUTTON,
        )
    }

    pub fn slot(&mut self) -> Rect {
        let rect = Rect::from_xywh(self.x, self.y, Self::BUTTON, Self::BUTTON);
        self.y += Self::BUTTON + Self::GAP;
        rect
    }

    pub fn divider_rect(&mut self) -> Rect {
        let rect = Rect::from_xywh(self.x, self.y, Self::BUTTON, Self::DIVIDER);
        self.y += Self::DIVIDER + Self::GAP;
        rect
    }

    pub fn divider<A: Copy + Eq + Hash, T: Theme>(&mut self, ui: &Frame<'_, A, T>) {
        ui.divider(self.divider_rect(), false);
    }

    pub fn height(&self) -> f32 {
        self.y - self.top
    }

    fn column_x(bounds: Rect) -> f32 {
        bounds.right() - Self::WIDTH + Self::GAP
    }
}
