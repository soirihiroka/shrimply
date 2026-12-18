//! Mutually exclusive buttons with one Tab stop and arrow-key navigation.
use crate::{
    Button, ButtonStyle, Component, Frame, Icon, Role, Theme,
    button::{ButtonVariant, Radius},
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
        let connected = group_style.is_none() && ui.colors().tonal_surface;
        let gap = if connected {
            2_f32.min(bounds.width() / count as f32)
        } else {
            0.
        };
        let width = (bounds.width() + gap) / count as f32 - gap;
        let slot_at = |i: usize| {
            Rect::from_xywh(
                bounds.left() + i as f32 * (width + gap),
                bounds.top(),
                width,
                bounds.height(),
            )
        };
        let mut slots = ui.scratch.vec();
        if connected && count > 1 {
            slots.extend((0..count).map(slot_at));
            let capture = ui.controls.captured_bounds().map(|r| r.center());
            let timing = ui.theme.button_appearance().spatial_timing;
            for i in 0..count {
                let slot = slot_at(i);
                let pressed = ui.pointer.pressed
                    && ui.is_interactive()
                    && capture.is_some_and(|p| ui.surface_bounds(slot).contains(p));
                let press = ui.group_press(slot, pressed, timing);
                if press > 0. {
                    crate::math::expand_segment(&mut slots, i, press);
                }
            }
        }
        let draw = |ui: &mut Frame<'_, A, T>| {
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
            let inner_r = (radius - padding).max(0.);
            let mut prepared = Vec::with_capacity(count);
            for (index, (button, icon)) in self.items.enumerate() {
                let action = button.action;
                let selected = index == self.selected;
                let mut button = button.role(role).style(ButtonStyle::TEXT);
                if let Some(style) = group_style {
                    if selected && style.active.is_none() {
                        button = button.style(ButtonStyle::PRIMARY);
                    }
                    button = button
                        .radius(Radius::Fixed(inner_r))
                        .font(FontId::body().semibold());
                } else {
                    if connected {
                        button = button.variant(ButtonVariant::Connected);
                    }
                    button = button.selected(selected);
                }
                prepared.push((button.leading(icon), action, selected));
            }
            let show_labels = self.tabs
                && prepared
                    .iter()
                    .all(|(b, _, _)| b.preferred_width() <= width);
            let mut group = None;
            for (index, (content, action, selected)) in prepared.into_iter().enumerate() {
                let slot = slots.get(index).copied().unwrap_or_else(|| slot_at(index));
                if let Some(style) = group_style
                    && selected
                    && let Some(fill) = style.active
                    && ui.is_visible_padded(slot, 6.0)
                {
                    let r = inner_r;
                    ui.painter.offset_shadows(
                        slot,
                        r,
                        Color::<f32>::BLACK,
                        &[(0., 1., 3., 0.07), (0., 2., 6., 0.03)],
                    );
                    ui.painter.rect_filled(slot, r, fill);
                }
                if show_labels {
                    ui.draw(content, slot);
                } else {
                    ui.draw(content.icon_only(), slot);
                }
                ui.group_member(&mut group, action, selected);
            }
        };
        if connected {
            // The outer clip rounds only the two ends. Each segment animates
            // its own inner corners, including the ripple and focus outline.
            ui.with_rounded_clip(bounds, bounds.height() * 0.5, draw);
        } else {
            draw(ui);
        }
    }
}
