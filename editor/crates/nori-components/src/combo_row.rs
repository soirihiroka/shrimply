//! A single focusable selection row. The row activates the value, which anchors the menu.
use crate::{
    Button, Component, Frame, Icon, Label, Role, Theme,
    button::Radius,
    canvas::{FontId, Rect, Stroke, StrokeKind, vec2},
    layout::{FormRow, Item, VALUE_GAP, row, row_content, value_row},
};
use std::hash::Hash;

const MIN_PADDING: f32 = 4.;

fn arrow_size(style: nori_theme::DropdownStyle) -> f32 {
    if matches!(style.placement, nori_theme::DropdownPlacement::OverSelected) {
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
    pub fn preferred_height(&self, theme: &impl Theme, width: f32) -> f32 {
        if self.expanded {
            let split = self.form(theme.dropdown_style(), width);
            if split.extra_height > 0. {
                return split.extra_height
                    + FormRow::control_height(theme).max(FontId::body().line_height() + 12.);
            }
        }
        let label = self.slots(theme.dropdown_style(), Rect::from_xywh(0., 0., width, 30.))[0];
        Label::new(self.button.label)
            .subtitle(self.subtitle)
            .row_height(label.width())
    }

    fn form(&self, style: nori_theme::DropdownStyle, width: f32) -> FormRow {
        let value = FontId::body().semibold().width(self.value).ceil();
        FormRow::measure(
            width,
            self.button.label,
            value + arrow_size(style) + crate::layout::FORM_GAP + 2. * MIN_PADDING,
        )
    }

    fn slots(&self, style: nori_theme::DropdownStyle, slot: Rect) -> [Rect; 4] {
        let title = self.button.label;
        let font = FontId::body();
        let content = if self.expanded {
            slot
        } else {
            row_content(slot)
        };
        let arrow_size = arrow_size(style);
        let gap = if self.expanded || style.trigger_padding.is_some() {
            crate::layout::FORM_GAP
        } else {
            VALUE_GAP
        };
        let (label, trigger, padding) = if self.expanded {
            let [label, trigger] = self.form(style, content.width()).slots(content);
            let available =
                trigger.width() - arrow_size - gap - font.semibold().width(self.value).ceil();
            (label, trigger, (available * 0.5).clamp(MIN_PADDING, 10.))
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
        [label, trigger, value, arrow]
    }
}
impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for ComboRow<'_, A> {
    fn draw(self, ui: &mut Frame<'_, A, T>, slot: Rect) {
        let style = ui.theme.dropdown_style();
        let font = FontId::body();
        let title = self.button.label;
        let action = self.button.action;
        let paired = matches!(style.placement, nori_theme::DropdownPlacement::OverSelected);
        let [label, trigger, value, arrow] = self.slots(style, slot);
        let caption = Label::new(title).subtitle(self.subtitle).font(font);
        let button = if self.expanded {
            caption.paint_row(&ui.painter, label, ui.foreground().alpha_multiply(0.65));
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
                        caption.paint_row(painter, label, color);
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
