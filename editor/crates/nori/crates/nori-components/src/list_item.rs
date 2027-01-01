use crate::{
    Button, Component, Frame, Icon, Label, Theme,
    button::Radius,
    canvas::{Rect, vec2},
    layout::{Item, row},
    math::{clipped, inset_x, is_empty},
};
use std::hash::Hash;

/// A list surface with room for supporting text and independent trailing input.
#[must_use]
pub struct ListItem<'a, A, L = Icon<'a>, R = Icon<'a>> {
    button: Button<'a, A>,
    subtitle: &'a str,
    leading: Option<L>,
    trailing: Option<R>,
    viewport: Option<Rect>,
}

impl<'a, A> ListItem<'a, A> {
    pub fn new(label: &'a str, action: A) -> Self {
        Self {
            button: Button::new(label, action),
            subtitle: "",
            leading: None,
            trailing: None,
            viewport: None,
        }
    }
}

impl<'a, A, L, R> ListItem<'a, A, L, R> {
    crate::setters!(subtitle: &'a str);

    pub fn leading<C>(self, child: C) -> ListItem<'a, A, C, R> {
        ListItem {
            leading: Some(child),
            button: self.button,
            subtitle: self.subtitle,
            trailing: self.trailing,
            viewport: self.viewport,
        }
    }

    pub fn trailing<C>(self, child: C) -> ListItem<'a, A, L, C> {
        ListItem {
            trailing: Some(child),
            button: self.button,
            subtitle: self.subtitle,
            leading: self.leading,
            viewport: self.viewport,
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.button = self.button.selected(selected);
        self
    }

    pub fn clip_to(mut self, viewport: Rect) -> Self {
        self.viewport = Some(viewport);
        self
    }
}

impl<A: Copy + Eq + Hash, T: Theme, L: Component<A, T>, R: Component<A, T>> Component<A, T>
    for ListItem<'_, A, L, R>
{
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        const INSET: f32 = 12.0;
        let visible = clipped(bounds, self.viewport);
        if is_empty(visible) {
            return;
        }
        let palette = frame.colors();
        let inner = inset_x(bounds, INSET);
        let leading = if self.leading.is_some() { 16.0 } else { 0.0 };
        let trailing = if self.trailing.is_some() { 34.0 } else { 0.0 };
        let label = Label::new(self.button.label).subtitle(self.subtitle);
        let [symbol, text, accessory] = row(
            inner,
            0.0,
            [
                Item::fixed(vec2(
                    leading + if leading > 0.0 { INSET } else { 0.0 },
                    leading,
                )),
                Item::stretch(vec2(0.0, inner.height())),
                Item::square(trailing),
            ],
        );
        frame.with_clip(visible, |ui| {
            ui.painter
                .rect_filled(bounds, palette.list_radius, palette.list_surface);
            ui.paint_button(
                self.button.radius(Radius::Fixed(palette.list_radius)),
                bounds,
            );
            if let Some(child) = self.leading {
                let rect = Rect::from_min_size(
                    symbol.min,
                    vec2(leading.min(symbol.width()), symbol.height()),
                );
                ui.draw_child(child, rect, palette.on_list_surface);
            }
            label.paint(&ui.painter, text, palette.on_list_surface);
        });
        if let Some(button) = self.trailing {
            let target = clipped(accessory, self.viewport);
            if !is_empty(target) {
                frame.draw(button, target);
            }
        }
    }
}
