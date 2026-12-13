use crate::{
    Button, Component, Frame, Icon, Label, Theme,
    button::Radius,
    canvas::{Rect, vec2},
    layout::{Direction, Item, Stack},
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
    pub fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = subtitle;
        self
    }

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
        const ICON_SIZE: f32 = 16.0;
        const TRAILING_SIZE: f32 = 34.0;
        let clip = |rect| crate::math::clipped(rect, self.viewport);
        let visible = clip(bounds);
        if visible.width() <= 0.0 || visible.height() <= 0.0 {
            return;
        }
        let palette = frame.theme.palette();
        if visible == bounds {
            frame
                .painter
                .rect_filled(bounds, palette.list_radius, palette.list_surface);
        } else {
            frame.painter.with_clip_rect(visible).rect_filled(
                bounds,
                palette.list_radius,
                palette.list_surface,
            );
        }
        let inner = bounds.outset(vec2(-INSET.min(bounds.width() * 0.5), 0.0));
        let leading = if self.leading.is_some() {
            ICON_SIZE
        } else {
            0.0
        };
        let trailing = if self.trailing.is_some() {
            TRAILING_SIZE
        } else {
            0.0
        };
        let label = Label::new(self.button.label).subtitle(self.subtitle);
        let [symbol, text, accessory] = Stack::new(Direction::Row).resolve(
            inner,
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
            ui.paint_button(
                self.button.radius(Radius::Fixed(palette.list_radius)),
                bounds,
            );
            if let Some(child) = self.leading {
                let bounds = Rect::from_min_size(
                    symbol.min,
                    vec2(leading.min(symbol.width()), symbol.height()),
                );
                ui.draw_child(child, bounds, palette.on_list_surface);
            }
            label.paint(&ui.painter, text, palette.on_list_surface);
        });
        if let Some(button) = self.trailing {
            let target = clip(accessory);
            if target.width() > 0.0 && target.height() > 0.0 {
                frame.draw(button, target);
            }
        }
    }
}
