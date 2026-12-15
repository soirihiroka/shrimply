//! Input and composition shared by retained layers and transient overlays.
mod tooltip;
mod view;
pub use view::{Mount, View};
mod layer;
pub use layer::{Layer, Surface};

use crate::{
    ControlEvent, Dispatch, Pointer,
    button::{Button, Click},
    canvas::{FontId, Rect, TimelinePainter as Painter, Vec2, ika_rect, vec2},
    frame::FrameScratch,
};
use nori::{
    animation::{Instant, Transition},
    button::{Button as Animation, Config, Draw, Style},
};
use nori_input::{Dispatcher, Target, Targets};
use nori_theme::{ButtonAppearance, ButtonInput, ButtonPainter, ButtonState, Radius, Timing};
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
        }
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

    pub fn clip<A: Copy + Eq + Hash, T: Theme>(
        self,
        ui: &mut Frame<'_, A, T>,
        draw: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) {
        ui.with_vertical_scroll_areas(self.viewport, self.safe_viewport(), |ui| {
            draw(ui, self.content)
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
    pub(crate) action_group_inset: f32,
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
            action_group_inset: 0.,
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

struct JellyState {
    last_pos: f32,
    last_time: Instant,
    stretch: f32,
    velocity: f32,
}

impl JellyState {
    fn step(&mut self, pos: f32, now: Instant) -> (Vec2, bool) {
        let dt = now
            .saturating_duration_since(self.last_time)
            .as_secs_f32()
            .min(0.05);
        self.last_time = now;
        let mut speed = 0.0;
        if dt > 1e-4 {
            let delta = pos - self.last_pos;
            self.last_pos = pos;
            speed = (delta / dt).abs().min(3200.);
            // Velocity-driven damped spring for Apple Liquid Glass squash-and-stretch wobble.
            let target = (speed / 1200.).min(0.26);
            let accel = (target - self.stretch) * 280.0 - self.velocity * 13.5;
            self.velocity += accel * dt;
            self.stretch = (self.stretch + self.velocity * dt).clamp(-0.14, 0.30);
        }
        let active = speed > 1.0 || self.stretch.abs() > 0.002 || self.velocity.abs() > 0.01;
        if dt > 1e-4 && !active {
            self.stretch = 0.;
            self.velocity = 0.;
        }
        let along = (1.0 + self.stretch).max(0.84);
        let across = (1.0 / (1.0 + self.stretch * 0.72)).clamp(0.80, 1.16);
        (vec2(along, across), active)
    }
}

struct ControlEntry<A> {
    label: Option<Rc<str>>,
    button: Option<ButtonRecord>,
    motion: Option<[Transition; 3]>,
    jelly: Option<JellyState>,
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

pub struct Controls<A> {
    mount: Option<Mount>,
    entries: HashMap<(usize, A), ControlEntry<A>>,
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
    tooltip: tooltip::Tooltip<A>,
    deadline: Option<Instant>,
    pub animating: bool,
}

impl<A> Default for Controls<A> {
    fn default() -> Self {
        Self {
            mount: None,
            entries: HashMap::new(),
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
        self.captured_bounds = self
            .captured()
            .and_then(|action| self.find_target(action).map(|t| t.bounds));
        self.hit_targets.begin();
        self.window_handle = None;
        self.animating = false;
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
        self.find_target(action)?.dropdown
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
            ControlEvent::Cancel => self.release_capture(previous_capture, self.depth, true),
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
        let painter = self.painter.clone().with_theme(&theme);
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
        [motion, press_motion, hover_motion]: [Timing; 3],
    ) -> (f32, f32, f32) {
        let value = f64::from(u8::from(state.selected));
        let entry = self
            .controls
            .entries
            .entry((self.controls.depth, action))
            .or_default();
        entry.sync_label(label);
        let [position, press, hover] = entry.motion.get_or_insert_with(|| {
            [
                Transition::new(value),
                Transition::new(0.),
                Transition::new(0.),
            ]
        });
        let now = Instant::now();
        if state.pressed
            && let Some(fraction) = self
                .controls
                .switch
                .as_ref()
                .and_then(crate::math::SwitchDrag::fraction)
        {
            *position = Transition::new(fraction.into());
        } else {
            self.controls.animating |= position.advance(now, value, motion);
        }
        self.controls.animating |=
            press.advance(now, f64::from(u8::from(state.pressed)), press_motion);
        self.controls.animating |=
            hover.advance(now, f64::from(u8::from(state.hovered)), hover_motion);
        (
            position.value() as f32,
            press.value() as f32,
            hover.value() as f32,
        )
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

    pub(crate) fn jelly_scale(&mut self, action: A, pos: f32) -> Vec2 {
        if self.controls.scope.passive {
            return Vec2::ONE;
        }
        let now = Instant::now();
        let entry = self
            .controls
            .entries
            .entry((self.controls.depth, action))
            .or_default();
        let jelly = entry.jelly.get_or_insert(JellyState {
            last_pos: pos,
            last_time: now,
            stretch: 0.,
            velocity: 0.,
        });
        let (scale, active) = jelly.step(pos, now);
        self.controls.animating |= active;
        scale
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

    pub(crate) fn group_press_scale(
        &mut self,
        bounds: Rect,
        pressed: bool,
        timing: Timing,
        pressed_scale: f32,
    ) -> f32 {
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
            return 1.0;
        };
        *seen = true;
        let running = transition.advance(Instant::now(), f64::from(u8::from(pressed)), timing);
        self.controls.animating |= running;
        let value = transition.value().max(0.) as f32;
        if !running && !pressed {
            self.controls.group_press.remove(&key);
        }
        1.0 + (pressed_scale - 1.0) * value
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
        let group_inset = self.controls.scope.action_group_inset;
        let stateful = self.controls.button_record(button);
        let mut chrome = IkaButtonPainter {
            opacity,
            continuous: self.theme.continuous_corners(),
            canvas: self.painter.canvas(),
            animation: &mut stateful.animation,
            bounds: crate::math::inset_xy(
                bounds,
                button.inset.x + group_inset,
                button.inset.y + group_inset,
            ),
            state,
            visual: None,
        };
        let mut style = button.style;
        // Inside a Liquid Glass action_group platter, child Action buttons share
        // the outer glass pill instead of nesting a second glass surface.
        if group_inset > 0.0 && style.variant == nori_theme::ButtonVariant::Action {
            style.variant = nori_theme::ButtonVariant::Text;
        }
        self.theme.draw_button(
            &mut chrome,
            ButtonInput {
                style,
                state,
                radius: button.radius,
            },
        );
        let (draw, foreground) = chrome.visual.expect("button theme must set its geometry");
        let corners = chrome.corners();
        let canvas = self.painter.canvas();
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
                canvas.clip_rect(draw.background.bounds, corners);
                self.painter
                    .rect_filled(bar, 0., self.theme.palette().primary);
                canvas.restore();
            }
        }
        (draw.content_bounds, foreground, draw.scale)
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
        self.paint_surface(bounds, radius, fill, self.theme.glass_style(), false);
    }

    pub(crate) fn paint_surface(
        &self,
        bounds: Rect,
        radius: f32,
        fill: Color,
        glass: Option<nori_theme::GlassStyle>,
        opaque: bool,
    ) {
        if let Some(style) = glass {
            let canvas = self.painter.canvas();
            let scale = canvas.pixel_scale().x;
            let corners = self.painter.corners(bounds, radius);
            let glass = ika::gpu::scene::materials::Glass {
                tint: style.tint,
                blur: style.blur * scale,
                refraction: style.refraction * scale,
                corners,
            };
            canvas.material(
                ika_rect(bounds),
                corners,
                if opaque {
                    glass.opaque()
                } else {
                    glass.material()
                },
            );
        } else {
            self.painter.rect_filled(bounds, radius, fill);
        }
    }

    /// A GtkPaned separator overlays the trailing pane. Keep its one-pixel
    /// stroke independent of the expanded drag target and fixed navigation.
    pub fn resize_handle(&self, split: &nori::split::Split, active: bool) -> Rect {
        let mut bounds = split.divider;
        match split.axis {
            nori::split::Axis::Horizontal => bounds.max.x += 1.,
            nori::split::Axis::Vertical => bounds.max.y += 1.,
        }
        self.divider(bounds, active);
        split.hit_bounds()
    }

    pub fn divider(&self, bounds: Rect, active: bool) {
        let colors = self.theme.palette();
        self.painter.rect_filled(
            bounds,
            0.0,
            if active {
                colors.primary
            } else {
                colors.border
            },
        );
    }

    /// Paint a floating Liquid Glass action pill (or its flat unfocused /
    /// reduce-transparency / non-glass fallback) without repeating theme checks.
    pub fn action_pill_surface(&self, bounds: Rect, radius: f32, opacity: f32) {
        let corners = self.painter.corners(bounds, radius);
        let rect = ika_rect(bounds);
        let canvas = self.painter.canvas();
        if let Some(glass) = self.theme.action_glass() {
            paint_floating_glass(canvas, rect, corners, glass, 1., opacity);
        } else {
            let (fill, border, width) = self.theme.action_pill_fallback();
            canvas.rect(rect, corners, fill.alpha_multiply(opacity));
            if width > 0. && !border.is_transparent() {
                canvas.border(rect, corners, width, border.alpha_multiply(opacity));
            }
        }
    }
}

pub(crate) fn paint_floating_glass(
    canvas: &ika::gpu::canvas::Canvas,
    bounds: ika::draw::Rect,
    corners: ika::draw::Corners,
    style: nori_theme::GlassStyle,
    shadow: f32,
    opacity: f32,
) {
    let scale = canvas.pixel_scale().x;
    let glass = ika::gpu::scene::materials::Glass {
        corners,
        tint: style.tint.alpha_multiply(opacity),
        blur: style.blur * scale,
        refraction: style.refraction * scale,
    };
    canvas.material(bounds, corners, glass.material());
    // Whisper-light macOS 27 NSGlassEffectView ambient lift (~1.5% on white, not a
    // heavy Material shadow) drawn AFTER the glass material so refraction stays clean.
    let shadow_alpha = shadow * opacity;
    if shadow_alpha > 0. {
        canvas.offset_shadow(
            bounds,
            corners,
            vec2(0., 3.0),
            0.,
            10.,
            Color::<f32>::BLACK.alpha_multiply(0.032 * shadow_alpha),
        );
        canvas.offset_shadow(
            bounds,
            corners,
            vec2(0., 0.5),
            0.,
            1.5,
            Color::<f32>::BLACK.alpha_multiply(0.022 * shadow_alpha),
        );
    }
}

pub fn icon(painter: &Painter<'_>, name: &str, bounds: Rect, color: Color) {
    if !color.is_transparent() && !crate::math::is_empty(bounds) {
        ika::icons::draw(painter.canvas(), name, ika_rect(bounds), color)
            .unwrap_or_else(|error| panic!("Render icon {name}: {error}"));
    }
}

struct IkaButtonPainter<'a> {
    opacity: f32,
    continuous: bool,
    canvas: &'a ika::gpu::canvas::Canvas,
    animation: &'a mut Animation,
    bounds: Rect,
    state: ButtonState,
    visual: Option<(Draw, Color)>,
}

impl IkaButtonPainter<'_> {
    fn corners(&self) -> ika::draw::Corners {
        let shape = self.draw().background;
        crate::canvas::corners(
            shape.radius,
            shape.bounds.width().min(shape.bounds.height()),
            self.continuous,
        )
    }

    fn draw(&self) -> Draw {
        self.visual
            .expect("button theme must set its geometry before drawing")
            .0
    }
}

impl ButtonPainter for IkaButtonPainter<'_> {
    fn geometry(
        &mut self,
        appearance: ButtonAppearance,
        radius: Radius,
        foreground: Color,
        raised: bool,
    ) {
        let draw = self.animation.draw(
            Config::new(self.bounds, foreground)
                .appearance(appearance)
                .radius(radius)
                .style(if raised { Style::Raised } else { Style::Flat })
                .checked(self.state.selected)
                .interaction(self.state.hovered, self.state.pressed),
        );
        self.visual = Some((draw, foreground));
    }

    fn fill(&mut self, color: Color) {
        if self.opacity > 0. && !color.is_transparent() {
            self.canvas.rect(
                self.draw().background.bounds,
                self.corners(),
                color.alpha_multiply(self.opacity),
            );
        }
    }

    fn glass(&mut self, style: nori_theme::GlassStyle, shadow: f32) {
        if self.opacity <= 0. {
            return;
        }
        paint_floating_glass(
            self.canvas,
            self.draw().background.bounds,
            self.corners(),
            style,
            shadow,
            self.opacity,
        );
    }

    fn state_layer(&mut self) {
        if self.opacity <= 0. {
            return;
        }
        let mut draw = self.draw();
        draw.background.color = draw.background.color.alpha_multiply(self.opacity);
        if let Some(ripple) = &mut draw.ripple {
            ripple.color = ripple.color.alpha_multiply(self.opacity);
        }
        draw.paint_with(self.canvas, self.corners());
    }

    fn outline(&mut self, color: Color, width: f32) {
        if width > 0. && self.opacity > 0. && !color.is_transparent() {
            let shape = self.draw().background;
            let half = width * 0.5;
            self.canvas.border(
                shape.bounds.inflate(half, half),
                self.corners().with_radius(shape.radius + half),
                width,
                color.alpha_multiply(self.opacity),
            );
        }
    }
}
