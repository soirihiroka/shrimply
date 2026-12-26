use crate::{
    Frame, Pointer, Theme,
    canvas::{Color, Rect, Vec2, ika_rect, vec2},
    math::{alert_zoom, dismiss_sheet, lerp, open_exit_progress},
};
use nori::animation::{Instant, Transition};
use nori_theme::{AlertStyle, ModalTransition, Timing};
use panko::Affine2;
use std::{hash::Hash, time::Duration};

/// A vertical drag can belong to either a sheet or its scroller. Decide
/// once, before scrolling, so reaching the top mid-gesture never dismisses it.
#[derive(Default)]
pub struct SheetSwipe {
    tracking: bool,
    claimed: bool,
    pull: Transition,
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
        let slop = nori_input::touch_slop();
        if !self.claimed {
            if travel.length() < slop {
                return false;
            }
            if travel.y <= travel.x.abs() {
                self.tracking = false;
                return false;
            }
            if travel.y < slop {
                return true;
            }
            self.claimed = true;
        }
        self.pull = Transition::new(f64::from(((travel.y - slop) / height).clamp(0., 1.)));
        true
    }

    /// A cancelled pull springs back. On dismissal the modal owns the exit
    /// transition, starting at the fraction the user already dragged.
    pub fn progress(&mut self, animating: &mut bool, timing: Timing, closing: bool) -> f64 {
        if !self.claimed && !closing {
            *animating |= self.pull.advance(Instant::now(), 0., timing);
        }
        self.pull.value()
    }

    /// None leaves a tap or scroll to its original owner.
    pub fn end(&mut self, cancelled: bool, velocity: f32) -> Option<bool> {
        self.tracking = false;
        std::mem::take(&mut self.claimed)
            .then(|| !cancelled && dismiss_sheet(self.pull.value(), velocity))
    }
}

/// Predictive back progress forwarded from Android's OnBackAnimationCallback.
#[derive(Clone, Copy, Debug)]
pub struct BackPreview {
    pub progress: f32,
    pub swipe_edge: u8,
    pub delta_y: f32,
}

impl BackPreview {
    /// AOSP MaterialBackAnimationHelper.java: PathInterpolator(0.1, 0.1, 0, 1).
    pub fn interpolated(self) -> f32 {
        nori::animation::cubic_bezier(self.progress.clamp(0.0, 1.0), 0.1, 0.1, 0.0, 1.0)
    }

    /// AOSP MaterialMainContainerBackHelper.java + dimens.xml (MIN_SCALE=0.9, minEdgeGap=8dp, maxTranslationY=24dp).
    pub fn main_container_transform(self, surface: Rect) -> Affine2 {
        const MIN_SCALE: f32 = 0.9;
        const MIN_EDGE_GAP: f32 = 8.0;
        const MAX_TRANSLATION_Y: f32 = 24.0;
        let p = self.interpolated();
        let w = surface.width();
        let h = surface.height();
        if w <= 0.0 || h <= 0.0 {
            return Affine2::IDENTITY;
        }
        let scale = lerp(1.0, MIN_SCALE, p);
        let avail_x = ((w - MIN_SCALE * w) * 0.5 - MIN_EDGE_GAP).max(0.0);
        let dir = if self.swipe_edge == 0 { 1.0 } else { -1.0 };
        let tx = avail_x * p * dir;
        let avail_y = ((h - scale * h) * 0.5 - MIN_EDGE_GAP).clamp(0.0, MAX_TRANSLATION_Y);
        let y_progress = (self.delta_y.abs() / h).min(1.0);
        let ty = avail_y * y_progress * self.delta_y.signum();
        Affine2::from_scale_angle_translation(
            Vec2::splat(scale),
            0.0,
            surface.center() * (1.0 - scale) + vec2(tx, ty),
        )
    }

    /// AOSP MaterialBottomContainerBackHelper.java + dimens.xml (48dp X, 24dp Y, bottom pivot).
    pub fn bottom_sheet_transform(self, surface: Rect) -> Affine2 {
        const MAX_SCALE_X_DISTANCE: f32 = 48.0;
        const MAX_SCALE_Y_DISTANCE: f32 = 24.0;
        let p = self.interpolated();
        let w = surface.width();
        let h = surface.height();
        if w <= 0.0 || h <= 0.0 {
            return Affine2::IDENTITY;
        }
        let scale_x = (1.0 - (MAX_SCALE_X_DISTANCE / w) * p).max(0.5);
        let scale_y = (1.0 - (MAX_SCALE_Y_DISTANCE / h) * p).max(0.5);
        let pivot = vec2(surface.center().x, surface.bottom());
        Affine2::from_scale_angle_translation(
            vec2(scale_x, scale_y),
            0.0,
            vec2(pivot.x * (1.0 - scale_x), pivot.y * (1.0 - scale_y)),
        )
    }
}

/// An overlay that draws and receives input inside its parent window.
#[must_use]
pub struct Modal {
    size: Vec2,
    margin: Vec2,
    sheet_pull: Option<f64>,
    alert: Option<(f32, Option<nori_theme::GlassStyle>)>,
    background: Option<Color>,
    opaque_surface: bool,
    elapsed: Option<Duration>,
    exit_elapsed: Option<Duration>,
    back_preview: Option<BackPreview>,
}

impl Modal {
    pub fn new(size: Vec2) -> Self {
        Self {
            size,
            margin: Vec2::ZERO,
            sheet_pull: None,
            alert: None,
            background: None,
            opaque_surface: false,
            elapsed: None,
            exit_elapsed: None,
            back_preview: None,
        }
    }

    crate::setters!(exit_elapsed: Option<Duration>, back_preview: Option<BackPreview>);
    crate::setters!(some background: Color);

    /// Skip translucent backdrop glass when the modal's content paints an opaque
    /// surface across the whole shell (e.g. single-pane white/dark sheets).
    pub fn opaque(mut self) -> Self {
        self.opaque_surface = true;
        self
    }

    /// Alerts stay floating even when a navigation sheet would fill the window.
    pub fn alert(mut self, style: AlertStyle) -> Self {
        self.alert = Some((style.radius, style.glass));
        self.background = Some(style.surface);
        self
    }

    /// Use the theme's bottom sheet even on a wide display.
    pub fn bottom_sheet(mut self, pull: f64) -> Self {
        self.sheet_pull = Some(pull.clamp(0., 1.));
        self
    }

    pub fn margin(mut self, margin: f32) -> Self {
        self.margin = Vec2::splat(margin.max(0.0));
        self
    }

    pub fn horizontal_margin(mut self, margin: f32) -> Self {
        self.margin.x = margin.max(0.0);
        self
    }

    pub fn opening_elapsed(mut self, elapsed: Duration) -> Self {
        self.elapsed = Some(elapsed);
        self
    }

    /// Draw after the parent controls. Only the modal's targets receive input for this frame.
    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        parent: Rect,
        pointer: Pointer,
        draw: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) -> Rect {
        self.show_inner(frame, parent, pointer, draw).0
    }

    fn show_inner<A: Copy + Eq + Hash, T: Theme>(
        self,
        frame: &mut Frame<'_, A, T>,
        parent: Rect,
        pointer: Pointer,
        draw: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) -> (Rect, bool) {
        let is_alert = self.alert.is_some();
        let style = if is_alert {
            frame.theme.alert_motion()
        } else {
            frame.theme.modal_style()
        };
        let backdrop = frame.controls.safe_area.background(parent);
        let parent_size = parent.size();
        let sheet = (!is_alert)
            .then(|| (style.bottom_sheet)(parent_size, self.size, self.sheet_pull.is_some()))
            .flatten();
        let compact = sheet.is_some();
        // AndroidX BottomSheetDefaults.DragHandle, including its vertical padding.
        let handle =
            compact && self.sheet_pull.is_some() && frame.theme.sheet_style().dialog_chrome;
        let grip = vec2(32., 4.);
        let handle_height = if handle { grip.y + 2. * 12. } else { 0. };
        let slides_from_top = matches!(style.transition, ModalTransition::SlideFromTop);
        let attached = !is_alert && !compact && slides_from_top;
        let surface = if let Some(mut size) = sheet {
            let top = if slides_from_top {
                frame.controls.modal_top_inset
            } else {
                0.
            };
            size.y = (size.y + handle_height).min((parent.height() - top).max(0.));
            Rect::from_min_size(
                vec2(parent.center().x - size.x * 0.5, parent.bottom() - size.y),
                size,
            )
        } else {
            let mut padding = self.margin;
            if !is_alert {
                padding = (style.outer_padding)(parent_size).max(padding);
            }
            let top_pad = padding.y.max(frame.controls.modal_top_inset);
            let available = vec2(
                (parent_size.x - padding.x * 2.).max(0.0),
                (parent_size.y - top_pad - padding.y).max(0.0),
            );
            let size = self.size.min(available);
            let min_y = parent.top() + top_pad;
            let max_y = (parent.bottom() - padding.y - size.y).max(min_y);
            let top = (parent.center().y - size.y * 0.5).clamp(min_y, max_y);
            Rect::from_min_size(vec2(parent.center().x - size.x * 0.5, top), size)
        };
        let elapsed = self
            .elapsed
            .or_else(|| Some(frame.controls.modal_elapsed()));
        let (opened, progress, animating) = open_exit_progress(
            style.motion,
            style.exit,
            elapsed,
            self.exit_elapsed,
            self.sheet_pull.unwrap_or_default(),
        );
        // A finished exit must leave the parent's hit targets and focus intact.
        if self.exit_elapsed.is_some() && !animating {
            return (surface, false);
        }
        let fraction = progress as f32;
        let alert = self.alert.map(|_| crate::composition::AlertPresentation {
            active: self.exit_elapsed.is_none() && frame.theme.window_active(),
            response: frame.controls.alert_response(self.exit_elapsed.is_some()),
        });
        frame.controls.sheet_visible |= attached;
        // Native sheets and alerts fade in over the first half, then
        // fade out continuously on dismissal. The parent dims independently.
        let opacity = if attached || matches!(style.transition, ModalTransition::AlertZoom) {
            // Preserve the current opacity if dismissed before opening completes.
            fraction / (opened as f32).max(0.5)
        } else if self.exit_elapsed.is_some() || compact {
            fraction.clamp(0.0, 1.0)
        } else {
            (fraction * 3.0).clamp(0.0, 1.0)
        };
        let scrim_opacity = fraction.clamp(0.0, 1.0);
        frame.controls.animating |= animating;
        frame.pointer = pointer;
        let back_scrim = self
            .back_preview
            .map_or(1.0, |b| 1.0 - 0.15 * b.interpolated());
        let dim = scrim_opacity * back_scrim;
        if dim > 0. {
            let color = match style.scrim_tints {
                Some(tints) => {
                    ika::gpu::scene::materials::Glass::scrim_color(tints, style.scrim, dim)
                }
                None => style.scrim.alpha_multiply(dim),
            };
            frame.painter.rect_filled(backdrop, 0., color);
        }
        let palette = frame.colors();
        let radius = self.alert.map_or(palette.dialog_radius, |a| a.0);
        // Keep the handle and rows inside the safe area. The sheet surface,
        // animation travel and predictive-back pivot include the navigation bar.
        let mut panel = surface;
        if compact {
            panel.max.y = backdrop.bottom();
            if surface.width() >= parent.width() {
                panel.min.x = backdrop.left();
                panel.max.x = backdrop.right();
            }
        }
        let (scale, shift) = if compact {
            (Vec2::ONE, vec2(0., (1. - scrim_opacity) * panel.height()))
        } else {
            match style.transition {
                ModalTransition::AlertZoom => alert_zoom(surface.size(), opened, progress),
                ModalTransition::SlideFromTop => (Vec2::ONE, vec2(0., 32. * (fraction - 1.))),
                ModalTransition::Zoom(from) => (Vec2::splat(lerp(from, 1., fraction)), Vec2::ZERO),
                ModalTransition::ZoomIn(from) => {
                    (Vec2::splat(lerp(from, 1., opened as f32)), Vec2::ZERO)
                }
            }
        };
        let base_transform = Affine2::from_scale_angle_translation(
            scale,
            0.0,
            surface.center() * (Vec2::ONE - scale) + shift,
        );
        let back_transform = self.back_preview.map_or(Affine2::IDENTITY, |b| {
            if compact {
                b.bottom_sheet_transform(panel)
            } else {
                b.main_container_transform(surface)
            }
        });
        // AndroidX BottomSheet.contentPredictiveBackScaling keeps content
        // isotropic around the top edge while the shell scales about its base.
        let child = if compact && self.back_preview.is_some() {
            let scale = back_transform.matrix2.x_axis.x / back_transform.matrix2.y_axis.y;
            Affine2::from_scale_angle_translation(
                vec2(1., scale),
                0.,
                vec2(0., surface.top() * (1. - scale)),
            )
        } else {
            Affine2::IDENTITY
        };
        let mut visible_bounds = surface;
        frame.show_overlay_shell_transform(
            Some(backdrop),
            if compact { 1. } else { opacity },
            base_transform * back_transform,
            |frame| {
                visible_bounds = frame.surface_bounds(surface);
                let shell = if compact {
                    Rect::from_min_max(panel.min, panel.max + vec2(0.0, radius))
                } else {
                    surface
                };
                let glass = frame.theme.glass_style().is_some();
                let fill = self.background.unwrap_or(palette.dialog);
                if self.opaque_surface {
                    frame.painter.rect_filled(shell, radius, fill);
                } else if let Some((_, style)) = self.alert {
                    frame.paint_surface(shell, radius, fill, style, alert.map(|a| a.active));
                } else {
                    frame.overlay_surface(shell, radius, fill);
                }
                let canvas = frame.painter.canvas();
                canvas.save();
                canvas.clip_rect(ika_rect(shell), frame.painter.corners(shell, radius));
                frame.with_modal_transform(child, |frame| {
                    let mut content = surface;
                    if handle {
                        let center = vec2(surface.center().x, surface.top() + handle_height * 0.5);
                        frame.painter.rect_filled(
                            Rect::from_center_size(center, grip),
                            grip.y * 0.5,
                            frame.theme.entry_style(true).icon,
                        );
                        content.min.y = (content.min.y + handle_height).min(content.bottom());
                    }
                    frame.with_scope(
                        |s| {
                            s.alert = alert;
                            s.sheet_handle = handle.then(|| {
                                Rect::from_center_size(
                                    vec2(surface.center().x, surface.top() + 24.),
                                    Vec2::splat(48.),
                                )
                            });
                        },
                        |frame| draw(frame, content),
                    );
                });
                frame.painter.canvas().restore();
                // Draw exterior shadows AFTER overlay_surface AND sheet/dialog content
                // so neither glass refraction nor bottom scroll edge-pocket blur can
                // ever sample dark exterior shadow pixels back inside the modal.
                if !compact && style.shadow > 0.0 {
                    let layers = if glass {
                        [
                            (10., 0., style.shadow * 2.8, 0.15),
                            (2., 0., style.shadow * 0.6, 0.06),
                            (0., 0.5, 0., 0.05),
                        ]
                    } else {
                        [
                            (0., 2., style.shadow * 2., 0.03),
                            (0., 2., style.shadow * (10. / 14.), 0.10),
                            (0., 1., 0., 0.05),
                        ]
                    };
                    if !self.opaque_surface && matches!(self.alert, Some((_, Some(_)))) {
                        let shape = ika::gpu::scene::materials::Popover {
                            panel: ika_rect(shell),
                            radius,
                            center: 0.,
                            inset: 0.,
                        };
                        frame.painter.popover_shadows(shape, shape.panel, &layers);
                    } else {
                        frame.painter.offset_shadows(
                            shell,
                            radius,
                            frame.colors().shade.with_alpha(1.),
                            &layers,
                        );
                    }
                }
                if !glass {
                    frame
                        .painter
                        .stroke_inside(shell, radius, 1.0, style.border);
                }
            },
        );
        (visible_bounds, animating)
    }
}

/// Owns a modal's lifecycle, enter/exit animations, and scrim click-outside dismissal.
pub struct ModalState<T> {
    content: Option<T>,
    opened_at: Option<Instant>,
    closing_at: Option<Instant>,
    pub surface: Option<Rect>,
}

impl<T> Default for ModalState<T> {
    fn default() -> Self {
        Self {
            content: None,
            opened_at: None,
            closing_at: None,
            surface: None,
        }
    }
}

impl<T> ModalState<T> {
    pub fn open(&mut self, value: T) {
        self.open_settled(value);
        self.opened_at = Some(Instant::now());
    }

    /// Open already settled (skips the entrance animation, e.g. for snapshots).
    pub fn open_settled(&mut self, value: T) {
        self.content = Some(value);
        self.opened_at = None;
        self.closing_at = None;
        self.surface = None;
    }

    pub fn close(&mut self) -> bool {
        if !self.is_open() {
            return false;
        }
        if self.surface.is_none() {
            *self = Self::default();
        } else {
            self.closing_at = Some(Instant::now());
        }
        true
    }

    pub fn dismiss_at(&mut self, point: Vec2) -> bool {
        if self.is_open() && self.surface.is_some_and(|r| !r.contains(point)) {
            self.close()
        } else {
            false
        }
    }

    pub fn is_open(&self) -> bool {
        self.content.is_some() && self.closing_at.is_none()
    }

    pub fn is_active(&self) -> bool {
        self.content.is_some()
    }

    pub fn current(&self) -> Option<&T> {
        self.content.as_ref()
    }

    pub fn show<A: Copy + Eq + Hash, S: Theme>(
        &mut self,
        modal: Modal,
        frame: &mut Frame<'_, A, S>,
        parent: Rect,
        pointer: Pointer,
        draw: impl FnOnce(&mut Frame<'_, A, S>, Rect),
    ) {
        if self.content.is_none() {
            self.surface = None;
            return;
        }
        let closing = self.closing_at.is_some();
        let first_frame = self.surface.is_none() && self.opened_at.is_some();
        let opened = if first_frame {
            Duration::ZERO
        } else {
            self.opened_at
                .map_or(Duration::from_secs(10), |t| t.elapsed())
        };
        let modal = modal
            .opening_elapsed(opened)
            .exit_elapsed(self.closing_at.map(|t| t.elapsed()));
        let (surface, animating) = modal.show_inner(frame, parent, pointer, |ui, panel| {
            ui.with_input(!closing, |ui| draw(ui, panel));
        });
        // Text shaping and resource preparation on a cold frame can outlast
        // the animation. Start the clock once the first frame is built.
        if first_frame {
            self.opened_at = Some(Instant::now());
        }
        self.surface = Some(surface);
        if closing && !animating {
            self.content = None;
            self.closing_at = None;
            self.surface = None;
        }
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Frame<'_, A, T> {
    pub(crate) fn show_overlay_shell_transform(
        &mut self,
        clip: Option<Rect>,
        opacity: f32,
        transform: Affine2,
        draw: impl FnOnce(&mut Self),
    ) {
        self.controls.modal();
        self.with_opacity_layer(clip, opacity, |frame| {
            frame.with_modal_transform(transform, draw);
        });
    }
}
