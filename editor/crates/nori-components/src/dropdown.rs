use crate::{
    Button, Frame, Theme,
    button::Radius,
    canvas::{FontId, Rect, Stroke, StrokeKind, Vec2, ika_rect, vec2},
    desktop::icon,
    layout::{Item, row},
};
use nori_theme::{DropdownIndicator, DropdownPlacement};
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
    selected_anchor_row: Option<usize>,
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

    pub fn can_scroll(&self, count: usize) -> bool {
        self.rows > 0 && count > self.rows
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
    arrow: Option<Rect>,
    elapsed: Duration,
    exit_elapsed: Option<Duration>,
}

impl<'a, A: Copy + Eq + Hash> Dropdown<'a, A> {
    pub fn new(options: &'a [DropdownOption<'a, A>], anchor: Rect) -> Self {
        Self {
            options,
            anchor,
            arrow: None,
            elapsed: Duration::MAX,
            exit_elapsed: None,
        }
    }

    pub fn arrow_anchor(mut self, bounds: Rect) -> Self {
        self.arrow = Some(bounds);
        self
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
        let pointing = matches!(style.placement, DropdownPlacement::BelowCenter);
        let aligns_selection = matches!(style.placement, DropdownPlacement::AlignSelection);
        let anchor = if pointing {
            self.arrow.unwrap_or(self.anchor)
        } else {
            self.anchor
        };
        let natural_width = label_width
            + SYMBOL
            + LABEL_GAP
            + 2.0 * (style.padding + nori::button::HORIZONTAL_PADDING);
        let width = if style.match_trigger_width {
            anchor.width()
        } else if pointing {
            natural_width
        } else {
            natural_width.max(anchor.width())
        }
        .max(style.minimum_width)
        .min(available.width());
        let below = (available.bottom() - anchor.bottom() - style.gap).max(0.0);
        let above = (anchor.top() - available.top() - style.gap).max(0.0);
        let cap = style.max_content_height + style.padding * 2.0;
        let wanted = (style.row_height * self.options.len() as f32 + style.padding * 2.0).min(cap);
        let opens_below = if matches!(style.placement, DropdownPlacement::AboveEnd) {
            above < wanted && below > above
        } else if pointing {
            below >= wanted || (above < wanted && below >= style.row_height)
        } else {
            below >= wanted || below >= above
        };
        let room = if aligns_selection {
            available.height()
        } else if opens_below {
            below
        } else {
            above
        }
        .min(cap);
        let previous_rows = state.rows;
        state.rows = (((room - style.padding * 2.0) / style.row_height).floor() as usize)
            .max(1)
            .min(self.options.len());
        state.first = state.first.min(self.options.len() - state.rows);
        if previous_rows != state.rows
            && let Some(index) = state.highlighted
        {
            state.highlight(index.min(self.options.len() - 1));
        }
        let visible = state.first..state.first + state.rows;
        if state
            .highlighted
            .is_none_or(|index| !visible.contains(&index) || self.options[index].disabled)
        {
            state.highlighted = visible.clone().find(|&index| !self.options[index].disabled);
        }
        let height =
            (style.row_height * state.rows as f32 + style.padding * 2.0).min(available.height());
        let x = match style.placement {
            DropdownPlacement::BelowCenter => anchor.center().x - width * 0.5,
            DropdownPlacement::BelowStart | DropdownPlacement::AlignSelection => anchor.left(),
            DropdownPlacement::BelowEnd | DropdownPlacement::AboveEnd => anchor.right() - width,
        }
        .clamp(available.left(), available.right() - width);
        let y = if aligns_selection {
            let selected = self
                .options
                .iter()
                .position(|option| option.selected)
                .unwrap_or_default();
            let row = *state
                .selected_anchor_row
                .get_or_insert_with(|| selected.saturating_sub(state.first).min(state.rows - 1));
            let row = row.min(state.rows - 1);
            anchor.center().y - style.padding - (row as f32 + 0.5) * style.row_height
        } else if opens_below {
            anchor.bottom() + style.gap
        } else {
            anchor.top() - style.gap - height
        }
        .clamp(available.top(), available.bottom() - height);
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
            anchor.center().x.clamp(panel.left(), panel.right()),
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
                frame.overlay_surface(panel, style.radius, style.surface);
                frame.painter.rect_stroke(
                    panel.outset(Vec2::splat(-0.5)),
                    style.radius,
                    Stroke::new(1.0, style.border),
                    StrokeKind::Inside,
                );
                if pointing {
                    let y = if opens_below {
                        panel.top() + 0.5
                    } else {
                        panel.bottom() - 0.5
                    };
                    let half = (style.arrow_width * 0.5).min(panel.width() * 0.25);
                    let inset = (style.radius + half).min(panel.width() * 0.5);
                    let x = anchor
                        .center()
                        .x
                        .clamp(panel.left() + inset, panel.right() - inset);
                    let tip = if opens_below {
                        anchor.bottom()
                    } else {
                        anchor.top()
                    };
                    if (tip - y).abs() <= style.gap + 1.0 {
                        frame.painter.convex_polygon(
                            &[vec2(x - half, y), vec2(x, tip), vec2(x + half, y)],
                            style.surface,
                            Stroke::new(0.0, Color::TRANSPARENT),
                        );
                    }
                }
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
                                let mark = Item::square(SYMBOL);
                                let label = Item::stretch(bounds.size());
                                let (label, check) = match style.indicator {
                                    DropdownIndicator::Leading => {
                                        let [check, label] = row(bounds, LABEL_GAP, [mark, label]);
                                        (label, check)
                                    }
                                    DropdownIndicator::Trailing => {
                                        let [label, check] = row(bounds, LABEL_GAP, [label, mark]);
                                        (label, check)
                                    }
                                    DropdownIndicator::AfterLabel => {
                                        let width = font
                                            .width(item.label)
                                            .ceil()
                                            .min((bounds.width() - SYMBOL - LABEL_GAP).max(0.0));
                                        let [label, check] = row(
                                            bounds,
                                            LABEL_GAP,
                                            [Item::fixed(vec2(width, bounds.height())), mark],
                                        );
                                        (label, check)
                                    }
                                };
                                let foreground = style
                                    .foreground
                                    .alpha_multiply(if item.disabled { 0.5 } else { 1.0 });
                                painter.system_text_ellipsized(label, item.label, font, foreground);
                                if item.selected {
                                    icon(painter, "object-select-symbolic", check, foreground);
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
