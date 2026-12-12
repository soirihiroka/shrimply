//! A full-width action with a trailing value and a decorative child.
use crate::{
    Button, Component, Frame, Icon, Label, Theme,
    button::Radius,
    canvas::{FontId, Rect, vec2},
    layout::{Item, row},
};
use std::hash::Hash;

#[must_use]
pub struct ValueRow<'a, A, C> {
    button: Button<'a, A>,
    value: &'a str,
    subtitle: &'a str,
    prefix: Option<Icon<'a>>,
    trailing: C,
}

impl<'a, A, C> ValueRow<'a, A, C> {
    pub fn new(title: &'a str, value: &'a str, action: A, trailing: C) -> Self {
        Self {
            button: Button::new(title, action).radius(Radius::Fixed(0.)),
            value,
            subtitle: "",
            prefix: None,
            trailing,
        }
    }
    pub fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = subtitle;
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
        let font = FontId::body();
        let content = slot.outset(vec2(-13., 0.));
        const GAP: f32 = 10.;
        let prefix_width = if self.prefix.is_some() {
            Icon::SIZE + 6.
        } else {
            0.
        };
        // Use natural widths while both texts fit. Under pressure, let the
        // longer side use the space the other side does not need.
        let available = (content.width() - Icon::SIZE - 2. * GAP).max(0.);
        let title_width = font
            .width(title)
            .ceil()
            .max(FontId::supporting().width(self.subtitle).ceil());
        let width = (font.width(self.value).ceil() + prefix_width)
            .min(available - title_width.min(available * 0.5));
        let [label, mut value, trailing] = row(
            content,
            GAP,
            [
                Item::stretch(vec2(0., content.height())),
                Item::fixed(vec2(width, content.height())),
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
            .system_text_ellipsized(value, self.value, font, ink);
        ui.draw_child(self.trailing, trailing, ink);
    }
}
