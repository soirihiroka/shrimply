//! A two-pane navigation container. The preferred width is preserved through
//! compact sizes, including when the user has dragged the divider.
use crate::{
    Frame, Theme,
    canvas::{Color, Rect, sp},
};
use nori::split::{Axis, Split};
use std::hash::Hash;

/// Shared settings navigation metrics in scaled points.
pub mod settings {
    pub const SIDEBAR_MIN: f32 = 210.;
    pub const SIDEBAR_MAX: f32 = 244.;
    pub const SIDEBAR_FRACTION: f32 = 0.25;
    pub const COLLAPSE_WIDTH: f32 = 550.;
}

/// AppKit's thin split accepts two points on either side of its one-point divider.
pub fn divider_hit_bounds(split: &Split, glass: bool, touch: bool) -> Rect {
    if touch {
        let size = split.divider.size() + split.axis.vector(48., 0.);
        return Rect::from_center_size(split.divider.center(), size.min(split.bounds().size()));
    }
    if !glass {
        return split.hit_bounds();
    }
    Rect::from_min_max(
        split.divider.min - split.axis.vector(3., 0.),
        split.divider.max + split.axis.vector(2., 0.),
    )
}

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
    /// The list keeps its full width while the reveal clip moves.
    pub leading_content: Rect,
    pub compact: bool,
    pub overlay: bool,
    reveal: f32,
}

/// Retain the current page across breakpoint changes. A new narrow view
/// starts with its index. Resizing an open detail keeps that detail visible.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum NavigationPage {
    #[default]
    Sidebar,
    Detail,
    Both,
}

impl SplitView {
    /// The preferred sidebar takes a fraction of the unscaled allocation.
    pub fn settings(width: f32) -> Self {
        let minimum = sp(settings::SIDEBAR_MIN).ceil();
        let preferred = (width * settings::SIDEBAR_FRACTION).floor();
        Self::new(minimum, sp(settings::COLLAPSE_WIDTH) - minimum)
            .width(preferred.min(sp(settings::SIDEBAR_MAX).ceil()))
    }

    pub fn fits(self, bounds: Rect) -> bool {
        bounds.width() > self.minimum + self.content_minimum
    }

    /// Show both panes when they fit, otherwise slide between full-width pages.
    pub fn navigate<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        page: &mut NavigationPage,
        slide: &mut crate::NavigationSlide,
        draw: impl FnMut(&mut Frame<'_, A, T>, Option<Rect>, Option<Rect>),
    ) {
        self.navigate_with_back(ui, bounds, page, slide, None, draw);
    }

    pub fn navigate_with_back<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        page: &mut NavigationPage,
        slide: &mut crate::NavigationSlide,
        back: Option<crate::modal::BackPreview>,
        mut draw: impl FnMut(&mut Frame<'_, A, T>, Option<Rect>, Option<Rect>),
    ) {
        if self.fits(bounds) {
            *page = NavigationPage::Both;
            slide.settle(false);
            let split = self.resolve(bounds).split;
            draw(ui, Some(split.leading), Some(split.trailing));
            ui.sidebar_divider(split.leading);
            return;
        }
        if *page == NavigationPage::Both {
            *page = NavigationPage::Detail;
            slide.settle(true);
        }
        slide.show_with_back(
            ui,
            bounds,
            *page == NavigationPage::Detail,
            back,
            |ui, detail| {
                draw(ui, (!detail).then_some(bounds), detail.then_some(bounds));
            },
        );
    }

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
        let mut split = Split::new(
            Axis::Horizontal,
            bounds,
            (width * self.reveal).round(),
            [0.; 2],
        );
        if overlay && self.reveal > 0. {
            // Slide the fully laid-out drawer past the edge without reflowing its rows.
            split.leading.min.x = split.leading.max.x - width;
        }
        if overlay || self.reveal == 0. {
            split.trailing = bounds;
        }
        let mut leading_content = split.leading;
        leading_content.min.x = leading_content.right() - width;
        Panes {
            leading_content,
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

    /// Paint after the detail pane so navigation glass sees the real backdrop.
    pub fn paint_sidebar<A: Copy + Eq + Hash, T: Theme>(&self, ui: &mut Frame<'_, A, T>) {
        let bg = ui.colors().sidebar;
        if self.reveal > 0.
            && !self.overlay
            && crate::scrollbar::paint_edge_blur(
                &ui.painter,
                &ui.theme,
                ui.controls.safe_area.background(self.split.leading),
                crate::scroll_effect::Edge::Left,
                bg,
                crate::ScrollEdgeStyle::Hard,
                1.,
            )
        {
            return;
        }
        self.paint(ui, bg);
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
                ui.controls.safe_area.background(self.split.trailing),
                0.,
                Color::<f32>::BLACK.alpha_multiply(0.25 * self.reveal),
            );
        }
        ui.painter.rect_filled(
            ui.controls.safe_area.background(self.split.leading),
            0.,
            background,
        );
    }
}
