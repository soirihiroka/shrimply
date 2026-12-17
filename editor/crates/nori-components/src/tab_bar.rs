//! Single-line tabs with a trailing overflow menu.
use crate::{
    Button, ButtonColor, ButtonStyle, Frame, Icon, Role, Theme,
    canvas::{FontId, Rect},
    layout::overflow_row,
};
use std::hash::Hash;

/// Retains only the folded keys so the host can open its usual menu on demand.
pub struct TabBar<K> {
    pub overflow: Vec<K>,
}

impl<K> Default for TabBar<K> {
    fn default() -> Self {
        Self {
            overflow: Vec::new(),
        }
    }
}

impl<K: Copy + Eq> TabBar<K> {
    /// Keys must be unique. The selected tab gets priority when space is tight.
    /// The menu button is the last focus target and appears only for folded tabs.
    pub fn show<'a, A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        tabs: impl IntoIterator<Item = (K, &'a str)>,
        selected: K,
        action: impl Fn(K) -> A,
        more: Button<'_, A>,
    ) {
        self.overflow.clear();
        if bounds.size().min_element() <= 0. {
            return;
        }
        let side = bounds.height();
        let font = FontId::body();
        let mut items = ui.scratch.vec();
        let mut widths = ui.scratch.vec();
        let mut priority = None;
        for (key, label) in tabs {
            if key == selected {
                priority = Some(items.len());
            }
            widths.push(crate::button::label_width(label, font).max(side));
            items.push((key, label));
        }
        let (slots, menu) = overflow_row(bounds, &widths, side, priority);
        let mut group = None;
        for (&(key, label), slot) in items.iter().zip(slots) {
            let Some(slot) = slot else {
                self.overflow.push(key);
                continue;
            };
            let id = action(key);
            let active = key == selected;
            let mut tab = Button::new(label, id)
                .font(font)
                .style(ButtonStyle::TEXT)
                .role(Role::Tab)
                .tooltip(label)
                .selected(active);
            if active {
                tab = tab.color(ButtonColor::Primary);
                let inset = 4_f32.min(slot.width() * 0.25);
                let thickness = 3_f32.min(slot.height());
                ui.painter.rect_filled(
                    Rect::from_xywh(
                        slot.left() + inset,
                        slot.bottom() - thickness,
                        slot.width() - 2. * inset,
                        thickness,
                    ),
                    thickness / 2.,
                    ui.colors().primary,
                );
            }
            ui.draw(tab, slot);
            ui.group_member(&mut group, id, active);
        }
        if let Some(slot) = menu {
            let label = more.label;
            let id = more.action;
            ui.draw(
                more.style(ButtonStyle::TEXT)
                    .tooltip(label)
                    .child(Icon::new("view-more-horizontal-symbolic")),
                slot,
            );
            ui.set_dropdown_anchor(id, slot, slot, None);
        }
    }
}
