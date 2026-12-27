//! Header, drag region and dismissal for a single pane or split sheet.
use crate::{
    Button, ButtonStyle, Frame, Icon, Label, Theme,
    canvas::{Color, FontId, Rect, Vec2, vec2},
    math::{hbar, inset_x, is_empty, square_at},
};
use ika_fonts::typography::HeadingLevel;
use nori::animation::{Instant, Transition};
use nori_theme::DismissPlacement;
use std::hash::Hash;

/// Describe what each action does. The active theme owns position, order and style.
pub enum SheetResponse<'a, A> {
    Close(A),
    Done(A),
    About(A),
    Secondary {
        dismiss: A,
        action: Button<'a, A>,
    },
    Actions {
        primary: Button<'a, A>,
        secondary: Button<'a, A>,
    },
}

impl<'a, A> SheetResponse<'a, A> {
    pub fn confirm(primary: Button<'a, A>, cancel: A) -> Self {
        Self::Actions {
            primary,
            secondary: Button::new("Cancel", cancel),
        }
    }
}

pub struct Sheet {
    pub header: Rect,
    pub leading: Rect,
    pub content: Rect,
}

impl Sheet {
    /// The footer is confined to the detail pane. Dragging can start in
    /// either pane, including the top inset beside a persistent search field.
    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        detail: Rect,
        hide_title: bool,
        dismiss: A,
    ) -> Self {
        Self::with_response(
            ui,
            bounds,
            detail,
            hide_title,
            SheetResponse::Close(dismiss),
        )
    }

    pub fn with_response<A: Copy + Eq + Hash, T: Theme>(
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        detail: Rect,
        hide_title: bool,
        response: SheetResponse<'_, A>,
    ) -> Self {
        Self::with_content(ui, bounds, detail, hide_title, response, |_, _, _| {})
    }

    /// Paint sheet content before floating chrome so Liquid Glass scroll views
    /// can glide underneath the header and footer with soft edge blur.
    pub fn with_content<A: Copy + Eq + Hash, T: Theme>(
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        detail: Rect,
        hide_title: bool,
        response: SheetResponse<'_, A>,
        draw_content: impl FnOnce(&mut Frame<'_, A, T>, Rect, [f32; 2]),
    ) -> Self {
        let style = match response {
            SheetResponse::About(_) => ui.theme.about_style(),
            _ => ui.theme.sheet_style(),
        };
        if style.detail_opacity > 0. {
            ui.painter.rect_filled(
                detail,
                0.,
                ui.colors().panel.alpha_multiply(style.detail_opacity),
            );
        }
        let h = style.header_height.min(bounds.height());
        ui.window_handle(hbar(bounds, bounds.top(), h));
        let mut header = hbar(detail, detail.top(), h);
        let mut content = detail;
        let mut leading = Rect::from_min_size(header.min, Vec2::splat(h));
        let done = matches!(response, SheetResponse::Done(_));
        let secondary_style = if style.dialog_chrome {
            ui.theme.alert_style(false).normal
        } else {
            ButtonStyle::SURFACE
        };
        let (dismiss, primary, secondary) = match response {
            SheetResponse::Actions { primary, secondary } => (
                secondary.action,
                Some(primary.style(ButtonStyle::PRIMARY)),
                Some(secondary.style(secondary_style)),
            ),
            SheetResponse::Secondary { dismiss, action } => {
                (dismiss, None, Some(action.style(secondary_style)))
            }
            SheetResponse::Close(d) | SheetResponse::About(d) | SheetResponse::Done(d) => {
                (d, None, None)
            }
        };
        if let Some(grip) = ui.controls.scope.sheet_handle {
            let state = ui.control_state(dismiss, grip, false, false);
            ui.register_control(dismiss, "Dismiss", grip, state, crate::Role::Button);
        }
        let placement = if primary.is_some() && !style.actions_in_header {
            DismissPlacement::Footer
        } else {
            style.dismiss
        };
        let top_chrome = if matches!(placement, DismissPlacement::Footer) && hide_title {
            0.
        } else {
            h
        };
        let bottom_chrome = if matches!(placement, DismissPlacement::Footer) {
            style.footer.height
        } else {
            0.
        };
        content.min.y = detail.top() + top_chrome;
        content.max.y = (detail.bottom() - bottom_chrome).max(content.min.y);
        if ui.theme.header_style().glass_actions {
            draw_content(ui, detail, [top_chrome, bottom_chrome]);
        } else {
            draw_content(ui, content, [0., 0.]);
        }
        let done_button = || Button::new("Done", dismiss).style(ButtonStyle::ACTION_PRIMARY);
        match placement {
            DismissPlacement::LeadingClose => {
                let close = crate::leading_close_button(ui, header, "Close", dismiss);
                let shift = close.right() - detail.left();
                leading = leading.translated(vec2(shift, 0.));
                header.min.x = close.right();
                header.max.x -= shift;
            }
            DismissPlacement::Header(close) => {
                let inset = ((h - style.control_height) * 0.5).max(0.);
                let place =
                    |ui: &mut Frame<'_, A, T>, button: Button<'_, A>, left: bool, offset: f32| {
                        let width = button
                            .preferred_width()
                            .min((header.width() * 0.5 - offset - inset).max(0.));
                        let x = if left {
                            header.left() + offset
                        } else {
                            header.right() - offset - width
                        };
                        ui.draw(
                            button,
                            Rect::from_xywh(x, header.top() + inset, width, h - 2. * inset),
                        );
                        width + offset + inset
                    };
                let clearance = if let Some(primary) = primary {
                    let secondary = secondary.expect("paired sheet actions");
                    place(ui, secondary, true, inset).max(place(ui, primary, false, inset))
                } else if done {
                    place(ui, done_button(), false, inset)
                } else if ui.controls.scope.sheet_handle.is_some() {
                    secondary.map_or(0., |button| place(ui, button, false, inset))
                } else {
                    let center = vec2(header.right() - h / 2., header.center().y);
                    ui.with_activation_area(dismiss, square_at(center, h), |ui| {
                        ui.draw(
                            Button::new("Close", dismiss)
                                .style(close.style)
                                .radius(close.radius)
                                .child(Icon::new("window-close-symbolic")),
                            square_at(center, close.size),
                        );
                    });
                    secondary.map_or(h, |button| place(ui, button, false, h))
                };
                if style.dialog_chrome {
                    let padding = if ui.controls.scope.sheet_handle.is_some() {
                        24.
                    } else {
                        12.
                    };
                    header.min.x += padding;
                    header.max.x = (header.right() - clearance.max(padding)).max(header.left());
                } else {
                    header = inset_x(header, clearance);
                }
            }
            DismissPlacement::Footer => {
                let nori_theme::SheetFooter {
                    height,
                    inset,
                    size,
                    radius,
                } = style.footer;
                if hide_title {
                    header.max.y = header.top();
                } else if style.dialog_chrome {
                    header = inset_x(header, inset);
                }
                let footer = hbar(detail, detail.bottom() - height, height);
                if !style.dialog_chrome && !ui.theme.header_style().glass_actions {
                    ui.painter.rect_filled(
                        hbar(footer, footer.top(), 1.),
                        0.,
                        ui.colors().foreground.alpha_multiply(0.07),
                    );
                }
                let available = (footer.width() - 2. * inset).max(0.);
                let gap = 8_f32.min(available);
                let max_width = if secondary.is_some() {
                    (available - gap) / 2.
                } else {
                    available
                };
                let mut right = footer.right() - inset;
                let mut place = |button: Button<'_, A>| {
                    let width = button.preferred_width().max(size.x).min(max_width);
                    right -= width;
                    ui.draw(
                        button.radius(radius),
                        Rect::from_xywh(right, footer.center().y - size.y / 2., width, size.y),
                    );
                    right -= gap;
                };
                place(primary.unwrap_or_else(done_button));
                if let Some(button) = secondary {
                    place(button);
                }
            }
        }
        Self {
            header,
            content,
            leading,
        }
    }

    /// Row height and spacing for a searchable settings sidebar.
    pub fn sidebar_row(theme: &impl Theme) -> (f32, f32) {
        let sheet = theme.sheet_style();
        if sheet.grouped_sidebar {
            (sheet.row_height, theme.row_group_style().gap)
        } else if theme.header_style().glass_actions {
            // A 20pt tile with six points above and below.
            ((FontId::body().line_height().max(20.) + 12.), 0.)
        } else {
            (
                (FontId::body().line_height().max(Icon::SIZE) + 16.).max(36.),
                2.,
            )
        }
    }

    pub fn draw_back<A: Copy + Eq + Hash, T: Theme>(
        ui: &mut Frame<'_, A, T>,
        center: Vec2,
        action: A,
    ) {
        let back = ui.theme.sheet_style().back;
        ui.draw(
            Button::new("Back", action)
                .style(back.style)
                .radius(back.radius)
                .child(Icon::new("go-previous-symbolic")),
            square_at(center, back.size),
        );
    }

    pub fn back_button<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        action: A,
    ) {
        ui.with_activation_area(action, self.leading, |ui| {
            Self::draw_back(ui, self.leading.center(), action)
        });
        let clearance = self.leading.right() - self.content.left();
        self.header.min.x = self.header.left().max(self.leading.right());
        if ui.controls.scope.sheet_handle.is_none() {
            self.header.max.x = self.header.right().min(self.content.right() - clearance);
        }
    }

    pub fn title<A: Copy + Eq + Hash, T: Theme>(
        ui: &Frame<'_, A, T>,
        bounds: Rect,
        title: &str,
        background: Color,
    ) {
        Self::paint_title(
            ui,
            bounds,
            title,
            background,
            ui.theme.sheet_style().dialog_chrome,
        );
    }

    pub fn leading_title<A: Copy + Eq + Hash, T: Theme>(
        ui: &Frame<'_, A, T>,
        bounds: Rect,
        title: &str,
        background: Color,
    ) {
        Self::paint_title(ui, bounds, title, background, true);
    }

    fn paint_title<A: Copy + Eq + Hash, T: Theme>(
        ui: &Frame<'_, A, T>,
        bounds: Rect,
        title: &str,
        background: Color,
        leading: bool,
    ) {
        if is_empty(bounds) {
            return;
        }
        let painter = if ui.theme.glass_style().is_some() {
            ui.painter
        } else {
            ui.painter.on_text_background(background)
        };
        let font = if ui.theme.sheet_style().dialog_chrome {
            let style = ui.theme.alert_style(false);
            FontId::proportional(style.title_size).weight(style.title_weight)
        } else if leading {
            FontId::heading(HeadingLevel::H5)
        } else {
            FontId::heading(HeadingLevel::H6)
        };
        let color = ui.colors().foreground;
        if leading {
            Label::new(title).font(font).paint(&painter, bounds, color);
        } else {
            painter.centered_text_ellipsized(bounds, title, font, color);
        }
    }
}

/// Keep the previous page stationary and slide the detail page over it.
/// Only the destination participates in focus, input and accessibility.
#[derive(Default)]
pub struct NavigationSlide {
    position: Transition,
    exit: Option<crate::modal::BackPreview>,
}

impl NavigationSlide {
    pub(crate) fn settle(&mut self, detail: bool) {
        self.position = Transition::new(f64::from(detail as u8));
        self.exit = None;
    }

    /// Seed the slide transition from a predictive back preview so invoking back continues smoothly.
    pub fn seed_back(&mut self, back: crate::modal::BackPreview) {
        self.settle(true);
        self.exit = Some(back);
    }

    pub fn exiting(&self) -> bool {
        self.exit.is_some()
    }

    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        detail: bool,
        draw: impl FnMut(&mut Frame<'_, A, T>, bool),
    ) -> bool {
        self.show_with_back(ui, bounds, detail, None, draw)
    }

    pub fn show_with_back<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        detail: bool,
        back: Option<crate::modal::BackPreview>,
        mut draw: impl FnMut(&mut Frame<'_, A, T>, bool),
    ) -> bool {
        let active = self.position.advance(
            Instant::now(),
            f64::from(detail as u8),
            ui.theme.sheet_style().navigation,
        );
        ui.controls.animating |= active;
        let offset = 1. - self.position.value().clamp(0., 1.) as f32;
        if detail || !active {
            self.exit = None;
        }
        if let Some(preview) = back.filter(|b| detail && b.progress > 0.).or(self.exit) {
            // Continue from the last gesture transform, including its edge and scale.
            let remaining = if detail { 1. } else { 1. - offset };
            // AOSP CrossActivityBackAnimation.kt + MaterialMainContainerBackHelper.java:
            // reveal the previous page underneath while shrinking and shifting the detail page.
            let p = preview.interpolated();
            let dir = if preview.swipe_edge == 0 { 1.0 } else { -1.0 };
            let under_shift = vec2(-dir * bounds.width() * 0.08 * (1.0 - p) * remaining, 0.0);
            ui.with_modal_transform(panko::Affine2::from_translation(under_shift), |ui| {
                ui.with_clip(bounds.translated(-under_shift), |ui| {
                    ui.with_input(false, |ui| draw(ui, false));
                });
            });
            ui.painter.rect_filled(
                bounds,
                0.0,
                Color::<f32>::BLACK.alpha_multiply(0.18 * (1.0 - p) * remaining),
            );
            let mut transform = preview.main_container_transform(bounds);
            transform.translation.x += dir * bounds.width() * 0.08 * p;
            transform.translation.x += dir * bounds.width() * (1. - remaining);
            let corner = (24.0 * p).min(bounds.size().min_element() * 0.5);
            ui.with_modal_transform(transform, |ui| {
                ui.with_rounded_clip(bounds, corner, |ui| {
                    ui.painter
                        .rect_filled(bounds, corner, ui.colors().background);
                    ui.with_input(false, |ui| draw(ui, true));
                });
            });
            return true;
        }
        let offset = (offset * bounds.width()).round();
        if !active {
            draw(ui, detail);
            return false;
        }
        // Never mount a fully occluded page, even on the first animation frame.
        if offset >= bounds.width() || offset <= 0. {
            let front = offset <= 0.;
            ui.with_input(front == detail, |ui| draw(ui, front));
            return true;
        }
        let edge = bounds.left() + offset;
        ui.with_clip(
            Rect::from_min_max(bounds.min, vec2(edge, bounds.bottom())),
            |ui| ui.with_input(!detail, |ui| draw(ui, false)),
        );
        let shift = vec2(offset, 0.);
        ui.with_modal_transform(panko::Affine2::from_translation(shift), |ui| {
            ui.with_clip(bounds.translated(-shift), |ui| {
                ui.with_input(detail, |ui| draw(ui, true));
            });
        });
        true
    }
}
