use crate::{
    Frame, Pointer, Theme,
    canvas::{Color, Rect, Vec2, ika_rect},
};
use ika::draw::Corners;
use nori_theme::ModalTransition;
use panko::Affine2;
use std::time::Duration;

/// A vertical drag can belong to either a sheet or its scroller. Decide
/// once, before scrolling, so reaching the top mid-gesture never dismisses it.
#[derive(Default)]
pub struct SheetSwipe {
    tracking: bool,
    claimed: bool,
    pull: nori::animation::Transition,
}

impl SheetSwipe {
    pub fn begin(&mut self, at_top: bool) {
        self.tracking = at_top;
        self.claimed = false;
    }

    pub fn drag(&mut self, travel: Vec2, height: f32) -> bool {
        if !self.tracking || height <= 0. {
            return false;
        }
        if !self.claimed {
            if travel.y <= travel.x.abs() {
                self.tracking = false;
                return false;
            }
            // AdwSwipeTracker's drag threshold, after scroll arbitration.
            if travel.length_squared() < 16. * 16. {
                return true;
            }
            self.claimed = true;
        }
        self.pull = nori::animation::Transition::new(f64::from((travel.y / height).clamp(0., 1.)));
        true
    }

    /// A cancelled pull springs back. On dismissal the modal owns the exit
    /// transition, starting at the fraction the user already dragged.
    pub fn progress(
        &mut self,
        animating: &mut bool,
        timing: nori_theme::Timing,
        closing: bool,
    ) -> f64 {
        if !self.claimed && !closing {
            *animating |= self
                .pull
                .advance(nori::animation::Instant::now(), 0., timing);
        }
        self.pull.value()
    }

    /// None leaves a tap or scroll to its original owner.
    pub fn end(&mut self, cancelled: bool, velocity: f32) -> Option<bool> {
        self.tracking = false;
        std::mem::take(&mut self.claimed)
            .then(|| !cancelled && crate::math::dismiss_sheet(self.pull.value(), velocity))
    }
}

/// An overlay that draws and receives input inside its parent window.
#[must_use]
pub struct Modal {
    size: Vec2,
    margin: f32,
    sheet_pull: Option<f64>,
    alert_radius: Option<f32>,
    dim: Option<f32>,
    background: Option<Color>,
    elapsed: Option<Duration>,
    exit_elapsed: Option<Duration>,
}

impl Modal {
    pub fn new(size: Vec2) -> Self {
        Self {
            size,
            margin: 0.0,
            sheet_pull: None,
            alert_radius: None,
            dim: None,
            background: None,
            elapsed: None,
            exit_elapsed: None,
        }
    }

    /// Alerts stay floating even when a navigation sheet would fill the window.
    pub fn alert(mut self, style: nori_theme::AlertStyle) -> Self {
        self.alert_radius = Some(style.radius);
        self.background = Some(style.surface);
        self
    }

    /// Use the theme's bottom sheet even on a wide display.
    pub fn bottom_sheet(mut self, pull: f64) -> Self {
        self.sheet_pull = Some(pull.clamp(0., 1.));
        self
    }

    pub fn margin(mut self, margin: f32) -> Self {
        self.margin = margin.max(0.0);
        self
    }

    pub fn dim(mut self, opacity: f32) -> Self {
        self.dim = Some(opacity.clamp(0.0, 1.0));
        self
    }

    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    pub fn opening_elapsed(mut self, elapsed: Duration) -> Self {
        self.elapsed = Some(elapsed);
        self
    }

    pub fn exit_elapsed(mut self, elapsed: Option<Duration>) -> Self {
        self.exit_elapsed = elapsed;
        self
    }

    /// Draw after the parent controls. Only the modal's targets receive input for this frame.
    pub fn show<A: Copy + Eq + std::hash::Hash, T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        parent: Rect,
        pointer: Pointer,
        draw: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) {
        let style = if self.alert_radius.is_some() {
            frame.theme.alert_motion()
        } else {
            frame.theme.modal_style()
        };
        let parent_size = parent.size();
        let sheet = if self.alert_radius.is_some() {
            None
        } else {
            (style.bottom_sheet)(parent_size, self.size, self.sheet_pull.is_some())
        };
        let compact = sheet.is_some();
        let surface = if let Some(size) = sheet {
            Rect::from_min_size(
                Vec2::new(parent.center().x - size.x * 0.5, parent.bottom() - size.y),
                size,
            )
        } else {
            let padding = if self.alert_radius.is_some() {
                Vec2::splat(self.margin)
            } else {
                (style.outer_padding)(parent_size).max(Vec2::splat(self.margin))
            };
            let available = (parent_size - padding * 2.0).max(Vec2::ZERO);
            Rect::from_center_size(parent.center(), self.size.min(available))
        };
        // Freeze the entrance at dismissal so an interrupted transition never jumps.
        let (opened, opening) = self.elapsed.map_or((1., false), |elapsed| {
            style.motion.sample(
                0.,
                1.,
                elapsed.saturating_sub(self.exit_elapsed.unwrap_or_default()),
            )
        });
        let opened = opened * (1. - self.sheet_pull.unwrap_or_default());
        let (progress, animating) = self.exit_elapsed.map_or((opened, opening), |elapsed| {
            style.exit.sample(opened, 0., elapsed)
        });
        let progress = progress as f32;
        let opacity = progress.clamp(0.0, 1.0);
        frame.controls.animating |= animating;
        frame.controls.modal();
        frame.pointer = pointer;
        frame.painter.rect_filled(
            parent,
            0.0,
            Color::<f32>::BLACK.alpha_multiply(self.dim.unwrap_or(style.scrim_opacity) * opacity),
        );
        let palette = frame.theme.palette();
        let radius = self.alert_radius.unwrap_or(palette.dialog_radius);
        let canvas = frame.painter.canvas();
        canvas.save();
        canvas.clip_rect(ika_rect(parent), Corners::Round(0.0));
        if opacity < 1.0 {
            canvas.save_layer(opacity);
        }
        let center = surface.center();
        let (scale, slide) = if compact {
            (1., (1. - opacity) * surface.height())
        } else {
            match style.transition {
                ModalTransition::SlideFromTop => {
                    (1., (parent.top() - surface.bottom()) * (1. - progress))
                }
                ModalTransition::Zoom(from) => (from + (1. - from) * progress, 0.),
                ModalTransition::ZoomIn(from) => (from + (1. - from) * opened as f32, 0.),
            }
        };
        let transform = Affine2::from_scale_angle_translation(
            Vec2::splat(scale),
            0.0,
            center * (1.0 - scale) + Vec2::new(0.0, slide),
        );
        frame.with_modal_transform(transform, |frame| {
            let shell = if compact {
                Rect::from_min_max(surface.min, surface.max + Vec2::new(0.0, radius))
            } else {
                surface
            };
            if !compact && style.shadow > 0.0 {
                let shadow = Color::<f32>::from(Color::from_rgb_u32(0x000006));
                for (sigma, opacity) in [(style.shadow, 0.03), (style.shadow * (5. / 14.), 0.10)] {
                    canvas.outer_shadow(
                        ika_rect(shell),
                        radius,
                        2.,
                        sigma * 2.,
                        shadow.alpha_multiply(opacity * style.shadow_strength),
                    );
                }
                canvas.outer_shadow(
                    ika_rect(shell),
                    radius,
                    1.,
                    0.,
                    shadow.alpha_multiply(0.05 * style.shadow_strength),
                );
            }
            frame.overlay_surface(shell, radius, self.background.unwrap_or(palette.dialog));
            canvas.clip_rect(ika_rect(shell), frame.painter.corners(shell, radius));
            draw(frame, surface);
            frame.painter.rect_stroke(
                shell.outset(Vec2::splat(-0.5)),
                radius,
                crate::canvas::Stroke::new(1.0, Color::<f32>::WHITE.alpha_multiply(0.07)),
                crate::canvas::StrokeKind::Inside,
            );
        });
        if opacity < 1.0 {
            canvas.restore();
        }
        canvas.restore();
    }
}
