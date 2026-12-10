use crate::{
    Frame, Pointer, Theme,
    canvas::{Color, Rect, Vec2, ika_rect},
};
use ika::draw::Corners;
use panko::Affine2;
use std::time::Duration;

/// An overlay that draws and receives input inside its parent window.
#[must_use]
pub struct Modal {
    size: Vec2,
    margin: f32,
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
            dim: None,
            background: None,
            elapsed: None,
            exit_elapsed: None,
        }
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
        let style = frame.theme.modal_style();
        let parent_size = parent.size();
        let compact = parent_size.x <= style.compact_at.x || parent_size.y <= style.compact_at.y;
        let (surface, scale) = if compact {
            let height = self.size.y.min(parent_size.y);
            (
                Rect::from_min_size(
                    parent.min + Vec2::new(0.0, parent_size.y - height),
                    Vec2::new(parent_size.x, height),
                ),
                1.0,
            )
        } else {
            let padding = (style.outer_padding)(parent_size).max(Vec2::splat(self.margin));
            let available = (parent_size - padding * 2.0).max(Vec2::ZERO);
            (
                Rect::from_center_size(parent.center(), self.size.min(available)),
                style.opening_scale,
            )
        };
        let (progress, animating) = if let Some(elapsed) = self.exit_elapsed {
            let start = self.elapsed.map_or(1.0, |open| {
                style
                    .motion
                    .sample(0.0, 1.0, open.saturating_sub(elapsed))
                    .0
            });
            style.exit.sample(start, 0.0, elapsed)
        } else {
            self.elapsed.map_or((1.0, false), |elapsed| {
                style.motion.sample(0.0, 1.0, elapsed)
            })
        };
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
        let canvas = frame.painter.canvas();
        canvas.save();
        canvas.clip_rect(ika_rect(parent), Corners::Round(0.0));
        if opacity < 1.0 {
            canvas.save_layer(opacity);
        }
        let scale = if let Some(closing) = self.exit_elapsed {
            let opening = self.elapsed.map_or(1.0, |elapsed| {
                style
                    .motion
                    .sample(0.0, 1.0, elapsed.saturating_sub(closing))
                    .0
            }) as f32;
            let initial = scale + (1.0 - scale) * opening;
            if compact {
                1.0
            } else {
                style
                    .exit
                    .sample(
                        f64::from(initial),
                        f64::from(style.exit_scale.unwrap_or(initial)),
                        closing,
                    )
                    .0 as f32
            }
        } else {
            scale + (1.0 - scale) * progress
        };
        let center = parent.center();
        let slide = if compact {
            (1.0 - opacity) * surface.height()
        } else {
            0.0
        };
        let transform = Affine2::from_scale_angle_translation(
            Vec2::splat(scale),
            0.0,
            center * (1.0 - scale) + Vec2::new(0.0, slide),
        );
        frame.with_modal_transform(transform, |frame| {
            let shell = if compact {
                Rect::from_min_max(
                    surface.min,
                    surface.max + Vec2::new(0.0, palette.corner_radius),
                )
            } else {
                surface
            };
            if !compact && style.shadow > 0.0 {
                let shadow = Color::<f32>::from(Color::from_rgb_u32(0x000006));
                for (sigma, opacity) in [(style.shadow, 0.03), (style.shadow * (5.0 / 14.0), 0.10)]
                {
                    canvas.blur(sigma, || {
                        frame.painter.rect_filled(
                            shell.outset(Vec2::splat(2.0)),
                            palette.corner_radius + 2.0,
                            shadow.alpha_multiply(opacity),
                        )
                    });
                }
                frame.painter.rect_filled(
                    shell.outset(Vec2::ONE),
                    palette.corner_radius + 1.0,
                    shadow.alpha_multiply(0.05),
                );
            }
            if let Some(background) = self.background {
                frame
                    .painter
                    .rect_filled(shell, palette.corner_radius, background);
            } else {
                frame.overlay_surface(shell, palette.corner_radius, palette.dialog);
            }
            canvas.clip_rect(ika_rect(shell), Corners::Round(palette.corner_radius));
            draw(frame, surface);
            frame.painter.rect_stroke(
                shell.outset(Vec2::splat(-0.5)),
                palette.corner_radius,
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
