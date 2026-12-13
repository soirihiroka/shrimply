use crate::{
    Button, Frame, Theme,
    button::Radius,
    canvas::{FontId, Rect, Stroke, StrokeKind, Vec2, ika_rect, vec2},
    icon,
};
use nori_theme::{DropdownIndicator, DropdownPlacement, DropdownStyle};
use panko::{Affine2, Color};
use std::{hash::Hash, time::Duration};

/// A native popup shares the parent's logical coordinates. Its backdrop
/// is the portion of the parent drawable intersecting the popup, on the GPU.
#[derive(Clone, Copy)]
pub struct DropdownSurface<'a> {
    pub canvas: &'a ika::gpu::canvas::Canvas,
    pub panel: Rect,
    pub backdrop: Option<(&'a ika::gpu::wgpu::TextureView, Rect)>,
}

impl<A: Copy + Eq + Hash, T: Theme> Frame<'_, A, T> {
    pub fn popover_surface(&self, panel: Rect, native: Option<DropdownSurface<'_>>) {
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
        if native.is_some() && style.glass.is_some() {
            // The desktop behind a separate swapchain is not our backdrop.
            self.painter.rect_filled(panel, style.radius, style.surface);
        }
        if let Some((view, bounds)) = native.and_then(|surface| surface.backdrop) {
            canvas.save();
            canvas.clip_rect(ika_rect(panel), self.painter.corners(panel, style.radius));
            canvas.image_view_clamped(
                ika_rect(panel),
                ika_rect(bounds),
                view,
                1.,
                ika::gpu::canvas::ImageSampling::Linear,
            );
            canvas.restore();
        }
        self.paint_surface(
            panel,
            style.radius,
            style.surface,
            style.glass,
            native.is_some(),
        );
        self.painter.rect_stroke(
            panel,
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
    text: Option<crate::canvas::TextEnvironment>,
    label_width: f32,
    surface_height: f32,
    // Preserve the initial anchor even if filtering removes the selected choice.
    anchor_index: Option<usize>,
    checks: bool,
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

    /// Keep the native allocation across menu pages, even if the transition
    /// is skipped by reduced motion or a delayed frame.
    pub fn inherit_surface(&mut self, previous: &Self) {
        if self.text.is_none() {
            self.text.clone_from(&previous.text);
        } else if self.text != previous.text {
            return;
        }
        self.label_width = self.label_width.max(previous.label_width);
        self.surface_height = self.surface_height.max(previous.surface_height);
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
    context: bool,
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
            context: false,
            elapsed: Duration::MAX,
            exit_elapsed: None,
            search: None,
        }
    }

    /// Anchor a command menu at the pointer and prefer a side that fits the whole list.
    pub fn context_menu(mut self) -> Self {
        self.context = true;
        self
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
        self.show_on(frame, parent, state, |_, _, _, _| {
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
        surface: impl FnOnce(Rect, Rect, Option<Rect>, f32) -> Result<Option<DropdownSurface<'s>>, E>,
    ) -> Result<(), E> {
        let text = crate::canvas::TextEnvironment::current();
        if state.text.as_ref() != Some(&text) {
            state.text = Some(text);
            state.label_width = 0.;
            state.surface_height = 0.;
            // Re-reveal the current selection even if the viewport stays
            // capped while the number of visible rows changes.
            state.viewport = 0.;
        }
        let mut style = frame.theme.dropdown_style();
        let line = FontId::body().line_height();
        style.row_height = style.row_height.max(line + style.row_gap);
        style.search_height = style.search_height.max(line);
        if self.context {
            style.placement = DropdownPlacement::BelowStart;
            style.gap = 0.;
            if matches!(style.indicator, DropdownIndicator::AfterLabel) {
                style.indicator = DropdownIndicator::Trailing;
            }
        }
        const SEARCH_GAP: f32 = 6.;
        let header = if self.search.is_some() {
            // GTK searchable menus have no pointer or pointer gap. The
            // search field stays above the scrollable 280 × 240–360 list.
            style.gap = 0.;
            style.minimum_width = style.search_minimum.x + style.padding * 2.;
            style.max_content_height = 360.;
            style.search_height + SEARCH_GAP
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
        let overlay = matches!(style.placement, DropdownPlacement::OverSelected);
        let font = if self.search.is_some() && !overlay {
            FontId::body().semibold()
        } else {
            FontId::body()
        };
        let get = |options: Options<'a, A>, index: usize| match options {
            Options::Slice(options) => options[index],
            Options::Indexed(get) => get(index),
        };
        let option = |index| get(self.options, index);
        if state.search.is_none() {
            state.checks = self.selected.is_some();
        }
        if overlay && state.search.is_none() {
            state.anchor_index = self.selected;
        }
        let selected = state.anchor_index;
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
        state.row_height = style.row_height;
        state.separator_height = style.separator_height;
        let list_extent = state.extent(self.count);
        let opens_below = if self.context {
            below >= above || below >= list_extent + style.padding * 2.
        } else {
            below >= minimum || below >= above
        };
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
        state.viewport =
            list_extent.min((room - header - style.padding * 2.).max(style.row_height));
        state.scroll(0., self.count);
        if self.count > 0
            && previous_viewport != state.viewport
            && let Some(index) = state
                .highlighted
                .or(self.selected.filter(|_| !self.context))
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
            .map(|index| MenuRow::new(&style, state, index, font).width(option(index).label))
            .fold(state.label_width, f32::max);
        // GtkPopoverMenu's stack is homogeneous horizontally. Keep the native
        // surface stable during the slide and interpolate only the painted panel.
        if let Some(slide) = self.slide {
            state.inherit_surface(slide.previous);
        }
        let natural_width = state.label_width + 2.0 * (style.padding + style.row_padding);
        let width = if (pointing || selected.is_some()) && !style.match_trigger_width {
            natural_width
        } else {
            natural_width.max(anchor.width())
        }
        .max(style.minimum_width)
        .min(available.width());
        let mut list_height = state.viewport;
        if self.search.is_some() {
            list_height = list_height.max(
                style
                    .search_minimum
                    .y
                    .min(room - header - style.padding * 2.),
            );
        }
        let slide = self.slide.and_then(|slide| {
            let (progress, active) = style.page_motion.sample(0., 1., slide.elapsed);
            frame.controls.animating |= active;
            active.then_some((slide, progress.clamp(0., 1.) as f32))
        });
        let capacity = (room - header - style.padding * 2.).max(style.row_height);
        let display_height = slide.map_or(list_height, |(slide, t)| {
            let old = slide.previous.viewport.min(capacity);
            old + (list_height - old) * t
        });
        state.surface_height = state.surface_height.max(list_height).min(capacity);
        let surface_height = state.surface_height;
        let height = (header + surface_height + style.padding * 2.).min(available.height());
        let x = match style.placement {
            DropdownPlacement::BelowCenter => anchor.center().x - width * 0.5,
            DropdownPlacement::BelowStart => anchor.left(),
            DropdownPlacement::BelowEnd => anchor.right() - width,
            DropdownPlacement::OverSelected if selected.is_some() => {
                // Align the first glyph, independent of the widest option.
                anchor.left()
                    - style.padding
                    - style.row_padding
                    - MenuRow::new(&style, state, 0, font).start
            }
            DropdownPlacement::OverSelected => anchor.right() - width,
        }
        .clamp(available.left(), available.right() - width);
        let y = if let Some(index) = selected {
            // Keep the popup fixed while the list scrolls away from its initial selection.
            let offset =
                (index as f32 * style.row_height).min((surface_height - style.row_height).max(0.));
            anchor.center().y - style.padding - header - offset - style.row_height * 0.5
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
        let shrink = (surface_height - display_height)
            .round()
            .clamp(0., panel.height());
        let native = surface(panel, anchor, arrow(panel), shrink)?;
        let panel = native.map_or(panel, |surface| surface.panel);
        let opens_below = panel.center().y >= anchor.center().y;
        let mut panel = panel;
        if self.search.is_some() || opens_below {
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
                frame.popover_surface(panel, native);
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
                        vec2(viewport.width(), style.search_height.min(viewport.height())),
                    );
                    crate::TextField::new(search)
                        .autofocus()
                        .placeholder(hint)
                        .show_search(frame, field, action, clear, hint);
                    viewport.min.y = (viewport.top() + header).min(viewport.bottom());
                }
                frame.with_clip(viewport, |frame| {
                    let draw_page =
                        |frame: &mut Frame<'_, A, T>, state: &DropdownState, options, x: f32| {
                            for row_index in state.visible.clone() {
                                let item = get(options, row_index);
                                let slot = Rect::from_xywh(
                                    viewport.left() + x,
                                    viewport.top() + state.top(row_index) - state.offset,
                                    viewport.width(),
                                    style.row_height,
                                );
                                MenuRow::new(&style, state, row_index, font).draw(
                                    frame,
                                    slot,
                                    item,
                                    self.context,
                                );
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
        if let Some(DropdownSurface { canvas, .. }) = native {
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

/// One column plan drives intrinsic measurement, separators and painting.
/// Only menus with a checked item need a shared leading check column.
struct MenuRow<'a> {
    style: &'a DropdownStyle,
    font: FontId,
    start: f32,
    end: f32,
    shortcut: Option<(&'a str, f32)>,
    submenu: bool,
    back: bool,
    separator: bool,
    highlighted: bool,
    searching: bool,
}

impl<'a> MenuRow<'a> {
    fn new(style: &'a DropdownStyle, state: &'a DropdownState, index: usize, font: FontId) -> Self {
        let submenu = state.submenus.contains(&index);
        let back = state.back && index == 0;
        let shortcut = state
            .accelerators
            .get(&index)
            .map(|keys| (keys.as_str(), font.width(keys).ceil()));
        let column = style.indicator_size + style.indicator_gap;
        let leading = matches!(style.indicator, DropdownIndicator::Leading);
        let start = if back || leading && state.checks {
            column
        } else {
            0.
        };
        let end = if let Some((_, width)) = shortcut {
            width + column
        } else if submenu || state.checks && !leading {
            column
        } else {
            0.
        };
        Self {
            style,
            font,
            start,
            end,
            shortcut,
            submenu,
            back,
            separator: state.sections.binary_search(&index).is_ok(),
            highlighted: state.highlighted == Some(index),
            searching: state.search.is_some() && state.highlighted.is_some(),
        }
    }

    fn width(&self, label: &str) -> f32 {
        self.start + self.font.width(label).ceil() + self.end
    }

    fn draw<A: Copy + Eq + Hash, T: Theme>(
        &self,
        frame: &mut Frame<'_, A, T>,
        slot: Rect,
        item: DropdownOption<'_, A>,
        context: bool,
    ) {
        let style = self.style;
        let content = slot.outset(vec2(-style.row_padding.min(slot.width() / 2.), 0.));
        let mut label = content;
        label.min.x = (label.left() + self.start).min(content.right());
        label.max.x = (label.right() - self.end).max(label.left());
        if self.separator {
            let (left, right) = if style.separator_align_label {
                (label.left(), content.right())
            } else {
                (
                    slot.left() + style.separator_inset,
                    slot.right() - style.separator_inset,
                )
            };
            frame.painter.rect_filled(
                Rect::from_xywh(
                    left,
                    slot.top() - (style.separator_height + 1.) * 0.5,
                    (right - left).max(0.),
                    1.,
                ),
                0.,
                frame.colors().border,
            );
        }
        let role = crate::Role::ListBoxOption;
        let state = frame.control_state(item.action, slot, item.selected, item.disabled);
        let mut foreground = style.foreground;
        if context && item.selected {
            frame.register_control(item.action, item.label, slot, state, role);
        } else if let Some((bg, fg)) = style.hover_fill {
            if !item.disabled && (state.hovered || state.focused && self.highlighted) {
                frame.painter.rect_filled(slot, style.row_radius, bg);
                foreground = fg;
            }
            frame.register_control(item.action, item.label, slot, state, role);
        } else {
            frame.paint_button(
                Button::new(item.label, item.action)
                    .role(role)
                    .selected(if self.searching {
                        self.highlighted
                    } else {
                        item.selected
                    })
                    .disabled(item.disabled)
                    .radius(Radius::Fixed(style.row_radius))
                    .inset(vec2(0., style.row_gap * 0.5)),
                slot,
            );
            if let Some(target) = frame.last_target(item.action) {
                target.selected = item.selected;
            }
        }
        if item.disabled {
            foreground = foreground.alpha_multiply(0.5);
        }
        let painter = frame.painter.with_clip_rect(slot);
        painter.system_text_ellipsized(label, item.label, self.font, foreground);
        if let Some((keys, width)) = self.shortcut
            && width < content.width()
        {
            painter.system_text_ellipsized(
                Rect::from_xywh(content.right() - width, slot.top(), width, slot.height()),
                keys,
                self.font,
                foreground.alpha_multiply(style.shortcut_opacity),
            );
        }
        let size = style.indicator_size;
        let (symbol, x) = if self.back {
            ("go-previous-symbolic", content.left())
        } else if self.submenu {
            ("go-next-symbolic", content.right() - size)
        } else if item.selected {
            (
                "object-select-symbolic",
                match style.indicator {
                    DropdownIndicator::Leading => content.left(),
                    DropdownIndicator::Trailing => content.right() - size,
                    DropdownIndicator::AfterLabel => {
                        (label.left() + self.font.width(item.label).ceil() + style.indicator_gap)
                            .min(content.right() - size)
                    }
                },
            )
        } else {
            return;
        };
        icon(
            &painter,
            symbol,
            Rect::from_xywh(x, slot.center().y - size / 2., size, size),
            foreground,
        );
    }
}
