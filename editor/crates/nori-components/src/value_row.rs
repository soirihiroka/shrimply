//! A full-width action with a trailing value and a decorative child.
use crate::{
    Button, Component, Frame, Icon, Label, Theme,
    button::Radius,
    canvas::{FontId, Rect, vec2},
    layout::{Item, VALUE_GAP, row, row_content, value_row},
};
use std::hash::Hash;

#[must_use]
pub struct ValueRow<'a, A, C> {
    button: Button<'a, A>,
    value: &'a str,
    subtitle: &'a str,
    font: Option<ika_fonts::typography::TextStyle>,
    prefix: Option<Icon<'a>>,
    trailing: C,
}

impl<'a, A, C> ValueRow<'a, A, C> {
    pub fn new(title: &'a str, value: &'a str, action: A, trailing: C) -> Self {
        Self {
            button: Button::new(title, action).radius(Radius::Fixed(0.)),
            value,
            subtitle: "",
            font: None,
            prefix: None,
            trailing,
        }
    }
    pub fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = subtitle;
        self
    }
    pub fn value_font(mut self, font: impl Into<ika_fonts::typography::TextStyle>) -> Self {
        self.font = Some(font.into());
        self
    }
    pub fn prefix(mut self, icon: Icon<'a>) -> Self {
        self.prefix = Some(icon);
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.button = self.button.disabled(disabled);
        self
    }
}

impl<A: Copy + Eq + Hash, T: Theme, C: Component<A, T>> Component<A, T> for ValueRow<'_, A, C> {
    fn draw(self, ui: &mut Frame<'_, A, T>, slot: Rect) {
        let title = self.button.label;
        let action = self.button.action;
        let (_, ink) = ui.paint_button(self.button, slot);
        if let Some(target) = ui.last_target(action) {
            target.value = Some(self.value.into());
        }
        let font = self.font.unwrap_or_else(|| FontId::body().resolve());

        let prefix_width = if self.prefix.is_some() {
            Icon::SIZE + 6.
        } else {
            0.
        };
        let [label, field] = value_row(
            row_content(slot),
            title,
            self.subtitle,
            crate::canvas::text_layout_with_style(self.value, &font, None, false)
                .size
                .x
                .ceil()
                + prefix_width,
            Icon::SIZE + VALUE_GAP,
        );
        let [mut value, trailing] = row(
            field,
            VALUE_GAP,
            [
                Item::stretch(vec2(0., field.height())),
                Item::square(Icon::SIZE),
            ],
        );
        Label::new(title)
            .subtitle(self.subtitle)
            .paint(&ui.painter, label, ink);
        if let Some(icon) = self.prefix {
            let area = Rect::from_min_size(value.min, vec2(Icon::SIZE, value.height()));
            icon.paint(&ui.painter, area, ink);
            value.min.x = (value.left() + prefix_width).min(value.right());
        }
        ui.painter
            .with_clip_rect(value)
            .system_text_ellipsized(value, self.value, font, ink);
        ui.draw_child(self.trailing, trailing, ink);
    }
}
