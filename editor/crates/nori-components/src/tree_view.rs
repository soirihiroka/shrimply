use crate::{
    Button, ButtonStyle, Frame, Role, ScrollView, Theme, VirtualList,
    button::Radius,
    canvas::{Color, FontId, Rect, Vec2, vec2},
    icon,
    math::{clipped, is_empty},
};
use std::hash::Hash;

pub const ROW_HEIGHT: f32 = 26.0;

#[derive(Clone, Copy)]
pub struct RowState {
    pub hovered: bool,
    pub focused: bool,
    pub selected: bool,
    pub foreground: Color,
}

#[must_use]
pub struct TreeRow<'a, A> {
    pub label: &'a str,
    pub depth: usize,
    pub expanded: Option<bool>,
    pub selected: bool,
    pub highlighted: bool,
    pub toggle: Option<A>,
    pub select: Option<A>,
}

impl<'a, A> TreeRow<'a, A> {
    pub fn new(label: &'a str, depth: usize) -> Self {
        Self {
            label,
            depth,
            expanded: None,
            selected: false,
            highlighted: false,
            toggle: None,
            select: None,
        }
    }

    crate::setters!(
        expanded: Option<bool>,
        selected: bool,
        highlighted: bool,
    );

    crate::setters!(some toggle: A, select: A);

    pub fn label_left(depth: usize, bounds: Rect) -> f32 {
        bounds.left() + (depth as f32 * 14.0 + 5.0).min((bounds.width() - 40.0).max(0.0)) + 16.
    }
}

#[derive(Clone, Copy)]
pub struct TreeRowSlot {
    pub rect: Rect,
    radius: Radius,
}

impl TreeRowSlot {
    pub fn draw<A: Copy + Eq + Hash, T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        row: TreeRow<'_, A>,
    ) -> RowState {
        let label = row.label;
        self.draw_with(frame, row, |frame, area, state| {
            frame.painter.text_ellipsized(
                area,
                label,
                FontId::proportional(12.0),
                state.foreground,
            );
        })
    }

    pub fn draw_with<A: Copy + Eq + Hash, T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        row: TreeRow<'_, A>,
        paint: impl FnOnce(&mut Frame<'_, A, T>, Rect, RowState),
    ) -> RowState {
        let rect = self.rect;
        let label_left = TreeRow::<A>::label_left(row.depth, rect).min(rect.right());
        let mut hovered = false;
        let mut focused = false;
        let mut foreground = frame.colors().on_surface;
        let mut effects = None;
        let mut row_icon = None;
        if let Some(action) = row.select {
            let state = frame.control_state(action, rect, row.selected, false);
            hovered |= state.hovered;
            focused |= state.focused;
            let button = Button::new(row.label, action)
                .role(Role::ListBoxOption)
                .style(ButtonStyle::TEXT)
                .radius(self.radius)
                .selected(row.selected);
            let (_, fg, fx) = frame.paint_button(button, rect);
            foreground = fg;
            effects = Some(fx);
        }
        if row.highlighted && !hovered && !row.selected {
            let radius = match self.radius {
                Radius::Style => frame
                    .theme
                    .button_appearance()
                    .radius
                    .min(rect.height() * 0.5),
                Radius::Full => rect.height() * 0.5,
                Radius::Fixed(r) => r,
            };
            frame
                .painter
                .rect_filled(rect, radius, foreground.alpha_multiply(0.08));
        }
        if let Some(open) = row.expanded {
            let symbol = if open {
                "pan-down-symbolic"
            } else {
                "pan-end-symbolic"
            };
            let arrow_center = vec2(label_left - 10., rect.center().y);
            let icon_rect = Rect::from_center_size(arrow_center, Vec2::splat(12.0));
            if let Some(action) = row.toggle {
                let target = if row.select.is_some() {
                    let side = rect.height().min(20.0);
                    clipped(
                        Rect::from_center_size(arrow_center, Vec2::splat(side)),
                        Some(rect),
                    )
                } else {
                    rect
                };
                let state = frame.control_state(action, target, false, false);
                hovered |= state.hovered;
                focused |= state.focused;
                let radius = if row.select.is_some() {
                    Radius::Full
                } else {
                    self.radius
                };
                let button = Button::new(row.label, action)
                    .role(Role::DisclosureTriangle)
                    .style(ButtonStyle::TEXT)
                    .radius(radius)
                    .selected(open);
                let (_, fg, fx) = frame.paint_button(button, target);
                if row.select.is_some() {
                    frame.with_button_effects(fx, |frame| {
                        icon(&frame.painter, symbol, icon_rect, fg);
                    });
                } else {
                    foreground = fg;
                    effects = Some(fx);
                    row_icon = Some((symbol, icon_rect));
                }
            } else {
                row_icon = Some((symbol, icon_rect));
            }
        }
        let area = Rect::from_xywh(
            label_left,
            rect.top(),
            (rect.right() - label_left - 4.).max(0.0),
            rect.height(),
        );
        let state = RowState {
            hovered,
            focused,
            selected: row.selected,
            foreground,
        };
        let draw_content = |frame: &mut Frame<'_, A, T>| {
            if let Some((symbol, icon_rect)) = row_icon {
                icon(&frame.painter, symbol, icon_rect, state.foreground);
            }
            paint(frame, area, state);
        };
        if let Some(fx) = effects {
            frame.with_button_effects(fx, draw_content);
        } else {
            draw_content(frame);
        }
        state
    }
}

/// Virtualized, disclosure-capable tree list using each theme's native button feedback.
#[must_use]
pub struct TreeView {
    row_height: f32,
    row_gap: f32,
    radius: Radius,
    scroll_container: bool,
}

impl Default for TreeView {
    fn default() -> Self {
        Self::new()
    }
}

impl TreeView {
    pub fn new() -> Self {
        Self {
            row_height: ROW_HEIGHT,
            row_gap: 0.0,
            radius: Radius::Style,
            scroll_container: true,
        }
    }

    crate::setters!(row_height: f32, row_gap: f32, radius: Radius);

    /// Draw rows without wrapping in a new `ScrollView`, for trees embedded in an outer scroll view.
    pub fn embedded(mut self) -> Self {
        self.scroll_container = false;
        self
    }

    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        scroll: &mut VirtualList,
        count: usize,
        mut render: impl FnMut(&mut Frame<'_, A, T>, usize, TreeRowSlot),
    ) {
        if is_empty(bounds) {
            if self.scroll_container {
                scroll.detach();
            } else {
                scroll.set_extent(0.0, 0.0);
            }
            return;
        }
        let mut draw_rows = |frame: &mut Frame<'_, A, T>,
                             scroll: &mut VirtualList,
                             content: Rect| {
            for (index, rect) in scroll.cells(content, count, self.row_height, self.row_gap, 0.0) {
                render(
                    frame,
                    index,
                    TreeRowSlot {
                        rect,
                        radius: self.radius,
                    },
                );
            }
        };
        if self.scroll_container {
            ScrollView::new(bounds)
                .scrolled(scroll)
                .clip(frame, |frame, content| draw_rows(frame, scroll, content));
            ScrollView::new(bounds).overlay(frame, scroll);
        } else {
            frame.with_clip(bounds, |frame| draw_rows(frame, scroll, bounds));
        }
    }
}
