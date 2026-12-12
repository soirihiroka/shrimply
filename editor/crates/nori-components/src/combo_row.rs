//! A single focusable selection row. The row activates the value, which anchors the menu.
use crate::{
    Button, Component, Frame, Icon, Label, Role, Theme,
    button::Radius,
    canvas::{FontId, Rect, Stroke, StrokeKind, vec2},
    layout::{Item, VALUE_GAP, row, row_content, value_row},
};
use std::hash::Hash;

#[must_use]
pub struct ComboRow<'a, A> {
    button: Button<'a, A>,
    subtitle: &'a str,
    expanded: bool,
    value: &'a str,
}
impl<'a, A> ComboRow<'a, A> {
    pub fn new(title: &'a str, value: &'a str, action: A) -> Self {
        Self {
            button: Button::new(title, action)
                .role(Role::ComboBox)
                .radius(Radius::Fixed(0.)),
            value,
            subtitle: "",
            expanded: false,
        }
    }
    pub fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = subtitle;
        self
    }
    /// Fill the remaining space after a form label with the selector.
    pub fn expanded(mut self) -> Self {
        self.expanded = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.button = self.button.disabled(disabled);
        self
    }
}
impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for ComboRow<'_, A> {
    fn draw(self, ui: &mut Frame<'_, A, T>, slot: Rect) {
        let style = ui.theme.dropdown_style();
        let font = FontId::body();
        let title = self.button.label;
        let action = self.button.action;
        let content = if self.expanded {
            slot
        } else {
            row_content(slot)
        };
        let paired = matches!(style.placement, nori_theme::DropdownPlacement::OverSelected);
        let arrow_size = if paired { 20. } else { Icon::SIZE };
        let gap = if self.expanded || style.trigger_padding.is_some() {
            6.
        } else {
            VALUE_GAP
        };
        let (label, trigger, padding) = if self.expanded {
            let [label, trigger] = crate::layout::form_row(content, title);
            let available =
                trigger.width() - arrow_size - gap - font.semibold().width(self.value).ceil();
            (label, trigger, (available * 0.5).clamp(4., 10.))
        } else {
            let padding = style.trigger_padding.unwrap_or_default();
            let [label, trigger] = value_row(
                content,
                title,
                self.subtitle,
                font.width(self.value).ceil(),
                arrow_size + gap + 2. * padding,
            );
            (label, trigger, padding)
        };
        let [value, arrow] = row(
            trigger.outset(vec2(-padding, 0.)),
            gap,
            [
                Item::stretch(vec2(0., trigger.height())),
                Item::square(arrow_size),
            ],
        );
        let caption = Label::new(title).subtitle(self.subtitle).font(font);
        let button = if self.expanded {
            caption.paint(&ui.painter, label, ui.foreground().alpha_multiply(0.65));
            self.button
                .style(crate::ButtonStyle::SURFACE)
                .radius(Radius::Fixed(9.))
        } else {
            self.button
        };
        ui.with_activation_area(action, slot, |ui| {
            button.draw_with(
                ui,
                if self.expanded { trigger } else { slot },
                |painter, _, color| {
                    if style.trigger_padding.is_some() && !self.expanded {
                        painter.rect_filled(trigger, style.row_radius, style.surface);
                        painter.rect_stroke(
                            trigger,
                            style.row_radius,
                            Stroke::new(1., style.border),
                            StrokeKind::Inside,
                        );
                    }
                    if !self.expanded {
                        caption.paint(painter, label, color);
                    }
                    painter.system_text_ellipsized(
                        value,
                        self.value,
                        if self.expanded { font.semibold() } else { font },
                        color,
                    );
                    if paired {
                        painter.circle_filled(
                            arrow.center(),
                            arrow.width() * 0.5,
                            color.alpha_multiply(0.08),
                        );
                        for (name, dy) in [("pan-up-symbolic", -3.), ("pan-down-symbolic", 3.)] {
                            crate::icon(
                                painter,
                                name,
                                Rect::from_center_size(
                                    arrow.center() + vec2(0., dy),
                                    vec2(12., 12.),
                                ),
                                color,
                            );
                        }
                    } else {
                        crate::icon(painter, "pan-down-symbolic", arrow, color);
                    }
                },
            )
        });
        ui.set_dropdown_anchor(
            action,
            if paired { value } else { trigger },
            arrow,
            self.value,
        );
    }
}
