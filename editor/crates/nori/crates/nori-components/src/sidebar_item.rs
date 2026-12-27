//! Reusable sidebar navigation row shared by launcher, settings, and split views.
use crate::{
    Button, ButtonStyle, Component, Frame, Icon, Theme,
    button::Radius,
    canvas::{Color, FontId, Rect, vec2},
};
use nori::adaptive::{Item, row};
use std::hash::Hash;

#[must_use]
pub struct SidebarItem<'a, A> {
    label: &'a str,
    action: A,
    icon: &'a str,
    accent: Option<Color<u8>>,
    selected: bool,
    grouped: bool,
}

impl<'a, A> SidebarItem<'a, A> {
    pub fn new(label: &'a str, action: A, icon: &'a str) -> Self {
        Self {
            label,
            action,
            icon,
            accent: None,
            selected: false,
            grouped: false,
        }
    }

    crate::setters!(selected: bool, grouped: bool);
    crate::setters!(some accent: Color<u8>);
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for SidebarItem<'_, A> {
    fn draw(self, ui: &mut Frame<'_, A, T>, slot: Rect) {
        let colors = ui.colors();
        let liquid_glass = ui.theme.header_style().glass_actions;
        let radius = if self.grouped {
            0.
        } else if liquid_glass {
            colors.corner_radius.min(10.)
        } else {
            colors.corner_radius.min(8.)
        };
        let highlighted =
            liquid_glass && self.accent.is_some() && self.selected && ui.controls.window_active;
        let button = Button::new(self.label, self.action)
            .style(if highlighted {
                ButtonStyle::PRIMARY
            } else {
                ButtonStyle::default()
            })
            .radius(Radius::Fixed(radius))
            .selected(self.selected);
        let font = if colors.tonal_surface && !self.grouped {
            FontId::label()
        } else if liquid_glass && self.selected {
            FontId::body().semibold()
        } else {
            FontId::body()
        };
        button.draw_with(ui, slot, |painter, bounds, foreground| {
            let icon_size = if self.grouped {
                30.
            } else if liquid_glass && self.accent.is_some() {
                20.
            } else {
                Icon::SIZE
            };
            let inner = if self.grouped {
                bounds
            } else {
                slot.outset(vec2(-10., 0.))
            };
            let gap = if liquid_glass && self.accent.is_some() {
                8.
            } else {
                10.
            };
            let [symbol, label] = row(
                inner,
                gap,
                [
                    Item::square(icon_size),
                    Item::stretch(vec2(0.0, inner.height())),
                ],
            );
            let icon = Icon::new(self.icon);
            let (icon, fallback_ink) = match (self.grouped, liquid_glass, self.accent) {
                (true, _, Some(base)) => {
                    let accent = Color::<f32>::from(base);
                    let (surface, ink) = if colors.dark {
                        (Color::BLACK, Color::WHITE)
                    } else {
                        (Color::WHITE, Color::BLACK)
                    };
                    (
                        icon.circle(surface.lerp(accent, if colors.dark { 0.46 } else { 0.21 }))
                            .color(accent.lerp(ink, if colors.dark { 0.68 } else { 0.42 })),
                        colors.on_sidebar,
                    )
                }
                (_, true, Some(_)) if self.icon == "appearance-symbolic" => (
                    Icon::new("contrast-symbolic").tile(Color::BLACK),
                    colors.on_sidebar,
                ),
                (_, true, Some(base)) => (icon.tile(base), colors.on_sidebar),
                (_, true, None) => (icon, colors.primary),
                _ => (icon, colors.on_sidebar),
            };
            icon.paint(painter, symbol, fallback_ink);
            painter.text_ellipsized(
                label,
                self.label,
                font,
                if highlighted {
                    foreground
                } else {
                    colors.on_sidebar
                },
            );
        });
    }
}
