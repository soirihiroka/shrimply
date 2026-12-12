//! An adaptive disclosure card. Header controls remain independently focusable
//! and the body loses input as soon as it begins to collapse.
use crate::{
    Button, ButtonStyle, Frame, Label, RowGroup, Theme,
    canvas::{FontId, Rect, vec2},
};
use std::hash::Hash;

#[derive(Clone, Copy)]
pub struct Expander {
    suffix: f32,
    wrap: bool,
    dimmed: bool,
}

impl Expander {
    const PAD: f32 = 8.;
    const GAP: f32 = 4.;
    const BUTTON: f32 = 34.;
    const HEIGHT: f32 = 46.;
    const INSET: f32 = 12.;

    pub fn new(width: f32, suffix: f32) -> Self {
        let available = (width - Self::PAD * 2.).max(0.);
        Self {
            suffix: suffix.min(available),
            dimmed: false,
            wrap: suffix > 0. && available - suffix < 3. * Self::BUTTON,
        }
    }

    pub fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
        self
    }

    pub fn header_height(self) -> f32 {
        Self::HEIGHT
            + if self.wrap {
                Self::BUTTON + Self::GAP
            } else {
                0.
            }
    }

    pub fn body_width(width: f32) -> f32 {
        (width - 2. * Self::INSET).max(0.)
    }

    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        disclosure: Button<'_, A>,
        expanded: bool,
        suffix: impl FnOnce(&mut Frame<'_, A, T>, Rect),
        body: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) {
        let group = RowGroup::new(&ui.theme);
        group.card(ui, bounds, true, |ui, _| {
            let area = bounds;
            let x = area.left() + Self::PAD;
            let y = area.top() + (Self::HEIGHT - Self::BUTTON) * 0.5;
            let right = area.right() - Self::PAD;
            let end = if self.wrap || self.suffix == 0. {
                right
            } else {
                right - self.suffix - Self::GAP
            };
            let title = disclosure.label;
            ui.draw(
                disclosure
                    .style(ButtonStyle::TEXT)
                    .disclosure(expanded)
                    .icon_only(),
                Rect::from_xywh(x, y, Self::BUTTON, Self::BUTTON),
            );
            let left = x + Self::BUTTON + Self::GAP;
            if left < end {
                ui.draw(
                    Label::new(title).font(FontId::body().semibold()),
                    Rect::from_xywh(left, y, end - left, Self::BUTTON),
                );
            }
            if self.suffix > 0. {
                let top = area.top() + self.header_height() - (Self::HEIGHT + Self::BUTTON) * 0.5;
                suffix(
                    ui,
                    Rect::from_xywh(right - self.suffix, top, self.suffix, Self::BUTTON),
                );
            }
            if area.height() > self.header_height() {
                let rect = Rect::from_min_size(
                    vec2(area.left() + Self::INSET, area.top() + self.header_height()),
                    vec2(
                        Self::body_width(area.width()),
                        area.height() - self.header_height(),
                    ),
                );
                ui.with_clip(rect, |ui| {
                    if expanded {
                        body(ui, rect)
                    } else {
                        ui.without_input(|ui| body(ui, rect))
                    }
                });
            }
            if self.dimmed {
                // Reuse the card clip without compositing an offscreen layer per section.
                ui.painter
                    .rect_filled(area, 0., ui.theme.inactive_card_overlay());
            }
        });
    }
}
