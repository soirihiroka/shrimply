//! A full-width action with a trailing value and a decorative child.
use crate::{
    Button, Component, Frame, Icon, Label, Theme,
    button::Radius,
    canvas::{FontId, Rect, text_layout_with_style, vec2},
    layout::{VALUE_GAP, row_content, split_trailing, value_row},
};
use ika_fonts::typography::TextStyle;
use std::hash::Hash;

#[must_use]
pub struct ValueRow<'a, A, C> {
    button: Button<'a, A>,
    value: &'a str,
    subtitle: &'a str,
    font: Option<TextStyle>,
    prefix: Option<Icon<'a>>,
    trailing: C,
}

impl<'a, A, C> ValueRow<'a, A, C> {
    const PREFIX_WIDTH: f32 = Icon::SIZE + 6.;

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

    crate::setters!(subtitle: &'a str);
    crate::setters!(some prefix: Icon<'a>);

    pub fn value_font(mut self, font: impl Into<TextStyle>) -> Self {
        self.font = Some(font.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.button = self.button.disabled(disabled);
        self
    }

    pub fn preferred_height(&self, width: f32) -> f32 {
        let [label, _] = self.slots(Rect::from_xywh(0., 0., width, 30.));
        Label::new(self.button.label)
            .subtitle(self.subtitle)
            .row_height(label.width())
    }

    fn slots(&self, slot: Rect) -> [Rect; 2] {
        let prefix_width = if self.prefix.is_some() {
            Self::PREFIX_WIDTH
        } else {
            0.
        };
        let value_width = match &self.font {
            Some(font) => text_layout_with_style(self.value, font, None, false).size.x,
            None => FontId::body().width(self.value),
        }
        .ceil();
        value_row(
            row_content(slot),
            self.button.label,
            self.subtitle,
            value_width + prefix_width,
            Icon::SIZE + VALUE_GAP,
        )
    }
}

impl<A: Copy + Eq + Hash, T: Theme, C: Component<A, T>> Component<A, T> for ValueRow<'_, A, C> {
    fn draw(self, ui: &mut Frame<'_, A, T>, slot: Rect) {
        let (title, action) = (self.button.label, self.button.action);
        let slots = ui.is_visible_padded(slot, 4.0).then(|| self.slots(slot));
        let (_, ink, _) = ui.paint_button(self.button, slot);
        if let Some(target) = ui.last_target(action) {
            target.value = Some(self.value.into());
        }
        let Some([label, field]) = slots else { return };
        let [mut value, trailing] = split_trailing(field, 0., VALUE_GAP, Icon::SIZE);
        Label::new(title)
            .subtitle(self.subtitle)
            .paint_row(&ui.painter, label, ink);
        if let Some(icon) = self.prefix {
            icon.paint(
                &ui.painter,
                Rect::from_min_size(value.min, vec2(Icon::SIZE, value.height())),
                ink,
            );
            value.min.x = (value.left() + Self::PREFIX_WIDTH).min(value.right());
        }
        if let Some(font) = self.font {
            ui.painter
                .with_clip_rect(value)
                .system_text_ellipsized(value, self.value, font, ink);
        } else {
            ui.painter.draw_ellipsized_clipped(
                value,
                value,
                self.value,
                FontId::body(),
                ink,
                false,
            );
        }
        ui.draw_child(self.trailing, trailing, ink);
    }
}
