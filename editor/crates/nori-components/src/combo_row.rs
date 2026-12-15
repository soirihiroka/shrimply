//! A single focusable selection row. The row activates the value, which anchors the menu.
use crate::{
    Button, ButtonStyle, Component, Frame, Icon, Label, Role, Theme,
    button::Radius,
    canvas::{FontId, Rect, vec2},
    icon,
    layout::{FORM_GAP, FormRow, VALUE_GAP, row_content, split_trailing, value_row},
    math::square_at,
};
use nori_theme::{DropdownPlacement, DropdownStyle};
use std::hash::Hash;

const MIN_PADDING: f32 = 4.;

fn arrow_size(style: DropdownStyle) -> f32 {
    if matches!(style.placement, DropdownPlacement::OverSelected) {
        20.
    } else {
        Icon::SIZE
    }
}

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

    crate::setters!(subtitle: &'a str);
    crate::setters!(flag
        /// Fill the remaining space after a form label with the selector.
        expanded
    );

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.button = self.button.disabled(disabled);
        self
    }

    pub fn preferred_height(&self, theme: &impl Theme, width: f32) -> f32 {
        let style = theme.dropdown_style();
        if self.expanded {
            let split = self.form(
                style,
                width,
                FontId::body().semibold().width(self.value).ceil(),
            );
            if split.extra_height > 0. {
                return split.extra_height
                    + FormRow::control_height(theme).max(FontId::body().line_height() + 12.);
            }
        }
        let label = self.slots(style, Rect::from_xywh(0., 0., width, 30.))[0];
        Label::new(self.button.label)
            .subtitle(self.subtitle)
            .row_height(label.width())
    }

    fn form(&self, style: DropdownStyle, width: f32, value_width: f32) -> FormRow {
        FormRow::measure(
            width,
            self.button.label,
            value_width + arrow_size(style) + FORM_GAP + 2. * MIN_PADDING,
        )
    }

    fn slots(&self, style: DropdownStyle, slot: Rect) -> [Rect; 4] {
        let font = FontId::body();
        let arrow = arrow_size(style);
        let gap = if self.expanded || style.trigger_padding.is_some() {
            FORM_GAP
        } else {
            VALUE_GAP
        };
        let (label, trigger, padding) = if self.expanded {
            let value_width = font.semibold().width(self.value).ceil();
            let [label, trigger] = self.form(style, slot.width(), value_width).slots(slot);
            let available = trigger.width() - arrow - gap - value_width;
            (label, trigger, (available * 0.5).clamp(MIN_PADDING, 10.))
        } else {
            let padding = style.trigger_padding.unwrap_or_default();
            let [label, trigger] = value_row(
                row_content(slot),
                self.button.label,
                self.subtitle,
                font.width(self.value).ceil(),
                arrow + gap + 2. * padding,
            );
            (label, trigger, padding)
        };
        let [value, arrow] = split_trailing(trigger, padding, gap, arrow);
        [label, trigger, value, arrow]
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for ComboRow<'_, A> {
    fn draw(self, ui: &mut Frame<'_, A, T>, slot: Rect) {
        let style = ui.theme.dropdown_style();
        let font = FontId::body();
        let action = self.button.action;
        let paired = matches!(style.placement, DropdownPlacement::OverSelected);
        let [label, trigger, value, arrow] = self.slots(style, slot);
        let caption = Label::new(self.button.label)
            .subtitle(self.subtitle)
            .font(font);
        let button = if self.expanded {
            if ui.is_visible(label) {
                caption.paint_row(&ui.painter, label, ui.foreground().alpha_multiply(0.65));
            }
            self.button
                .style(ButtonStyle::SURFACE)
                .radius(crate::text_field::entry_radius(
                    &ui.theme,
                    Radius::Fixed(9.),
                ))
        } else {
            self.button
        };
        ui.with_activation_area(action, slot, |ui| {
            button.draw_with(
                ui,
                if self.expanded { trigger } else { slot },
                |painter, _, color| {
                    if style.trigger_padding.is_some() && !self.expanded {
                        painter.rect_bordered(
                            trigger,
                            style.row_radius,
                            style.surface,
                            style.border,
                        );
                    }
                    if !self.expanded {
                        caption.paint_row(painter, label, color);
                    }
                    painter.draw_ellipsized(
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
                            icon(
                                painter,
                                name,
                                square_at(arrow.center() + vec2(0., dy), 12.),
                                color,
                            );
                        }
                    } else {
                        icon(painter, "pan-down-symbolic", arrow, color);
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
