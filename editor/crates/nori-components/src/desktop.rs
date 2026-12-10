//! Immediate-mode Nori desktop controls. The host supplies logical input and a canvas.

use crate::{
    ControlEvent, Dispatch, Pointer,
    button::Button,
    canvas::{FontId, Rect, Stroke, StrokeKind, TimelinePainter as Painter, Vec2, ika_rect, vec2},
    frame::FrameScratch,
};
use nori::{
    animation::{Instant, Transition},
    button::{Button as Animation, Config, Draw, Style},
};
use nori_input::{Dispatcher, Target};
use nori_theme::{ButtonAppearance, ButtonInput, ButtonPainter, ButtonState, Radius, Timing};
pub use nori_theme::{Palette, Theme};
use panko::{Affine2, Color};
use std::{collections::HashMap, hash::Hash, rc::Rc};

pub struct Controls<A> {
    buttons: HashMap<(usize, A), Animation>,
    switches: HashMap<(usize, A), (String, Transition)>,
    handlers: HashMap<A, Rc<dyn Fn()>>,
    dropdown_anchors: HashMap<A, (Rect, Rect)>,
    hit_targets: Vec<Target<A>>,
    previous: Vec<Target<A>>,
    input: Dispatcher<A>,
    clip: Option<Rect>,
    modal_transform: Affine2,
    depth: usize,
    previous_depth: usize,
    passive: bool,
    pub animating: bool,
}

impl<A> Default for Controls<A> {
    fn default() -> Self {
        Self {
            buttons: HashMap::new(),
            switches: HashMap::new(),
            handlers: HashMap::new(),
            dropdown_anchors: HashMap::new(),
            hit_targets: Vec::new(),
            previous: Vec::new(),
            input: Dispatcher::default(),
            clip: None,
            modal_transform: Affine2::IDENTITY,
            depth: 0,
            previous_depth: 0,
            passive: false,
            animating: false,
        }
    }
}

impl<A: Copy + Eq + Hash> Controls<A> {
    pub fn begin(&mut self) {
        std::mem::swap(&mut self.hit_targets, &mut self.previous);
        self.hit_targets.clear();
        self.handlers.clear();
        self.dropdown_anchors.clear();
        self.animating = false;
        self.previous_depth = self.depth;
        self.depth = 0;
    }

    pub fn modal(&mut self) {
        if self.passive {
            return;
        }
        self.depth += 1;
        self.hit_targets.clear();
        self.handlers.clear();
        self.dropdown_anchors.clear();
    }

    pub fn targets(&self) -> &[Target<A>] {
        &self.hit_targets
    }

    pub fn dropdown_anchor(&self, action: A) -> Option<(Rect, Rect)> {
        self.dropdown_anchors.get(&action).copied()
    }

    pub fn focused(&self) -> Option<A> {
        self.input.focused()
    }

    pub fn focus(&mut self, action: Option<A>) {
        self.input.focus(action);
    }

    pub fn captured(&self) -> Option<A> {
        self.input.captured()
    }

    pub fn finish(&mut self) {
        let previous_capture = self.captured();
        if self.previous_depth != self.depth {
            self.input.focus(None);
            self.input.dispatch(ControlEvent::Cancel, &self.hit_targets);
        }
        self.input.reconcile(&self.hit_targets);
        if previous_capture != self.captured()
            && let Some(button) = previous_capture
                .and_then(|action| self.buttons.get_mut(&(self.previous_depth, action)))
        {
            button.end_ripple();
        }
        self.buttons.retain(|(depth, _), _| *depth <= self.depth);
        self.switches.retain(|(depth, _), _| *depth <= self.depth);
        for previous in self.previous.drain(..) {
            if self.previous_depth == self.depth
                && !self
                    .hit_targets
                    .iter()
                    .any(|target| target.action == previous.action)
            {
                self.buttons.remove(&(self.depth, previous.action));
                self.switches.remove(&(self.depth, previous.action));
            }
        }
    }

    pub fn hit(&self, position: Vec2) -> Option<A> {
        Dispatcher::hit(&self.hit_targets, position)
    }

    pub fn dispatch(&mut self, event: ControlEvent<A>) -> Dispatch<A> {
        let previous_capture = self.captured();
        let result = self.input.dispatch(event, &self.hit_targets);
        if matches!(
            event,
            ControlEvent::Press(_) | ControlEvent::Release(_) | ControlEvent::Cancel
        ) && let Some(previous) =
            previous_capture.and_then(|action| self.buttons.get_mut(&(self.depth, action)))
        {
            previous.end_ripple();
        }
        if let ControlEvent::Press(position) = event
            && let Some(button) = self
                .captured()
                .and_then(|action| self.buttons.get_mut(&(self.depth, action)))
        {
            button.begin_ripple(position);
        }
        if let Dispatch::Activate(action) = result {
            if matches!(event, ControlEvent::Activate(_))
                && let Some(target) = self
                    .hit_targets
                    .iter()
                    .find(|target| target.action == action)
                && let Some(button) = self.buttons.get_mut(&(self.depth, action))
            {
                button.begin_ripple(target.bounds.center());
                button.end_ripple();
            }
            if let Some(handler) = self.handlers.get(&action) {
                handler();
                return Dispatch::Handled;
            }
        }
        result
    }
}

pub trait Component<A, T> {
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

impl<A: Copy + Eq + Hash, T: Theme> Frame<'_, A, T> {
    /// Run composition and layout with the active theme's typography.
    pub fn compose<R>(&mut self, compose: impl FnOnce(&mut Self) -> R) -> R {
        crate::canvas::with_typography(self.theme.typography(), || compose(self))
    }

    pub fn draw(&mut self, component: impl Component<A, T>, bounds: Rect) {
        self.compose(|frame| component.draw(frame, bounds));
    }

    pub fn without_input(&mut self, draw: impl FnOnce(&mut Self)) {
        let passive = self.controls.passive;
        self.controls.passive = true;
        draw(self);
        self.controls.passive = passive;
    }

    /// Clip both drawing and pointer targets to a scroll viewport.
    pub fn with_clip(&mut self, bounds: Rect, draw: impl FnOnce(&mut Self)) {
        let canvas = self.painter.canvas();
        let previous = self.controls.clip;
        self.controls.clip = Some(self.hit_bounds(bounds));
        canvas.save();
        canvas.clip_rect(ika_rect(bounds), ika::draw::Corners::Round(0.0));
        draw(self);
        canvas.restore();
        self.controls.clip = previous;
    }

    fn hit_bounds(&self, bounds: Rect) -> Rect {
        self.controls.clip.map_or(bounds, |clip| {
            Rect::from_min_max(bounds.min.max(clip.min), bounds.max.min(clip.max))
        })
    }

    pub fn surface_bounds(&self, bounds: Rect) -> Rect {
        let transform = self.controls.modal_transform;
        Rect::from_min_max(
            transform.transform_point2(bounds.min),
            transform.transform_point2(bounds.max),
        )
    }

    pub fn surface_transform(&self) -> Affine2 {
        self.controls.modal_transform
    }

    pub fn set_dropdown_anchor(&mut self, action: A, trigger: Rect, arrow: Rect) {
        if !self.controls.passive {
            let anchor = (self.surface_bounds(trigger), self.surface_bounds(arrow));
            self.controls.dropdown_anchors.insert(action, anchor);
        }
    }

    pub(crate) fn with_modal_transform(
        &mut self,
        transform: Affine2,
        draw: impl FnOnce(&mut Self),
    ) {
        let previous_transform = self.controls.modal_transform;
        let previous_pointer = self.pointer.position;
        self.controls.modal_transform *= transform;
        self.pointer.position =
            previous_pointer.map(|point| transform.inverse().transform_point2(point));
        let canvas = self.painter.canvas();
        canvas.save();
        canvas.transform(transform);
        draw(self);
        canvas.restore();
        self.pointer.position = previous_pointer;
        self.controls.modal_transform = previous_transform;
    }

    pub(crate) fn control_state(
        &self,
        action: A,
        bounds: Rect,
        selected: bool,
        disabled: bool,
    ) -> ButtonState {
        if self.controls.passive {
            return ButtonState {
                selected,
                disabled,
                ..ButtonState::default()
            };
        }
        ButtonState {
            hovered: !disabled
                && self
                    .pointer
                    .position
                    .is_some_and(|p| self.hit_bounds(bounds).contains(p)),
            pressed: !disabled
                && self.controls.depth == self.controls.previous_depth
                && self.pointer.pressed
                && self.controls.captured() == Some(action),
            focused: !disabled
                && self.controls.depth == self.controls.previous_depth
                && self.controls.focused() == Some(action),
            selected,
            disabled,
        }
    }

    pub(crate) fn register_control(
        &mut self,
        action: A,
        label: &str,
        bounds: Rect,
        state: ButtonState,
    ) {
        let bounds = self.hit_bounds(bounds);
        if !self.controls.passive && bounds.width() > 0.0 && bounds.height() > 0.0 {
            self.controls.hit_targets.push(Target {
                bounds: self.surface_bounds(bounds),
                action,
                label: label.into(),
                selected: state.selected,
                disabled: state.disabled,
            });
        }
    }

    pub(crate) fn switch_position(
        &mut self,
        action: A,
        label: &str,
        checked: bool,
        motion: Timing,
    ) -> f32 {
        let target = f64::from(u8::from(checked));
        let (name, position) = self
            .controls
            .switches
            .entry((self.controls.depth, action))
            .or_insert_with(|| (label.into(), Transition::new(target)));
        if name != label {
            *name = label.into();
            *position = Transition::new(target);
        }
        self.controls.animating |= position.advance(Instant::now(), target, motion);
        position.value() as f32
    }

    pub(crate) fn paint_button(
        &mut self,
        button: Button<'_, A>,
        bounds: Rect,
        draw_content: impl FnOnce(&Painter<'_>, Rect, Color),
    ) {
        let action = button.action;
        let state = self.control_state(action, bounds, button.selected, button.disabled);
        let style = if state.hovered || state.pressed {
            button.hover_style.unwrap_or(button.style)
        } else {
            button.style
        };
        let mut chrome = IkaButtonPainter {
            canvas: self.painter.canvas(),
            animation: self
                .controls
                .buttons
                .entry((self.controls.depth, action))
                .or_default(),
            bounds,
            state,
            visual: None,
        };
        self.theme.draw_button(
            &mut chrome,
            ButtonInput {
                style,
                state,
                radius: button.radius,
            },
        );
        let (draw, foreground) = chrome.visual.expect("button theme must set its geometry");
        draw_content(
            &self.painter.with_clip_rect(bounds),
            draw.content_bounds,
            foreground,
        );
        self.controls.animating |= draw.animating;
        if !self.controls.passive
            && let Some(handler) = button.on_click
        {
            self.controls.handlers.insert(action, handler);
        }
        self.register_control(action, button.label, bounds, state);
    }

    pub fn label(&self, bounds: Rect, label: &str, font_size: f32) {
        self.painter.system_text_ellipsized(
            bounds,
            label,
            FontId::proportional(font_size),
            self.theme.palette().foreground,
        );
    }

    pub fn panel(&self, bounds: Rect) {
        let colors = self.theme.palette();
        self.painter
            .rect_filled(bounds, colors.corner_radius, colors.panel);
        if colors.bordered_surfaces {
            self.painter.rect_stroke(
                bounds,
                colors.corner_radius,
                Stroke::new(1.0, colors.border),
                StrokeKind::Inside,
            );
        }
    }

    pub fn overlay_surface(&self, bounds: Rect, radius: f32, fill: Color) {
        if let Some(style) = self.theme.glass_style() {
            let canvas = self.painter.canvas();
            let scale = canvas.pixel_scale().x;
            let corners = ika::draw::Corners::Continuous(radius);
            let glass = ika::gpu::scene::materials::Glass {
                tint: style.tint,
                blur: style.blur * scale,
                refraction: style.refraction * scale,
                corners,
            };
            canvas.material(ika_rect(bounds), corners, glass.material());
        } else {
            self.painter.rect_filled(bounds, radius, fill);
        }
    }

    pub fn divider(&self, bounds: Rect, active: bool) {
        let hovered = self
            .pointer
            .position
            .is_some_and(|point| bounds.contains(point));
        let colors = self.theme.palette();
        let color = if active || hovered {
            colors.primary
        } else {
            colors.border
        };
        let size = bounds.size();
        let grip = if size.x < size.y {
            vec2(2.0, 36.0)
        } else {
            vec2(36.0, 2.0)
        };
        let center = bounds.center();
        self.painter.rect_filled(
            Rect::from_min_max(center - grip * 0.5, center + grip * 0.5),
            1.0,
            color,
        );
    }
}

pub fn icon(painter: &Painter<'_>, name: &str, bounds: Rect, color: Color) {
    if bounds.width() > 0.0 && bounds.height() > 0.0 {
        ika::icons::draw(painter.canvas(), name, ika_rect(bounds), color)
            .unwrap_or_else(|error| panic!("Render icon {name}: {error}"));
    }
}

struct IkaButtonPainter<'a> {
    canvas: &'a ika::gpu::canvas::Canvas,
    animation: &'a mut Animation,
    bounds: Rect,
    state: ButtonState,
    visual: Option<(Draw, Color)>,
}

impl IkaButtonPainter<'_> {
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
        self.canvas.rounded_rect(ika::draw::RoundedRect {
            color,
            ..self.draw().background
        });
    }

    fn state_layer(&mut self) {
        self.draw().paint(self.canvas);
    }

    fn outline(&mut self, color: Color, width: f32) {
        self.canvas.rounded_rect(ika::draw::RoundedRect {
            color,
            stroke: Some(width),
            ..self.draw().background
        });
    }
}
