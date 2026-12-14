//! Grouped preferences. The group owns both the layout and the clip used
//! for backgrounds, hover states and child controls.
use crate::{Frame, Theme, canvas::{Rect, vec2}, math::hbar};
use panko::Color;
use std::hash::Hash;

pub struct RowGroup {
    style: nori_theme::RowGroupStyle,
}

impl RowGroup {
    pub fn new(theme: &impl Theme) -> Self {
        Self {
            style: theme.row_group_style(),
        }
    }

    /// Independently styled controls, with no enclosing card or separators.
    pub fn spaced(gap: f32) -> Self {
        Self {
            style: nori_theme::RowGroupStyle {
                fill: Color::TRANSPARENT,
                outer: 0.,
                inner: 0.,
                gap,
                separator: None,
                separator_inset: 0.,
                border: None,
                card_shadow: false,
            },
        }
    }

    pub fn form(theme: &impl Theme) -> Self {
        if theme.entry_style(false).filled_row.is_some() {
            Self::spaced(8.)
        } else {
            Self::new(theme)
        }
    }

    pub fn extent(&self, count: usize, height: f32) -> f32 {
        height * count as f32 + self.style.gap * count.saturating_sub(1) as f32
    }

    /// Logical positions are available for keyboard traversal before the
    /// visible subset is painted.
    pub fn layout<'a, R>(
        &self,
        rows: &'a [R],
        height: impl Fn(&R) -> f32,
    ) -> impl ExactSizeIterator<Item = (&'a R, std::ops::Range<f32>)> {
        let mut top = 0.;
        rows.iter().map(move |row| {
            let range = top..top + height(row);
            top = range.end + self.style.gap;
            (row, range)
        })
    }

    pub fn show<A: Copy + Eq + Hash, T: Theme, R>(
        &self,
        ui: &mut Frame<'_, A, T>,
        card: Rect,
        rows: &[R],
        height: impl Fn(&R) -> f32,
        draw: impl FnMut(&mut Frame<'_, A, T>, &R, Rect),
    ) {
        self.show_layout(ui, card, self.layout(rows, height), draw);
    }

    /// Paint previously measured positions. Reuse these ranges for focus,
    /// scrolling and input so wrapped rows keep a single allocation.
    pub fn show_layout<A: Copy + Eq + Hash, T: Theme, R>(
        &self,
        ui: &mut Frame<'_, A, T>,
        card: Rect,
        rows: impl ExactSizeIterator<Item = (R, std::ops::Range<f32>)>,
        mut draw: impl FnMut(&mut Frame<'_, A, T>, R, Rect),
    ) {
        let count = rows.len();
        self.card(ui, card, self.style.separator.is_some(), |ui, content| {
            for (i, (entry, range)) in rows.enumerate() {
                let top = card.top() + range.start;
                if top >= content.bottom() {
                    break;
                }
                let slot = hbar(card, top, range.end - range.start);
                if slot.bottom() + self.style.gap <= content.top() {
                    continue;
                }
                // Assign the two ends from the logical group, independently of
                // nested viewport and item clips. This also covers partial rows.
                let edge = |outer| {
                    if outer {
                        self.style.outer
                    } else {
                        self.style.inner
                    }
                };
                let radii = [edge(i == 0), edge(i + 1 == count)];
                ui.with_scope(
                    |s| s.row_radii = radii,
                    |ui| {
                        let row_visible = ui.is_visible(slot);
                        if let Some(separator) = self.style.separator {
                            draw(ui, entry, slot);
                            if row_visible && i + 1 < count {
                                let y = slot.bottom() + (self.style.gap - 1.) * 0.5;
                                let line = hbar(slot, y, 1.)
                                    .outset(vec2(-self.style.separator_inset, 0.));
                                if line.width() > 0. {
                                    ui.painter.rect_filled(line, 0., separator);
                                }
                            }
                        } else {
                            if row_visible {
                                ui.painter
                                    .rect_filled(slot, self.style.inner, self.style.fill);
                            }
                            ui.with_rounded_clip(slot, self.style.inner, |ui| {
                                draw(ui, entry, slot)
                            });
                        }
                    },
                );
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
        if self.style.card_shadow && visible {
            // libadwaita %card in widgets/_misc.scss. Paint beneath the opaque fill.
            ui.painter.offset_shadows(
                card,
                self.style.outer,
                Color::<f32>::from(Color::from_rgb_u32(0x000006)),
                &[(2., 2., 6., 0.03), (1., 1., 3., 0.07), (0., 1., 0., 0.03)],
            );
        }
        if fill && visible {
            ui.painter
                .rect_filled(card, self.style.outer, self.style.fill);
        }
        ui.with_rounded_clip(card, self.style.outer, |ui| draw(ui, content));
        if fill
            && visible
            && let Some(border) = self.style.border
        {
            ui.painter.stroke_inside(card, self.style.outer, 1., border);
        }
    }
}
