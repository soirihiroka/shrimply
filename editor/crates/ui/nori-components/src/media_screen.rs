use crate::{Color, Rect, Vec2};
use nori_ui::canvas::{FontId, Painter, TextAnchor};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    hash::Hash,
    rc::Rc,
    time::Duration,
};
use web_time::Instant;

/// Presentation-only feedback for a preview whose source cannot supply a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MediaScreen {
    Loading,
    Offline,
}

/// Called once per change in the presented clip, including removal (None).
pub type MediaCallback<K> = Rc<dyn Fn(&K, Option<MediaScreen>)>;

pub struct MediaStatus<K> {
    pending: Cell<bool>,
    screens: RefCell<HashMap<K, MediaScreen>>,
    callback: RefCell<Option<MediaCallback<K>>>,
}

impl<K> Default for MediaStatus<K> {
    fn default() -> Self {
        Self {
            pending: Cell::default(),
            screens: RefCell::default(),
            callback: RefCell::default(),
        }
    }
}

impl<K: Eq + Hash + Clone> MediaStatus<K> {
    pub fn set_callback(&self, callback: Option<MediaCallback<K>>) {
        self.callback.replace(callback);
    }

    pub fn request(&self) {
        self.pending.set(true);
    }

    pub fn finish_request(&self) {
        self.pending.set(false);
    }

    pub fn pending(&self) -> bool {
        self.pending.get()
    }

    pub fn update(&self, screens: &HashMap<K, MediaScreen>) {
        self.pending.set(MediaScreen::loading(screens));
        if *self.screens.borrow() == *screens {
            return;
        }
        let previous = self.screens.replace(screens.clone());
        let callback = self.callback.borrow().clone();
        if let Some(callback) = callback {
            for (key, screen) in screens {
                if previous.get(key) != Some(screen) {
                    callback(key, Some(*screen));
                }
            }
            for key in previous.keys().filter(|key| !screens.contains_key(*key)) {
                callback(key, None);
            }
        }
    }
}

/// Debounce only explicit source startup, never ordinary frame latency.
#[derive(Default)]
pub struct LoadingDelay(Option<Instant>);

impl LoadingDelay {
    pub fn hold(&mut self, loading: bool) -> bool {
        const SHOW_AFTER: Duration = Duration::from_millis(200);
        if !loading {
            self.0 = None;
            return false;
        }
        self.0.get_or_insert_with(Instant::now).elapsed() < SHOW_AFTER
    }
}

impl MediaScreen {
    pub fn loading<K>(screens: &HashMap<K, Self>) -> bool {
        screens.values().any(|s| *s == Self::Loading)
    }

    pub fn paint(self, canvas: &ika::gpu::canvas::Canvas, [width, height]: [u32; 2]) {
        let bounds = Rect::from_xywh(0., 0., width as f32, height as f32);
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
        let painter = &Painter::new(canvas);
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
        }
    }
}
