use crate::{Color, Rect, Vec2};
use nori_ui::{
    Component, Frame, ResolvedTheme,
    canvas::{FontId, TextAnchor},
};
use std::{cell::Cell, time::Duration};
use web_time::Instant;

/// Presentation-only feedback for a preview whose source cannot supply a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaScreen {
    Loading,
    Offline,
}

/// Keep the last picture through short seeks and ordinary frame delivery.
/// Superseding requests share the timer until a picture or an error arrives.
#[derive(Default)]
pub struct MediaStatus {
    waiting: Cell<Option<Instant>>,
    visible: Cell<Option<MediaScreen>>,
}

impl MediaStatus {
    pub fn request(&self) {
        if self.waiting.get().is_none() {
            self.waiting.set(Some(Instant::now()));
        }
    }

    pub fn update(&self, status: Option<MediaScreen>) {
        if status == Some(MediaScreen::Loading) {
            self.request();
        } else {
            self.waiting.set(None);
            self.visible.set(status);
        }
    }

    pub fn pending(&self) -> bool {
        self.waiting.get().is_some()
    }

    pub fn poll(&self) {
        const SHOW_AFTER: Duration = Duration::from_millis(200);
        if self
            .waiting
            .get()
            .is_some_and(|start| start.elapsed() >= SHOW_AFTER)
        {
            self.visible.set(Some(MediaScreen::Loading));
        }
    }

    pub fn screen(&self) -> Option<MediaScreen> {
        self.visible.get()
    }
}

impl<A> Component<A, ResolvedTheme> for MediaScreen {
    fn draw(self, ui: &mut Frame<'_, A, ResolvedTheme>, bounds: Rect) {
        let side = bounds.size().min_element();
        if side <= 0. {
            return;
        }
        let (label, top, bottom) = match self {
            Self::Loading => (
                shrimply_i18n::text("Loading media"),
                Color::BLUE3,
                Color::BLUE5,
            ),
            Self::Offline => (
                shrimply_i18n::text("Media offline"),
                Color::RED2,
                Color::RED5,
            ),
        };
        let painter = &ui.painter;
        painter.linear_gradient(
            bounds,
            true,
            ika::draw::Corners::SQUARE,
            [
                (0., top),
                (0.5, bottom),
                (1., bottom.lerp(Color::DARK4, 0.65)),
            ],
        );
        let em = (side / 18.).clamp(12., 36.);
        let mut font = FontId::proportional(em).semibold();
        let max_width = bounds.width() * 0.9;
        let width = font.width(&label);
        if width > max_width {
            font = FontId::proportional((em * max_width / width).max(11.)).semibold();
        }
        let compact = bounds.height() < 7. * em || font.width(&label) > max_width;
        let center = bounds.center();
        let mark = if compact {
            center
        } else {
            center - Vec2::Y * em
        };
        nori_ui::icon(
            painter,
            "dev.shrimply.Shrimply-symbolic",
            Rect::from_center_size(mark, Vec2::splat((3.6 * em).min(side * 0.6))),
            Color::LIGHT1,
        );
        if !compact {
            painter.text(
                center + Vec2::Y * (1.8 * em),
                TextAnchor::Center,
                label,
                font,
                Color::LIGHT1,
            );
        }
        if self == Self::Loading {
            let track = Rect::from_center_size(
                center + Vec2::Y * (3. * em).min(side * 0.4),
                Vec2::new((6. * em).min(side * 0.8), 2.),
            );
            painter.rect_filled(track, 1., Color::LIGHT1.alpha_multiply(0.24));
            painter.rect_filled(nori_ui::progress_bar(track, None), 1., Color::LIGHT1);
            ui.controls.animating = true;
        }
    }
}
