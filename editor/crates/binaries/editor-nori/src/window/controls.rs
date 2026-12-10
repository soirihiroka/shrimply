use super::{Command, WindowButtons};
use crate::{
    app::Action,
    view::{HEADER, Ui},
};
use ika::layout::flow::Justify;
use nori::adaptive::{Item, aligned_row, row};
use nori_ui::{Button, ButtonStyle, IconButton, button::Radius};
use panko::Vec2;
use shrimply_components_nori::{Rect, theme::Style};

pub struct Header<'a> {
    size: Vec2,
    buttons: Option<&'a WindowButtons>,
    style: Style,
    regions: [Rect; 3],
}

impl<'a> Header<'a> {
    pub fn new(
        size: Vec2,
        buttons: &'a WindowButtons,
        style: Style,
        native_inset: Option<f32>,
    ) -> Self {
        let (width, gap, inset) = Self::metrics(style);
        let bounds = Rect::from_min_size(Vec2::ZERO, Vec2::new(size.x, HEADER))
            .outset(Vec2::new(-inset, 0.0));
        let group = |count: usize| {
            Item::fixed(Vec2::new(
                count as f32 * width + count.saturating_sub(1) as f32 * gap,
                HEADER,
            ))
        };
        let regions = row(
            bounds,
            gap,
            [
                native_inset.map_or_else(
                    || group(buttons.leading.len()),
                    |width| Item::fixed(Vec2::new((width - inset).max(0.0), HEADER)),
                ),
                Item::stretch(Vec2::new(0.0, HEADER)),
                group(if native_inset.is_some() {
                    0
                } else {
                    buttons.trailing.len()
                }),
            ],
        );
        Self {
            size,
            buttons: native_inset.is_none().then_some(buttons),
            style,
            regions,
        }
    }

    pub fn insets(&self) -> (f32, f32) {
        let [left, _, right] = self.regions;
        (left.right(), self.size.x - right.left())
    }

    pub fn title_bounds(
        &self,
        content_start: f32,
        leading_reserved: f32,
        trailing_reserved: f32,
    ) -> Rect {
        let [_, title, _] = self.regions;
        let title = Rect::from_min_max(
            Vec2::new(
                title.left().max(content_start).min(title.right()),
                title.top(),
            ),
            title.max,
        );
        row(
            title,
            0.0,
            [
                Item::fixed(Vec2::new(leading_reserved, title.height())),
                Item::stretch(Vec2::new(0.0, title.height())),
                Item::fixed(Vec2::new(trailing_reserved, title.height())),
            ],
        )[1]
    }

    fn metrics(style: Style) -> (f32, f32, f32) {
        match style {
            Style::Adwaita => (24.0, 3.0, 10.0),
            Style::Fluent => (42.0, 2.0, 1.0),
            Style::MaterialExpressive => (30.0, 6.0, 10.0),
            Style::MacOs => (26.0, 5.0, 11.0),
        }
    }

    pub fn draw(&self, ui: &mut Ui<'_>, maximized: bool) {
        let Some(buttons) = self.buttons else {
            return;
        };
        let (button_width, gap, _) = Self::metrics(self.style);
        let height = if self.style == Style::Fluent {
            HEADER
        } else {
            button_width
        };
        let [left, _, right] = self.regions;
        for (actions, region) in [(&buttons.leading, left), (&buttons.trailing, right)] {
            let item = Item::fixed(Vec2::new(button_width, height));
            let mut items = ui.scratch.vec();
            items.resize(actions.len(), item);
            let slots = aligned_row(region, gap, Justify::Start, &items);
            for (&action, bounds) in actions.iter().zip(slots) {
                let (label, name) = match action {
                    Command::Minimize => ("Minimize", "window-minimize-symbolic"),
                    Command::Maximize if maximized => ("Restore", "window-restore-symbolic"),
                    Command::Maximize => ("Maximize", "window-maximize-symbolic"),
                    Command::Close => ("Close", "window-close-symbolic"),
                };
                let mut button = Button::new(label, Action::Window(action));
                button = match self.style {
                    Style::Adwaita => button.style(ButtonStyle::SURFACE).radius(Radius::Full),
                    Style::MaterialExpressive => button.style(ButtonStyle::SURFACE),
                    Style::Fluent if action == Command::Close => {
                        button.hover_style(ButtonStyle::ERROR)
                    }
                    Style::Fluent => button,
                    Style::MacOs => button.style(ButtonStyle::SURFACE).radius(Radius::Full),
                };
                ui.draw(IconButton::new(name, button), bounds);
            }
        }
    }
}
