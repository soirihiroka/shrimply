//! Transient, non-modal messages scoped to a window.
use crate::{
    Button, ButtonStyle, Frame, Icon, Theme,
    button::Radius,
    canvas::{Affine2, Color, FontId, Rect, TextFlow, Vec2, cached_layout_font, sp, vec2},
    math::{square_at, toast_motion},
};
use ika_fonts::typography::FontWeight;
use nori::animation::Instant;
use nori_theme::Style;
use std::{collections::VecDeque, hash::Hash, time::Duration};

#[derive(Default)]
pub struct ToastOverlay {
    messages: VecDeque<Box<str>>,
    opened: Option<Instant>,
    expires: Option<Instant>,
}

impl ToastOverlay {
    pub fn push(&mut self, message: impl Into<Box<str>>) {
        let mut message = message.into();
        if message.contains(['\n', '\r']) {
            message = message.replace(['\n', '\r'], " ").into_boxed_str();
        }
        if !message.trim().is_empty() && !self.messages.contains(&message) {
            self.messages.push_back(message);
        }
    }

    pub fn current(&self) -> Option<&str> {
        self.messages.front().map(AsRef::as_ref)
    }

    pub fn dismiss(&mut self) {
        if self.opened.is_some() {
            self.expires = Some(Instant::now());
        }
    }

    /// Draw after the window content. Only the desktop toast has a close button.
    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        frame: &mut Frame<'_, A, T>,
        viewport: Rect,
        status: A,
        dismiss: (A, &str),
        app_icon: impl FnOnce(&Frame<'_, A, T>, Rect),
    ) {
        let Some(message) = self.messages.front() else {
            return;
        };
        let style = frame.theme.toast_style();
        let now = Instant::now();
        let opened = *self.opened.get_or_insert(now);
        let exiting = self.expires.and_then(|at| now.checked_duration_since(at));
        let motion = toast_motion(style, now - opened, exiting);
        if exiting.is_some() && !motion.animating {
            self.messages.pop_front();
            self.opened = None;
            self.expires = None;
            frame.controls.animating |= !self.messages.is_empty();
            return;
        }
        frame.controls.animating |= motion.animating;
        const ICON: f32 = 24.;
        let android = style == Style::MaterialExpressive;
        let glass = style == Style::LiquidGlass;
        let close_size = if glass {
            frame.theme.header_style().button_size.x
        } else {
            34.
        };
        let colors = frame.colors();
        let (font, margin, bottom, leading, trailing, background, foreground) = match style {
            Style::MaterialExpressive => (
                FontId::proportional(sp(14.)),
                16.,
                48.,
                16. + ICON + 10.,
                16.,
                colors.surface,
                colors.on_surface,
            ),
            Style::LiquidGlass => (
                FontId::body().semibold(),
                12.,
                20.,
                16.,
                8. + close_size + 6.,
                Color::TRANSPARENT,
                colors.foreground,
            ),
            Style::Adwaita => (
                FontId::body().weight(FontWeight::Bold),
                12.,
                24.,
                18.,
                12. + close_size + 6.,
                Color::from(Color::from_rgb_u32(0x505053)),
                Color::WHITE,
            ),
        };
        let max_width =
            (viewport.width() - margin * 2.).min(if android { 300. } else { viewport.width() });
        let width = (font.width(message).ceil() + leading + trailing).min(max_width);
        let text_width = width - leading - trailing;
        if text_width <= 0. {
            return;
        }
        let split = if android {
            cached_layout_font(message, font, Some(text_width), TextFlow::Wrap)
                .paragraph
                .lines()
                .next()
                .map_or(message.len(), |line| line.text_range().end)
        } else {
            message.len()
        };
        let (first, second) = message.split_at(split);
        let line = if android { sp(20.) } else { font.line_height() };
        let text_height = if second.is_empty() { line } else { 2. * line };
        let height = if android {
            (text_height + 24.).max(ICON + 20.)
        } else {
            text_height.max(close_size) + 12.
        };
        let radius = if android { 28. } else { height / 2. };
        let bottom = f32::min(bottom, (viewport.height() - height).max(0.));
        let center = vec2(
            viewport.center().x,
            viewport.bottom() - bottom - height / 2. + motion.slide * (height + bottom + margin),
        );
        let bounds = Rect::from_center_size(center, vec2(width, height));
        if exiting.is_none() {
            let held = !android
                && (frame.control_state(status, bounds, false, false).hovered
                    || frame.controls.focused() == Some(dismiss.0)
                    || frame.controls.captured() == Some(dismiss.0));
            if held {
                self.expires = None;
            } else {
                let timeout = if android {
                    Duration::from_millis(3500)
                } else {
                    Duration::from_secs(5)
                };
                frame
                    .controls
                    .redraw_at(*self.expires.get_or_insert(now + timeout));
            }
        }
        let transform = Affine2::from_scale_angle_translation(
            Vec2::splat(motion.scale),
            0.,
            center * (1. - motion.scale),
        );
        frame.with_modal_transform(transform, |frame| {
            // The lens must sample the window before the foreground gets its own fade layer.
            if glass {
                frame.action_pill_surface(bounds, radius, motion.opacity);
            }
            frame.with_opacity_layer(None, motion.opacity, |frame| {
                if !glass {
                    frame.painter.offset_shadows(
                        bounds,
                        radius,
                        Color::<f32>::BLACK,
                        if android {
                            &[(2., 0., 4., 0.18)]
                        } else {
                            &[(1., 1., 3., 0.07), (2., 2., 6., 0.03)]
                        },
                    );
                    frame.painter.rect_filled(bounds, radius, background);
                }
                frame.register_status(status, message, bounds, false);
                frame.with_opacity_layer(None, motion.content, |frame| {
                    let painter = frame.painter.on_text_background(background);
                    let mut y = center.y - text_height / 2.;
                    for text in [first, second] {
                        if !text.is_empty() {
                            let label =
                                Rect::from_xywh(bounds.left() + leading, y, text_width, line);
                            painter.text_ellipsized(label, text.trim(), font, foreground);
                            y += line;
                        }
                    }
                    if android {
                        let x = bounds.left() + 16. + ICON / 2.;
                        app_icon(frame, square_at(vec2(x, center.y), ICON));
                    } else {
                        let x = bounds.right() - 6. - close_size / 2.;
                        frame.draw(
                            Button::new(dismiss.1, dismiss.0)
                                .tooltip(dismiss.1)
                                .style(ButtonStyle::TEXT)
                                .radius(Radius::Full)
                                .disabled(exiting.is_some())
                                .child(Icon::new("window-close-symbolic").color(foreground)),
                            square_at(vec2(x, center.y), close_size),
                        );
                    }
                });
            });
        });
    }
}
