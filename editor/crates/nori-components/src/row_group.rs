//! Grouped preferences. The group owns both the layout and the clip used
//! for backgrounds, hover states and child controls.
use crate::{
    Frame, ResolvedTheme, Style, Theme,
    canvas::{Rect, ika_rect, vec2},
};
use panko::Color;
use std::hash::Hash;

pub struct RowGroup {
    fill: Color,
    outer: f32,
    inner: f32,
    gap: f32,
    separator: Option<Color>,
    card_shadow: bool,
}

impl RowGroup {
    pub fn new(theme: &ResolvedTheme) -> Self {
        let palette = theme.palette();
        // SettingsLib MarginItemDecoration uses space_extrasmall1 (2dp).
        // Row heights are chosen by the caller.
        if theme.style == Style::MaterialExpressive {
            return Self {
                fill: palette.list_surface,
                outer: 20.,
                inner: 4.,
                gap: 2.,
                separator: None,
                card_shadow: false,
            };
        }
        let mac = theme.style == Style::LiquidGlass;
        Self {
            fill: if mac {
                palette.background
            } else {
                palette.list_surface
            },
            outer: if mac {
                palette.list_radius
            } else {
                palette.corner_radius
            },
            inner: 0.,
            // Adwaita boxed rows allocate a 1px bottom border except on the last row.
            gap: if theme.style == Style::Adwaita {
                1.
            } else {
                0.
            },
            separator: Some(theme.colors.card_shade),
            card_shadow: theme.style == Style::Adwaita,
        }
    }

    /// Logical positions are available for keyboard traversal before the
    /// visible subset is painted.
    pub fn layout<'a, R>(
        &self,
        rows: &'a [R],
        height: impl Fn(&R) -> f32,
    ) -> impl Iterator<Item = (&'a R, std::ops::Range<f32>)> {
        let mut top = 0.;
        rows.iter().map(move |row| {
            let range = top..top + height(row);
            top = range.end + self.gap;
            (row, range)
        })
    }

    pub fn show<A: Copy + Eq + Hash, T: Theme, R>(
        &self,
        ui: &mut Frame<'_, A, T>,
        card: Rect,
        rows: &[R],
        height: impl Fn(&R) -> f32,
        mut draw: impl FnMut(&mut Frame<'_, A, T>, &R, Rect),
    ) {
        self.card(ui, card, self.separator.is_some(), |ui, content| {
            for (i, (entry, range)) in self.layout(rows, height).enumerate() {
                let top = card.top() + range.start;
                if top >= content.bottom() {
                    break;
                }
                let slot = Rect::from_xywh(card.left(), top, card.width(), range.end - range.start);
                if slot.bottom() + self.gap <= content.top() {
                    continue;
                }
                if let Some(separator) = self.separator {
                    draw(ui, entry, slot);
                    if i + 1 < rows.len() {
                        let y = slot.bottom() + (self.gap - 1.) * 0.5;
                        ui.painter.rect_filled(
                            Rect::from_xywh(slot.left(), y, slot.width(), 1.),
                            0.,
                            separator,
                        );
                    }
                } else {
                    ui.painter.rect_filled(slot, self.inner, self.fill);
                    ui.with_rounded_clip(slot, self.inner, |ui| draw(ui, entry, slot));
                }
            }
        });
    }

    pub(crate) fn card<A: Copy + Eq + Hash, T: Theme>(
        &self,
        ui: &mut Frame<'_, A, T>,
        card: Rect,
        fill: bool,
        draw: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) {
        let content = ui.content_bounds(card);
        if content.height() <= 0. {
            return;
        }
        // Mounted cards outside the scroll viewport still own focus targets.
        let visible = ui.hit_bounds(card).height() > 0.;
        if self.card_shadow && visible {
            // libadwaita %card in widgets/_misc.scss. Paint beneath the opaque fill.
            let ink = Color::<f32>::from(Color::from_rgb_u32(0x000006));
            for (y, spread, blur, alpha) in
                [(2., 2., 6., 0.03), (1., 1., 3., 0.07), (0., 1., 0., 0.03)]
            {
                ui.painter.canvas().offset_shadow(
                    ika_rect(card),
                    self.outer,
                    vec2(0., y),
                    spread,
                    blur,
                    ink.alpha_multiply(alpha),
                );
            }
        }
        if fill && visible {
            ui.painter.rect_filled(card, self.outer, self.fill);
        }
        ui.with_rounded_clip(card, self.outer, |ui| draw(ui, content));
    }
}
