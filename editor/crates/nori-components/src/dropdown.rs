use crate::{
    Button, Frame, Theme,
    button::Radius,
    canvas::{FontId, Rect, Stroke, StrokeKind, Vec2, ika_rect, vec2},
    icon,
    layout::{Item, row},
};
use nori_theme::{DropdownIndicator, DropdownPlacement};
use panko::{Affine2, Color};
use std::{hash::Hash, time::Duration};

impl<A: Copy + Eq + Hash, T: Theme> Frame<'_, A, T> {
    pub fn popover_surface(&self, panel: Rect, native: bool) {
        let style = self.theme.dropdown_style();
        let canvas = self.painter.canvas();
        for &(y, spread, blur, alpha) in style.shadows {
            canvas.offset_shadow(
                ika_rect(panel),
                style.radius,
                vec2(0., y),
                spread,
                blur,
                Color::<f32>::BLACK.alpha_multiply(alpha),
            );
        }
        if native {
            // A separate swapchain has no parent pixels to sample.
            self.painter.rect_filled(panel, style.radius, style.surface);
        } else {
            self.overlay_surface(panel, style.radius, style.surface);
        }
        self.painter.rect_stroke(
            panel.outset(Vec2::splat(-0.5)),
            style.radius,
            Stroke::new(1.0, style.border),
            StrokeKind::Inside,
        );
    }
}

#[derive(Clone, Copy)]
pub struct DropdownOption<'a, A> {
    pub action: A,
    pub label: &'a str,
    pub selected: bool,
    pub disabled: bool,
}

/// Indexed menu data. Filtering changes the visible indices only, leaving
/// command payloads in place even for very large selectors.
pub struct DropdownItems<T> {
    items: Vec<T>,
    matches: Option<Vec<usize>>,
}

impl<T> From<Vec<T>> for DropdownItems<T> {
    fn from(items: Vec<T>) -> Self {
        Self {
            items,
            matches: None,
        }
    }
}

impl<T> DropdownItems<T> {
    pub fn filter(&mut self, matches: impl Fn(&T) -> bool) {
        let indices = self.matches.get_or_insert_with(Vec::new);
        indices.clear();
        indices.extend(
            self.items
                .iter()
                .enumerate()
                .filter_map(|(i, item)| matches(item).then_some(i)),
        );
    }

    pub fn reset(&mut self) {
        self.matches = None;
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        let source = match &self.matches {
            Some(indices) => *indices.get(index)?,
            None => index,
        };
        self.items.get(source)
    }

    pub fn len(&self) -> usize {
        self.matches.as_ref().map_or(self.items.len(), Vec::len)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        (0..self.len()).map(|i| &self[i])
    }
}

impl<T> std::ops::Index<usize> for DropdownItems<T> {
    type Output = T;
    fn index(&self, index: usize) -> &T {
        self.get(index).expect("dropdown index out of bounds")
    }
}

#[derive(Default)]
pub struct DropdownState {
    pub highlighted: Option<usize>,
    pub search: Option<Box<crate::text_entry::TextEntry>>,
    pub bounds: Option<Rect>,
    label_width: f32,
    offset: f32,
    row_height: f32,
    rows: usize,
    visible: std::ops::Range<usize>,
    viewport: f32,
    separator_height: f32,
    sections: Vec<usize>,
    submenus: Vec<usize>,
    accelerators: std::collections::BTreeMap<usize, String>,
    back: bool,
}

impl DropdownState {
    /// Start a group before this item. Separators occupy space without
    /// consuming an option index or becoming a focus or click target.
    pub fn section_before(&mut self, index: usize) {
        if index > 0
            && let Err(at) = self.sections.binary_search(&index)
        {
            self.sections.insert(at, index);
        }
    }

    /// A trailing accelerator is presentation only. Key dispatch belongs to
    /// the command's keymap, and the accessible menu label stays unchanged.
    pub fn accelerator(&mut self, index: usize, label: String) {
        self.accelerators.insert(index, label);
    }

    pub fn submenu(&mut self, index: usize) {
        self.submenus.push(index);
    }

    pub fn back_row(&mut self) {
        self.back = true;
    }

    fn top(&self, index: usize) -> f32 {
        self.row_height * index as f32
            + self.separator_height * self.sections.partition_point(|&start| start <= index) as f32
    }

    fn extent(&self, count: usize) -> f32 {
        if count == 0 {
            0.
        } else {
            self.top(count - 1) + self.row_height
        }
    }

    pub fn reset_results(&mut self) {
        self.offset = 0.;
        self.highlighted = None;
    }

    pub fn highlight(&mut self, index: usize) {
        self.highlighted = Some(index);
        self.reveal(index);
    }

    fn reveal(&mut self, index: usize) {
        if self.rows == 0 {
            return;
        }
        let top = self.top(index);
        self.offset = self.offset.clamp(
            (top + self.row_height - self.viewport).max(0.).min(top),
            top,
        );
    }

    pub fn can_scroll(&self, count: usize) -> bool {
        self.viewport > 0. && self.extent(count) > self.viewport
    }

    pub fn scroll(&mut self, pixels: f32, count: usize) {
        self.offset =
            (self.offset + pixels).clamp(0., (self.extent(count) - self.viewport).max(0.));
    }
}

#[derive(Clone, Copy)]
enum Options<'a, A> {
    Slice(&'a [DropdownOption<'a, A>]),
    Indexed(&'a dyn Fn(usize) -> DropdownOption<'a, A>),
}

#[derive(Clone, Copy)]
struct PageSlide<'a, A> {
    previous: &'a DropdownState,
    options: Options<'a, A>,
    elapsed: Duration,
    forward: bool,
}

#[derive(Clone, Copy)]
#[must_use]
pub struct Dropdown<'a, A> {
    options: Options<'a, A>,
    slide: Option<PageSlide<'a, A>>,
    count: usize,
    selected: Option<usize>,
    anchor: Rect,
    arrow: Option<Rect>,
    elapsed: Duration,
    exit_elapsed: Option<Duration>,
    search: Option<(&'a str, A, A)>,
}

impl<'a, A: Copy + Eq + Hash> Dropdown<'a, A> {
    pub fn new(options: &'a [DropdownOption<'a, A>], anchor: Rect) -> Self {
        Self::build(
            Options::Slice(options),
            options.len(),
            options.iter().position(|item| item.selected),
            anchor,
        )
    }

    /// Only request rows near the viewport. Pass the selected index so a menu
    /// can align it with the trigger without walking the entire model.
    pub fn indexed(
        count: usize,
        selected: Option<usize>,
        anchor: Rect,
        option: &'a dyn Fn(usize) -> DropdownOption<'a, A>,
    ) -> Self {
        Self::build(Options::Indexed(option), count, selected, anchor)
    }

    fn build(options: Options<'a, A>, count: usize, selected: Option<usize>, anchor: Rect) -> Self {
        Self {
            options,
            slide: None,
            count,
            selected: selected.filter(|i| *i < count),
            anchor,
            arrow: None,
            elapsed: Duration::MAX,
            exit_elapsed: None,
            search: None,
        }
    }

    /// Keep a search entry mounted even when its result list is empty.
    pub fn searchable(mut self, placeholder: &'a str, action: A, clear: A) -> Self {
        self.search = Some((placeholder, action, clear));
        self
    }

    /// Keep the outgoing page visible during navigation without exposing its
    /// controls to hit testing, keyboard traversal or accessibility.
    pub fn slide_from(
        mut self,
        previous: &'a DropdownState,
        option: &'a dyn Fn(usize) -> DropdownOption<'a, A>,
        elapsed: Duration,
        forward: bool,
    ) -> Self {
        self.slide = Some(PageSlide {
            previous,
            options: Options::Indexed(option),
            elapsed,
            forward,
        });
        self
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

    pub fn show<T: Theme + Copy>(
        self,
        frame: &mut Frame<'_, A, T>,
        parent: Rect,
        state: &mut DropdownState,
    ) {
        self.show_on(frame, parent, state, |_, _, _| {
            Ok::<_, std::convert::Infallible>(None)
        })
        .unwrap();
    }

    /// A host may supply a separate surface for the resolved panel. Its canvas
    /// must be transformed from the same logical coordinates as the parent.
    pub fn show_on<'s, T: Theme + Copy, E>(
        self,
        frame: &mut Frame<'_, A, T>,
        parent: Rect,
        state: &mut DropdownState,
        surface: impl FnOnce(
            Rect,
            Rect,
            Option<Rect>,
        ) -> Result<Option<(&'s ika::gpu::canvas::Canvas, Rect)>, E>,
    ) -> Result<(), E> {
        const SYMBOL: f32 = 16.0;
        const LABEL_GAP: f32 = 8.0;
        let mut style = frame.theme.dropdown_style();
        const SEARCH_HEIGHT: f32 = 34.;
        const SEARCH_GAP: f32 = 6.;
        let header = if self.search.is_some() {
            // GTK searchable menus have no pointer or pointer gap. The
            // search field stays above the scrollable 280 × 240–360 list.
            style.gap = 0.;
            style.minimum_width = 280. + style.padding * 2.;
            style.max_content_height = 360.;
            SEARCH_HEIGHT + SEARCH_GAP
        } else {
            0.
        };
        let available = parent.outset(Vec2::splat(-style.padding));
        if available.width() <= 0.0
            || available.height() <= 0.0
            || (self.count == 0 && self.search.is_none())
        {
            state.bounds = None;
            return Ok(());
        }
        let font = if self.search.is_some() {
            FontId::body().semibold()
        } else {
            FontId::body()
        };
        let get = |options: Options<'a, A>, index: usize| match options {
            Options::Slice(options) => options[index],
            Options::Indexed(get) => get(index),
        };
        let option = |index| get(self.options, index);
        let selected = self.selected.filter(|_| {
            self.search.is_none() && matches!(style.placement, DropdownPlacement::OverSelected)
        });
        let pointing =
            self.search.is_none() && matches!(style.placement, DropdownPlacement::BelowCenter);
        let anchor = if pointing {
            self.arrow.unwrap_or(self.anchor)
        } else {
            self.anchor
        };
        let below = (available.bottom() - anchor.bottom() - style.gap).max(0.0);
        let above = (anchor.top() - available.top() - style.gap).max(0.0);
        let cap = style.max_content_height + header + style.padding * 2.0;
        // A dropdown scrolls below the trigger while a whole row fits.
        // Only a real edge should require flipping it.
        let minimum = style.row_height + header + 2. * style.padding;
        let opens_below = below >= minimum || below >= above;
        let room = if selected.is_some() {
            available.height()
        } else if opens_below {
            below
        } else {
            above
        }
        .min(cap);
        let previous_viewport = state.viewport;
        state.rows = (((room - header - style.padding * 2.0) / style.row_height).floor() as usize)
            .max(1)
            .min(self.count);
        state.row_height = style.row_height;
        state.separator_height = style.separator_height;
        state.viewport = state
            .extent(self.count)
            .min((room - header - style.padding * 2.).max(style.row_height));
        state.scroll(0., self.count);
        if self.count > 0
            && previous_viewport != state.viewport
            && let Some(index) = state.highlighted.or(self.selected)
        {
            // Scrolling to the current choice must leave focus in the search
            // entry until the user explicitly navigates into the results.
            let index = index.min(self.count - 1);
            if self.search.is_some() && state.highlighted.is_none() {
                state.reveal(index);
            } else {
                state.highlight(index);
            }
        }
        let mut first = (state.offset / style.row_height).floor() as usize;
        while first > 0 && state.top(first) > state.offset {
            first -= 1
        }
        let mut end = first;
        while end < self.count && state.top(end) < state.offset + state.viewport {
            end += 1
        }
        let visible = first..end;
        state.visible = visible.clone();
        if (self.search.is_none() || state.highlighted.is_some())
            && state
                .highlighted
                .is_none_or(|index| !visible.contains(&index) || option(index).disabled)
        {
            state.highlighted = visible.clone().find(|&index| !option(index).disabled);
        }
        // Like GtkListView, measure the realized rows. Include a page on
        // either side and keep the widest measurement while scrolling so
        // moving past a long label does not shrink the popup under the pointer.
        let start = visible.start.saturating_sub(state.rows);
        let end = (visible.end + state.rows).min(self.count);
        state.label_width = (start..end)
            .map(|index| {
                font.width(option(index).label)
                    + state
                        .accelerators
                        .get(&index)
                        .map_or(0., |key| font.width(key))
            })
            .fold(state.label_width, f32::max)
            .ceil();
        // GtkPopoverMenu's stack is homogeneous horizontally. Keep the native
        // surface stable during the slide and interpolate only the painted panel.
        if let Some(slide) = self.slide {
            state.label_width = state.label_width.max(slide.previous.label_width);
        }
        let natural_width = state.label_width
            + SYMBOL
            + LABEL_GAP
            + 2.0 * (style.padding + nori::button::HORIZONTAL_PADDING);
        let width = if (pointing || selected.is_some()) && !style.match_trigger_width {
            natural_width
        } else {
            natural_width.max(anchor.width())
        }
        .max(style.minimum_width)
        .min(available.width());
        let mut list_height = state.viewport;
        if self.search.is_some() {
            list_height = list_height.max(240_f32.min(room - header - style.padding * 2.));
        }
        let slide = self.slide.and_then(|slide| {
            let (progress, active) = style.page_motion.sample(0., 1., slide.elapsed);
            frame.controls.animating |= active;
            active.then_some((slide, progress.clamp(0., 1.) as f32))
        });
        let (surface_height, display_height) = if let Some((slide, t)) = slide {
            let old = slide.previous.viewport.min(room);
            (old.max(list_height), old + (list_height - old) * t)
        } else {
            (list_height, list_height)
        };
        let height = (header + surface_height + style.padding * 2.).min(available.height());
        let x = match style.placement {
            DropdownPlacement::BelowCenter => anchor.center().x - width * 0.5,
            DropdownPlacement::BelowStart => anchor.left(),
            DropdownPlacement::BelowEnd => anchor.right() - width,
            DropdownPlacement::OverSelected if selected.is_some() => {
                // Align the first glyph, independent of the widest option.
                anchor.left()
                    - style.padding
                    - nori::button::HORIZONTAL_PADDING
                    - SYMBOL
                    - LABEL_GAP
            }
            DropdownPlacement::OverSelected => anchor.right() - width,
        }
        .clamp(available.left(), available.right() - width);
        let y = if let Some(index) = selected {
            // Keep the popup fixed while the list scrolls away from its initial selection.
            let slot = index.min(state.rows - 1);
            anchor.center().y - style.padding - style.row_height * (slot as f32 + 0.5)
        } else if opens_below {
            anchor.bottom() + style.gap
        } else {
            anchor.top() - style.gap - height
        }
        .clamp(available.top(), available.bottom() - height);
        let panel = Rect::from_xywh(x, y, width, height);
        // Placement can change after xdg_popup.configure. Resolve the pointer
        // again against the actual edge, including horizontal sliding.
        let arrow = |panel: Rect| {
            pointing.then(|| {
                let half = (style.arrow_width * 0.5).min(panel.width() * 0.25);
                let inset = (style.radius + half).min(panel.width() * 0.5);
                let x = anchor
                    .center()
                    .x
                    .clamp(panel.left() + inset, panel.right() - inset);
                let y = if panel.center().y >= anchor.center().y {
                    panel.top() - style.gap
                } else {
                    panel.bottom()
                };
                Rect::from_xywh(x - half, y, 2. * half, style.gap)
            })
        };
        let native = surface(panel, anchor, arrow(panel))?;
        let panel = native.map_or(panel, |(_, actual)| actual);
        let opens_below = panel.center().y >= anchor.center().y;
        let mut panel = panel;
        let shrink = (surface_height - display_height).min(panel.height());
        if opens_below {
            panel.max.y -= shrink;
        } else {
            panel.min.y += shrink;
        }
        let (opened, opening) = style.motion.sample(
            0.,
            1.,
            self.elapsed
                .saturating_sub(self.exit_elapsed.unwrap_or_default()),
        );
        let (progress, animating) = self.exit_elapsed.map_or((opened, opening), |exit| {
            style.exit.sample(opened, 0., exit)
        });
        let progress = (progress as f32).clamp(0., 1.);
        let scale = style.opening_scale + (1. - style.opening_scale) * progress;
        let pivot = vec2(
            anchor.center().x.clamp(panel.left(), panel.right()),
            if selected.is_some() {
                anchor.center().y.clamp(panel.top(), panel.bottom())
            } else if opens_below {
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
            if native.is_none() {
                canvas.clip_rect(ika_rect(parent), ika::draw::Corners::Round(0.0));
            }
            if progress < 1.0 {
                canvas.save_layer(progress);
            }
            frame.with_modal_transform(transform, |frame| {
                state.bounds = Some(frame.surface_bounds(panel));
                frame.popover_surface(panel, native.is_some());
                if let Some(arrow) = arrow(panel) {
                    let (base, tip) = if opens_below {
                        (arrow.bottom() + 2., arrow.top())
                    } else {
                        (arrow.top() - 2., arrow.bottom())
                    };
                    frame.painter.convex_polygon(
                        &[
                            vec2(arrow.left(), base),
                            vec2(arrow.center().x, tip),
                            vec2(arrow.right(), base),
                        ],
                        style.surface,
                        Stroke::new(0., Color::TRANSPARENT),
                    );
                }
                let mut viewport = panel.outset(Vec2::splat(-style.padding));
                if let Some((hint, action, clear)) = self.search {
                    let search = state.search.get_or_insert_with(|| {
                        Box::new(crate::text_entry::TextEntry::new(String::new()))
                    });
                    let field = Rect::from_min_size(
                        viewport.min,
                        vec2(viewport.width(), SEARCH_HEIGHT.min(viewport.height())),
                    );
                    crate::TextField::new(search)
                        .autofocus()
                        .placeholder(hint)
                        .show_search(frame, field, action, clear, hint);
                    viewport.min.y = (viewport.top() + header).min(viewport.bottom());
                }
                frame.with_clip(viewport, |frame| {
                    let draw_page = |frame: &mut Frame<'_, A, T>,
                                     state: &DropdownState,
                                     options,
                                     x: f32| {
                        for row_index in state.visible.clone() {
                            let item = get(options, row_index);
                            let slot = Rect::from_xywh(
                                viewport.left() + x,
                                viewport.top() + state.top(row_index) - state.offset,
                                viewport.width(),
                                style.row_height,
                            );
                            if state.sections.binary_search(&row_index).is_ok() {
                                let y = slot.top() - (style.separator_height + 1.) * 0.5;
                                frame.painter.rect_filled(
                                    Rect::from_xywh(slot.left(), y, slot.width(), 1.),
                                    0.,
                                    frame.colors().border,
                                );
                            }
                            let submenu = state.submenus.contains(&row_index);
                            let back = state.back && row_index == 0;
                            Button::new(item.label, item.action)
                                .role(crate::Role::ListBoxOption)
                                .selected(
                                    item.selected
                                        || self.search.is_some()
                                            && state.highlighted == Some(row_index),
                                )
                                .disabled(item.disabled)
                                .radius(Radius::Fixed(style.row_radius))
                                .draw_with(frame, slot, |painter, bounds, _| {
                                    let mark = Item::square(SYMBOL);
                                    let label = Item::stretch(vec2(0., bounds.height()));
                                    let indicator = if back {
                                        DropdownIndicator::Leading
                                    } else if submenu {
                                        DropdownIndicator::Trailing
                                    } else {
                                        style.indicator
                                    };
                                    let (label, check) = match indicator {
                                        DropdownIndicator::Leading => {
                                            let [check, label] =
                                                row(bounds, LABEL_GAP, [mark, label]);
                                            (label, check)
                                        }
                                        DropdownIndicator::Trailing => {
                                            let [label, check] =
                                                row(bounds, LABEL_GAP, [label, mark]);
                                            (label, check)
                                        }
                                        DropdownIndicator::AfterLabel => {
                                            let width = font.width(item.label).ceil().min(
                                                (bounds.width() - SYMBOL - LABEL_GAP).max(0.0),
                                            );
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
                                    let mut label = label;
                                    if let Some(shortcut) = state.accelerators.get(&row_index) {
                                        let width = font.width(shortcut).ceil();
                                        let x = bounds.right() - width;
                                        if x > label.left() + LABEL_GAP + SYMBOL {
                                            label.max.x = x - LABEL_GAP;
                                            painter.system_text_ellipsized(
                                                Rect::from_xywh(
                                                    x,
                                                    bounds.top(),
                                                    width,
                                                    bounds.height(),
                                                ),
                                                shortcut,
                                                font,
                                                foreground.alpha_multiply(0.55),
                                            );
                                        }
                                    }
                                    painter.system_text_ellipsized(
                                        label, item.label, font, foreground,
                                    );
                                    let symbol = if back {
                                        Some("go-previous-symbolic")
                                    } else if submenu {
                                        Some("go-next-symbolic")
                                    } else {
                                        item.selected.then_some("object-select-symbolic")
                                    };
                                    if let Some(symbol) = symbol {
                                        icon(painter, symbol, check, foreground);
                                    }
                                });
                        }
                    };
                    let mut x = 0.;
                    if let Some((slide, t)) = slide {
                        let travel = if slide.forward {
                            viewport.width()
                        } else {
                            -viewport.width()
                        };
                        x = (travel * (1. - t)).round();
                        frame.without_input(|frame| {
                            draw_page(frame, slide.previous, slide.options, x - travel)
                        });
                    }
                    draw_page(frame, state, self.options, x);
                });
            });
            if progress < 1.0 {
                canvas.restore();
            }
            canvas.restore();
        };
        let draw = |frame: &mut Frame<'_, A, T>| {
            if self.exit_elapsed.is_some() {
                frame.without_input(paint);
            } else {
                paint(frame);
            }
        };
        if let Some((canvas, _)) = native {
            draw(&mut Frame {
                painter: crate::canvas::TimelinePainter::themed(canvas, &frame.theme),
                scratch: frame.scratch,
                theme: frame.theme,
                pointer: frame.pointer,
                controls: frame.controls,
            });
        } else {
            draw(frame);
        }
        Ok(())
    }
}
