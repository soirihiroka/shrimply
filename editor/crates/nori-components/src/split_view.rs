//! A two-pane navigation container. The preferred width is preserved through
//! compact sizes, including when the user has dragged the divider.
use crate::{
    Frame, Theme,
    canvas::{Color, Rect},
};
use nori::split::{Axis, Split};
use std::hash::Hash;

#[derive(Clone, Copy)]
pub struct SplitView {
    minimum: f32,
    content_minimum: f32,
    preferred: f32,
    rail: Option<f32>,
    reveal: f32,
}

pub struct Panes {
    pub split: Split,
    pub compact: bool,
    pub overlay: bool,
    reveal: f32,
}

impl SplitView {
    pub const fn new(minimum: f32, content_minimum: f32) -> Self {
        Self {
            minimum,
            content_minimum,
            preferred: minimum,
            rail: None,
            reveal: 1.,
        }
    }
    pub fn width(mut self, width: f32) -> Self {
        self.preferred = width;
        self
    }
    /// Keep navigation as a narrow rail when the expanded sidebar cannot fit.
    /// With no rail the sidebar opens above the content as a dismissible sheet.
    pub const fn rail(mut self, width: f32) -> Self {
        self.rail = Some(width);
        self
    }
    pub fn reveal(mut self, progress: f32) -> Self {
        self.reveal = progress.clamp(0., 1.);
        self
    }
    pub fn resolve(self, bounds: Rect) -> Panes {
        let available = Axis::Horizontal.available(bounds);
        let compact = available < self.minimum + self.content_minimum;
        let overlay = compact && self.rail.is_none();
        let width = if compact {
            self.rail
                .unwrap_or_else(|| self.preferred.max(self.minimum).min(bounds.width() * 0.75))
        } else {
            self.preferred
                .clamp(self.minimum, available - self.content_minimum)
        };
        let mut split = Axis::Horizontal.split(bounds, (width * self.reveal).round(), [0.; 2]);
        if overlay || self.reveal == 0. {
            split.trailing = bounds;
        }
        Panes {
            split,
            compact,
            overlay,
            reveal: self.reveal,
        }
    }
}

impl Panes {
    pub fn handle(&self) -> Option<&Split> {
        (!self.compact && self.reveal == 1.).then_some(&self.split)
    }

    pub fn dismiss_at(&self, point: crate::canvas::Vec2) -> bool {
        self.overlay && self.split.trailing.contains(point) && !self.split.leading.contains(point)
    }

    pub fn paint<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        background: Color,
    ) {
        if self.reveal == 0. {
            return;
        }
        if self.overlay {
            ui.painter.rect_filled(
                self.split.trailing,
                0.,
                Color::<f32>::BLACK.alpha_multiply(0.25 * self.reveal),
            );
        }
        let mut fill = self.split.leading;
        if !self.overlay {
            fill.max.x = self.split.trailing.left();
        }
        ui.painter.rect_filled(fill, 0., background);
    }
}
