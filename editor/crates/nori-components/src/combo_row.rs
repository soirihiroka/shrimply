//! A single focusable selection row. The row activates the value, which anchors the menu.
use crate::{
    Button, ButtonStyle, Component, Frame, Icon, Label, Role, Theme,
    button::Radius,
    canvas::{FontId, Rect, Stroke, vec2},
    icon,
    layout::{FORM_GAP, FormRow, VALUE_GAP, row_content, split_trailing, value_row},
};
use nori_theme::{DropdownStyle, GlassControlSize};
use std::hash::Hash;

const MIN_PADDING: f32 = 4.;

pub(crate) fn picker_font(style: DropdownStyle) -> FontId {
    match style.glass_size {
        Some(GlassControlSize::Mini) => FontId::proportional(crate::canvas::sp(9.)),
        Some(GlassControlSize::Small) => FontId::proportional(crate::canvas::sp(11.)),
        _ => FontId::body(),
    }
}

// Expanded fields have bare chevrons. Settings rows use a separate, larger button.
fn arrow_metrics(style: DropdownStyle, expanded: bool) -> (f32, f32) {
    let width = match style.glass_size {
        Some(GlassControlSize::Mini) => 12.,
        Some(GlassControlSize::Small) => 16.,
        Some(GlassControlSize::Regular) => 20.,
        Some(GlassControlSize::Large) => 24.,
        None => return (Icon::SIZE, MIN_PADDING),
    };
    if expanded {
        (8., width * 0.5 + 2.)
    } else {
        (width, 0.)
    }
}

#[must_use]
pub struct ComboRow<'a, A> {
    button: Button<'a, A>,
    subtitle: &'a str,
    expanded: bool,
    label_opacity: f32,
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
            label_opacity: 1.,
        }
    }

    crate::setters!(subtitle: &'a str, label_opacity: f32);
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
                self.value_font(style).width(self.value).ceil(),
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
        let (arrow, padding) = arrow_metrics(style, true);
        FormRow::measure(
            width,
            self.button.label,
            value_width + arrow + FORM_GAP + 2. * padding,
        )
    }

    fn value_font(&self, style: DropdownStyle) -> FontId {
        if self.expanded && style.glass_size.is_none() {
            FontId::body().semibold()
        } else {
            picker_font(style)
        }
    }

    fn slots(&self, style: DropdownStyle, slot: Rect) -> [Rect; 4] {
        let font = self.value_font(style);
        let (arrow, min_padding) = arrow_metrics(style, self.expanded);
        let gap = if self.expanded || style.trigger_padding.is_some() {
            FORM_GAP
        } else {
            VALUE_GAP
        };
        let (label, trigger, padding) = if self.expanded {
            let value_width = font.width(self.value).ceil();
            let [label, trigger] = self.form(style, slot.width(), value_width).slots(slot);
            let padding = if style.glass_size.is_some() {
                min_padding
            } else {
                let available = trigger.width() - arrow - gap - value_width;
                (available * 0.5).clamp(min_padding, 10.)
            };
            (label, trigger, padding)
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
        let [value, mut arrow] = split_trailing(trigger, padding, gap, arrow);
        if self.expanded && style.glass_size.is_some() {
            arrow = arrow.translated(vec2(2., 0.));
        }
        [label, trigger, value, arrow]
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for ComboRow<'_, A> {
    fn draw(self, ui: &mut Frame<'_, A, T>, slot: Rect) {
        let style = ui.theme.dropdown_style();
        let font = self.value_font(style);
        let action = self.button.action;

        let [label, trigger, value, arrow] = self.slots(style, slot);
        let caption = Label::new(self.button.label).subtitle(self.subtitle);
        let button = if self.expanded {
            if ui.is_visible(label) {
                caption.paint_row(
                    &ui.painter,
                    label,
                    ui.foreground().alpha_multiply(self.label_opacity),
                );
            }
            self.button
                .style(ButtonStyle::SURFACE)
                .radius(match style.glass_size {
                    Some(GlassControlSize::Large) => Radius::Full,
                    Some(_) => Radius::Fixed(trigger.height() * 0.25),
                    None => crate::text_field::entry_radius(&ui.theme, Radius::Fixed(9.)),
                })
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
                        caption.paint_row(painter, label, color.alpha_multiply(self.label_opacity));
                    }
                    painter.draw_ellipsized(value, self.value, font, color);
                    if let Some(size) = style.glass_size {
                        if !self.expanded {
                            let height = arrow.width().max(if size == GlassControlSize::Mini {
                                16.
                            } else {
                                20.
                            });
                            painter.rect_filled(
                                Rect::from_center_size(arrow.center(), vec2(arrow.width(), height)),
                                arrow.width() * 0.5,
                                color.alpha_multiply(0.08),
                            );
                        }
                        let scale = match size {
                            GlassControlSize::Mini | GlassControlSize::Small => 0.85,
                            GlassControlSize::Regular => 1.,
                            GlassControlSize::Large => 1.25,
                        };
                        for sign in [-1.0_f32, 1.] {
                            let p = |x, y| arrow.center() + vec2(x, sign * y) * scale;
                            painter.rounded_stroke(
                                &[p(-2.9, 1.65), p(0., 4.5), p(2.9, 1.65)],
                                Stroke::new(1.45 * scale, color),
                            );
                        }
                    } else {
                        icon(painter, "pan-down-symbolic", arrow, color);
                    }
                },
            )
        });
        let anchor = match style.glass_size {
            Some(_) if self.expanded => value.translated(vec2(FORM_GAP, 0.)),
            Some(_) => value,
            None => trigger,
        };
        ui.set_dropdown_anchor(action, anchor, arrow, Some(self.value));
    }
}
