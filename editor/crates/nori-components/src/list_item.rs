use crate::{
    Button, Component, Frame, IconButton, Label, Theme,
    button::Radius,
    canvas::{Rect, vec2},
    desktop::icon,
    layout::{Direction, Item, Stack},
};
use std::hash::Hash;

/// A list surface with room for supporting text and independent trailing input.
#[must_use]
pub struct ListItem<'a, A> {
    button: Button<'a, A>,
    subtitle: &'a str,
    start_icon: Option<&'a str>,
    trailing: Option<IconButton<'a, A>>,
    viewport: Option<Rect>,
}

impl<'a, A> ListItem<'a, A> {
    pub fn new(label: &'a str, action: A) -> Self {
        Self {
            button: Button::new(label, action),
            subtitle: "",
            start_icon: None,
            trailing: None,
            viewport: None,
        }
    }

    pub fn subtitle(mut self, subtitle: &'a str) -> Self {
        self.subtitle = subtitle;
        self
    }

    pub fn start_icon(mut self, icon: &'a str) -> Self {
        self.start_icon = Some(icon);
        self
    }

    pub fn trailing(mut self, button: IconButton<'a, A>) -> Self {
        self.trailing = Some(button);
        self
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

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for ListItem<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        const INSET: f32 = 12.0;
        const ICON_SIZE: f32 = 16.0;
        const TRAILING_SIZE: f32 = 34.0;
        let clip = |rect: Rect| {
            self.viewport.map_or(rect, |viewport| {
                Rect::from_min_max(rect.min.max(viewport.min), rect.max.min(viewport.max))
            })
        };
        let visible = clip(bounds);
        if visible.width() <= 0.0 || visible.height() <= 0.0 {
            return;
        }
        let palette = frame.theme.palette();
        frame.painter.with_clip_rect(visible).rect_filled(
            bounds,
            palette.list_radius,
            palette.list_surface,
        );
        let inner = bounds.outset(vec2(-INSET.min(bounds.width() * 0.5), 0.0));
        let leading = if self.start_icon.is_some() {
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
        self.button
            .radius(Radius::Fixed(palette.list_radius))
            .draw_with(frame, visible, |painter, _, _| {
                if let Some(name) = self.start_icon {
                    let bounds = Rect::from_min_size(
                        symbol.min,
                        vec2(leading.min(symbol.width()), symbol.height()),
                    );
                    icon(painter, name, bounds, palette.on_list_surface);
                }
                label.paint(painter, text, palette.on_list_surface);
            });
        if let Some(button) = self.trailing {
            let target = clip(accessory);
            if target.width() > 0.0 && target.height() > 0.0 {
                frame.draw(button, target);
            }
        }
    }
}
