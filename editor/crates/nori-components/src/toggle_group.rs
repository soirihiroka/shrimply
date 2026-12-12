//! Mutually exclusive buttons with one Tab stop and arrow-key navigation.
use crate::{Button, ButtonStyle, Component, Frame, Icon, Role, Theme, canvas::Rect};
use crate::{
    button::Radius,
    canvas::{Color, FontId, ika_rect, vec2},
};
use std::hash::Hash;

pub struct ToggleGroup<I> {
    items: I,
    selected: usize,
    tabs: bool,
}

impl<I> ToggleGroup<I> {
    pub fn new(items: I, selected: usize) -> Self {
        Self {
            items,
            selected,
            tabs: false,
        }
    }

    /// Show labels when they fit, preserving the accessible names when collapsed.
    pub fn tabs(mut self) -> Self {
        self.tabs = true;
        self
    }
}

impl<'a, A, T, I> Component<A, T> for ToggleGroup<I>
where
    A: Copy + Eq + Hash + 'a,
    T: Theme,
    I: ExactSizeIterator<Item = (Button<'a, A>, Icon<'a>)>,
{
    fn draw(self, ui: &mut Frame<'_, A, T>, bounds: Rect) {
        if self.items.len() == 0 {
            return;
        }
        let colors = ui.theme.toggle_group_colors();
        let radius = ui.theme.button_appearance().radius;
        let padding = 3_f32.min(bounds.size().min_element() * 0.5);
        let bounds = if let Some((bg, _)) = colors {
            ui.painter.rect_filled(bounds, radius, bg);
            bounds.outset(vec2(-padding, -padding))
        } else {
            bounds
        };
        let width = bounds.width() / self.items.len() as f32;
        let role = if self.tabs {
            Role::Tab
        } else {
            Role::RadioButton
        };
        let mut group = None;
        for (index, (button, icon)) in self.items.enumerate() {
            let action = button.action;
            let slot = Rect::from_xywh(
                bounds.left() + index as f32 * width,
                bounds.top(),
                width,
                bounds.height(),
            );
            let selected = index == self.selected;
            let mut button = button.role(role).style(ButtonStyle::TEXT);
            if let Some((_, active)) = colors {
                let radius = (radius - padding).max(0.);
                if selected {
                    for (offset, blur, alpha) in [(1., 3., 0.07), (2., 6., 0.03)] {
                        ui.painter.canvas().outer_shadow(
                            ika_rect(slot),
                            radius,
                            offset,
                            blur,
                            Color::<f32>::BLACK.alpha_multiply(alpha),
                        );
                    }
                    ui.painter.rect_filled(slot, radius, active);
                }
                button = button
                    .radius(Radius::Fixed(radius))
                    .font(FontId::body().semibold());
            } else {
                button = button.selected(selected);
            }
            let content = button.leading(icon);
            if self.tabs && content.preferred_width() <= width {
                ui.draw(content, slot);
            } else {
                ui.draw(content.icon_only(), slot);
            }
            if let Some(target) = ui.last_target(action)
                && !target.disabled
            {
                target.selected = selected;
                target.group = Some(*group.get_or_insert(action));
            }
        }
    }
}
