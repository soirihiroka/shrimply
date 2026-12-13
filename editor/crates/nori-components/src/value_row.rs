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
    const PREFIX_WIDTH: f32 = Icon::SIZE + 6.;
    pub fn preferred_height(&self, width: f32) -> f32 {
        let (_, [label, _]) = self.slots(Rect::from_xywh(0., 0., width, 30.));
        Label::new(self.button.label)
            .subtitle(self.subtitle)
            .row_height(label.width())
    }

    fn slots(&self, slot: Rect) -> (ika_fonts::typography::TextStyle, [Rect; 2]) {
        let font = self
            .font
            .clone()
            .unwrap_or_else(|| FontId::body().resolve());
        let prefix_width = if self.prefix.is_some() {
            Self::PREFIX_WIDTH
        } else {
            0.
        };
        let slots = value_row(
            row_content(slot),
            self.button.label,
            self.subtitle,
            crate::canvas::text_layout_with_style(self.value, &font, None, false)
                .size
                .x
                .ceil()
                + prefix_width,
            Icon::SIZE + VALUE_GAP,
        );
        (font, slots)
    }
}

impl<A: Copy + Eq + Hash, T: Theme, C: Component<A, T>> Component<A, T> for ValueRow<'_, A, C> {
    fn draw(self, ui: &mut Frame<'_, A, T>, slot: Rect) {
        let title = self.button.label;
        let action = self.button.action;
        let (font, [label, field]) = self.slots(slot);
        let (_, ink) = ui.paint_button(self.button, slot);
        if let Some(target) = ui.last_target(action) {
            target.value = Some(self.value.into());
        }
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
            .paint_row(&ui.painter, label, ink);
        if let Some(icon) = self.prefix {
            let area = Rect::from_min_size(value.min, vec2(Icon::SIZE, value.height()));
            icon.paint(&ui.painter, area, ink);
            value.min.x = (value.left() + Self::PREFIX_WIDTH).min(value.right());
        }
        ui.painter
            .with_clip_rect(value)
            .system_text_ellipsized(value, self.value, font, ink);
        ui.draw_child(self.trailing, trailing, ink);
    }
}
