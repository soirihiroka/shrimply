use crate::{
    Button, Frame, Modal, Role, RowGroup, ScrollView, TextField, Theme,
    button::Radius,
    canvas::{FontId, Rect, TextEnvironment, Vec2, ika_rect, vec2},
    icon,
    math::{hbar, inset_x, is_empty, lerp, open_exit_progress},
    text_entry::TextEntry,
};
mod navigation;
use ika::gpu::scene::materials::Popover;
pub use navigation::DropdownKey;
use nori_input::MenuItem;
use nori_theme::{DropdownIndicator, DropdownPlacement, DropdownStyle};
use panko::Color;
use std::{hash::Hash, rc::Rc, time::Duration};

/// A native popup shares the parent's logical coordinates. Its backdrop
/// is the portion of the parent drawable intersecting the popup, on the GPU.
#[derive(Clone, Copy)]
pub struct DropdownSurface<'a> {
    pub canvas: &'a ika::gpu::canvas::Canvas,
    pub panel: Rect,
    pub backdrop: Option<(&'a ika::gpu::wgpu::TextureView, Rect)>,
}

impl<A: Copy + Eq + Hash, T: Theme> Frame<'_, A, T> {
    /// Paint a drag preview above the pointer, outside the source's clip and hit targets.
    pub fn drag_surface(&self, viewport: Rect, size: Vec2) -> Option<Rect> {
        let point = self.pointer.position.filter(|&p| viewport.contains(p))?;
        let anchor = Rect::from_center_size(point, Vec2::splat(32.));
        let bounds = crate::math::floating_toolbar_bounds(viewport, anchor, size, 0.);
        let bounds = crate::clipped(bounds, Some(viewport));
        if is_empty(bounds) {
            return None;
        }
        self.popover_surface(bounds, None);
        Some(bounds)
    }

    pub fn popover_surface(&self, panel: Rect, native: Option<DropdownSurface<'_>>) {
        self.menu_surface(panel, native, None, &self.theme.dropdown_style());
    }

    pub(crate) fn menu_surface(
        &self,
        panel: Rect,
        native: Option<DropdownSurface<'_>>,
        arrow: Option<Rect>,
        style: &DropdownStyle,
    ) {
        use ika::draw::Corners;

        let canvas = self.painter.canvas();
        let glass_shape = style.glass_size.is_some();
        let backdrop = native.and_then(|surface| surface.backdrop);
        let shape = Popover {
            panel: ika_rect(panel),
            radius: style.radius,
            center: arrow.map_or(0., |a| a.center().x),
            inset: arrow.map_or(0., |a| {
                if a.top() < panel.top() {
                    -a.height()
                } else {
                    a.height()
                }
            }),
        };
        let body = arrow.map_or(shape.panel, |a| shape.panel.union(&ika_rect(a)));
        let padding = ika::gpu::scene::materials::Glass::INTERACTIVE_PADDING;
        let padded = body.inflate(padding, padding);
        let paint = || {
            if let Some(style_glass) = style.glass {
                let glass = crate::composition::glass_material(
                    canvas,
                    Corners::Round(style.radius),
                    style_glass,
                    panel.size().min_element(),
                );
                let material = glass.menu(
                    self.colors().dark,
                    style_glass.frost,
                    arrow.map(|_| shape),
                    backdrop.is_some(),
                );
                canvas.material(padded, Corners::Round(0.), material);
            } else if glass_shape {
                canvas.material(body, Corners::Round(0.), shape.ink(style.surface, 0.));
            } else {
                self.painter.rect_filled(panel, style.radius, style.surface);
            }
        };
        if let Some((view, bounds)) = backdrop.filter(|_| style.glass.is_some()) {
            // Filter the entire popup drawable. Mask only the result, so the
            // glass can bend pixels from outside the menu into its rim.
            let [width, height] = canvas.size();
            let drawable = crate::math::transform_rect(
                canvas.local_to_device().inverse(),
                Rect::from_xywh(0., 0., width as f32, height as f32),
            );
            canvas.mask(
                || {
                    canvas.image_view_clamped(
                        ika_rect(drawable),
                        ika_rect(bounds),
                        view,
                        1.,
                        ika::gpu::canvas::ImageSampling::Linear,
                    );
                    paint();
                },
                || canvas.material(padded, Corners::Round(0.), shape.glass_mask()),
            );
        } else {
            paint();
        }
        if glass_shape {
            self.painter.popover_shadows(shape, body, style.shadows);
            if style.glass.is_none() {
                canvas.material(body, Corners::Round(0.), shape.ink(style.border, 0.5));
            }
            return;
        }
        self.painter
            .offset_shadows(panel, style.radius, Color::<f32>::BLACK, style.shadows);
        self.painter
            .stroke_inside(panel, style.radius, 1., style.border);
    }
}

#[derive(Clone, Copy)]
pub struct DropdownOption<'a, A> {
    pub action: A,
    pub label: &'a str,
    pub selected: bool,
    pub disabled: bool,
    pub trailing_icon: Option<&'a str>,
}

/// Indexed menu data. Filtering changes the visible indices only, leaving
/// command payloads in place even for very large selectors.
pub struct DropdownItems<T> {
    items: Vec<T>,
    rows: nori::virtual_list::RowFilter,
}

impl<T> From<Vec<T>> for DropdownItems<T> {
    fn from(items: Vec<T>) -> Self {
        Self {
            items,
            rows: Default::default(),
        }
    }
}

impl<T> DropdownItems<T> {
    pub fn filter(&mut self, matches: impl Fn(&T) -> bool) {
        self.rows.filter(&self.items, matches);
    }

    pub fn reset(&mut self) {
        self.rows.reset();
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        self.iter().nth(index)
    }

    pub fn len(&self) -> usize {
        self.iter().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &T> {
        self.rows.indices(self.items.len()).map(|i| &self.items[i])
    }
}

impl<T> std::ops::Index<usize> for DropdownItems<T> {
    type Output = T;
    fn index(&self, index: usize) -> &T {
        self.get(index).expect("dropdown index out of bounds")
    }
}

#[derive(Default, PartialEq)]
struct MenuColumns {
    indicator: f32,
    leading: bool,
    checks: bool,
    semibold: bool,
}

#[derive(Default)]
pub struct DropdownState {
    /// Keep the opening input modality through filtering and page changes.
    pub bottom_sheet: bool,
    pub swipe: crate::modal::SheetSwipe,
    pub highlighted: Option<usize>,
    pub search: Option<Box<crate::text_entry::TextEntry>>,
    pub bounds: Option<Rect>,
    text: Option<crate::canvas::TextEnvironment>,
    label_width: f32,
    measured: std::ops::Range<usize>,
    columns: MenuColumns,
    surface_height: f32,
    // Preserve the initial anchor even if filtering removes the selected choice.
    anchor_index: Option<usize>,
    pub list: crate::VirtualList,
    row_height: f32,
    rows: usize,
    visible: std::ops::Range<usize>,
    viewport: f32,
    separator_height: f32,
    sections: Vec<usize>,
    items: std::collections::BTreeMap<usize, Rc<MenuItem>>,
    commands: bool,
    keyboard: bool,
    back: bool,
}

impl DropdownState {
    pub fn exit_duration(&self, theme: &impl Theme) -> Duration {
        if self.bottom_sheet {
            theme.modal_style().exit.duration
        } else {
            theme.dropdown_style().exit.duration
        }
    }

    /// Start a group before this item. Separators occupy space without
    /// consuming an option index or becoming a focus or click target.
    pub fn section_before(&mut self, index: usize) {
        if index > 0
            && let Err(at) = self.sections.binary_search(&index)
        {
            self.sections.insert(at, index);
        }
    }

    pub fn has_section_before(&self, index: usize) -> bool {
        self.sections.binary_search(&index).is_ok()
    }

    fn item(&mut self, index: usize) -> &mut MenuItem {
        self.measured = 0..0;
        Rc::make_mut(self.items.entry(index).or_default())
    }

    /// A trailing accelerator is presentation only. Key dispatch belongs to
    /// the command's keymap, and the accessible menu label stays unchanged.
    pub fn accelerator(&mut self, index: usize, label: String) {
        self.item(index).shortcut = Some(label);
    }

    pub fn submenu(&mut self, index: usize) {
        self.item(index).submenu = true;
    }

    pub fn checkable(&mut self, index: usize) {
        self.item(index).check_role = Some(crate::Role::MenuItemCheckBox);
    }

    pub fn radio(&mut self, index: usize) {
        self.item(index).check_role = Some(crate::Role::MenuItemRadio);
    }

    /// Command menus cycle focus and expose menu items. Selectors retain
    /// listbox semantics and leave Tab available for dismissing the popup.
    pub fn command_menu(&mut self) {
        self.commands = true;
    }

    pub fn is_command_menu(&self) -> bool {
        self.commands
    }

    pub fn pointer_moved(&mut self, hovered: Option<usize>) {
        self.keyboard = false;
        if self.commands && self.search.is_none() && hovered.is_some() {
            self.highlighted = hovered;
        }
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

    /// Preserve the parent row and input modality across a page slide.
    pub fn submenu_page(&mut self, index: usize) -> Self {
        self.highlighted = Some(index);
        self.reveal(index);
        let mut child = Self {
            commands: true,
            bottom_sheet: self.bottom_sheet,
            keyboard: self.keyboard,
            back: true,
            highlighted: Some(1),
            ..Self::default()
        };
        child.inherit_surface(self);
        child.section_before(1);
        child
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
        self.measured = 0..0;
        self.list.reset();
        self.keyboard = false;
        self.highlighted = None;
    }

    pub fn highlight(&mut self, index: usize) {
        self.keyboard = true;
        self.highlighted = Some(index);
        self.reveal(index);
    }

    fn reveal(&mut self, index: usize) {
        if self.rows == 0 {
            return;
        }
        let top = self.top(index);
        self.list.reveal(top..top + self.row_height);
    }
}

type OptionFn<'a, A> = &'a dyn Fn(usize) -> DropdownOption<'a, A>;

const SEARCH_GAP: f32 = 6.;

#[derive(Clone, Copy)]
struct PageSlide<'a, A> {
    previous: &'a DropdownState,
    options: OptionFn<'a, A>,
    elapsed: Duration,
    forward: bool,
}

#[derive(Clone, Copy)]
#[must_use]
pub struct Dropdown<'a, A> {
    options: OptionFn<'a, A>,
    slide: Option<PageSlide<'a, A>>,
    count: usize,
    selected: Option<usize>,
    anchor: Rect,
    arrow: Option<Rect>,
    context: bool,
    at_pointer: bool,
    fit_field: bool,
    stable_labels: bool,
    elapsed: Duration,
    exit_elapsed: Option<Duration>,
    back_preview: Option<crate::modal::BackPreview>,
    search: Option<(&'a str, A, A)>,
}

impl<'a, A: Copy + Eq + Hash> Dropdown<'a, A> {
    /// Only request rows near the viewport. Pass the selected index so a menu
    /// can align it with the trigger without walking the entire model.
    pub fn indexed(
        count: usize,
        selected: Option<usize>,
        anchor: Rect,
        option: OptionFn<'a, A>,
    ) -> Self {
        Self {
            options: option,
            slide: None,
            count,
            selected: selected.filter(|i| *i < count),
            anchor,
            arrow: None,
            context: false,
            at_pointer: false,
            fit_field: false,
            stable_labels: false,
            elapsed: Duration::MAX,
            exit_elapsed: None,
            back_preview: None,
            search: None,
        }
    }

    crate::setters!(flag
        /// Anchor a selector at the pointer and prefer a side that fits the list.
        at_pointer,
        /// Align with the field and use its width, subject to the menu minimum.
        fit_field,
        /// Reuse measured pages while the labels are stable. Call
        /// DropdownState::reset_results when replacing or filtering the model.
        stable_labels
    );
    crate::setters!(exit_elapsed: Option<Duration>, back_preview: Option<crate::modal::BackPreview>);

    /// Anchor a command menu at the pointer and prefer a side that fits the whole list.
    pub fn context_menu(mut self) -> Self {
        self.context = true;
        self.at_pointer = true;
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
        option: OptionFn<'a, A>,
        elapsed: Duration,
        forward: bool,
    ) -> Self {
        self.slide = Some(PageSlide {
            previous,
            options: option,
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

    fn resolve_style<T: Theme>(
        self,
        frame: &Frame<'_, A, T>,
        state: &mut DropdownState,
    ) -> (DropdownStyle, FontId) {
        let mut style = frame.theme.dropdown_style();
        let body = crate::combo_row::picker_font(style);
        let line = body.line_height();
        style.row_height = style.row_height.max(line + style.row_gap);
        style.search_height = style.search_height.max(line);
        if self.fit_field || self.at_pointer {
            style.placement = DropdownPlacement::BelowStart;
            style.gap = 0.;
        }
        if self.fit_field && !state.bottom_sheet {
            // The field inset already includes the menu's outer padding.
            style.row_padding = (style.row_padding - style.padding).max(0.);
        }
        if self.context {
            state.command_menu();
        }
        if self.at_pointer && matches!(style.indicator, DropdownIndicator::AfterLabel) {
            style.indicator = DropdownIndicator::Trailing;
        }
        let glass_commands = state.commands
            && !state.bottom_sheet
            && self.search.is_none()
            && style.glass_size.is_some();
        if glass_commands && !self.context {
            // The 9.75pt tip stops 3.25pt short of the trigger.
            style.placement = DropdownPlacement::BelowCenter;
            style.gap = 13.;
            style.arrow_width = 28.;
        }
        if self.search.is_some() {
            style.gap = 0.;
            style.minimum_width = style.search_minimum.x + style.padding * 2.;
            style.max_content_height = 360.;
        }
        if state.bottom_sheet {
            let sheet = frame.theme.sheet_style();
            style.row_height = style.row_height.max(sheet.row_height);
            if let Some(height) = sheet.sidebar_search {
                style.search_height = style.search_height.max(height);
            }
            if !(state.commands && self.search.is_some()) {
                style.padding = style.sheet_padding;
            }
            style.foreground = frame.colors().foreground;
            style.indicator = DropdownIndicator::Trailing;
            if !state.commands {
                style.row_radius = 0.;
                style.row_gap = 0.;
            }
        }
        let overlay =
            !state.bottom_sheet && matches!(style.placement, DropdownPlacement::OverSelected);
        let semibold = self.search.is_some() && !overlay && !state.bottom_sheet;
        let font = if semibold { body.semibold() } else { body };
        let columns = MenuColumns {
            indicator: style.indicator_size + style.indicator_gap,
            leading: matches!(style.indicator, DropdownIndicator::Leading),
            checks: self.selected.is_some()
                || state.items.values().any(|item| item.check_role.is_some())
                || (state.search.is_some() && state.columns.checks),
            semibold,
        };
        if state.columns != columns || !self.stable_labels {
            state.measured = 0..0;
        }
        if glass_commands && !columns.checks {
            // Without a check column the labels align with the separator.
            style.row_padding = style.separator_inset;
            style.minimum_width = 2. * style.radius + style.arrow_width;
        }
        state.columns = columns;
        if overlay && !state.commands && self.search.is_none() && state.search.is_none() {
            state.anchor_index = self.selected;
            if self.search.is_none() && style.glass_size.is_some() && self.selected.is_some() {
                // A picker fits its longest value, including compact choices like Yes/No.
                style.minimum_width = 0.;
                if state.viewport == 0. && state.highlighted.is_none() {
                    state.keyboard = true;
                }
            }
        }
        state.row_height = style.row_height;
        state.separator_height = style.separator_height;
        (style, font)
    }

    fn layout_rows(
        self,
        style: &DropdownStyle,
        state: &mut DropdownState,
        list_extent: f32,
        capacity: f32,
    ) {
        let previous_viewport = state.viewport;
        state.rows = ((capacity / style.row_height).floor() as usize)
            .max(1)
            .min(self.count);
        state.viewport = list_extent.min(capacity);
        state.list.set_extent(list_extent, state.viewport);
        if self.count > 0
            && previous_viewport != state.viewport
            && let Some(index) = state
                .highlighted
                .or(self.selected.filter(|_| !state.commands))
        {
            let index = index.min(self.count - 1);
            if self.search.is_none() || state.highlighted.is_some() {
                state.highlighted = Some(index);
            }
            state.reveal(index);
        }
        let mut first = (state.list.offset / style.row_height).floor() as usize;
        while first > 0 && state.top(first) > state.list.offset {
            first -= 1;
        }
        let mut end = first;
        while end < self.count && state.top(end) < state.list.offset + state.viewport {
            end += 1;
        }
        let visible = first..end;
        state.visible = visible.clone();
        if (self.search.is_none() || state.highlighted.is_some())
            && state
                .highlighted
                .is_none_or(|index| !visible.contains(&index) || (self.options)(index).disabled)
        {
            state.highlighted = visible
                .clone()
                .find(|&index| !(self.options)(index).disabled);
        }
    }

    fn paint_contents<T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        style: &DropdownStyle,
        state: &mut DropdownState,
        (panel, header): (Rect, f32),
        font: FontId,
        slide: Option<(PageSlide<'a, A>, f32)>,
    ) {
        state.bounds = Some(frame.surface_bounds(panel));
        let mut viewport = panel.outset(Vec2::splat(-style.padding));
        if let Some((hint, action, clear)) = self.search {
            let search = state
                .search
                .get_or_insert_with(|| Box::new(TextEntry::new(String::new())));
            let field = Rect::from_min_size(
                viewport.min,
                vec2(viewport.width(), style.search_height.min(viewport.height())),
            );
            // The menu already supplies the glass background.
            TextField::new(search)
                .background(frame.theme.entry_style(true).background)
                .autofocus()
                .placeholder(hint)
                .show_search(frame, field, action, clear, hint);
            viewport.min.y = (viewport.top() + header).min(viewport.bottom());
        }
        let offset = crate::scrollbar::scroll_offset(frame, &mut state.list);
        let view = ScrollView::new(viewport).scrolled(&state.list);
        view.clip(frame, |frame, _| {
            if state.bottom_sheet && !state.commands && state.viewport > 0. {
                let metrics = MenuMetrics::new(style, state, font);
                let card =
                    Rect::from_min_size(viewport.min, vec2(viewport.width(), state.viewport));
                let gap = frame.theme.row_group_style().gap;
                let rows = state.visible.clone().map(|index| {
                    let start = state.top(index) - offset;
                    (index, start..start + style.row_height - gap)
                });
                RowGroup::new(&frame.theme).show_layout(frame, card, rows, |frame, index, slot| {
                    metrics.draw_row(frame, state, index, slot, (self.options)(index))
                });
            } else {
                let draw_page = |frame: &mut Frame<'_, A, T>,
                                 page: &DropdownState,
                                 options: OptionFn<'a, A>,
                                 origin: Vec2| {
                    let metrics = MenuMetrics::new(style, page, font);
                    for index in page.visible.clone() {
                        let slot = Rect::from_xywh(
                            origin.x,
                            origin.y + page.top(index),
                            viewport.width(),
                            style.row_height,
                        );
                        metrics.draw_row(frame, page, index, slot, options(index));
                    }
                };
                let x = if let Some((slide, t)) = slide {
                    let travel = if slide.forward {
                        viewport.width()
                    } else {
                        -viewport.width()
                    };
                    let x = (travel * (1. - t)).round();
                    let previous = slide
                        .previous
                        .list
                        .displaced_offset(frame.theme.scroll_behavior());
                    frame.without_input(|frame| {
                        draw_page(
                            frame,
                            slide.previous,
                            slide.options,
                            viewport.min + vec2(x - travel, -previous),
                        )
                    });
                    x
                } else {
                    0.
                };
                draw_page(frame, state, self.options, viewport.min + vec2(x, -offset));
            }
        });
        viewport.max.x = panel.right();
        let top_inset = (style.radius * 0.65 - (viewport.top() - panel.top())).max(0.);
        let bottom_inset = (style.radius * 0.65 - (panel.bottom() - viewport.bottom())).max(0.);
        ScrollView::new(viewport)
            .scrollbar_insets(top_inset, bottom_inset)
            .bounce_when_short(self.search.is_some() && self.count > 0)
            .paint_overlay(frame, &mut state.list);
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
        let text = TextEnvironment::current();
        if state.text.as_ref() != Some(&text) {
            state.text = Some(text);
            state.label_width = 0.;
            state.measured = 0..0;
            state.surface_height = 0.;
            state.viewport = 0.;
        }
        let (style, font) = self.resolve_style(frame, state);
        let available = parent.outset(Vec2::splat(-style.padding));
        if is_empty(available) || (self.count == 0 && self.search.is_none()) {
            state.bounds = None;
            state.list.detach();
            return Ok(());
        }
        let header = self.search.map_or(0., |_| style.search_height + SEARCH_GAP);
        let list_extent = state.extent(self.count);
        let slide = self.slide.and_then(|slide| {
            let (progress, active) = style.page_motion.sample(0., 1., slide.elapsed);
            frame.controls.animating |= active;
            active.then_some((slide, progress.clamp(0., 1.) as f32))
        });
        if state.bottom_sheet {
            let list_height = if self.search.is_some() {
                let [min, max] = if state.commands {
                    style.sheet_search_height
                } else {
                    [0., style.sheet_content.y]
                };
                state.surface_height = state.surface_height.max(list_extent.clamp(min, max));
                state.surface_height
            } else {
                slide
                    .map_or(list_extent, |(s, t)| {
                        lerp(s.previous.viewport, list_extent, t)
                    })
                    .min(style.sheet_content.y)
            };
            let size = vec2(
                style.sheet_content.x,
                list_height + header + 2. * style.padding,
            );
            frame.with_input(self.exit_elapsed.is_none(), |frame| {
                let pull = state.swipe.progress(
                    &mut frame.controls.animating,
                    frame.theme.modal_style().motion,
                    self.exit_elapsed.is_some(),
                );
                let shell = Modal::new(size)
                    .opening_elapsed(self.elapsed)
                    .exit_elapsed(self.exit_elapsed)
                    .bottom_sheet(pull)
                    .back_preview(self.back_preview)
                    .show(frame, parent, frame.pointer, |frame, panel| {
                        let capacity = (panel.height() - header - 2. * style.padding).max(0.);
                        self.layout_rows(&style, state, list_extent, capacity);
                        self.paint_contents(frame, &style, state, (panel, header), font, slide);
                    });
                state.bounds = Some(shell);
            });
            return Ok(());
        }
        let (panel, anchor, pointing, shrink) =
            self.layout_popover(&style, state, available, header, list_extent, slide, font);
        let arrow = |panel: Rect| {
            if style.glass_size.is_some() && panel.width() < style.radius * 2. + style.arrow_width {
                return None;
            }
            pointing.then(|| {
                let half = if style.glass_size.is_some() {
                    style.arrow_width * 0.5
                } else {
                    (style.arrow_width * 0.5).min(panel.width() * 0.25)
                };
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
        let native = surface(panel, anchor, arrow(panel), shrink)?;
        let mut panel = native.map_or(panel, |s| s.panel);
        let opens_below = panel.center().y >= anchor.center().y;
        if self.search.is_some() || opens_below {
            panel.max.y -= shrink;
        } else {
            panel.min.y += shrink;
        }
        let (_, progress, animating) = open_exit_progress(
            style.motion,
            style.exit,
            Some(self.elapsed),
            self.exit_elapsed,
            0.,
        );
        let progress = (progress as f32).clamp(0., 1.);
        let scale = lerp(style.opening_scale, 1., progress);
        let pivot = vec2(
            anchor.center().x.clamp(panel.left(), panel.right()),
            if state.anchor_index.is_some() {
                anchor.center().y.clamp(panel.top(), panel.bottom())
            } else if opens_below {
                panel.top()
            } else {
                panel.bottom()
            },
        );
        frame.controls.animating |= animating;
        let base_transform = panko::Affine2::from_scale_angle_translation(
            Vec2::splat(scale),
            0.0,
            pivot * (1.0 - scale),
        );
        let back_transform = self.back_preview.map_or(panko::Affine2::IDENTITY, |b| {
            b.main_container_transform(panel)
        });
        let mut paint = |frame: &mut Frame<'_, A, T>| {
            frame.with_input(self.exit_elapsed.is_none(), |frame| {
                frame.show_overlay_shell_transform(
                    native.is_none().then_some(parent),
                    progress,
                    back_transform * base_transform,
                    |frame| {
                        let arrow = arrow(panel);
                        let glass = style.glass_size.is_some();
                        frame.menu_surface(panel, native, arrow.filter(|_| glass), &style);
                        if let Some(arrow) = arrow.filter(|_| !glass) {
                            let (base, tip) = if opens_below {
                                (arrow.bottom() + 2., arrow.top())
                            } else {
                                (arrow.top() - 2., arrow.bottom())
                            };
                            frame.painter.polygon_filled(
                                &[
                                    vec2(arrow.left(), base),
                                    vec2(arrow.center().x, tip),
                                    vec2(arrow.right(), base),
                                ],
                                style.surface,
                            );
                        }
                        self.paint_contents(frame, &style, state, (panel, header), font, slide);
                    },
                );
            });
        };
        if let Some(DropdownSurface { canvas, .. }) = native {
            frame.on_canvas(canvas, |local| paint(local));
        } else {
            paint(frame);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn layout_popover(
        self,
        style: &DropdownStyle,
        state: &mut DropdownState,
        available: Rect,
        header: f32,
        list_extent: f32,
        slide: Option<(PageSlide<'a, A>, f32)>,
        font: FontId,
    ) -> (Rect, Rect, bool, f32) {
        let selected = state.anchor_index;
        let pointing =
            self.search.is_none() && matches!(style.placement, DropdownPlacement::BelowCenter);
        let anchor = if pointing {
            self.arrow.unwrap_or(self.anchor)
        } else {
            self.anchor
        };
        let pad2 = style.padding * 2.;
        let chrome = header + pad2;
        let below = (available.bottom() - anchor.bottom() - style.gap).max(0.0);
        let above = (anchor.top() - available.top() - style.gap).max(0.0);
        let opens_below = if self.at_pointer || (pointing && style.glass_size.is_some()) {
            below >= above || below >= list_extent.min(style.max_content_height) + chrome
        } else {
            below >= style.row_height + chrome || below >= above
        };
        let room = if selected.is_some() {
            available.height()
        } else if opens_below {
            below
        } else {
            above
        }
        .min(style.max_content_height + chrome);
        let capacity = (room - chrome).max(style.row_height);
        self.layout_rows(style, state, list_extent, capacity);
        let metrics = MenuMetrics::new(style, state, font);
        if !self.fit_field {
            let start = state.visible.start.saturating_sub(state.rows);
            let end = (state.visible.end + state.rows).min(self.count);
            let unseen =
                (start..end.min(state.measured.start)).chain(start.max(state.measured.end)..end);
            state.label_width = unseen
                .map(|index| {
                    let opt = (self.options)(index);
                    metrics.row_width(state, index, opt.label, opt.trailing_icon.is_some())
                })
                .fold(state.label_width, f32::max);
            state.measured = start..end;
        }
        if let Some(slide) = self.slide {
            state.inherit_surface(slide.previous);
        }
        let trailing = if self.search.is_none() && style.glass_size.is_some() && selected.is_some()
        {
            style.indicator_gap
        } else {
            0.
        };
        let natural_width =
            (state.label_width + pad2 + style.row_padding * 2. + trailing).max(style.minimum_width);
        let width = if self.fit_field {
            anchor.width()
        } else if (pointing || selected.is_some()) && !style.match_trigger_width {
            natural_width
        } else {
            natural_width.max(anchor.width())
        }
        .min(available.width());
        let mut list_height = state.viewport;
        if self.search.is_some() {
            list_height = list_height.max(style.search_minimum.y.min(room - chrome));
        }
        let display_height = slide.map_or(list_height, |(s, t)| {
            lerp(s.previous.viewport.min(capacity), list_height, t)
        });
        state.surface_height = state.surface_height.max(list_height).min(capacity);
        let surface_height = state.surface_height;
        let height = (chrome + surface_height).min(available.height());
        let x = match style.placement {
            DropdownPlacement::BelowCenter => anchor.center().x - width * 0.5,
            DropdownPlacement::BelowStart => anchor.left(),
            DropdownPlacement::BelowEnd => anchor.right() - width,
            DropdownPlacement::OverSelected if selected.is_some() => {
                anchor.left() - style.padding - style.row_padding - metrics.row_start(0)
            }
            DropdownPlacement::OverSelected => anchor.right() - width,
        }
        .clamp(available.left(), available.right() - width);
        let y = if let Some(index) = selected {
            let offset = state
                .top(index)
                .min((surface_height - style.row_height).max(0.));
            anchor.center().y - style.padding - header - offset - style.row_height * 0.5
        } else if opens_below {
            anchor.bottom() + style.gap
        } else {
            anchor.top() - style.gap - height
        }
        .clamp(available.top(), available.bottom() - height);
        let panel = Rect::from_xywh(x, y, width, height);
        let shrink = (surface_height - display_height)
            .round()
            .clamp(0., panel.height());
        (panel, anchor, pointing, shrink)
    }
}

/// Page-wide column metrics computed once per dropdown frame.
struct RowLayout<'b> {
    metadata: Option<&'b Rc<MenuItem>>,
    shortcut: Option<(&'b str, f32)>,
    submenu: bool,
    start: f32,
    end: f32,
}

struct MenuMetrics<'a> {
    style: &'a DropdownStyle,
    font: FontId,
    line_height: f32,
    base_start: f32,
    base_end: f32,
    indicator: f32,
    commands: bool,
    boxed: bool,
    keyboard: bool,
    back: bool,
}

impl<'a> MenuMetrics<'a> {
    fn new(style: &'a DropdownStyle, state: &DropdownState, font: FontId) -> Self {
        let c = &state.columns;
        let ind = if c.checks { c.indicator } else { 0. };
        Self {
            style,
            font,
            line_height: font.line_height(),
            base_start: if c.leading { ind } else { 0. },
            base_end: if c.leading { 0. } else { ind },
            indicator: c.indicator,
            commands: state.commands,
            boxed: state.bottom_sheet && !state.commands,
            keyboard: state.keyboard,
            back: state.back,
        }
    }

    fn row_start(&self, index: usize) -> f32 {
        if self.back && index == 0 {
            self.indicator
        } else {
            self.base_start
        }
    }

    fn row_meta<'b>(&self, state: &'b DropdownState, index: usize) -> RowLayout<'b> {
        let metadata = state.items.get(&index);
        let submenu = metadata.is_some_and(|item| item.submenu);
        let shortcut = metadata
            .and_then(|item| item.shortcut.as_deref())
            .map(|keys| (keys, self.font.width(keys).ceil()));
        let end = match (shortcut, submenu) {
            (Some((_, width)), _) => width + self.indicator,
            (None, true) => self.indicator,
            (None, false) => self.base_end,
        };
        RowLayout {
            metadata,
            shortcut,
            submenu,
            start: self.row_start(index),
            end,
        }
    }

    fn row_width(
        &self,
        state: &DropdownState,
        index: usize,
        label: &str,
        has_trailing_icon: bool,
    ) -> f32 {
        let meta = self.row_meta(state, index);
        let badge = if has_trailing_icon {
            self.indicator
        } else {
            0.
        };
        meta.start + self.font.width(label).ceil() + meta.end + badge
    }

    fn draw_row<A: Copy + Eq + Hash, T: Theme>(
        &self,
        frame: &mut Frame<'_, A, T>,
        state: &DropdownState,
        index: usize,
        slot: Rect,
        item: DropdownOption<'_, A>,
    ) {
        let style = self.style;
        let meta = self.row_meta(state, index);
        let back = self.back && index == 0;
        let content = inset_x(slot, style.row_padding);
        let badge_space = if item.trailing_icon.is_some() {
            self.indicator
        } else {
            0.
        };
        let mut label = content;
        label.min.x = (label.left() + meta.start).min(content.right());
        label.max.x = (label.right() - meta.end - badge_space).max(label.left());
        if state.sections.binary_search(&index).is_ok() {
            let mut line = inset_x(slot, style.separator_inset);
            if style.separator_align_label {
                line.min.x = line.left().max(label.left());
                line.max.x = line.right().min(content.right());
            }
            let y = slot.top() - (style.separator_height + 1.) * 0.5;
            let colors = frame.colors();
            let color = if style.glass_size.is_some() {
                colors
                    .foreground
                    .alpha_multiply(if colors.dark { 0.15 } else { 0.12 })
            } else {
                colors.border
            };
            frame.paint_separator(hbar(line, y, 1.), color);
        }
        let role = if self.commands {
            meta.metadata
                .and_then(|m| m.check_role)
                .unwrap_or(Role::MenuItem)
        } else {
            Role::ListBoxOption
        };
        let mut control = frame.control_state(item.action, slot, item.selected, item.disabled);
        frame.register_control(item.action, item.label, slot, control, role);
        if let Some(target) = frame.last_target(item.action) {
            target.menu = meta.metadata.cloned();
        }
        if !frame.is_visible(slot) {
            return;
        }
        control.focused = false;
        if self.keyboard {
            control.hovered = state.highlighted == Some(index);
        }
        control.selected = !self.commands && !self.boxed && !self.keyboard && item.selected;
        let mut foreground = style.foreground;
        if let Some((bg, fg)) = style.hover_fill {
            if !item.disabled && control.hovered {
                frame.painter.rect_filled(slot, style.row_radius, bg);
                foreground = fg;
            }
        } else {
            frame.button_surface(
                &Button::new(item.label, item.action)
                    .radius(Radius::Fixed(style.row_radius))
                    .inset(vec2(0., style.row_gap * 0.5)),
                slot,
                control,
                1.,
            );
        }
        if item.disabled {
            foreground = foreground.alpha_multiply(if style.glass_size.is_some() {
                0.30
            } else {
                0.5
            });
        }
        let clipped =
            (slot.height() < self.line_height).then(|| frame.painter.with_clip_rect(slot));
        let painter = clipped.as_deref().unwrap_or(&frame.painter);
        let label_width = painter.draw_ellipsized(label, item.label, self.font, foreground);
        if let Some((keys, width)) = meta.shortcut
            && width < content.width()
        {
            painter.draw_ellipsized(
                Rect::from_xywh(content.right() - width, slot.top(), width, slot.height()),
                keys,
                self.font,
                foreground.alpha_multiply(style.shortcut_opacity),
            );
        }
        let size = style.indicator_size;
        if let Some(badge) = item.trailing_icon {
            let reserved_end = if matches!(style.indicator, DropdownIndicator::AfterLabel)
                && !meta.submenu
                && meta.shortcut.is_none()
            {
                0.
            } else {
                meta.end
            };
            let badge_x = (content.right() - reserved_end - size).max(content.left());
            icon(
                painter,
                badge,
                Rect::from_xywh(badge_x, slot.center().y - size / 2., size, size),
                foreground.alpha_multiply(0.75),
            );
        }
        let (symbol, x) = if back {
            ("go-previous-symbolic", content.left())
        } else if meta.submenu {
            ("go-next-symbolic", content.right() - size)
        } else if item.selected {
            let x = match style.indicator {
                DropdownIndicator::Leading => content.left(),
                DropdownIndicator::Trailing => content.right() - size,
                DropdownIndicator::AfterLabel => {
                    (label.left() + label_width.ceil() + style.indicator_gap)
                        .min(content.right() - badge_space - size)
                }
            };
            ("object-select-symbolic", x)
        } else {
            return;
        };
        if symbol == "object-select-symbolic" && style.glass_size.is_some() {
            let scale = size / 12.;
            let center = vec2(x + size * 0.5, slot.center().y) + vec2(-0.75, 0.75) * scale;
            let p = |x, y| center + vec2(x, y) * scale;
            painter.rounded_stroke(
                &[p(-3.75, 0.), p(-1., 3.25), p(3.75, -3.5)],
                crate::canvas::Stroke::new(1.75 * scale, foreground),
            );
            return;
        }
        icon(
            painter,
            symbol,
            Rect::from_xywh(x, slot.center().y - size / 2., size, size),
            foreground,
        );
    }
}
