//! Immediate-mode Nori desktop controls. The host supplies logical input and a canvas.

use crate::{
    canvas::{Align2, FontId, Rect, Stroke, StrokeKind, TimelinePainter as Painter, Vec2, vec2},
    theme::Theme,
};
use nori::button::{Button, Config, Style};
use std::{collections::HashMap, hash::Hash};

#[derive(Clone, Copy, Default)]
pub struct Pointer {
    pub position: Option<Vec2>,
    pub pressed: bool,
}

pub struct Target<A> {
    pub bounds: Rect,
    pub action: A,
    pub label: String,
    pub selected: bool,
}

pub struct Controls<A> {
    buttons: HashMap<A, Button>,
    hit_targets: Vec<Target<A>>,
    previous: Vec<Target<A>>,
    pub captured: Option<A>,
    pub focused: Option<A>,
    pub animating: bool,
}

impl<A> Default for Controls<A> {
    fn default() -> Self {
        Self {
            buttons: HashMap::new(),
            hit_targets: Vec::new(),
            previous: Vec::new(),
            captured: None,
            focused: None,
            animating: false,
        }
    }
}

impl<A: Copy + Eq + Hash> Controls<A> {
    pub fn begin(&mut self) {
        std::mem::swap(&mut self.hit_targets, &mut self.previous);
        self.hit_targets.clear();
        self.animating = false;
    }

    pub fn modal(&mut self) {
        self.hit_targets.clear();
    }

    pub fn targets(&self) -> &[Target<A>] {
        &self.hit_targets
    }

    pub fn finish(&mut self) {
        for previous in self.previous.drain(..) {
            if !self
                .hit_targets
                .iter()
                .any(|target| target.action == previous.action)
            {
                self.buttons.remove(&previous.action);
            }
        }
        if self.focused.is_some_and(|action| {
            !self
                .hit_targets
                .iter()
                .any(|target| target.action == action)
        }) {
            self.focused = None;
        }
    }

    pub fn hit(&self, position: Vec2) -> Option<A> {
        self.hit_targets
            .iter()
            .rev()
            .find_map(|target| target.bounds.contains(position).then_some(target.action))
    }

    pub fn focus_next(&mut self, reverse: bool) {
        let actions = self
            .hit_targets
            .iter()
            .map(|target| target.action)
            .collect::<Vec<_>>();
        self.focused = nori::navigation::cycle(&actions, self.focused, reverse);
    }
}

pub struct Frame<'a, A> {
    pub painter: Painter<'a>,
    pub theme: Theme,
    pub pointer: Pointer,
    pub controls: &'a mut Controls<A>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Flat,
    Raised,
    Accent,
    Close,
}

pub struct Control<'a, A> {
    pub bounds: Rect,
    pub label: &'a str,
    pub action: A,
    pub role: Role,
    pub selected: bool,
}

impl<A: Copy + Eq + Hash> Frame<'_, A> {
    pub fn button(&mut self, control: Control<'_, A>) {
        let Control {
            bounds,
            label,
            action,
            role,
            selected,
        } = control;
        let colors = self.theme.colors;
        let hovered = self
            .pointer
            .position
            .is_some_and(|point| bounds.contains(point));
        let pressed = self.pointer.pressed && self.controls.captured == Some(action);
        let (background, foreground) = match role {
            Role::Accent => (colors.accent_bg, colors.accent_fg),
            Role::Close if hovered || pressed => (colors.destructive_bg, colors.destructive_fg),
            _ => (colors.card_bg, colors.window_fg),
        };
        let raised = role == Role::Raised;
        let highlighted = role == Role::Accent || (role == Role::Close && hovered);
        let button = self.controls.buttons.entry(action).or_default();
        let draw = button.draw(
            Config::new(bounds, foreground)
                .style(if raised { Style::Raised } else { Style::Flat })
                .checked(selected)
                .interaction(hovered, pressed),
        );
        if highlighted || (raised && self.theme.button_outline) {
            self.painter.canvas().rounded_rect(ika::draw::RoundedRect {
                color: background,
                ..draw.background
            });
        }
        self.painter.canvas().rounded_rect(draw.background);
        let focused = self.controls.focused == Some(action);
        if focused || (raised && self.theme.button_outline) {
            self.painter.canvas().rounded_rect(ika::draw::RoundedRect {
                color: if focused {
                    colors.accent_bg
                } else {
                    colors.headerbar_border
                },
                stroke: Some(if focused { 2.0 } else { 1.0 }),
                ..draw.background
            });
        }
        self.painter.with_clip_rect(bounds).text(
            draw.content_bounds.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(13.0),
            foreground,
        );
        self.controls.animating |= draw.animating;
        self.controls.hit_targets.push(Target {
            bounds,
            action,
            label: label.into(),
            selected,
        });
    }

    pub fn label(&self, bounds: Rect, label: &str, font_size: f32) {
        self.painter.system_text_ellipsized(
            bounds,
            label,
            FontId::proportional(font_size),
            self.theme.colors.window_fg,
        );
    }

    pub fn panel(&self, bounds: Rect) {
        self.painter
            .rect_filled(bounds, self.theme.radius, self.theme.colors.view_bg);
        if self.theme.button_outline {
            self.painter.rect_stroke(
                bounds,
                self.theme.radius,
                Stroke::new(1.0, self.theme.colors.headerbar_border),
                StrokeKind::Inside,
            );
        }
    }

    pub fn divider(&self, bounds: Rect, active: bool) {
        let hovered = self
            .pointer
            .position
            .is_some_and(|point| bounds.contains(point));
        let color = if active || hovered {
            self.theme.colors.accent_bg
        } else {
            self.theme.colors.headerbar_border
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
