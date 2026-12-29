//! Input and composition shared by retained layers and transient overlays.
mod navigation;
pub use navigation::PageTransition;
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
    scrollbar::Axis,
};
use nori_input::{Dispatcher, PointerEvent, PointerInput, ScrollUnit, Target, Targets};
use nori_theme::{ButtonInput, ButtonState, ButtonSurface, Radius, Timing};
pub use nori_theme::{Palette, Theme};
use panko::{Affine2, Color};
use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
    rc::{Rc, Weak},
};

/// Window geometry in logical content coordinates. Layout and input stay
/// inside the safe area. Only backgrounds extend behind system decorations.
#[derive(Clone, Copy, Default)]
pub struct SafeArea {
    size: Vec2,
    window: Rect,
}

impl SafeArea {
    pub fn new(size: Vec2, [left, top, right, bottom]: [f32; 4]) -> Self {
        Self {
            size,
            window: Rect::from_min_max(-vec2(left, top), size + vec2(right, bottom)),
        }
    }

    /// A docked keyboard covers the navigation bar. Do not reserve both
    /// insets or animate the sheet through the keyboard on dismissal.
    pub fn with_keyboard(mut self, bottom: f32) -> Self {
        if bottom > self.window.bottom() - self.size.y {
            self.window.max.y = (self.window.bottom() - bottom).max(0.);
            self.size.y = self.window.bottom();
        }
        self
    }

    pub fn size(self) -> Vec2 {
        self.size
    }

    /// Extend only edges touching the window, preserving internal pane boundaries.
    pub fn background(self, mut rect: Rect) -> Rect {
        if rect.left() <= 0. {
            rect.min.x = rect.min.x.min(self.window.left());
        }
        if rect.top() <= 0. {
            rect.min.y = rect.min.y.min(self.window.top());
        }
        if rect.right() >= self.size.x {
            rect.max.x = rect.max.x.max(self.window.right());
        }
        if rect.bottom() >= self.size.y {
            rect.max.y = rect.max.y.max(self.window.bottom());
        }
        rect
    }
}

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
    pub(crate) bounce_when_short: bool,
    pub(crate) edge_styles: [crate::ScrollEdgeStyle; 2],
    pub(crate) wheel_axis: Axis,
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
            bounce_when_short: false,
            edge_styles: [crate::ScrollEdgeStyle::Hard; 2],
            wheel_axis: Axis::Vertical,
            stretch: 0.,
        }
    }

    /// Choose the default wheel direction for a two-axis view. Shift selects the other axis.
    pub fn wheel_axis(mut self, axis: Axis) -> Self {
        self.wheel_axis = axis;
        self
    }

    /// Allow elastic overscroll even when content fits inside the viewport.
    pub fn bounce_when_short(mut self, enabled: bool) -> Self {
        self.bounce_when_short = enabled;
        self
    }

    /// Convert a wheel event to viewport coordinates. Preserve native horizontal
    /// and diagonal input. Trackpad gestures and momentum keep their own axes.
    pub fn scroll_event(
        self,
        mut input: PointerInput,
        delta: Vec2,
        unit: ScrollUnit,
        source: crate::ScrollInput,
    ) -> PointerEvent<'static> {
        input.sample.position -= self.viewport.min;
        let delta = if source == crate::ScrollInput::Wheel
            && delta.x == 0.
            && (self.wheel_axis == Axis::Horizontal) != input.modifiers.shift
        {
            vec2(delta.y, 0.)
        } else {
            delta
        };
        PointerEvent::Scroll { input, delta, unit }
    }

    /// Sidebar rows scroll behind the window controls and pinned footer.
    pub fn sidebar(viewport: Rect, top: f32, bottom: f32) -> Self {
        let mut view = Self::new(viewport)
            .edge_insets(top, bottom)
            .bounce_when_short(true);
        view.sidebar = true;
        view.edge_styles = [crate::ScrollEdgeStyle::Soft {
            overlap: 10.,
            ramp: 30.,
        }; 2];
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

    /// Choose the treatment of each reserved edge independently of pane placement.
    pub fn edge_styles(
        mut self,
        top: crate::ScrollEdgeStyle,
        bottom: crate::ScrollEdgeStyle,
    ) -> Self {
        self.edge_styles = [top, bottom];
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

    pub fn viewport(self) -> Rect {
        self.viewport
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
            self.stretch_layer(
                ui.painter.canvas(),
                self.viewport,
                vec2(0., self.stretch),
                || draw(ui, self.content),
            );
        });
    }

    /// Stretch only rendered content inside a fixed viewport. Keep scrollbars
    /// and gesture coordinates outside this layer.
    pub fn stretch_layer<R>(
        self,
        canvas: &ika::gpu::canvas::Canvas,
        scrollable: Rect,
        stretch: Vec2,
        draw: impl FnOnce() -> R,
    ) -> R {
        if stretch == Vec2::ZERO || self.viewport.size().min_element() <= 0. {
            return draw();
        }
        canvas.save_layer_in(
            ika_rect(self.viewport),
            ika::gpu::scene::LayerEffect::Stretch {
                amount: stretch,
                origin: (scrollable.min - self.viewport.min) / self.viewport.size(),
                extent: scrollable.size() / self.viewport.size(),
            },
        );
        let result = draw();
        canvas.restore();
        result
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
pub(crate) struct AlertPresentation<A> {
    pub active: bool,
    pub response: Option<A>,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct FrameScope<A> {
    pub(crate) clip: Option<Rect>,
    pub(crate) paint_viewport: Option<Rect>,
    pub(crate) scroll_viewport: Option<Rect>,
    pub(crate) modal_transform: Affine2,
    pub(crate) row_radii: [f32; 2],
    pub(crate) action_group: Option<Rect>,
    pub(crate) alert: Option<AlertPresentation<A>>,
    pub(crate) sheet_handle: Option<Rect>,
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
            alert: None,
            sheet_handle: None,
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

enum ControlMotion {
    Channels([Transition; 3]),
    Slider {
        start: Instant,
        lift: nori_theme::GlassSliderLift,
    },
}

impl ControlMotion {
    fn slider_press(&mut self, pressed: bool, now: Instant) {
        if let Self::Slider { start, lift } = self
            && lift.retarget(pressed, now.saturating_duration_since(*start))
        {
            *start = now;
        }
    }
}

struct ControlEntry<A> {
    label: Option<Rc<str>>,
    button: Option<ButtonRecord>,
    motion: Option<ControlMotion>,
    jelly: Option<Box<crate::math::JellyState>>,
    switch_drag_ended: bool,
    edit: Option<(A, Transition)>,
}

impl<A> Default for ControlEntry<A> {
    fn default() -> Self {
        Self {
            label: None,
            button: None,
            motion: None,
            jelly: None,
            switch_drag_ended: false,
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
            self.switch_drag_ended = false;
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
struct GlassPress<A> {
    point: Vec2,
    depth: usize,
    start: Instant,
    end: Option<Instant>,
    surface: Option<(Rect, Option<A>)>,
    motion: nori_theme::GlassMotion,
}

impl<A> GlassPress<A> {
    fn expired(&self, now: Instant) -> bool {
        self.end
            .is_some_and(|end| now.saturating_duration_since(end) >= nori_theme::GLASS_PRESS_SETTLE)
    }

    fn release(&mut self, end: Instant) {
        self.motion = self
            .motion
            .advance(true, end.saturating_duration_since(self.start));
        self.end = Some(end);
    }
}

/// Draw the face, its scaled content and the two contact lights in that order.
pub(crate) struct ButtonEffects {
    pub(crate) label_background: Option<u32>,
    bounds: Rect,
    scale: f32,
    point: Vec2,
    glow: f32,
    spread: f32,
}

impl ButtonEffects {
    fn idle(bounds: Rect) -> Self {
        Self {
            bounds,
            label_background: None,
            scale: 1.,
            point: Vec2::ZERO,
            glow: 0.,
            spread: 1.,
        }
    }
}

pub struct Controls<A> {
    mount: Option<Mount>,
    entries: HashMap<(usize, A), ControlEntry<A>>,
    glass_presses: Vec<GlassPress<A>>,
    glass_to_local: Affine2,
    last_frame: Instant,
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
    modal_activation: Option<(usize, A)>,
    input: Dispatcher<A>,
    pub(crate) slider: Option<nori_input::SliderDrag>,
    switch: Option<crate::math::SwitchDrag>,
    pub(crate) touch: bool,
    pub(crate) scope: FrameScope<A>,
    depth: usize,
    previous_depth: usize,
    initial_focus: Option<A>,
    keyboard_focus: bool,
    pub cursor_blink: crate::text_entry::CursorBlink,
    pub window_active: bool,
    pub modal_top_inset: f32,
    pub safe_area: SafeArea,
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
            glass_presses: Vec::new(),
            glass_to_local: Affine2::IDENTITY,
            last_frame: Instant::now(),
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
            modal_activation: None,
            input: Dispatcher::default(),
            slider: None,
            switch: None,
            touch: false,
            scope: FrameScope::default(),
            depth: 0,
            previous_depth: 0,
            initial_focus: None,
            keyboard_focus: false,
            cursor_blink: Default::default(),
            window_active: true,
            modal_top_inset: 0.0,
            safe_area: SafeArea::default(),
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

    fn button_animation_mut(&mut self, depth: usize, action: A) -> Option<&mut Animation> {
        let button = self.entries.get_mut(&(depth, action))?.button.as_mut()?;
        if let Some(owner) = button.owner.upgrade() {
            owner.mark();
        }
        Some(&mut button.animation)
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
        self.last_frame = Instant::now();
        self.glass_presses.retain(|p| !p.expired(self.last_frame));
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

    // Read before modal() advances the depth. An exiting dialog may be
    // drawn passively, with no hit targets or live pointer capture.
    pub(crate) fn alert_response(&mut self, closing: bool) -> Option<A> {
        let (depth, action) = self.modal_activation?;
        if depth != self.depth + 1 {
            return None;
        }
        if !closing {
            self.modal_activation = None;
        }
        closing.then_some(action)
    }

    pub fn finish(&mut self) {
        let previous_capture = self.captured();
        self.glass_presses.retain(|p| p.surface.is_some());
        self.modal_opened.truncate(self.depth);
        if self.previous_depth != self.depth {
            self.modal_activation = None;
            // Re-evaluate hover and focus with the new topmost modal.
            self.animating = true;
            while self.focus_stack.len() < self.depth {
                self.focus_stack.push(self.input.focused());
                self.input.focus(None);
            }
            while self.focus_stack.len() > self.depth {
                self.input.focus(self.focus_stack.pop().unwrap());
            }
            self.glass_presses.clear();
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

    fn touch_button_bounds(&self, action: A) -> Option<Rect> {
        let target = self.find_target(action)?;
        (!target.disabled
            && target.slider.is_none()
            && !matches!(
                target.role,
                crate::Role::Slider
                    | crate::Role::TextInput
                    | crate::Role::MultilineTextInput
                    | crate::Role::SearchInput
                    | crate::Role::PasswordInput
                    | crate::Role::GraphicsObject
            ))
        .then(|| target.bounds.expand(nori_input::touch_slop()))
    }

    pub fn motion(&mut self, position: Vec2, touch: bool) {
        self.touch = touch;
        if let Some(switch) = &mut self.switch {
            switch.update(position.x);
        } else if touch
            && let Some(bounds) = self.captured().and_then(|a| self.touch_button_bounds(a))
            && !bounds.contains(position)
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

    pub(crate) fn update_slider(&mut self, action: A, position: Vec2, shift: bool) -> Option<f32> {
        let slider = self.slider.as_mut()?;
        let value = slider.update(position, shift);
        // A drawable can take a full refresh to arrive. Integrate drag impulses
        // at the input event, including reversals between successive paints.
        if slider.live_fraction.is_some()
            && let Some(entry) = self.entries.get_mut(&(self.depth, action))
            && entry.motion.is_some()
        {
            entry
                .jelly
                .get_or_insert_with(|| {
                    Box::new(crate::math::JellyState::new(slider.initial_fraction))
                })
                .update(value, Instant::now(), true);
        }
        Some(value)
    }

    fn release_capture(&mut self, previous: Option<A>, depth: usize, cancel: bool) {
        if cancel {
            self.glass_presses.retain(|p| p.end.is_some());
        }
        let slider = self.slider.take().is_some();
        let dragged = self.switch.take().and_then(|s| s.fraction()).is_some();
        if let Some(entry) = previous.and_then(|action| self.entries.get_mut(&(depth, action)))
            && let Some(motion) = &mut entry.motion
        {
            let now = Instant::now();
            motion.slider_press(false, now);
            entry.switch_drag_ended = dragged && !cancel;
            if cancel {
                entry.jelly = None;
            } else if (dragged || slider)
                && let Some(jelly) = &mut entry.jelly
            {
                jelly.release(now, slider);
            }
        }
        if let Some(button) = previous.and_then(|action| self.button_animation_mut(depth, action)) {
            button.end_ripple();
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
                if let Some(press) = self.glass_presses.last_mut().filter(|p| p.end.is_none()) {
                    press.release(Instant::now());
                }
                // Once a finger leaves the slop region, motion has already
                // cancelled capture. Re-entering cannot activate the button.
                if self.touch
                    && self.switch.is_none()
                    && let Some(action) = previous_capture
                    && self
                        .touch_button_bounds(action)
                        .is_some_and(|b| b.contains(point))
                {
                    result = Dispatch::Activate(action);
                } else if let Some(value) = self.switch.as_mut().and_then(|d| d.update(point.x))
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
                let captured = self.captured();
                let same_capture = previous_capture.is_some() && previous_capture == captured;
                if !same_capture {
                    self.release_capture(previous_capture, self.depth, true);
                }
                let now = Instant::now();
                if let Some(motion) = captured
                    .and_then(|action| self.entries.get_mut(&(self.depth, action)))
                    .and_then(|e| e.motion.as_mut())
                {
                    motion.slider_press(true, now);
                }
                // The first spring step includes time since the last idle
                // frame. SwiftUI discards that interval after one second.
                let start = if !self.animating
                    && now.saturating_duration_since(self.last_frame)
                        < std::time::Duration::from_secs(1)
                {
                    self.last_frame
                } else {
                    now
                };
                self.glass_presses
                    .retain(|p| p.end.is_some() && p.surface.is_some() && !p.expired(now));
                self.glass_presses.push(GlassPress {
                    point,
                    depth: self.depth,
                    start,
                    end: None,
                    surface: None,
                    motion: Default::default(),
                });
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
                        .and_then(|action| self.button_animation_mut(self.depth, action))
                    {
                        button.begin_ripple(offset);
                    }
                }
            }
            ControlEvent::Cancel => {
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
            if self.in_modal() {
                self.modal_activation = Some((self.depth, action));
            }
            if matches!(
                event,
                ControlEvent::Activate(_) | ControlEvent::GroupNext { .. }
            ) && let Some(button) = self.button_animation_mut(self.depth, action)
            {
                button.begin_ripple(Vec2::ZERO);
                button.end_ripple();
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

impl Painter<'_> {
    pub(crate) fn divider(&self, theme: &impl Theme, bounds: Rect, active: bool) {
        let colors = theme.palette();
        let color = if active {
            colors.primary
        } else if theme.header_style().glass_actions {
            if colors.dark {
                Color::<f32>::WHITE.alpha_multiply(0.12)
            } else {
                Color::<f32>::BLACK.alpha_multiply(0.10)
            }
        } else {
            colors.border
        };
        self.paint_separator(theme, bounds, color);
    }

    fn paint_separator(&self, theme: &impl Theme, bounds: Rect, color: Color) {
        let bounds = if theme.header_style().glass_actions {
            crate::math::snap_separator(self.canvas().local_to_device(), bounds)
        } else {
            bounds
        };
        self.rect_filled(bounds, 0., color);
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

    pub fn cursor_blink(&self) -> nori_theme::CursorBlink {
        self.theme.cursor_blink(self.controls.cursor_blink)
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
        value: Option<&str>,
    ) {
        if !self.controls.scope.passive {
            let anchor = (self.surface_bounds(trigger), self.surface_bounds(arrow));
            if let Some(target) = self.last_target(action) {
                target.dropdown = Some(anchor);
                target.value = value.map(Into::into);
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
        self.with_presentation_transform(transform, |frame| {
            frame.with_scope(|s| s.modal_transform *= transform, draw);
        });
        self.pointer.position = previous_pointer;
    }

    /// Rasterize glass labels at the window's backing scale, then transform
    /// their masks with the rest of the control. The presentation can scale
    /// the two axes differently without changing the font or the baseline.
    fn with_presentation_transform(&mut self, transform: Affine2, draw: impl FnOnce(&mut Self)) {
        let canvas = self.painter.canvas();
        let previous = self.painter.label_transform;
        if previous.is_none() && self.theme.header_style().glass_actions {
            self.painter.label_transform = Some(canvas.local_to_device());
        }
        canvas.save();
        canvas.transform(transform);
        draw(self);
        canvas.restore();
        self.painter.label_transform = previous;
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
                && !self.controls.touch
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

    /// A group shares one Tab stop and selects members with the arrow keys.
    pub(crate) fn group_member(&mut self, group: &mut Option<A>, action: A, selected: bool) {
        if let Some(target) = self.last_target(action)
            && !target.disabled
        {
            target.selected = selected;
            target.group = Some(*group.get_or_insert(action));
        }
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
    ) -> (f32, f32, f32, bool) {
        let selected = f64::from(u8::from(state.selected));
        let pressed = f64::from(u8::from(state.pressed));
        let mut target = selected;
        let mut motion = style.motion;
        let mut lift = style.press_motion.unwrap_or(motion);
        let mut track = nori_theme::GLASS_TRACK;
        let drag = self
            .controls
            .switch
            .as_ref()
            .filter(|_| state.pressed)
            .and_then(crate::math::SwitchDrag::fraction);
        if let Some(fraction) = drag {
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
                .is_some_and(|e| e.switch_drag_ended)
        {
            lift = nori_theme::SWITCH_LIFT;
        }
        let (track_start, track_target) = if style.glass.is_some() {
            (selected, target)
        } else {
            (0., 0.)
        };
        let (position, press, selection) = self.animate_control(
            action,
            label,
            [selected, 0., track_start],
            [target, pressed, track_target],
            [motion, lift, track],
        );
        (position, press, selection, drag.is_some())
    }

    fn control_entry(&mut self, action: A, label: &str) -> &mut Option<ControlMotion> {
        let entry = self
            .controls
            .entries
            .entry((self.controls.depth, action))
            .or_default();
        entry.sync_label(label);
        &mut entry.motion
    }

    pub(crate) fn slider_lift(&mut self, action: A, label: &str, pressed: bool) -> (f32, f32, f32) {
        let now = Instant::now();
        let slot = self.control_entry(action, label);
        let motion = match slot {
            Some(motion @ ControlMotion::Slider { .. }) => motion,
            _ => slot.insert(ControlMotion::Slider {
                start: now,
                lift: Default::default(),
            }),
        };
        motion.slider_press(pressed, now);
        let ControlMotion::Slider { start, lift } = motion else {
            unreachable!()
        };
        let (value, growth, fill, running) = lift.sample(now.saturating_duration_since(*start));
        self.controls.animating |= running;
        (value, growth, fill)
    }

    fn animate_control(
        &mut self,
        action: A,
        label: &str,
        initial: [f64; 3],
        targets: [f64; 3],
        timing: [Timing; 3],
    ) -> (f32, f32, f32) {
        let motion = self.control_entry(action, label);
        if !matches!(motion, Some(ControlMotion::Channels(_))) {
            *motion = Some(ControlMotion::Channels(initial.map(Transition::new)));
        }
        let Some(ControlMotion::Channels(channels)) = motion else {
            unreachable!()
        };
        let now = Instant::now();
        let mut running = false;
        for ((channel, target), timing) in channels.iter_mut().zip(targets).zip(timing) {
            running |= channel.advance(now, target, timing);
        }
        let [a, b, c] = channels.map(|channel| channel.value() as f32);
        self.controls.animating |= running;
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

    pub(crate) fn handle_motion(
        &mut self,
        action: A,
        fraction: f32,
        travel: f32,
        active: bool,
        switch: bool,
    ) -> crate::math::HandleMotion {
        if self.controls.scope.passive {
            return Default::default();
        }
        let entry = self
            .controls
            .entries
            .entry((self.controls.depth, action))
            .or_default();
        // The first drag may precede the first paint. A track click has
        // already changed the live value by the time we get here.
        if active && entry.jelly.is_none() {
            let start = self
                .controls
                .slider
                .map_or(fraction, |s| s.initial_fraction);
            entry.jelly = Some(Box::new(crate::math::JellyState::new(start)));
        }
        let Some(jelly) = entry.jelly.as_mut() else {
            return Default::default();
        };
        let now = Instant::now();
        jelly.update(fraction, now, active);
        let (motion, moving) = jelly.step(travel, now, !switch);
        self.controls.animating |= moving;
        if !moving && !active {
            entry.jelly = None;
        }
        motion
    }

    pub(crate) fn with_button_effects(
        &mut self,
        effects: ButtonEffects,
        draw: impl FnOnce(&mut Self),
    ) {
        let ButtonEffects {
            bounds,
            scale,
            point,
            glow,
            spread,
            ..
        } = effects;
        if scale == 1. {
            draw(self);
        } else {
            let transform = Affine2::from_scale_angle_translation(
                Vec2::splat(scale),
                0.0,
                bounds.center() * (1.0 - scale),
            );
            self.with_presentation_transform(transform, draw);
        }
        if glow > 0. {
            let light = ika::gpu::scene::materials::Glass::contact_light(
                self.colors().dark,
                ((point - bounds.center()) * scale).to_array(),
                glow,
                spread,
            );
            paint_interactive(self.painter.canvas(), ika_rect(bounds), light);
        }
    }

    fn glass_light(&mut self, bounds: Rect, target: Rect, owner: Option<A>) -> ButtonEffects {
        if self.controls.glass_presses.is_empty()
            || !self.is_interactive()
            || !self.controls.is_top_modal()
        {
            return ButtonEffects::idle(bounds);
        }
        let local = self.controls.glass_to_local;
        let surface = crate::math::transform_rect(
            local.inverse(),
            self.surface_bounds(self.hit_bounds(target)),
        );
        // Resolve the plate during layout. Reusing an old hit rectangle on
        // mouse-down can transfer a fading press to a replacement control.
        let key = (surface, owner);
        let depth = self.controls.depth;
        let owns = |p: &GlassPress<A>| p.depth == depth && p.surface == Some(key);
        let contacts = &mut self.controls.glass_presses;
        if let Some((pending, previous)) = contacts.split_last_mut()
            && pending.surface.is_none()
            && pending.depth == depth
            && surface.contains(pending.point)
        {
            pending.surface = Some(key);
            if let Some(i) = previous.iter().position(owns) {
                let prior = previous[i];
                let end = prior.end.expect("previous contact still held");
                pending.start = pending.start.max(end);
                pending.motion = prior
                    .motion
                    .advance(false, pending.start.saturating_duration_since(end));
                // Both events may arrive before this surface is drawn.
                if let Some(up) = pending.end {
                    pending.release(up);
                }
                contacts.remove(i);
            }
        }
        if let Some(press) = contacts.iter().rev().find(|p| owns(p)) {
            let point = local.transform_point2(press.point);
            let elapsed = self
                .controls
                .last_frame
                .saturating_duration_since(press.end.unwrap_or(press.start));
            let (scale, glow, spread, running) =
                press
                    .motion
                    .sample(bounds.width(), press.end.is_none(), elapsed);
            self.controls.animating |= running;
            let point = self.surface_transform().inverse().transform_point2(point);
            return ButtonEffects {
                label_background: None,
                bounds: Rect::from_center_size(bounds.center(), bounds.size() * scale),
                scale,
                point,
                glow,
                spread,
            };
        }
        ButtonEffects::idle(bounds)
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
    ) -> (Rect, Color, ButtonEffects) {
        // Dynamic lists may reuse an action slot for different content.
        let progress = button.progress.filter(|_| self.is_visible(bounds));
        let group = self.controls.scope.action_group;
        let grouped = group.filter(|_| !state.selected);
        let dark = self.colors().dark;
        let inset = if group.is_some() {
            button.inset + crate::WindowHeader::ACTION_INSET
        } else {
            button.inset
        };
        let face = crate::math::inset_xy(bounds, inset.x, inset.y);
        let mut style = button.style;
        // Inside a Liquid Glass action_group platter, child Action buttons share
        // the outer glass pill instead of nesting a second glass surface.
        if group.is_some() && style.variant == nori_theme::ButtonVariant::Action {
            style.variant = nori_theme::ButtonVariant::Text;
        }
        let mut visual = self.theme.button_visual(ButtonInput {
            style,
            state,
            radius: button.radius,
        });
        let mut effects = if style.variant == nori_theme::ButtonVariant::Action
            && self.theme.header_style().glass_actions
            && !state.disabled
        {
            self.glass_light(face, bounds, Some(button.action))
        } else {
            ButtonEffects::idle(face)
        };
        let interactive = style.variant == nori_theme::ButtonVariant::Action
            && matches!(visual.surface, ButtonSurface::Glass(_))
            && opacity == 1.;
        let segment =
            grouped.filter(|_| matches!(self.theme.action_surface(), ButtonSurface::Glass(_)));
        let custom_feedback = interactive || segment.is_some();
        let mut animation_state = state;
        let response = self.controls.scope.alert.filter(|_| {
            self.theme.header_style().glass_actions
                && button.radius == Radius::Full
                && !custom_feedback
        });
        if let Some(alert) = response {
            // AppKit highlights immediately and holds the activated response
            // through dismissal, even after the pointer has been released.
            animation_state.pressed |= !state.disabled && alert.response == Some(button.action);
            visual.appearance.timing.duration = std::time::Duration::ZERO;
            if style.color == nori_theme::ButtonColor::Error {
                let ink = if dark { Color::WHITE } else { Color::BLACK };
                visual.appearance.pressed_overlay = Some(ink.with_alpha(9. / 255.));
            }
        }
        if custom_feedback {
            animation_state.pressed = false;
            animation_state.hovered = false;
        }
        let stateful = self.controls.button_record(button);
        let mut surface = effects.bounds;
        let mut content_face = face;
        if interactive {
            // Align the resting layer once, retaining fractional advances
            // within its label as the glass grows.
            let device = self.painter.canvas().local_to_device();
            let axes = device.matrix2;
            if axes.x_axis.y == 0. && axes.y_axis.x == 0. {
                let origin = device.transform_point2(face.min);
                let step = vec2(axes.x_axis.x, axes.y_axis.y);
                if step.min_element() > 0. && step == step.round() {
                    let offset = (origin.round() - origin) / step;
                    surface = surface.translated(offset);
                    content_face = face.translated(offset);
                }
            }
        }
        let draw = stateful.animation.draw(surface, &visual, animation_state);
        let placement = if interactive {
            ButtonPlacement::Interactive {
                radius: face.size().min_element() * 0.5,
                pressed: state.pressed,
            }
        } else {
            ButtonPlacement::Standalone
        };
        let corners = self.painter.corners(draw.bounds, draw.radius);
        let canvas = self.painter.canvas();
        let rect = ika_rect(draw.bounds);
        if opacity > 0. {
            let surface_opacity = opacity * visual.surface_opacity;
            if response.is_some()
                && let ButtonSurface::Fill(fill) = visual.surface
                && let Some(overlay) = draw.plain_overlay()
            {
                // The two AppKit layers have independent edge coverage.
                // Combining their alphas before rasterization thins the ends.
                let (base, top) = match style.variant {
                    nori_theme::ButtonVariant::Contained if fill.a == 1. => (fill.a, 0.75),
                    nori_theme::ButtonVariant::Surface
                        if style.color == nori_theme::ButtonColor::Neutral && !state.disabled =>
                    {
                        (12. / 255., 0.03)
                    }
                    _ => (fill.a, 0.),
                };
                for alpha in [base, top] {
                    canvas.continuous_capsule(rect, fill.with_alpha(alpha * surface_opacity));
                }
                if !overlay.is_transparent() {
                    canvas.continuous_capsule(rect, overlay.alpha_multiply(opacity));
                } else if progress.is_none() && fill.a * surface_opacity == 1. {
                    effects.label_background = Some(fill.to_rgba_u32());
                }
            } else {
                paint_button_surface(
                    canvas,
                    rect,
                    corners,
                    visual.surface,
                    surface_opacity,
                    dark,
                    placement,
                );
                if !custom_feedback {
                    draw.paint_state(canvas, corners, opacity);
                }
            }
            if let Some(group) = segment {
                // Hover and press share the same plate. The group's transform
                // scales this layer and the symbol around the same pivot.
                if state.hovered {
                    let plate = crate::math::clipped(crate::math::inset_x(bounds, 2.), Some(group));
                    if plate.size().min_element() > 0. {
                        let ink = if dark { Color::WHITE } else { Color::BLACK };
                        let alpha = if state.pressed { 25. } else { 10. };
                        canvas.rect(
                            ika_rect(plate),
                            ika::draw::Corners::Round(plate.height() * 0.5),
                            ink.with_alpha(opacity * alpha / 255.),
                        );
                    }
                }
            }
            if let Some(color) = visual.focus {
                canvas.outline(rect, corners, 2., color.alpha_multiply(opacity));
            }
        }
        effects.bounds = draw.bounds;
        effects.scale *= draw.scale;
        self.controls.animating |= draw.animating;
        if let Some(progress) = progress {
            let fraction = match progress {
                crate::Progress::Indeterminate => {
                    self.controls.animating = true;
                    None
                }
                crate::Progress::Fraction(value) => Some(value),
            };
            let track = crate::math::hbar(bounds, bounds.bottom() - 2., 2.);
            let bar = crate::math::progress_bar(track, fraction);
            if bar.width() > 0. {
                canvas.save();
                canvas.clip_rect(rect, corners);
                self.painter
                    .rect_filled(bar, 0., self.theme.palette().primary);
                canvas.restore();
            }
        }
        let content = if bounds.height() < 22. && button.glass_button(&self.theme) {
            crate::math::inset_xy(content_face, 6., 0.)
        } else {
            crate::math::inset_xy(content_face, crate::button::HORIZONTAL_PADDING, 5.)
        };
        let foreground = if grouped.is_some() && state.disabled {
            visual
                .foreground
                .with_alpha(if dark { 63. / 255. } else { 67. / 255. })
        } else if grouped.is_some() && state.hovered && (dark || !state.pressed) {
            if dark { Color::WHITE } else { Color::BLACK }
        } else {
            visual.foreground
        };
        if !interactive {
            effects.glow = 0.;
        }
        (content, foreground, effects)
    }

    pub(crate) fn paint_button(
        &mut self,
        mut button: Button<'_, A>,
        bounds: Rect,
    ) -> (Rect, Color, ButtonEffects) {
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
        let presentation = if self.is_visible_padded(bounds, 6.0) || state.focused {
            self.button_surface(&button, bounds, state, 1.)
        } else {
            (bounds, self.foreground(), ButtonEffects::idle(bounds))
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
        presentation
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
        self.paint_surface(bounds, radius, fill, self.theme.glass_style(), None);
    }

    pub(crate) fn paint_surface(
        &self,
        bounds: Rect,
        radius: f32,
        fill: Color,
        glass: Option<nori_theme::GlassStyle>,
        alert_active: Option<bool>,
    ) {
        if let Some(style) = glass {
            let canvas = self.painter.canvas();
            // The SDF constructs the continuous corner from its design radius.
            let corners = if alert_active.is_some() {
                ika::draw::Corners::Round(radius)
            } else {
                self.painter.corners(bounds, radius)
            };
            let glass = glass_material(canvas, corners, style, bounds.size().min_element());
            let dark = self.colors().dark;
            if let Some(active) = alert_active {
                paint_interactive(
                    canvas,
                    ika_rect(bounds),
                    glass.alert(dark, style.frost, active),
                );
            } else {
                canvas.material(ika_rect(bounds), corners, glass.overlay(dark));
            }
        } else {
            self.painter.rect_filled(bounds, radius, fill);
        }
    }

    /// Keep the painted separator independent of the expanded drag target.
    pub fn resize_handle(&self, split: &nori::split::Split, active: bool) -> Rect {
        self.resize_handle_progress(split, f32::from(active))
    }

    pub fn resize_handle_progress(&self, split: &nori::split::Split, progress: f32) -> Rect {
        let glass = self.theme.header_style().glass_actions;
        let touch = cfg!(target_os = "android") || self.controls.touch;
        let hit = crate::split_view::divider_hit_bounds(split, glass, touch);
        if !touch {
            self.split_line(split.divider, split.axis, !glass && progress > 0.);
            return hit;
        }
        let gutter = self.theme.entry_style(true).horizontal_padding;
        let grip = vec2(3., 36.).lerp(vec2(8., 44.), progress);
        let center = split.divider.center();
        let size = split.bounds().size();
        let colors = self.colors();
        let strip = Rect::from_center_size(
            center,
            (split.divider.size() + split.axis.vector(gutter, 0.)).min(size),
        );
        self.painter.rect_filled(strip, 0., colors.background);
        let ink = colors.foreground.alpha_multiply(colors.dim_opacity);
        self.painter.rect_filled(
            Rect::from_center_size(center, split.axis.vector(grip.x, grip.y).min(size)),
            grip.x / 2.,
            ink.lerp(colors.primary, progress),
        );
        hit
    }

    /// Fixed navigation sidebars have the same leading-pane edge as a draggable split.
    pub fn sidebar_divider(&self, sidebar: Rect) {
        if self.theme.header_style().glass_actions && sidebar.width() > 0. {
            let edge = Rect::from_min_max(vec2(sidebar.right(), sidebar.top()), sidebar.max);
            self.split_line(edge, Axis::Horizontal, false);
        }
    }

    fn split_line(&self, mut edge: Rect, axis: Axis, active: bool) {
        let i = axis.index();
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
        self.painter.divider(&self.theme, bounds, active);
    }

    pub(crate) fn paint_separator(&self, bounds: Rect, color: Color) {
        self.painter.paint_separator(&self.theme, bounds, color);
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

    pub(crate) fn toolbar_surface(&mut self, bounds: Rect) -> ButtonEffects {
        // Only the silhouette and contents grow on press. The filter stays
        // in screen points with the resting radius and contact location.
        let radius = bounds.size().min_element() * 0.5;
        let mut effects = self.glass_light(bounds, bounds, None);
        let surface = self.paint_action(
            effects.bounds,
            radius * effects.scale,
            1.,
            ButtonPlacement::Interactive {
                radius,
                pressed: false,
            },
        );
        if !matches!(surface, ButtonSurface::Glass(_)) {
            effects.glow = 0.;
        }
        effects
    }

    fn paint_action(
        &self,
        bounds: Rect,
        radius: f32,
        opacity: f32,
        placement: ButtonPlacement,
    ) -> ButtonSurface {
        let surface = self.theme.action_surface();
        paint_button_surface(
            self.painter.canvas(),
            ika_rect(bounds),
            self.painter.corners(bounds, radius),
            surface,
            opacity,
            self.colors().dark,
            placement,
        );
        surface
    }
}

enum ButtonPlacement {
    Standalone,
    Pill,
    Search { sidebar: bool },
    Interactive { radius: f32, pressed: bool },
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

fn paint_interactive(
    canvas: &ika::gpu::canvas::Canvas,
    bounds: ika::draw::Rect,
    material: ika::gpu::scene::Material<'static>,
) {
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
        ButtonPlacement::Interactive { radius, pressed } => {
            let lens = ika::gpu::scene::materials::Glass {
                corners: ika::draw::Corners::Round(radius),
                ..glass
            };
            Some(lens.interactive(dark, style.frost, pressed))
        }
        ButtonPlacement::Search { sidebar } => Some(glass.search(dark, style.frost, sidebar)),
        _ => None,
    };
    let floating = interactive.is_some();
    if let Some(material) = interactive {
        paint_interactive(canvas, bounds, material);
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
        ika::icons::draw_at_scale(
            painter.canvas(),
            name,
            ika_rect(bounds),
            color,
            None,
            painter.device_scale,
        )
        .unwrap_or_else(|error| panic!("Render icon {name}: {error}"));
    }
}
