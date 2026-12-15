//! Input and composition shared by retained layers and transient overlays.
mod tooltip;
mod view;
pub use view::{Mount, View};
mod layer;
pub use layer::{Layer, Surface};

use crate::{
    ControlEvent, Dispatch, Pointer,
    button::{Button, Click},
    canvas::{FontId, Painter, Rect, Vec2, ika_rect, vec2},
    frame::FrameScratch,
};
use nori::{
    animation::{Instant, Transition},
    button::Button as Animation,
};
use nori_input::{Dispatcher, Target, Targets};
use nori_theme::{ButtonInput, ButtonState, ButtonSurface, Radius, Timing};
pub use nori_theme::{Palette, Theme};
use panko::{Affine2, Color};
use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
    rc::{Rc, Weak},
};

/// The viewport clips ink and input. Padding belongs to the moving
/// content, so shadows can occupy the gutters and focus can reveal a row
/// all the way to the viewport edge.
#[derive(Clone, Copy)]
pub struct ScrollView {
    pub(crate) viewport: Rect,
    pub content: Rect,
    pub(crate) padding: Vec2,
    pub(crate) edge_insets: [f32; 2],
    pub(crate) bar_insets: [f32; 2],
    pub(crate) sidebar: bool,
    stretch: f32,
}

impl From<Rect> for ScrollView {
    fn from(viewport: Rect) -> Self {
        Self::new(viewport)
    }
}

impl ScrollView {
    pub fn new(viewport: Rect) -> Self {
        Self {
            viewport,
            content: viewport,
            padding: Vec2::ZERO,
            edge_insets: [0., 0.],
            bar_insets: [0., 0.],
            sidebar: false,
            stretch: 0.,
        }
    }

    /// Sidebar rows scroll behind the window controls and pinned footer.
    pub fn sidebar(viewport: Rect, top: f32, bottom: f32) -> Self {
        let mut view = Self::new(viewport).edge_insets(top, bottom);
        view.sidebar = true;
        view
    }

    fn update_content(&mut self) {
        self.content = crate::math::inset_xy(self.safe_viewport(), self.padding.x, self.padding.y);
    }

    pub fn padding(mut self, inset: Vec2) -> Self {
        self.padding += inset;
        self.update_content();
        self
    }

    /// Reserve top and bottom under-chrome bands (floating headers/footers).
    /// Content draws visually into the full viewport beneath those bands while
    /// scroll range, input hit testing and scrollbar track stay in the safe area.
    pub fn edge_insets(mut self, top: f32, bottom: f32) -> Self {
        self.edge_insets = [top.max(0.), bottom.max(0.)];
        self.update_content();
        self
    }

    /// Clear rounded top/bottom container corners so the scrollbar track is never clipped.
    pub fn scrollbar_insets(mut self, top: f32, bottom: f32) -> Self {
        self.bar_insets = [top.max(0.), bottom.max(0.)];
        self
    }

    pub fn safe_viewport(self) -> Rect {
        let top = (self.viewport.min.y + self.edge_insets[0]).min(self.viewport.max.y);
        let bottom = (self.viewport.max.y - self.edge_insets[1]).max(top);
        Rect::from_min_max(
            vec2(self.viewport.min.x, top),
            vec2(self.viewport.max.x, bottom),
        )
    }

    /// Apply the list's elastic transform to content only, inside the fixed clip.
    pub fn scrolled(mut self, list: &crate::VirtualList) -> Self {
        self.stretch = list.stretch();
        self
    }

    pub fn clip<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        draw: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) {
        ui.with_vertical_scroll_areas(self.viewport, self.safe_viewport(), |ui| {
            if self.stretch == 0. {
                return draw(ui, self.content);
            }
            let transform = crate::math::scroll_transform(self.viewport, self.stretch);
            let local = |rect| crate::math::transform_rect(transform.inverse(), rect);
            ui.with_modal_transform(transform, |ui| {
                ui.with_scope(
                    |s| {
                        s.paint_viewport = s.paint_viewport.map(local);
                        s.scroll_viewport = s.scroll_viewport.map(local);
                    },
                    |ui| draw(ui, self.content),
                );
            });
        });
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct LayerStats {
    pub recorded: usize,
    pub reused: usize,
}

struct Recording {
    owner: Rc<view::Dirty>,
    start: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct FrameScope<A> {
    pub(crate) clip: Option<Rect>,
    pub(crate) paint_viewport: Option<Rect>,
    pub(crate) scroll_viewport: Option<Rect>,
    pub(crate) modal_transform: Affine2,
    pub(crate) row_radii: [f32; 2],
    pub(crate) action_group: Option<f32>,
    pub(crate) activation_area: Option<(A, Rect)>,
    pub(crate) foreground: Option<Color>,
    pub(crate) passive: bool,
}

impl<A> Default for FrameScope<A> {
    fn default() -> Self {
        Self {
            clip: None,
            paint_viewport: None,
            scroll_viewport: None,
            modal_transform: Affine2::IDENTITY,
            row_radii: [0.; 2],
            action_group: None,
            activation_area: None,
            foreground: None,
            passive: false,
        }
    }
}

#[derive(Default)]
struct ButtonRecord {
    operation: Option<Rc<nori_signals::AsyncAction>>,
    animation: Animation,
    owner: Weak<view::Dirty>,
}

impl Drop for ButtonRecord {
    fn drop(&mut self) {
        if self.operation.is_some()
            && let Some(owner) = self.owner.upgrade()
        {
            owner.mark();
        }
    }
}

#[derive(Clone, Copy)]
enum RippleAction {
    Start(Vec2),
    End,
    Cancel,
}

impl ButtonRecord {
    fn ripple(&mut self, action: RippleAction) {
        match action {
            RippleAction::Start(offset) => self.animation.begin_ripple(offset),
            RippleAction::End => self.animation.end_ripple(),
            RippleAction::Cancel => self.animation.cancel_ripple(),
        }
        if let Some(owner) = self.owner.upgrade() {
            owner.mark();
        }
    }
}

struct ControlEntry<A> {
    label: Option<Rc<str>>,
    button: Option<ButtonRecord>,
    motion: Option<[Transition; 3]>,
    jelly: Option<crate::math::JellyState>,
    edit: Option<(A, Transition)>,
}

impl<A> Default for ControlEntry<A> {
    fn default() -> Self {
        Self {
            label: None,
            button: None,
            motion: None,
            jelly: None,
            edit: None,
        }
    }
}

impl<A> ControlEntry<A> {
    fn sync_label(&mut self, label: &str) {
        if self.label.as_deref() != Some(label) {
            self.label = Some(Rc::from(label));
            if let Some(button) = &mut self.button {
                button.animation = Animation::default();
            }
            self.motion = None;
            self.jelly = None;
        }
    }

    fn is_empty(&self) -> bool {
        self.button.is_none()
            && self.motion.is_none()
            && self.jelly.is_none()
            && self.edit.is_none()
    }
}

#[derive(Clone, Copy)]
struct GlassPress {
    point: Vec2,
    depth: usize,
    start: Instant,
    end: Option<Instant>,
}

pub struct Controls<A> {
    mount: Option<Mount>,
    entries: HashMap<(usize, A), ControlEntry<A>>,
    glass_press: Option<GlassPress>,
    group_press: HashMap<(usize, i32, i32), (Transition, bool)>,
    hit_targets: Targets<A>,
    captured_bounds: Option<Rect>,
    window_handle: Option<Rect>,
    recording: Option<Recording>,
    recording_targets: Vec<Target<A>>,
    layers: LayerStats,
    active: HashSet<A>,
    focus_stack: Vec<Option<A>>,
    modal_opened: Vec<Instant>,
    input: Dispatcher<A>,
    pub(crate) slider: Option<nori_input::SliderDrag>,
    switch: Option<crate::math::SwitchDrag>,
    pub(crate) scope: FrameScope<A>,
    depth: usize,
    previous_depth: usize,
    initial_focus: Option<A>,
    keyboard_focus: bool,
    pub cursor_blink: crate::text_entry::CursorBlink,
    pub window_active: bool,
    pub modal_top_inset: f32,
    /// An attached sheet, including any sheet underneath another modal.
    pub sheet_visible: bool,
    tooltip: tooltip::Tooltip<A>,
    deadline: Option<Instant>,
    pub animating: bool,
}

impl<A> Default for Controls<A> {
    fn default() -> Self {
        Self {
            mount: None,
            entries: HashMap::new(),
            glass_press: None,
            group_press: HashMap::new(),
            hit_targets: Targets::default(),
            captured_bounds: None,
            window_handle: None,
            recording: None,
            recording_targets: Vec::new(),
            layers: LayerStats::default(),
            active: HashSet::new(),
            focus_stack: Vec::new(),
            modal_opened: Vec::new(),
            input: Dispatcher::default(),
            slider: None,
            switch: None,
            scope: FrameScope::default(),
            depth: 0,
            previous_depth: 0,
            initial_focus: None,
            keyboard_focus: false,
            cursor_blink: Default::default(),
            window_active: true,
            modal_top_inset: 0.0,
            sheet_visible: false,
            tooltip: tooltip::Tooltip::Idle,
            deadline: None,
            animating: false,
        }
    }
}

impl<A: Copy + Eq + Hash> Controls<A> {
    fn button_record(&mut self, button: &Button<'_, A>) -> &mut ButtonRecord {
        let owner = self.owner();
        let entry = self.entries.entry((self.depth, button.action)).or_default();
        entry.sync_label(button.label);
        let stateful = entry.button.get_or_insert_with(ButtonRecord::default);
        if !stateful.owner.ptr_eq(&owner) {
            *stateful = ButtonRecord::default();
        } else if !matches!(button.on_click, Some(Click::Async(_))) {
            stateful.operation = None;
        }
        stateful.owner = owner;
        stateful
    }

    fn button_mut(&mut self, depth: usize, action: A) -> Option<&mut ButtonRecord> {
        self.entries
            .get_mut(&(depth, action))
            .and_then(|entry| entry.button.as_mut())
    }

    fn owner(&self) -> Weak<view::Dirty> {
        self.recording
            .as_ref()
            .map(|r| Rc::downgrade(&r.owner))
            .unwrap_or_default()
    }

    pub fn mounted(mount: Mount) -> Self {
        Self {
            mount: Some(mount),
            ..Self::default()
        }
    }

    /// Offscreen measurement and text preparation run without a window host.
    pub fn mount(&self) -> Option<&Mount> {
        self.mount.as_ref()
    }

    /// Hosts can sleep until the earliest pending visual change.
    pub fn next_redraw(&self) -> Option<Instant> {
        self.deadline
    }
    pub fn redraw_at(&mut self, deadline: Instant) {
        self.deadline = Some(
            self.deadline
                .map_or(deadline, |previous| previous.min(deadline)),
        );
    }
    /// Counts visited layers. Reusing a parent skips its descendants entirely.
    pub fn layer_stats(&self) -> LayerStats {
        self.layers
    }
    pub fn begin(&mut self) {
        self.layers = LayerStats::default();
        self.deadline = None;
        if let Some(end) = self.glass_press.and_then(|p| p.end)
            && Instant::now().saturating_duration_since(end) >= nori_theme::GLASS_PRESS_SETTLE
        {
            self.glass_press = None;
        }
        self.captured_bounds = self
            .captured()
            .and_then(|action| self.find_target(action).map(|t| t.bounds));
        self.hit_targets.begin();
        self.window_handle = None;
        self.animating = false;
        self.sheet_visible = false;
        self.previous_depth = self.depth;
        self.depth = 0;
    }

    pub fn modal(&mut self) {
        if self.scope.passive {
            return;
        }
        self.depth += 1;
        self.initial_focus = None;
        self.clear_targets();
    }

    fn clear_targets(&mut self) {
        if let Some(recording) = &self.recording {
            self.recording_targets.truncate(recording.start);
        } else {
            self.hit_targets.begin();
        }
        self.window_handle = None;
    }

    /// Check only after giving interactive children the first chance at the press.
    pub fn window_handle_at(&self, point: Vec2) -> bool {
        self.window_handle
            .is_some_and(|header| header.contains(point))
    }

    pub fn targets(&self) -> &Targets<A> {
        &self.hit_targets
    }

    pub(crate) fn find_target(&self, action: A) -> Option<&Target<A>> {
        self.hit_targets.iter().rev().find(|t| t.action == action)
    }

    pub(crate) fn emit_target(&mut self, target: Target<A>) {
        if self.recording.is_some() {
            self.recording_targets.push(target);
        } else {
            self.hit_targets.push(target);
        }
    }

    pub(crate) fn emit_targets(&mut self, targets: &Rc<[Target<A>]>) {
        if self.recording.is_some() {
            self.recording_targets.extend_from_slice(targets);
        } else {
            self.hit_targets.attach(targets);
        }
    }

    pub fn dropdown_anchor(&self, action: A) -> Option<(Rect, Rect)> {
        // A popup may be drawn before the retained layer submits its targets.
        self.recording_targets
            .iter()
            .rev()
            .find(|t| t.action == action)
            .or_else(|| self.find_target(action))?
            .dropdown
    }

    pub fn focused(&self) -> Option<A> {
        self.input.focused()
    }

    pub fn focus(&mut self, action: Option<A>) {
        self.input.focus(action);
    }

    pub(crate) fn request_focus(&mut self, action: A) {
        if !self.scope.passive {
            self.initial_focus.get_or_insert(action);
        }
    }

    pub(crate) fn is_top_modal(&self) -> bool {
        self.depth == self.previous_depth
    }

    pub(crate) fn captured_bounds(&self) -> Option<Rect> {
        self.captured_bounds
    }

    pub fn captured(&self) -> Option<A> {
        self.input.captured()
    }

    pub(crate) fn in_modal(&self) -> bool {
        self.depth > 0
    }

    pub(crate) fn modal_elapsed(&mut self) -> std::time::Duration {
        if self.scope.passive {
            return std::time::Duration::ZERO;
        }
        let now = Instant::now();
        while self.modal_opened.len() <= self.depth {
            self.modal_opened.push(now);
        }
        self.modal_opened[self.depth].elapsed()
    }

    pub fn finish(&mut self) {
        let previous_capture = self.captured();
        self.modal_opened.truncate(self.depth);
        if self.previous_depth != self.depth {
            // Re-evaluate hover and focus with the new topmost modal.
            self.animating = true;
            while self.focus_stack.len() < self.depth {
                self.focus_stack.push(self.input.focused());
                self.input.focus(None);
            }
            while self.focus_stack.len() > self.depth {
                self.input.focus(self.focus_stack.pop().unwrap());
            }
            self.input.dispatch(ControlEvent::Cancel, &self.hit_targets);
        }
        self.input.reconcile(&self.hit_targets);
        if let Some(action) = self.initial_focus.take() {
            self.input.focus(Some(action));
            self.input.reconcile(&self.hit_targets);
        }
        if previous_capture != self.captured() {
            self.release_capture(previous_capture, self.previous_depth, true);
        }
        self.group_press.retain(|_, (_, seen)| {
            let keep = *seen;
            *seen = false;
            keep
        });
        if !self.hit_targets.finish() && self.previous_depth == self.depth {
            return;
        }
        self.active.clear();
        self.active
            .extend(self.hit_targets.iter().map(|t| t.action));
        let mounted = |(depth, action): &(usize, A)| {
            *depth < self.depth || (*depth == self.depth && self.active.contains(action))
        };
        self.entries.retain(|&(depth, action), entry| {
            if !mounted(&(depth, action)) {
                entry.label = None;
                entry.button = None;
                entry.motion = None;
                entry.jelly = None;
            }
            if let Some((owner, _)) = entry.edit
                && !mounted(&(depth, owner))
            {
                entry.edit = None;
            }
            !entry.is_empty()
        });
    }

    pub fn hit(&self, position: Vec2) -> Option<A> {
        Dispatcher::hit(self.hit_targets.iter(), position)
    }

    /// Traverse a logical order that can include virtualized children.
    /// The caller reveals the chosen item before the next reconciliation.
    pub fn focus_next_in(
        &mut self,
        order: impl DoubleEndedIterator<Item = A>,
        reverse: bool,
    ) -> Option<A> {
        let focused = self.focused();
        let next = if reverse {
            nori_input::next_focus(order.rev(), focused)
        } else {
            nori_input::next_focus(order, focused)
        };
        self.keyboard_focus = true;
        self.focus(next);
        next
    }

    pub fn motion(&mut self, position: Vec2, touch: bool) {
        if let Some(switch) = &mut self.switch {
            switch.update(position.x);
            return;
        }
        // AOSP View.java:18236 (ViewConfiguration.TOUCH_SLOP = 8dp): dragging a touch
        // outside a pressed button/row cancels its press and ripple once without re-triggering.
        const TOUCH_SLOP: f32 = 8.0;
        if touch
            && let Some(action) = self.captured()
            && let Some(target) = self.find_target(action)
            && target.slider.is_none()
            && !matches!(
                target.role,
                crate::Role::Slider
                    | crate::Role::TextInput
                    | crate::Role::MultilineTextInput
                    | crate::Role::SearchInput
                    | crate::Role::PasswordInput
                    | crate::Role::GraphicsObject
            )
            && !target.bounds.expand(TOUCH_SLOP).contains(position)
        {
            self.dispatch(ControlEvent::Cancel);
        }
    }

    /// Only the switch itself competes with vertical scrolling for a
    /// horizontal drag. The rest of its row remains a regular tap target.
    pub fn switch_at(&self, point: Vec2) -> Option<Rect> {
        Dispatcher::target_at(self.hit_targets.iter(), point)
            .filter(|t| {
                t.role == crate::Role::Switch && !t.disabled && t.hover_bounds.contains(point)
            })
            .map(|t| t.hover_bounds)
    }

    fn release_capture(&mut self, previous: Option<A>, depth: usize, cancel: bool) {
        self.slider = None;
        self.switch = None;
        if let Some(button) = previous.and_then(|action| self.button_mut(depth, action)) {
            button.ripple(if cancel {
                RippleAction::Cancel
            } else {
                RippleAction::End
            });
        }
    }

    pub fn dispatch(&mut self, event: ControlEvent<A>) -> Dispatch<A> {
        let previous_capture = self.captured();
        self.tooltip = tooltip::Tooltip::Idle;
        let mut result = self.input.dispatch(event, &self.hit_targets);
        if matches!(event, ControlEvent::GroupNext { .. }) && matches!(result, Dispatch::Ignored) {
            return result;
        }
        match event {
            ControlEvent::Release(point) => {
                if let Some(press) = &mut self.glass_press {
                    press.end.get_or_insert_with(Instant::now);
                }
                if let Some(value) = self.switch.as_mut().and_then(|d| d.update(point.x))
                    && let Some(action) = previous_capture
                {
                    let changed = self
                        .hit_targets
                        .iter()
                        .any(|t| t.action == action && !t.disabled && t.selected != (value >= 0.5));
                    result = if changed {
                        Dispatch::Activate(action)
                    } else {
                        Dispatch::Handled
                    };
                }
                self.release_capture(previous_capture, self.depth, false);
            }
            ControlEvent::Press(point) => {
                self.glass_press = Some(GlassPress {
                    point,
                    depth: self.depth,
                    start: Instant::now(),
                    end: None,
                });
                self.keyboard_focus = false;
                let same_capture =
                    previous_capture.is_some() && previous_capture == self.captured();
                if !same_capture {
                    self.release_capture(previous_capture, self.depth, true);
                }
                self.switch = self
                    .switch_at(point)
                    .map(|bounds| crate::math::SwitchDrag::new(point.x, bounds));
                if !same_capture {
                    let offset = self
                        .captured()
                        .and_then(|action| self.find_target(action))
                        // Standalone checks have a centered circular ripple. Rows
                        // and connected buttons paint across the activation area.
                        .filter(|t| {
                            t.group.is_some()
                                || t.hover_bounds != t.bounds
                                || !matches!(
                                    t.role,
                                    crate::Role::CheckBox | crate::Role::RadioButton
                                )
                        })
                        .map(|target| point - target.bounds.center())
                        .unwrap_or(Vec2::ZERO);
                    if let Some(button) = self
                        .captured()
                        .and_then(|action| self.button_mut(self.depth, action))
                    {
                        button.ripple(RippleAction::Start(offset));
                    }
                }
            }
            ControlEvent::Cancel => {
                self.glass_press = None;
                self.release_capture(previous_capture, self.depth, true);
            }
            ControlEvent::FocusNext { .. } | ControlEvent::GroupNext { .. } => {
                self.keyboard_focus = true;
            }
            _ => {}
        }
        if let Dispatch::Activate(action) = result
            && let Some((is_selected_radio, handler)) = self.find_target(action).map(|t| {
                (
                    t.role == crate::Role::RadioButton && t.selected,
                    t.on_activate.clone(),
                )
            })
        {
            if is_selected_radio {
                return Dispatch::Handled;
            }
            if matches!(
                event,
                ControlEvent::Activate(_) | ControlEvent::GroupNext { .. }
            ) && let Some(button) = self.button_mut(self.depth, action)
            {
                button.ripple(RippleAction::Start(Vec2::ZERO));
                button.ripple(RippleAction::End);
            }
            if let Some(handler) = handler {
                handler();
                return Dispatch::Handled;
            }
        }
        result
    }
}

pub trait Component<A, T> {
    /// Pure paint components can declare their ink bounds to skip clipped draws.
    /// Interactive controls must still mount keyboard and accessibility targets.
    fn paint_bounds(&self, _bounds: Rect) -> Option<Rect> {
        None
    }

    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect);
}

impl<A, T, F: FnOnce(&mut Frame<'_, A, T>, Rect)> Component<A, T> for F {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        self(frame, bounds);
    }
}

pub struct Frame<'a, A, T> {
    pub painter: Painter<'a>,
    pub scratch: FrameScratch<'a>,
    pub theme: T,
    pub pointer: Pointer,
    pub controls: &'a mut Controls<A>,
}

impl<'a, A, T: Theme> Frame<'a, A, T> {
    pub fn new(
        canvas: &'a ika::gpu::canvas::Canvas,
        scratch: FrameScratch<'a>,
        theme: T,
        pointer: Pointer,
        controls: &'a mut Controls<A>,
    ) -> Self {
        Self {
            painter: Painter::themed(canvas, &theme),
            scratch,
            theme,
            pointer,
            controls,
        }
    }

    pub(crate) fn subframe<'b, U: Theme>(
        &'b mut self,
        painter: Painter<'b>,
        theme: U,
    ) -> Frame<'b, A, U> {
        Frame {
            painter,
            scratch: self.scratch,
            theme,
            pointer: self.pointer,
            controls: self.controls,
        }
    }

    pub(crate) fn on_canvas<'b, R>(
        &'b mut self,
        canvas: &'b ika::gpu::canvas::Canvas,
        draw: impl FnOnce(&mut Frame<'_, A, T>) -> R,
    ) -> R
    where
        T: Copy,
    {
        let theme = self.theme;
        draw(&mut self.subframe(Painter::themed(canvas, &theme), theme))
    }

    pub fn colors(&self) -> Palette {
        self.theme.palette()
    }

    pub fn foreground(&self) -> Color {
        self.controls
            .scope
            .foreground
            .unwrap_or_else(|| self.theme.palette().foreground)
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Frame<'_, A, T> {
    /// Record layout and text geometry without touching a surface or reading
    /// pixels. Run on a worker and install the result on the owning UI thread.
    pub fn prepare_text(
        theme: T,
        size: Vec2,
        scale: f32,
        build: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) -> crate::canvas::PreparedText {
        crate::canvas::PreparedText::collect(|| {
            let canvas = ika::gpu::canvas::Canvas::new(crate::math::canvas_size(size * scale));
            canvas.transform(Affine2::from_scale(Vec2::splat(scale)));
            let mut controls = Controls {
                scope: FrameScope {
                    passive: true,
                    ..FrameScope::default()
                },
                ..Default::default()
            };
            crate::frame::FrameArena::default().frame(|scratch| {
                Frame::new(&canvas, scratch, theme, Default::default(), &mut controls)
                    .compose(|frame| build(frame, Rect::from_min_size(Vec2::ZERO, size)));
            });
        })
    }

    /// Apply a local theme to a subtree, including text layout and corner shapes.
    /// The parent painter and theme remain unchanged.
    pub fn with_theme<U: Theme, R>(
        &mut self,
        theme: U,
        draw: impl FnOnce(&mut Frame<'_, A, U>) -> R,
    ) -> R {
        let painter = self.painter.with_theme(&theme);
        self.subframe(painter, theme).compose(draw)
    }

    pub(crate) fn with_scope<R>(
        &mut self,
        update: impl FnOnce(&mut FrameScope<A>),
        draw: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let previous = self.controls.scope;
        update(&mut self.controls.scope);
        let result = draw(self);
        self.controls.scope = previous;
        result
    }

    /// Run composition and layout with the active theme's typography.
    pub fn compose<R>(&mut self, compose: impl FnOnce(&mut Self) -> R) -> R {
        crate::canvas::with_typography(self.theme.typography(), || compose(self))
    }

    pub fn draw<C: Component<A, T>>(&mut self, component: C, bounds: Rect) {
        if let Some(ink) = component.paint_bounds(bounds)
            && crate::math::is_empty(self.paint_bounds(ink))
        {
            return;
        }
        self.compose(|frame| component.draw(frame, bounds));
    }

    /// Passive pages participate in transitions without mounting input state.
    pub fn is_interactive(&self) -> bool {
        !self.controls.scope.passive
    }

    pub fn without_input(&mut self, draw: impl FnOnce(&mut Self)) {
        self.with_input(false, draw);
    }

    pub(crate) fn with_input(&mut self, interactive: bool, draw: impl FnOnce(&mut Self)) {
        self.with_scope(|s| s.passive |= !interactive, draw);
    }

    pub(crate) fn is_visible(&self, bounds: Rect) -> bool {
        self.is_visible_padded(bounds, 0.0)
    }

    pub(crate) fn is_visible_padded(&self, bounds: Rect, pad: f32) -> bool {
        !crate::math::is_empty(self.paint_bounds(bounds.outset(Vec2::splat(pad))))
    }

    pub fn with_disabled_layer(&mut self, disabled: bool, draw: impl FnOnce(&mut Self)) {
        self.with_opacity_layer(None, if disabled { 0.5 } else { 1.0 }, draw);
    }

    pub fn interactive_control<R>(
        &mut self,
        (action, label, role): (A, &str, crate::Role),
        bounds: Rect,
        selected: bool,
        disabled: bool,
        cull_pad: f32,
        paint: impl FnOnce(&mut Self, ButtonState) -> R,
    ) -> Option<R> {
        if crate::math::is_empty(bounds) {
            return None;
        }
        let state = self.control_state(action, bounds, selected, disabled);
        self.register_control(action, label, bounds, state, role);
        (self.is_visible_padded(bounds, cull_pad) || state.focused).then(|| paint(self, state))
    }

    pub(crate) fn with_opacity_layer(
        &mut self,
        clip: Option<Rect>,
        opacity: f32,
        draw: impl FnOnce(&mut Self),
    ) {
        if clip.is_none() && opacity >= 1.0 {
            draw(self);
            return;
        }
        let canvas = self.painter.canvas();
        canvas.save();
        if let Some(clip) = clip {
            canvas.clip_rect(ika_rect(clip), ika::draw::Corners::Round(0.0));
        }
        if opacity < 1.0 {
            canvas.save_layer(opacity);
        }
        draw(self);
        if opacity < 1.0 {
            canvas.restore();
        }
        canvas.restore();
    }

    /// Clip a mounted vertical list while preserving keyboard and accessibility
    /// traversal. On focus, apply the target's reveal_y to the scroll offset.
    pub fn with_vertical_scroll(&mut self, bounds: Rect, draw: impl FnOnce(&mut Self)) {
        self.with_vertical_scroll_areas(bounds, bounds, draw);
    }

    pub(crate) fn with_vertical_scroll_areas(
        &mut self,
        visual: Rect,
        input: Rect,
        draw: impl FnOnce(&mut Self),
    ) {
        let paint_viewport = self.paint_bounds(visual);
        let viewport = self.hit_bounds(input);
        self.with_clip(visual, |ui| {
            ui.with_scope(
                |s| {
                    s.paint_viewport = Some(paint_viewport);
                    s.scroll_viewport = Some(viewport);
                    s.clip = None;
                },
                draw,
            );
        });
    }

    /// Clip both drawing and pointer targets to a scroll viewport.
    pub fn with_clip(&mut self, bounds: Rect, draw: impl FnOnce(&mut Self)) {
        self.with_rounded_clip(bounds, 0., draw);
    }
    pub fn with_rounded_clip(&mut self, bounds: Rect, radius: f32, draw: impl FnOnce(&mut Self)) {
        let content = self.content_bounds(bounds);
        let canvas = self.painter.canvas();
        canvas.save();
        canvas.clip_rect(ika_rect(bounds), self.painter.corners(bounds, radius));
        self.with_scope(|s| s.clip = Some(content), draw);
        canvas.restore();
    }

    /// Local intersection with the current input clip, before surface transforms.
    pub fn hit_bounds(&self, bounds: Rect) -> Rect {
        crate::math::clipped(
            self.content_bounds(bounds),
            self.controls.scope.scroll_viewport,
        )
    }

    /// Local intersection with the current visual clip (includes under-chrome
    /// scroll bands so rows glide beneath floating headers/footers without culling).
    pub(crate) fn paint_bounds(&self, bounds: Rect) -> Rect {
        crate::math::clipped(
            self.content_bounds(bounds),
            self.controls
                .scope
                .paint_viewport
                .or(self.controls.scope.scroll_viewport),
        )
    }

    pub(crate) fn content_bounds(&self, bounds: Rect) -> Rect {
        crate::math::clipped(bounds, self.controls.scope.clip)
    }

    /// Register the title bar for the current window or topmost modal.
    pub fn window_handle(&mut self, bounds: Rect) {
        if !self.controls.scope.passive {
            self.controls.window_handle = Some(self.surface_bounds(self.hit_bounds(bounds)));
        }
    }

    pub fn surface_bounds(&self, bounds: Rect) -> Rect {
        crate::math::transform_rect(self.controls.scope.modal_transform, bounds)
    }

    pub fn surface_transform(&self) -> Affine2 {
        self.controls.scope.modal_transform
    }

    pub(crate) fn set_dropdown_anchor(
        &mut self,
        action: A,
        trigger: Rect,
        arrow: Rect,
        value: &str,
    ) {
        if !self.controls.scope.passive {
            let anchor = (self.surface_bounds(trigger), self.surface_bounds(arrow));
            if let Some(target) = self.last_target(action) {
                target.dropdown = Some(anchor);
                target.value = Some(value.into());
            }
        }
    }

    pub(crate) fn with_modal_transform(
        &mut self,
        transform: Affine2,
        draw: impl FnOnce(&mut Self),
    ) {
        if transform == Affine2::IDENTITY {
            draw(self);
            return;
        }
        let previous_pointer = self.pointer.position;
        self.pointer.position =
            previous_pointer.map(|point| transform.inverse().transform_point2(point));
        let canvas = self.painter.canvas();
        canvas.save();
        canvas.transform(transform);
        self.with_scope(|s| s.modal_transform *= transform, draw);
        canvas.restore();
        self.pointer.position = previous_pointer;
    }

    /// Give a control a larger interactive area without adding a second
    /// tab stop or changing its painted size or popup anchor.
    pub fn with_activation_area(&mut self, action: A, area: Rect, draw: impl FnOnce(&mut Self)) {
        self.with_scope(|s| s.activation_area = Some((action, area)), draw);
    }

    fn activation_bounds(&self, action: A, bounds: Rect) -> Rect {
        self.hit_bounds(
            self.controls
                .scope
                .activation_area
                .filter(|(id, _)| *id == action)
                .map_or(bounds, |(_, area)| area),
        )
    }

    pub fn control_state(
        &self,
        action: A,
        bounds: Rect,
        selected: bool,
        disabled: bool,
    ) -> ButtonState {
        if self.controls.scope.passive {
            return ButtonState {
                selected,
                disabled,
                ..ButtonState::default()
            };
        }
        let active = !disabled && self.controls.depth == self.controls.previous_depth;
        ButtonState {
            hovered: active
                && self.pointer.position.is_some_and(|p| {
                    let hit = self.hit_bounds(bounds);
                    hit.height() > 0. && hit.width() > 0. && hit.contains(p)
                }),
            pressed: active && self.pointer.pressed && self.controls.captured() == Some(action),
            focused: self.controls.keyboard_focus
                && active
                && self.controls.focused() == Some(action),
            selected,
            disabled,
        }
    }

    pub(crate) fn last_target(&mut self, action: A) -> Option<&mut Target<A>> {
        if self.controls.scope.passive {
            return None;
        }
        match &self.controls.recording {
            Some(recording) => self.controls.recording_targets[recording.start..].last_mut(),
            None => self.controls.hit_targets.last_mut(),
        }
        .filter(|t| t.action == action)
    }

    /// Announce a changing message without adding a focus or activation stop.
    pub fn register_status(&mut self, action: A, label: &str, bounds: Rect, busy: bool) {
        let state = self.control_state(action, bounds, false, true);
        self.register_control(action, label, bounds, state, crate::Role::Status);
        if busy && let Some(target) = self.last_target(action) {
            target.progress = Some(crate::Progress::Indeterminate);
        }
    }

    pub fn register_control(
        &mut self,
        action: A,
        label: &str,
        bounds: Rect,
        state: ButtonState,
        role: crate::Role,
    ) {
        if self.controls.scope.passive {
            return;
        }
        let hover_bounds = self.surface_bounds(self.hit_bounds(bounds));
        let mut hit = self.activation_bounds(action, bounds);
        let viewport = self
            .controls
            .scope
            .scroll_viewport
            .filter(|v| v.height() > 0.);
        let reveal_y = if viewport.is_some() {
            let content = self.content_bounds(bounds);
            if content.height() <= 0. {
                return;
            }
            crate::math::viewport_reveal(content, &mut hit, viewport)
        } else {
            0.
        };
        if hit.width() > 0.0 && (hit.height() > 0.0 || reveal_y != 0.) {
            let label = self
                .controls
                .entries
                .get(&(self.controls.depth, action))
                .and_then(|entry| entry.label.as_ref())
                .filter(|cached| cached.as_ref() == label)
                .map_or_else(|| Rc::from(label), Rc::clone);
            self.controls.emit_target(Target {
                menu: None,
                progress: None,
                tooltip: None,
                hover_bounds,
                reveal_y,
                bounds: self.surface_bounds(hit),
                action,
                label,
                selected: state.selected,
                disabled: state.disabled,
                role,
                tab_stop: true,
                toggle: false,
                on_middle: None,
                on_activate: None,
                dropdown: None,
                slider: None,
                group: None,
                value: None,
            });
        }
    }

    /// Edit and display can use different input targets, but keep one
    /// transition under the stable identity of the display component.
    pub(crate) fn edit_transition(&mut self, action: A, field: Option<A>) -> f32 {
        let key = (self.controls.depth, action);
        let Some(edit) = (if let Some(field) = field {
            Some(
                self.controls
                    .entries
                    .entry(key)
                    .or_default()
                    .edit
                    .get_or_insert((field, Transition::default())),
            )
        } else {
            self.controls
                .entries
                .get_mut(&key)
                .and_then(|e| e.edit.as_mut())
        }) else {
            return 0.;
        };
        edit.0 = field.unwrap_or(action);
        let running = edit.1.advance(
            Instant::now(),
            f64::from(field.is_some()),
            self.theme.button_appearance().timing,
        );
        self.controls.animating |= running;
        let amount = edit.1.value().clamp(0., 1.) as f32;
        if !running
            && field.is_none()
            && let Some(entry) = self.controls.entries.get_mut(&key)
        {
            entry.edit = None;
            if entry.is_empty() {
                self.controls.entries.remove(&key);
            }
        }
        amount
    }

    /// Retarget selection, press and hover amounts without changing hit geometry.
    pub fn control_motion(
        &mut self,
        action: A,
        label: &str,
        state: ButtonState,
        motion: Timing,
    ) -> (f32, f32, f32) {
        self.control_transitions(action, label, state, [motion; 3])
    }

    pub(crate) fn control_transitions(
        &mut self,
        action: A,
        label: &str,
        state: ButtonState,
        timing: [Timing; 3],
    ) -> (f32, f32, f32) {
        let selected = f64::from(u8::from(state.selected));
        let pressed = f64::from(u8::from(state.pressed));
        let hovered = f64::from(u8::from(state.hovered));
        self.animate_control(
            action,
            label,
            [selected, 0., 0.],
            [selected, pressed, hovered],
            timing,
        )
    }

    pub(crate) fn switch_transitions(
        &mut self,
        action: A,
        label: &str,
        state: ButtonState,
        style: &nori_theme::SwitchStyle,
    ) -> (f32, f32, f32) {
        let selected = f64::from(u8::from(state.selected));
        let pressed = f64::from(u8::from(state.pressed));
        let mut target = selected;
        let mut motion = style.motion;
        let mut lift = style.press_motion.unwrap_or(motion);
        let mut track = nori_theme::GLASS_TRACK;
        if state.pressed
            && let Some(fraction) = self
                .controls
                .switch
                .as_ref()
                .and_then(crate::math::SwitchDrag::fraction)
        {
            if style.glass.is_some() {
                // SwiftUI snaps to the destination as the pointer crosses the midpoint.
                target = f64::from(u8::from(fraction >= 0.5));
                if target == 0. {
                    track = nori_theme::GLASS_DRAIN;
                }
            } else {
                target = fraction.into();
                motion.duration = std::time::Duration::ZERO;
            }
        }
        if !state.pressed
            && style.glass.is_some()
            && self
                .controls
                .entries
                .get(&(self.controls.depth, action))
                .is_some_and(|e| e.jelly.is_some())
        {
            lift = nori_theme::SWITCH_LIFT;
        }
        let (track_start, track_target) = if style.glass.is_some() {
            (selected, target)
        } else {
            (0., 0.)
        };
        self.animate_control(
            action,
            label,
            [selected, 0., track_start],
            [target, pressed, track_target],
            [motion, lift, track],
        )
    }

    fn animate_control(
        &mut self,
        action: A,
        label: &str,
        initial: [f64; 3],
        targets: [f64; 3],
        timing: [Timing; 3],
    ) -> (f32, f32, f32) {
        let entry = self
            .controls
            .entries
            .entry((self.controls.depth, action))
            .or_default();
        entry.sync_label(label);
        let channels = entry
            .motion
            .get_or_insert_with(|| initial.map(Transition::new));
        let now = Instant::now();
        for ((channel, target), timing) in channels.iter_mut().zip(targets).zip(timing) {
            self.controls.animating |= channel.advance(now, target, timing);
        }
        let [a, b, c] = channels.map(|channel| channel.value() as f32);
        (a, b, c)
    }

    /// Paint hover and press feedback for a composite control using its
    /// existing action, capture and animation owner, without another target.
    pub fn row_feedback(&mut self, action: A, label: &str, bounds: Rect, disabled: bool) {
        self.row_surface(action, label, bounds, disabled, 1.);
    }

    pub(crate) fn row_surface(
        &mut self,
        action: A,
        label: &str,
        bounds: Rect,
        disabled: bool,
        opacity: f32,
    ) {
        if opacity <= 0.0 || !self.is_visible_padded(bounds, 4.0) {
            return;
        }
        let button = Button::new(label, action)
            .style(crate::ButtonStyle::TEXT)
            .radius(Radius::Fixed(0.))
            .disabled(disabled);
        let mut state = self.control_state(action, bounds, false, disabled);
        // The child control owns keyboard focus.
        state.focused = false;
        self.button_surface(&button, bounds, state, opacity);
    }

    pub(crate) fn jelly_scale(&mut self, action: A, pos: f32, press: f32, switch: bool) -> Vec2 {
        if self.controls.scope.passive {
            return Vec2::ONE;
        }
        let dragging = switch
            && self.controls.captured() == Some(action)
            && self
                .controls
                .switch
                .as_ref()
                .and_then(crate::math::SwitchDrag::fraction)
                .is_some();
        let entry = self
            .controls
            .entries
            .entry((self.controls.depth, action))
            .or_default();
        if press <= 0. {
            entry.jelly = None;
            return Vec2::ONE;
        }
        // Seed a drag at the actual presentation position, including when
        // re-grabbing during travel. Clicks only collapse the lens.
        if switch && !dragging && entry.jelly.is_none() {
            return Vec2::ONE;
        }
        let jelly = entry
            .jelly
            .get_or_insert_with(|| crate::math::JellyState::new(pos));
        let (stretch, active) = jelly.step(pos, Instant::now());
        self.controls.animating |= active;
        let across = if switch { 1.28 } else { 1. };
        Vec2::ONE + vec2(1., -across) * (press * stretch)
    }

    pub(crate) fn with_scale_around<R>(
        &mut self,
        center: Vec2,
        scale: f32,
        draw: impl FnOnce(&mut Self) -> R,
    ) -> R {
        if (scale - 1.0).abs() <= 1e-4 {
            return draw(self);
        }
        let canvas = self.painter.canvas();
        canvas.save();
        canvas.transform(Affine2::from_scale_angle_translation(
            Vec2::splat(scale),
            0.0,
            center * (1.0 - scale),
        ));
        let result = draw(self);
        self.painter.canvas().restore();
        result
    }

    pub(crate) fn glass_light(&mut self, bounds: Rect) -> (f32, Vec2, f32) {
        let surface = self.surface_bounds(self.hit_bounds(bounds));
        if let Some(press) = self.controls.glass_press
            && self.is_interactive()
            && self.controls.is_top_modal()
            && self.controls.depth == press.depth
            && surface.contains(press.point)
        {
            let now = Instant::now();
            let held = press
                .end
                .unwrap_or(now)
                .saturating_duration_since(press.start);
            let released = press.end.map(|end| now.saturating_duration_since(end));
            let (scale, glow, running) = nori_theme::glass_press(bounds.width(), held, released);
            self.controls.animating |= running;
            let point = self
                .surface_transform()
                .inverse()
                .transform_point2(press.point);
            return (scale, point - bounds.min, glow);
        }
        (1., Vec2::ZERO, 0.)
    }

    pub(crate) fn group_press(&mut self, bounds: Rect, pressed: bool, timing: Timing) -> f32 {
        let key = (
            self.controls.depth,
            bounds.min.x.round() as i32,
            bounds.min.y.round() as i32,
        );
        let entry = if pressed {
            Some(self.controls.group_press.entry(key).or_default())
        } else {
            self.controls.group_press.get_mut(&key)
        };
        let Some((transition, seen)) = entry else {
            return 0.;
        };
        *seen = true;
        let running = transition.advance(Instant::now(), f64::from(u8::from(pressed)), timing);
        self.controls.animating |= running;
        let value = transition.value().max(0.) as f32;
        if !running && !pressed {
            self.controls.group_press.remove(&key);
        }
        value
    }

    /// Paint a button surface without mounting a second input target during an edit.
    pub(crate) fn button_surface(
        &mut self,
        button: &Button<'_, A>,
        bounds: Rect,
        state: ButtonState,
        opacity: f32,
    ) -> (Rect, Color, f32) {
        // Dynamic lists may reuse an action slot for different content.
        let progress = button.progress.filter(|_| self.is_visible(bounds));
        let group = self.controls.scope.action_group;
        let grouped = group.filter(|_| !state.selected);
        let dark = self.colors().dark;
        let inset = button.inset + Vec2::splat(if group.is_some() { 3.5 } else { 0. });
        let face = crate::math::inset_xy(bounds, inset.x, inset.y);
        let mut style = button.style;
        // Inside a Liquid Glass action_group platter, child Action buttons share
        // the outer glass pill instead of nesting a second glass surface.
        if group.is_some() && style.variant == nori_theme::ButtonVariant::Action {
            style.variant = nori_theme::ButtonVariant::Text;
        }
        let visual = self.theme.button_visual(ButtonInput {
            style,
            state,
            radius: button.radius,
        });
        let (scale, center, glow) = if style.variant == nori_theme::ButtonVariant::Action
            && self.theme.header_style().glass_actions
            && !state.disabled
        {
            self.glass_light(face)
        } else {
            (1., Vec2::ZERO, 0.)
        };
        let interactive = style.variant == nori_theme::ButtonVariant::Action
            && matches!(visual.surface, ButtonSurface::Glass(_))
            && opacity == 1.;
        let group_glass =
            group.is_some() && matches!(self.theme.action_surface(), ButtonSurface::Glass(_));
        let mut animation_state = state;
        if interactive || group_glass {
            // The shader composites the contact tint before the glow.
            animation_state.pressed = false;
            animation_state.hovered &= !state.pressed;
        }
        let stateful = self.controls.button_record(button);
        let mut surface = Rect::from_center_size(face.center(), face.size() * scale);
        if interactive {
            // Align the resting glass layer independently of its label. Keep
            // the press expansion continuous about that fixed center.
            let device = self.painter.canvas().local_to_device();
            let axes = device.matrix2;
            if axes.x_axis.y == 0. && axes.y_axis.x == 0. {
                let origin = device.transform_point2(face.min);
                let step = vec2(axes.x_axis.x, axes.y_axis.y);
                if step.min_element() > 0. && step == step.round() {
                    surface = surface.translated((origin.round() - origin) / step);
                }
            }
        }
        let draw = stateful.animation.draw(surface, &visual, animation_state);
        let placement = if interactive {
            ButtonPlacement::Interactive {
                center: center + face.min - draw.bounds.min,
                glow,
                contact: state.pressed.then_some([0., draw.bounds.width()]),
            }
        } else {
            ButtonPlacement::Standalone
        };
        let corners = self.painter.corners(draw.bounds, draw.radius);
        let canvas = self.painter.canvas();
        let rect = ika_rect(draw.bounds);
        if opacity > 0. {
            paint_button_surface(
                canvas,
                rect,
                corners,
                visual.surface,
                opacity * visual.surface_opacity,
                dark,
                placement,
            );
            if !(interactive || group_glass && state.pressed) {
                draw.paint_state(
                    canvas,
                    corners,
                    opacity * if grouped.is_some() && !dark { 0.9 } else { 1. },
                );
            }
            if let Some(color) = visual.focus {
                canvas.outline(rect, corners, 2., color.alpha_multiply(opacity));
            }
        }
        self.controls.animating |= draw.animating;
        if let Some(progress) = progress {
            let fraction = match progress {
                crate::Progress::Indeterminate => {
                    self.controls.animating = true;
                    None
                }
                crate::Progress::Fraction(value) => Some(value),
            };
            let bar = crate::math::progress_bar(bounds, fraction);
            if bar.width() > 0. {
                canvas.save();
                canvas.clip_rect(rect, corners);
                self.painter
                    .rect_filled(bar, 0., self.theme.palette().primary);
                canvas.restore();
            }
        }
        let content = if bounds.height() < 22. && button.glass_button(&self.theme) {
            crate::math::inset_xy(face, 6., 0.)
        } else {
            crate::math::inset_xy(face, crate::button::HORIZONTAL_PADDING, 5.)
        };
        let foreground = if let Some(glow) = grouped {
            if state.disabled {
                visual.foreground.alpha_multiply(if dark {
                    0.54 + 0.14 * glow
                } else {
                    0.63 - 0.13 * glow
                })
            } else if dark && (state.hovered || state.pressed) {
                Color::WHITE
            } else if state.hovered && !state.pressed {
                Color::BLACK
            } else {
                visual.foreground.alpha_multiply(if dark {
                    (0.9 + 0.4 * glow).min(1.)
                } else {
                    1. - 0.05 * glow
                })
            }
        } else {
            visual.foreground
        };
        (content, foreground, draw.scale * scale)
    }

    pub(crate) fn paint_button(
        &mut self,
        mut button: Button<'_, A>,
        bounds: Rect,
    ) -> (Rect, Color, f32) {
        let action = button.action;
        let operation = if matches!(button.on_click, Some(Click::Async(_))) && self.is_interactive()
        {
            let runtime = self
                .controls
                .mount()
                .expect("async button requires a mount")
                .runtime
                .clone();
            let operation = self
                .controls
                .button_record(&button)
                .operation
                .get_or_insert_with(|| Rc::new(runtime.action()));
            if operation.pending() {
                button.disabled = true;
                button
                    .progress
                    .get_or_insert(crate::Progress::Indeterminate);
            }
            Some(Rc::downgrade(operation))
        } else {
            None
        };
        let state = self.control_state(
            action,
            bounds,
            button.selected && button.role != crate::Role::DisclosureTriangle,
            button.disabled,
        );
        let (content, foreground, scale) = if self.is_visible_padded(bounds, 6.0) || state.focused {
            self.button_surface(&button, bounds, state, 1.)
        } else {
            (bounds, self.foreground(), 1.0)
        };
        self.register_control(action, button.label, bounds, state, button.role);
        if let Some(target) = self.last_target(action) {
            target.on_activate = match button.on_click {
                Some(Click::Sync(handler)) => Some(handler),
                // Cached hit targets must not retain removed controls.
                Some(Click::Async(start)) => operation.map(|weak| {
                    Rc::new(move || {
                        if let Some(operation) = weak.upgrade() {
                            start(&operation);
                        }
                    }) as Rc<dyn Fn()>
                }),
                None => None,
            };
            target.toggle = button.toggle;
            target.progress = button.progress;
            target.tooltip = button.tooltip.map(Rc::from);
            target.selected = button.selected;
        }
        (content, foreground, scale)
    }

    pub(crate) fn draw_child(
        &mut self,
        child: impl Component<A, T>,
        bounds: Rect,
        foreground: Color,
    ) {
        self.with_scope(
            |s| {
                s.foreground = Some(foreground);
                s.passive = true;
            },
            |ui| ui.with_clip(bounds, |ui| ui.draw(child, bounds)),
        );
    }

    pub fn label(&self, bounds: Rect, label: &str, font_size: f32) {
        self.painter.draw_ellipsized(
            bounds,
            label,
            FontId::proportional(font_size),
            self.theme.palette().foreground,
        );
    }

    pub fn overlay_surface(&self, bounds: Rect, radius: f32, fill: Color) {
        // A translucent host may have native vibrancy behind only part of
        // the window. Keep its hard boundary out of the filtered overlay.
        self.paint_surface(bounds, radius, fill, self.theme.glass_style(), |glass| {
            glass.overlay(self.colors().dark)
        });
    }

    pub(crate) fn paint_surface(
        &self,
        bounds: Rect,
        radius: f32,
        fill: Color,
        glass: Option<nori_theme::GlassStyle>,
        material: impl FnOnce(ika::gpu::scene::materials::Glass) -> ika::gpu::scene::Material<'static>,
    ) {
        if let Some(style) = glass {
            let canvas = self.painter.canvas();
            let corners = self.painter.corners(bounds, radius);
            let glass = glass_material(canvas, corners, style, bounds.size().min_element());
            canvas.material(ika_rect(bounds), corners, material(glass));
        } else {
            self.painter.rect_filled(bounds, radius, fill);
        }
    }

    /// Keep the painted separator independent of the expanded drag target.
    pub fn resize_handle(&self, split: &nori::split::Split, active: bool) -> Rect {
        self.split_line(split.divider, split.axis, active);
        split.hit_bounds()
    }

    /// Fixed navigation sidebars have the same leading-pane edge as a draggable split.
    pub fn sidebar_divider(&self, sidebar: Rect) {
        if self.theme.header_style().glass_actions && sidebar.width() > 0. {
            let edge = Rect::from_min_max(vec2(sidebar.right(), sidebar.top()), sidebar.max);
            self.split_line(edge, nori::split::Axis::Horizontal, false);
        }
    }

    fn split_line(&self, mut edge: Rect, axis: nori::split::Axis, active: bool) {
        let i = match axis {
            nori::split::Axis::Horizontal => 0,
            nori::split::Axis::Vertical => 1,
        };
        if self.theme.header_style().glass_actions {
            // NSSplitView draws one device pixel inside the leading pane.
            let scale = self.painter.canvas().pixel_scale()[i];
            if scale <= 0. {
                return;
            }
            edge.min[i] -= scale.recip();
        } else {
            edge.max[i] += 1.;
        }
        self.divider(edge, active);
    }

    pub fn divider(&self, bounds: Rect, active: bool) {
        let colors = self.colors();
        let color = if active {
            colors.primary
        } else if self.theme.header_style().glass_actions {
            if colors.dark {
                Color::<f32>::WHITE.alpha_multiply(0.12)
            } else {
                Color::<f32>::BLACK.alpha_multiply(0.10)
            }
        } else {
            colors.border
        };
        self.paint_separator(bounds, color);
    }

    pub(crate) fn paint_separator(&self, bounds: Rect, color: Color) {
        let bounds = if self.theme.header_style().glass_actions {
            crate::math::snap_separator(self.painter.canvas().local_to_device(), bounds)
        } else {
            bounds
        };
        self.painter.rect_filled(bounds, 0., color);
    }

    /// Draw a floating action pill with the theme's opaque fallback.
    pub fn action_pill_surface(&self, bounds: Rect, radius: f32, opacity: f32) {
        self.paint_action(bounds, radius, opacity, ButtonPlacement::Pill);
    }

    pub(crate) fn search_surface(&self, bounds: Rect, sidebar: bool) {
        self.paint_action(
            bounds,
            bounds.height() * 0.5,
            1.,
            ButtonPlacement::Search { sidebar },
        );
    }

    pub(crate) fn toolbar_surface(&self, bounds: Rect, radius: f32, center: Vec2, glow: f32) {
        let segment = self
            .controls
            .captured_bounds()
            .filter(|_| self.pointer.pressed && glow > 0.)
            .map(|target| crate::math::transform_rect(self.surface_transform().inverse(), target))
            .filter(|target| self.pointer.position.is_some_and(|p| target.contains(p)))
            .map_or([0.; 2], |target| {
                [
                    (target.left() - bounds.left() + 2.).max(4.),
                    (target.right() - bounds.left() - 2.).min(bounds.width() - 4.),
                ]
            });
        self.paint_action(
            bounds,
            radius,
            1.,
            ButtonPlacement::Interactive {
                center,
                glow,
                contact: self.pointer.pressed.then_some(segment),
            },
        );
    }

    fn paint_action(&self, bounds: Rect, radius: f32, opacity: f32, placement: ButtonPlacement) {
        paint_button_surface(
            self.painter.canvas(),
            ika_rect(bounds),
            self.painter.corners(bounds, radius),
            self.theme.action_surface(),
            opacity,
            self.colors().dark,
            placement,
        );
    }
}

enum ButtonPlacement {
    Standalone,
    Pill,
    Search {
        sidebar: bool,
    },
    Interactive {
        center: Vec2,
        glow: f32,
        contact: Option<[f32; 2]>,
    },
}

pub(crate) fn glass_material(
    canvas: &ika::gpu::canvas::Canvas,
    corners: ika::draw::Corners,
    style: nori_theme::GlassStyle,
    short_side: f32,
) -> ika::gpu::scene::materials::Glass {
    let scale = canvas.pixel_scale().x;
    ika::gpu::scene::materials::Glass {
        corners,
        tint: style.tint,
        blur: style.blur * scale,
        // Reserve the inner shoulder plus room for the outer ray on small pills.
        refraction: style.refraction.min((0.5 * short_side).max(16.)) * scale,
    }
}

fn paint_button_surface(
    canvas: &ika::gpu::canvas::Canvas,
    bounds: ika::draw::Rect,
    corners: ika::draw::Corners,
    surface: ButtonSurface,
    opacity: f32,
    dark: bool,
    placement: ButtonPlacement,
) {
    if opacity <= 0. {
        return;
    }
    let style = match surface {
        ButtonSurface::Fill(color) => {
            return canvas.rect(bounds, corners, color.alpha_multiply(opacity));
        }
        ButtonSurface::Bordered {
            fill,
            border,
            width,
        } => {
            canvas.rect(bounds, corners, fill.alpha_multiply(opacity));
            let border = border.alpha_multiply(opacity);
            if matches!(placement, ButtonPlacement::Standalone) {
                canvas.outline(bounds, corners, width, border);
            } else {
                canvas.border(bounds, corners, width, border);
            }
            return;
        }
        ButtonSurface::Glass(style) => style,
    };
    let glass = glass_material(canvas, corners, style, bounds.width().min(bounds.height()));
    let interactive = match placement {
        ButtonPlacement::Interactive {
            center,
            glow,
            contact,
        } => Some(glass.interactive(dark, style.frost, center.to_array(), glow, contact)),
        ButtonPlacement::Search { sidebar } => Some(glass.search(dark, style.frost, sidebar)),
        _ => None,
    };
    let floating = interactive.is_some();
    if let Some(material) = interactive {
        let padding = ika::gpu::scene::materials::Glass::INTERACTIVE_PADDING;
        // Interpolate around the optical center so the rim and its normal
        // are independent of the origin of a retained row.
        let origin = bounds.center();
        canvas.save();
        canvas.translate(Vec2::from_array(origin.to_array()));
        canvas.material(
            bounds
                .translate(-origin.to_vector())
                .inflate(padding, padding),
            ika::draw::Corners::Round(0.),
            material,
        );
        canvas.restore();
    } else {
        canvas.material(bounds, corners, glass.action(dark, opacity));
    }
    // Shadows follow the glass so the filter cannot sample its own outline.
    canvas.offset_shadow(
        bounds,
        corners,
        vec2(0., 3.0),
        0.,
        10.,
        Color::<f32>::BLACK.alpha_multiply(0.018 * opacity),
    );
    if !dark && !floating {
        let edge = if style.tint.a > 0.75 {
            Color::<f32>::new(style.tint.r, style.tint.g, style.tint.b, 1.)
        } else {
            Color::<f32>::BLACK.alpha_multiply(0.08)
        };
        canvas.offset_shadow(
            bounds,
            corners,
            Vec2::ZERO,
            0.5,
            0.,
            edge.alpha_multiply(opacity),
        );
    }
}

pub fn icon(painter: &Painter<'_>, name: &str, bounds: Rect, color: Color) {
    if !color.is_transparent() && !crate::math::is_empty(bounds) {
        ika::icons::draw(painter.canvas(), name, ika_rect(bounds), color)
            .unwrap_or_else(|error| panic!("Render icon {name}: {error}"));
    }
}
