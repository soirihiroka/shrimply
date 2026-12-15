//! AOSP-faithful touch text selection, handle drag, and magnifier state.
use std::time::Duration;

use nori::animation::Instant;
pub use nori::input::LONG_PRESS_DELAY as LONG_PRESS_TIMEOUT;
use panko::{Affine2, Color, Vec2, vec2};
use panko_geometry::Rect;

// AOSP ViewConfiguration.DOUBLE_TAP_TIMEOUT (300ms).
pub const DOUBLE_TAP_TIMEOUT: Duration = Duration::from_millis(300);
// AOSP Editor.InsertionHandleView.DELAY_BEFORE_HANDLE_FADES_OUT (4000ms).
pub const HANDLE_FADE_DELAY: Duration = Duration::from_millis(4000);
// AOSP ViewConfiguration.TOUCH_SLOP (8dp).
pub const TOUCH_SLOP: f32 = 8.0;
pub const DOUBLE_TAP_SLOP: f32 = 24.0;
// AOSP Material text_select_handle_*_mtrl (22dp) and text_handle_min_size (40dp).
pub const HANDLE_VISUAL_SIZE: f32 = 22.0;
pub const HANDLE_MIN_TOUCH_SIZE: f32 = 40.0;
pub const TOUCH_HIT_SLOP: f32 = 12.0;
pub const MOUSE_HIT_SLOP: f32 = 2.0;
// AOSP core/res/res/values/dimens.xml default_magnifier_*.
pub const MAGNIFIER_SIZE: Vec2 = vec2(100.0, 48.0);
pub const MAGNIFIER_ZOOM: f32 = 1.25;
pub const MAGNIFIER_VERTICAL_OFFSET: f32 = -42.0;
// AOSP core/res/res/values/dimens.xml floating_toolbar_height (48dp, compact 44dp).
pub const FLOATING_TOOLBAR_HEIGHT: f32 = 44.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleKind {
    Start,
    End,
    Insertion,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaretAnchor {
    pub top: Vec2,
    pub bottom: Vec2,
    pub is_rtl: bool,
}

impl CaretAnchor {
    pub fn mid(self) -> Vec2 {
        (self.top + self.bottom) * 0.5
    }

    pub fn transformed(self, transform: Affine2) -> Self {
        Self {
            top: transform.transform_point2(self.top),
            bottom: transform.transform_point2(self.bottom),
            is_rtl: self.is_rtl,
        }
    }

    pub fn translated(self, delta: Vec2) -> Self {
        Self {
            top: self.top + delta,
            bottom: self.bottom + delta,
            is_rtl: self.is_rtl,
        }
    }

    pub fn points_left(self, kind: HandleKind) -> bool {
        match kind {
            HandleKind::Start => !self.is_rtl,
            HandleKind::End => self.is_rtl,
            HandleKind::Insertion => false,
        }
    }

    pub fn down(self) -> Vec2 {
        let d = self.bottom - self.top;
        if d.length_squared() > 1e-4 {
            d.normalize()
        } else {
            Vec2::Y
        }
    }

    pub fn right(self) -> Vec2 {
        let d = self.down();
        // Rotate `down` -90 deg in screen space (+x right, +y down):
        // horizontal (0, 1) -> (1, 0); vertical (-1, 0) -> (0, 1).
        vec2(d.y, -d.x)
    }

    pub fn handle_center(self, kind: HandleKind) -> Vec2 {
        let r = HANDLE_VISUAL_SIZE * 0.5;
        let (right, down) = (self.right(), self.down());
        match kind {
            HandleKind::Insertion => {
                // Symmetric 45-degree rotated teardrop: center at r_mid * sqrt(2) = H * (2 - sqrt(2)).
                let offset = HANDLE_VISUAL_SIZE * (2.0 - std::f32::consts::SQRT_2);
                self.bottom + down * offset
            }
            HandleKind::Start | HandleKind::End => {
                let sign = if self.points_left(kind) { -1.0 } else { 1.0 };
                self.bottom + right * (sign * r) + down * r
            }
        }
    }

    /// 40dp AOSP touch target extending into the handle area along `+down` so it never
    /// overlaps the text line above `anchor.bottom` and hijacks double/triple taps.
    pub fn hit_rect(self, kind: HandleKind) -> Rect {
        let half = HANDLE_MIN_TOUCH_SIZE * 0.5;
        let r = HANDLE_VISUAL_SIZE * 0.5;
        let (right, down) = (self.right(), self.down());
        let center = match kind {
            HandleKind::Insertion => self.bottom + down * (half - 2.0),
            HandleKind::Start | HandleKind::End => {
                let sign = if self.points_left(kind) { -1.0 } else { 1.0 };
                self.bottom + right * (sign * r) + down * (half - 2.0)
            }
        };
        Rect::from_center_size(center, Vec2::splat(HANDLE_MIN_TOUCH_SIZE))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchEventResult {
    Ignored,
    Pending,
    Captured,
    ReleasedToScroll,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ToolbarCapabilities {
    pub cut: bool,
    pub copy: bool,
    pub paste: bool,
    pub select_all: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct OverlaySnapshot {
    pub start_handle: Option<CaretAnchor>,
    pub end_handle: Option<CaretAnchor>,
    pub insertion_handle: Option<CaretAnchor>,
    pub magnifier: Option<Vec2>,
    pub toolbar_anchor: Option<Rect>,
    pub accent: Option<Color>,
}

impl OverlaySnapshot {
    pub fn has_handles(&self) -> bool {
        self.start_handle.is_some()
            || self.end_handle.is_some()
            || self.insertion_handle.is_some()
    }

    pub fn translated(self, delta: Vec2) -> Self {
        Self {
            start_handle: self.start_handle.map(|a| a.translated(delta)),
            end_handle: self.end_handle.map(|a| a.translated(delta)),
            insertion_handle: self.insertion_handle.map(|a| a.translated(delta)),
            magnifier: self.magnifier.map(|p| p + delta),
            toolbar_anchor: self.toolbar_anchor.map(|r| r.translated(delta)),
            accent: self.accent,
        }
    }

    pub fn hit_handle(&self, window_point: Vec2) -> Option<HandleKind> {
        let candidates = [
            self.start_handle.map(|a| (HandleKind::Start, a)),
            self.end_handle.map(|a| (HandleKind::End, a)),
            self.insertion_handle.map(|a| (HandleKind::Insertion, a)),
        ];
        candidates
            .into_iter()
            .flatten()
            .filter(|&(kind, anchor)| anchor.hit_rect(kind).contains(window_point))
            .min_by(|&(ka, a), &(kb, b)| {
                a.handle_center(ka)
                    .distance_squared(window_point)
                    .total_cmp(&b.handle_center(kb).distance_squared(window_point))
            })
            .map(|(kind, _)| kind)
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) enum TouchMode {
    #[default]
    Idle,
    Pending {
        origin: Vec2,
        started: Instant,
        in_scroll: bool,
    },
    Handle {
        kind: HandleKind,
        origin: Vec2,
        offset: Vec2,
        moved: bool,
    },
    DragAccelerator {
        anchor_start: usize,
        anchor_end: usize,
        paragraph: bool,
        from_tap: bool,
    },
    HorizontalPan {
        last_local_x: f32,
    },
    AwaitLift,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct TouchState {
    pub(crate) mode: TouchMode,
    pub(crate) show_handles: bool,
    pub(crate) show_toolbar: bool,
    pub(crate) insertion_fade_at: Option<Instant>,
    pub(crate) magnifier_active: bool,
    pub(crate) last_tap: Option<(Instant, Vec2, u8)>,
}

impl TouchState {
    pub(crate) fn clear_overlay(&mut self) -> bool {
        let had = self.show_handles
            || self.show_toolbar
            || self.magnifier_active
            || !matches!(self.mode, TouchMode::Idle);
        self.mode = TouchMode::Idle;
        self.show_handles = false;
        self.show_toolbar = false;
        self.insertion_fade_at = None;
        self.magnifier_active = false;
        had
    }

    pub(crate) fn deadline(&self) -> Option<Instant> {
        let long_press = match self.mode {
            TouchMode::Pending { started, .. } => Some(started + LONG_PRESS_TIMEOUT),
            _ => None,
        };
        let fade = self
            .insertion_fade_at
            .filter(|_| self.show_handles && !self.show_toolbar && matches!(self.mode, TouchMode::Idle));
        long_press.into_iter().chain(fade).min()
    }

    pub(crate) fn is_dragging(&self) -> bool {
        matches!(
            self.mode,
            TouchMode::Handle { .. }
                | TouchMode::DragAccelerator { .. }
                | TouchMode::HorizontalPan { .. }
        )
    }
}
