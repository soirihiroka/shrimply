//! Mutually exclusive buttons with one Tab stop and arrow-key navigation.
use crate::{
    Button, ButtonStyle, Component, Frame, Icon, Role, Theme,
    button::Radius,
    canvas::{Color, FontId, Rect},
    math::inset_xy,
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

    crate::setters!(flag
        /// Show labels when they fit, preserving the accessible names when collapsed.
        tabs
    );
}

impl<'a, A, T, I> Component<A, T> for ToggleGroup<I>
where
    A: Copy + Eq + Hash + 'a,
    T: Theme,
    I: ExactSizeIterator<Item = (Button<'a, A>, Icon<'a>)>,
{
    fn draw(self, ui: &mut Frame<'_, A, T>, bounds: Rect) {
        let count = self.items.len();
        if count == 0 {
            return;
        }
        let group_style = ui.theme.toggle_group_style();
        let radius = ui.theme.button_appearance().radius;
        let padding = if group_style.is_some_and(|s| s.separator.is_some()) {
            0.
        } else {
            3_f32.min(bounds.size().min_element() * 0.5)
        };
        let bounds = if let Some(style) = group_style {
            ui.painter.rect_filled(bounds, radius, style.track);
            inset_xy(bounds, padding, padding)
        } else {
            bounds
        };
        let width = bounds.width() / count as f32;
        let role = if self.tabs {
            Role::Tab
        } else {
            Role::RadioButton
        };
        if let Some(sep) = group_style.and_then(|s| s.separator) {
            let inset = (bounds.height() * 0.22).min(5.);
            for index in 1..count {
                if index == self.selected || index - 1 == self.selected {
                    continue;
                }
                let x = (bounds.left() + index as f32 * width).round();
                ui.painter.rect_filled(
                    Rect::from_xywh(x, bounds.top() + inset, 1., bounds.height() - 2. * inset),
                    0.,
                    sep,
                );
            }
        }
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
            if let Some(style) = group_style {
                let r = (radius - padding).max(0.);
                if selected {
                    if let Some(fill) = style.active {
                        if ui.is_visible_padded(slot, 6.0) {
                            ui.painter.offset_shadows(
                                slot,
                                r,
                                Color::<f32>::BLACK,
                                &[(0., 1., 3., 0.07), (0., 2., 6., 0.03)],
                            );
                            ui.painter.rect_filled(slot, r, fill);
                        }
                    } else {
                        button = button.style(ButtonStyle::PRIMARY);
                    }
                }
                button = button
                    .radius(Radius::Fixed(r))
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
