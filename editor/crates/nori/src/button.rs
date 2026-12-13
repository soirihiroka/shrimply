use crate::animation::{Instant, Transition};
pub use nori_theme::{ButtonAppearance as Appearance, DEFAULT_CORNER_RADIUS, Radius};
pub const HORIZONTAL_PADDING: f32 = 10.0;
use std::cell::Cell;

use super::{Color, Rect, Vec2, rounded_rect};
mod ripple;
use ripple::Ripple;
pub use ripple::RippleDraw;

thread_local! {
    static APPEARANCE: Cell<Appearance> = Cell::new(Appearance::default());
}

pub fn set_appearance(appearance: Appearance) {
    APPEARANCE.set(appearance);
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Style {
    #[default]
    Raised,
    Flat,
    Pill,
    FlatPill,
    Circular,
    FlatCircular,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Padding {
    #[default]
    Style,
    ImageButton,
    None,
    Uniform(f32),
    Symmetric {
        horizontal: f32,
        vertical: f32,
    },
}

#[derive(Clone, Copy)]
pub struct Config {
    bounds: Rect,
    color: Color,
    style: Style,
    radius: Radius,
    padding: Padding,
    checked: bool,
    interaction: Option<(bool, bool)>,
    appearance: Option<Appearance>,
}

impl Config {
    pub fn new(bounds: Rect, color: Color) -> Self {
        Self {
            bounds,
            color,
            style: Style::default(),
            radius: Radius::default(),
            padding: Padding::default(),
            checked: false,
            interaction: None,
            appearance: None,
        }
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    pub fn radius(mut self, radius: Radius) -> Self {
        self.radius = radius;
        self
    }

    pub fn padding(mut self, padding: Padding) -> Self {
        self.padding = padding;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn interaction(mut self, hovered: bool, pressed: bool) -> Self {
        self.interaction = Some((hovered, pressed));
        self
    }

    pub fn appearance(mut self, appearance: Appearance) -> Self {
        self.appearance = Some(appearance);
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    PointerEntered,
    PointerLeft,
    Pressed,
    Released,
    Cancelled,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Response {
    pub handled: bool,
    pub clicked: bool,
    pub animating: bool,
}

#[derive(Clone, Copy)]
pub struct Draw {
    pub background: ika::draw::RoundedRect,
    pub animating: bool,
    pub ripple: Option<RippleDraw>,
    pub content_bounds: Rect,
}

#[derive(Clone, Copy, Default)]
pub struct Button {
    hovered: bool,
    pressed: bool,
    background: Option<Transition>,
    scale: Option<Transition>,
    corner: Option<Transition>,
    ripple: Option<Ripple>,
    ripple_enabled: bool,
}

impl Button {
    pub fn begin_ripple(&mut self, origin: Vec2) {
        if self.ripple_enabled {
            self.ripple = Some(Ripple::new(origin));
        }
    }

    pub fn end_ripple(&mut self) {
        if let Some(ripple) = &mut self.ripple {
            ripple.release(Instant::now());
        }
    }

    pub fn event(&mut self, event: Event) -> Response {
        let old_hovered = self.hovered;
        let old_pressed = self.pressed;
        let mut response = Response::default();

        match event {
            Event::PointerEntered => self.hovered = true,
            Event::PointerLeft => self.hovered = false,
            Event::Pressed if self.hovered => {
                self.pressed = true;
                response.handled = true;
            }
            Event::Released => {
                response.handled = self.pressed;
                response.clicked = self.pressed && self.hovered;
                self.pressed = false;
            }
            Event::Cancelled => {
                self.hovered = false;
                self.pressed = false;
            }
            Event::Pressed => {}
        }

        response.animating = old_hovered != self.hovered || old_pressed != self.pressed;
        response
    }

    pub fn draw(&mut self, config: Config) -> Draw {
        let mut now = None;
        let mut clock = || *now.get_or_insert_with(Instant::now);
        let appearance = config.appearance.unwrap_or_else(|| APPEARANCE.get());
        self.ripple_enabled = appearance.ripple;
        let (hovered, pressed) = config.interaction.unwrap_or((self.hovered, self.pressed));
        let target = if appearance.ripple {
            if hovered && !pressed { 0.08 } else { 0.0 }
        } else {
            f64::from(background_alpha(
                config.style,
                config.checked,
                hovered,
                pressed,
            ))
        };
        let background = self
            .background
            .get_or_insert_with(|| Transition::new(target));
        let animating = !background.is_settled(target)
            && background.advance(clock(), target, appearance.timing);
        let scale_target = if pressed {
            f64::from(appearance.pressed_scale)
        } else {
            1.0
        };
        let scale = self.scale.get_or_insert_with(|| Transition::new(1.0));
        let scaling = !scale.is_settled(scale_target)
            && scale.advance(clock(), scale_target, appearance.spatial_timing);
        let size = config.bounds.size() * scale.value() as f32;
        let center = config.bounds.center();
        let bounds = Rect::from_min_max(center - size * 0.5, center + size * 0.5);
        let radius_limit = bounds.width().min(bounds.height()) * 0.5;
        let normal_radius = radius(config.style, config.radius, bounds, appearance.radius);
        let shape_motion = match config.radius {
            Radius::Style => appearance.pressed_radius.or(appearance.selected_radius),
            _ => None,
        };
        let (radius, rounding) = if shape_motion.is_some() {
            let target_radius = if pressed {
                appearance.pressed_radius
            } else if config.checked {
                appearance.selected_radius
            } else {
                None
            };
            let normal = normal_radius.min(radius_limit);
            let target = f64::from(target_radius.unwrap_or(normal).min(radius_limit));
            let corner = self
                .corner
                .get_or_insert_with(|| Transition::new(f64::from(normal)));
            let rounding = !corner.is_settled(target)
                && corner.advance(clock(), target, appearance.spatial_timing);
            ((corner.value() as f32).clamp(0.0, radius_limit), rounding)
        } else {
            self.corner = None;
            (normal_radius, false)
        };
        if appearance.ripple {
            if pressed && self.ripple.is_none_or(|ripple| !ripple.held()) {
                self.ripple = Some(Ripple::new(center));
            }
            if !pressed && let Some(ripple) = &mut self.ripple {
                ripple.release(clock());
            }
        } else {
            self.ripple = None;
        }
        let ripple = self
            .ripple
            .and_then(|ripple| ripple.draw(clock(), bounds, config.color));
        if ripple.is_none() {
            self.ripple = None;
        }
        Draw {
            background: rounded_rect(
                bounds,
                radius,
                config.color.alpha_multiply(background.value() as f32),
                None,
            ),
            animating: animating
                || scaling
                || rounding
                || ripple.is_some_and(|ripple| ripple.animating),
            ripple,
            content_bounds: content_bounds(bounds, config.style, config.padding),
        }
    }
}

#[cfg(feature = "surface")]
impl Draw {
    pub fn paint(&self, canvas: &ika::gpu::canvas::Canvas) {
        self.paint_with(canvas, ika::draw::Corners::Round(self.background.radius));
    }

    pub fn paint_with(&self, canvas: &ika::gpu::canvas::Canvas, corners: ika::draw::Corners) {
        if !self.background.color.is_transparent() {
            canvas.rect(self.background.bounds, corners, self.background.color);
        }
        if let Some(ripple) = self.ripple {
            canvas.save();
            canvas.clip_rect(self.background.bounds, corners);
            canvas.circle(ripple.center, ripple.radius, ripple.color);
            canvas.restore();
        }
    }
}

fn background_alpha(style: Style, checked: bool, hovered: bool, pressed: bool) -> f32 {
    let flat = matches!(style, Style::Flat | Style::FlatPill | Style::FlatCircular);
    match (flat, checked, hovered, pressed) {
        (true, false, _, true) => 0.16,
        (true, false, true, false) => 0.07,
        (true, false, false, false) => 0.0,
        (true, true, _, true) => 0.19,
        (true, true, true, false) => 0.13,
        (true, true, false, false) => 0.10,
        (false, false, _, true) => 0.30,
        (false, false, true, false) => 0.15,
        (false, false, false, false) => 0.10,
        (false, true, _, true) => 0.40,
        (false, true, true, false) => 0.35,
        (false, true, false, false) => 0.30,
    }
}

fn radius(style: Style, radius: Radius, bounds: Rect, default_radius: f32) -> f32 {
    match radius {
        Radius::Fixed(radius) => radius.max(0.0),
        Radius::Full => bounds.width().min(bounds.height()) / 2.0,
        Radius::Style
            if matches!(
                style,
                Style::Pill | Style::FlatPill | Style::Circular | Style::FlatCircular
            ) =>
        {
            bounds.width().min(bounds.height()) / 2.0
        }
        Radius::Style => default_radius,
    }
}

fn content_bounds(bounds: Rect, style: Style, padding: Padding) -> Rect {
    let (horizontal, vertical) = match padding {
        Padding::Style if matches!(style, Style::Pill | Style::FlatPill) => (32.0, 10.0),
        Padding::Style if matches!(style, Style::Circular | Style::FlatCircular) => (0.0, 0.0),
        Padding::Style => (HORIZONTAL_PADDING, 5.0),
        Padding::ImageButton => (5.0, 5.0),
        Padding::None => (0.0, 0.0),
        Padding::Uniform(padding) => (padding, padding),
        Padding::Symmetric {
            horizontal,
            vertical,
        } => (horizontal, vertical),
    };
    let horizontal = horizontal.max(0.0).min(bounds.width() / 2.0);
    let vertical = vertical.max(0.0).min(bounds.height() / 2.0);
    Rect::from_xywh(
        bounds.left() + horizontal,
        bounds.top() + vertical,
        (bounds.width() - horizontal * 2.0).max(0.0),
        (bounds.height() - vertical * 2.0).max(0.0),
    )
}
