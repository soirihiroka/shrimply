use super::{Color, Rect, Vec2, surface::ika_rect};
use crate::animation::{Instant, Transition};
use nori_theme::{ButtonState, Radius};
mod ripple;
use ika::gpu::scene::materials::Ripple;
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
pub struct Draw {
    pub bounds: Rect,
    pub radius: f32,
    pub animating: bool,
    background: Color,
    ripple: Option<Ripple>,
    pub scale: f32,
}

#[derive(Clone, Copy, Default)]
pub struct Button {
    hovered: bool,
    pressed: bool,
    background: Option<Transition>,
    scale: Option<Transition>,
    corner: Option<Transition>,
    ripple: Option<Press>,
    ripple_enabled: bool,
}

impl Button {
    pub fn begin_ripple(&mut self, offset: Vec2) {
        if self.ripple_enabled {
            self.ripple = Some(Press::new(offset));
        }
    }

    pub fn end_ripple(&mut self) {
        if let Some(ripple) = &mut self.ripple {
            ripple.end(Instant::now(), false);
        }
    }

    pub fn cancel_ripple(&mut self) {
        if let Some(ripple) = &mut self.ripple {
            ripple.end(Instant::now(), true);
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
                self.cancel_ripple();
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
    ) -> Draw {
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
        if appearance.ripple {
            if !pressed && let Some(ripple) = &mut self.ripple {
                ripple.end(clock(), false);
            }
        } else {
            self.ripple = None;
        }
        let ripple = self
            .ripple
            .and_then(|ripple| ripple.sample(clock(), bounds, foreground));
        if ripple.is_none() {
            self.ripple = None;
        }
        Draw {
            bounds,
            radius,
            background: appearance
                .pressed_overlay
                .unwrap_or(foreground)
                .alpha_multiply(background.value() as f32),
            animating: animating || scaling || rounding || ripple.is_some_and(|(_, active)| active),
            ripple: ripple.map(|(wave, _)| wave),
            scale: scale_value,
        }
    }
}

impl Draw {
    /// A plain state layer can follow the control's own silhouette.
    pub fn plain_overlay(&self) -> Option<Color> {
        self.ripple.is_none().then_some(self.background)
    }

    pub fn paint_state(
        &self,
        canvas: &ika::gpu::canvas::Canvas,
        corners: ika::draw::Corners,
        opacity: f32,
    ) {
        let bounds = ika_rect(self.bounds);
        canvas.rect(bounds, corners, self.background.alpha_multiply(opacity));
        if let Some(mut ripple) = self.ripple {
            ripple.tint = ripple.tint.alpha_multiply(opacity);
            canvas.material(bounds, corners, ripple.material());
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
