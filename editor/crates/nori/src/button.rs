use super::{Color, Rect, Vec2, surface::ika_rect};
use crate::animation::{Instant, Transition};
use nori_theme::{ButtonState, Radius};
mod ripple;
use ripple::Press;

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
pub struct Draw<'a> {
    pub bounds: Rect,
    pub radius: f32,
    pub animating: bool,
    background: Color,
    ripples: Option<(&'a [Press], Instant, Color)>,
    pub scale: f32,
}

#[derive(Clone, Default)]
pub struct Button {
    hovered: bool,
    pressed: bool,
    background: Option<Transition>,
    scale: Option<Transition>,
    corner: Option<Transition>,
    ripples: Vec<Press>,
    ripple_enabled: bool,
}

impl Button {
    pub fn begin_ripple(&mut self, offset: Vec2) {
        if self.ripple_enabled {
            self.end_ripple();
            if self.ripples.len() <= ripple::MAX_RIPPLES {
                self.ripples.push(Press::new(offset));
            }
        }
    }

    pub fn end_ripple(&mut self) {
        if let Some(ripple) = self.ripples.last_mut() {
            ripple.end(Instant::now());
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
                self.begin_ripple(Vec2::ZERO);
                response.handled = true;
            }
            Event::Released => {
                response.handled = self.pressed;
                response.clicked = self.pressed && self.hovered;
                self.pressed = false;
                self.end_ripple();
            }
            Event::Cancelled => {
                self.hovered = false;
                self.pressed = false;
                self.end_ripple();
            }
            Event::Pressed => {}
        }

        response.animating = old_hovered != self.hovered || old_pressed != self.pressed;
        response
    }

    /// Timeline and other custom controls can supply pointer events directly.
    pub fn state(&self) -> ButtonState {
        ButtonState {
            hovered: self.hovered,
            pressed: self.pressed,
            ..Default::default()
        }
    }

    pub fn draw(
        &mut self,
        bounds: Rect,
        visual: &nori_theme::ButtonVisual,
        state: ButtonState,
    ) -> Draw<'_> {
        let nori_theme::ButtonVisual {
            appearance,
            foreground,
            radius,
            raised,
            ..
        } = *visual;
        let ButtonState {
            hovered,
            pressed,
            selected,
            ..
        } = state;
        let mut now = None;
        let mut clock = || *now.get_or_insert_with(Instant::now);
        self.ripple_enabled = appearance.ripple;
        let target = if appearance.pressed_overlay.is_some() {
            f64::from(pressed)
        } else if appearance.ripple {
            if hovered && !pressed { 0.08 } else { 0.0 }
        } else {
            f64::from(background_alpha(raised, selected, hovered, pressed))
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
        let scale_value = scale.value() as f32;
        let size = bounds.size() * scale_value;
        let center = bounds.center();
        let bounds = Rect::from_min_max(center - size * 0.5, center + size * 0.5);
        let radius_limit = bounds.width().min(bounds.height()) * 0.5;
        let normal_radius = match radius {
            Radius::Fixed(radius) => radius.max(0.),
            Radius::Full => radius_limit,
            Radius::Style => appearance.radius,
        };
        let shape_motion = radius == Radius::Style
            && (appearance.pressed_radius.is_some() || appearance.selected_radius.is_some());
        let (radius, rounding) = if shape_motion {
            let target_radius = if pressed {
                appearance.pressed_radius
            } else if selected {
                appearance.selected_radius
            } else {
                None
            };
            let normal = normal_radius.min(radius_limit);
            let target = f64::from(target_radius.unwrap_or(normal).min(radius_limit));
            let corner = self.corner.get_or_insert_with(|| Transition::new(target));
            let rounding = !corner.is_settled(target)
                && corner.advance(clock(), target, appearance.spatial_timing);
            ((corner.value() as f32).clamp(0.0, radius_limit), rounding)
        } else {
            self.corner = None;
            (normal_radius, false)
        };
        if !appearance.ripple {
            self.ripples.clear();
        } else if !self.ripples.is_empty() {
            let now = clock();
            if !pressed && let Some(ripple) = self.ripples.last_mut() {
                ripple.end(now);
            }
            self.ripples.retain(|press| !press.expired(now));
        }
        let ripples =
            (!self.ripples.is_empty()).then(|| (self.ripples.as_slice(), clock(), foreground));
        Draw {
            bounds,
            radius,
            background: appearance
                .pressed_overlay
                .unwrap_or(foreground)
                .alpha_multiply(background.value() as f32),
            animating: animating
                || scaling
                || rounding
                || self.ripples.iter().any(|press| press.animating(clock())),
            ripples,
            scale: scale_value,
        }
    }
}

impl Draw<'_> {
    /// A plain state layer can follow the control's own silhouette.
    pub fn plain_overlay(&self) -> Option<Color> {
        self.ripples.is_none().then_some(self.background)
    }

    pub fn paint_state(
        &self,
        canvas: &ika::gpu::canvas::Canvas,
        corners: ika::draw::Corners,
        opacity: f32,
    ) {
        let bounds = ika_rect(self.bounds);
        canvas.rect(bounds, corners, self.background.alpha_multiply(opacity));
        if let Some((presses, now, tint)) = self.ripples {
            for press in presses {
                let ripple = press.sample(now, self.bounds, tint.alpha_multiply(opacity));
                canvas.material(bounds, corners, ripple.material());
            }
        }
    }
}

fn background_alpha(raised: bool, checked: bool, hovered: bool, pressed: bool) -> f32 {
    const TABLE: [[[f32; 3]; 2]; 2] = [
        [[0.10, 0.15, 0.30], [0.30, 0.35, 0.40]],
        [[0.0, 0.07, 0.16], [0.10, 0.13, 0.19]],
    ];
    let state = if pressed { 2 } else { usize::from(hovered) };
    TABLE[usize::from(!raised)][usize::from(checked)][state]
}
