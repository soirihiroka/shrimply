use crate::{
    Button, Frame, Theme,
    button::Radius,
    canvas::{FontId, Rect, Stroke, StrokeKind, Vec2, ika_rect, vec2},
    desktop::icon,
    layout::{Item, row},
};
use nori_theme::DropdownPlacement;
use panko::{Affine2, Color};
use std::{hash::Hash, time::Duration};

#[derive(Clone, Copy)]
pub struct DropdownOption<'a, A> {
    pub action: A,
    pub label: &'a str,
    pub selected: bool,
    pub disabled: bool,
}

#[derive(Default)]
pub struct DropdownState {
    pub highlighted: Option<usize>,
    pub bounds: Option<Rect>,
    first: usize,
    rows: usize,
}

impl DropdownState {
    pub fn highlight(&mut self, index: usize) {
        self.highlighted = Some(index);
        if self.rows == 0 {
            return;
        }
        if index < self.first {
            self.first = index;
        } else if index - self.first >= self.rows {
            self.first = (index + 1).saturating_sub(self.rows);
        }
    }

    pub fn scroll(&mut self, rows: isize, count: usize) {
        self.first = self
            .first
            .saturating_add_signed(rows)
            .min(count.saturating_sub(self.rows));
    }
}

#[must_use]
pub struct Dropdown<'a, A> {
    options: &'a [DropdownOption<'a, A>],
    anchor: Rect,
    elapsed: Duration,
    exit_elapsed: Option<Duration>,
}

impl<'a, A: Copy + Eq + Hash> Dropdown<'a, A> {
    pub fn new(options: &'a [DropdownOption<'a, A>], anchor: Rect) -> Self {
        Self {
            options,
            anchor,
            elapsed: Duration::MAX,
            exit_elapsed: None,
        }
    }

    pub fn opening_elapsed(mut self, elapsed: Duration) -> Self {
        self.elapsed = elapsed;
        self
    }

    pub fn exit_elapsed(mut self, elapsed: Option<Duration>) -> Self {
        self.exit_elapsed = elapsed;
        self
    }

    pub fn show<T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        parent: Rect,
        state: &mut DropdownState,
    ) {
        const SYMBOL: f32 = 16.0;
        const LABEL_GAP: f32 = 8.0;
        let style = frame.theme.dropdown_style();
        let available = parent.outset(Vec2::splat(-style.padding));
        if available.width() <= 0.0 || available.height() <= 0.0 || self.options.is_empty() {
            state.bounds = None;
            return;
        }
        let font = FontId::body();
        let label_width = self
            .options
            .iter()
            .map(|item| font.width(item.label))
            .fold(0.0, f32::max);
        let width = (label_width
            + SYMBOL
            + LABEL_GAP
            + 2.0 * (style.padding + nori::button::HORIZONTAL_PADDING))
            .max(self.anchor.width())
            .min(available.width());
        let below = (available.bottom() - self.anchor.bottom() - style.gap).max(0.0);
        let above = (self.anchor.top() - available.top() - style.gap).max(0.0);
        let wanted = style.row_height * self.options.len() as f32 + style.padding * 2.0;
        let opens_below = if matches!(style.placement, DropdownPlacement::AboveEnd) {
            above < wanted && below > above
        } else {
            below >= wanted || below >= above
        };
        let room = if opens_below { below } else { above };
        let was_unmeasured = state.rows == 0;
        state.rows = (((room - style.padding * 2.0) / style.row_height).floor() as usize)
            .max(1)
            .min(self.options.len());
        state.first = state.first.min(self.options.len() - state.rows);
        if was_unmeasured && let Some(index) = state.highlighted { state.highlight(index); }
        let height =
            (style.row_height * state.rows as f32 + style.padding * 2.0).min(available.height());
        let x = if matches!(style.placement, DropdownPlacement::BelowStart) {
            self.anchor.left()
        } else {
            self.anchor.right() - width
        };
        let x = x.clamp(available.left(), available.right() - width);
        let y = if opens_below {
            self.anchor.bottom() + style.gap
        } else {
            self.anchor.top() - style.gap - height
        };
        let y = y.clamp(available.top(), available.bottom() - height);
        let panel = Rect::from_xywh(x, y, width, height);
        let (progress, animating) = self.exit_elapsed.map_or_else(
            || style.motion.sample(0.0, 1.0, self.elapsed),
            |exit| {
                let opened = style
                    .motion
                    .sample(0.0, 1.0, self.elapsed.saturating_sub(exit))
                    .0;
                style.exit.sample(opened, 0.0, exit)
            },
        );
        let progress = (progress as f32).clamp(0.0, 1.0);
        let scale = style.opening_scale + (1.0 - style.opening_scale) * progress;
        let pivot = vec2(
            self.anchor.center().x.clamp(panel.left(), panel.right()),
            if opens_below {
                panel.top()
            } else {
                panel.bottom()
            },
        );
        let transform =
            Affine2::from_scale_angle_translation(Vec2::splat(scale), 0.0, pivot * (1.0 - scale));
        frame.controls.animating |= animating;
        let mut paint = |frame: &mut Frame<'_, A, T>| {
            frame.controls.modal();
            let canvas = frame.painter.canvas();
            canvas.save();
            canvas.clip_rect(ika_rect(parent), ika::draw::Corners::Round(0.0));
            if progress < 1.0 {
                canvas.save_layer(progress);
            }
            frame.with_modal_transform(transform, |frame| {
                state.bounds = Some(frame.surface_bounds(panel));
                canvas.blur(5.0, || {
                    frame.painter.rect_filled(
                        panel.translated(vec2(0.0, 2.0)),
                        style.radius,
                        Color::<f32>::BLACK.alpha_multiply(0.24),
                    );
                });
                frame.overlay_surface(panel, style.radius, style.surface, progress == 1.0);
                frame.painter.rect_stroke(
                    panel.outset(Vec2::splat(-0.5)),
                    style.radius,
                    Stroke::new(1.0, style.border),
                    StrokeKind::Inside,
                );
                let viewport = panel.outset(Vec2::splat(-style.padding));
                frame.with_clip(viewport, |frame| {
                    let mut rows = frame.scratch.vec();
                    rows.resize(
                        state.rows,
                        Item::fixed(vec2(viewport.width(), style.row_height)),
                    );
                    for (item, slot) in self.options[state.first..][..state.rows]
                        .iter()
                        .zip(crate::layout::stack(viewport, 0.0, &rows))
                    {
                        Button::new(item.label, item.action)
                            .selected(item.selected)
                            .disabled(item.disabled)
                            .radius(Radius::Fixed(style.row_radius))
                            .draw_with(frame, slot, |painter, bounds, _| {
                                let [label, check] = row(
                                    bounds,
                                    LABEL_GAP,
                                    [Item::stretch(bounds.size()), Item::square(SYMBOL)],
                                );
                                painter.system_text_ellipsized(
                                    label,
                                    item.label,
                                    font,
                                    style.foreground,
                                );
                                if item.selected {
                                    icon(
                                        painter,
                                        "object-select-symbolic",
                                        check,
                                        style.foreground,
                                    );
                                }
                            });
                    }
                });
            });
            if progress < 1.0 {
                canvas.restore();
            }
            canvas.restore();
        };
        if self.exit_elapsed.is_some() {
            frame.without_input(paint);
        } else {
            paint(frame);
        }
    }
}
