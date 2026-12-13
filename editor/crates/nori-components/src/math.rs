use crate::canvas::{Rect, Vec2, vec2};

pub(crate) fn clipped(rect: Rect, clip: Option<Rect>) -> Rect {
    clip.map_or(rect, |clip| {
        Rect::from_min_max(rect.min.max(clip.min), rect.max.min(clip.max))
    })
}

pub(crate) fn inset_x(rect: Rect, pad: f32) -> Rect {
    inset_xy(rect, pad, 0.)
}

pub(crate) fn inset_xy(rect: Rect, x: f32, y: f32) -> Rect {
    rect.outset(-vec2(x, y).clamp(Vec2::ZERO, rect.size().max(Vec2::ZERO) * 0.5))
}

// GTK's indeterminate progress button sweeps one quarter of the bar
// across the width and back over a two-second cycle.
pub(crate) fn progress_bar(bounds: Rect, fraction: Option<f32>) -> Rect {
    let (start, width) = if let Some(fraction) = fraction {
        (0., fraction)
    } else {
        let phase = (activity_elapsed().as_millis() % 2000) as f32 / 1000.;
        ((1. - (phase - 1.).abs()) * 0.75, 0.25)
    };
    Rect::from_xywh(
        bounds.left() + bounds.width() * start,
        bounds.bottom() - 2.,
        bounds.width() * width,
        2.,
    )
}

pub(crate) fn activity_elapsed() -> std::time::Duration {
    use nori::animation::Instant;
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed()
}

pub(crate) fn tooltip_bounds(viewport: Rect, anchor: Rect, size: crate::canvas::Vec2) -> Rect {
    const GAP: f32 = 4.;
    let below = anchor.bottom() + GAP;
    let y = if below + size.y <= viewport.bottom() {
        below
    } else {
        anchor.top() - GAP - size.y
    };
    let origin = crate::canvas::vec2(anchor.center().x - size.x / 2., y);
    Rect::from_min_size(origin.min(viewport.max - size).max(viewport.min), size)
}

/// A tap toggles the current value. After horizontal motion exceeds tap
/// slop, the pointer selects the destination end of the switch instead.
pub(crate) struct SwitchDrag {
    origin: f32,
    track: Rect,
    dragging: bool,
}

impl SwitchDrag {
    pub fn new(origin: f32, track: Rect) -> Self {
        Self {
            origin,
            track,
            dragging: false,
        }
    }

    pub fn update(&mut self, x: f32) -> Option<f32> {
        const TAP_SLOP: f32 = 3.;
        self.dragging |= (x - self.origin).abs() >= TAP_SLOP;
        self.dragging.then(|| {
            let travel = (self.track.width() - self.track.height()).max(1.);
            (0.5 + (x - self.track.center().x) / travel).clamp(0., 1.)
        })
    }
}

// AdwSwipeTracker uses the nearest snap point for a slow release. A fling
// from the open stop toward the only other stop commits the dismissal.
pub(crate) fn dismiss_sheet(fraction: f64, speed: f32) -> bool {
    const FLING: f32 = 300.; // 0.3 logical px/ms
    if speed.abs() < FLING {
        fraction >= 0.5
    } else {
        speed > 0.
    }
}

/// Sample an entrance/exit transition pair, freezing entrance progress when exit begins.
pub(crate) fn open_exit_progress(
    motion: nori_theme::Timing,
    exit: nori_theme::Timing,
    elapsed: Option<std::time::Duration>,
    exit_elapsed: Option<std::time::Duration>,
    pull: f64,
) -> (f64, f64, bool) {
    let (opened, opening) = elapsed.map_or((1., false), |elapsed| {
        motion.sample(
            0.,
            1.,
            elapsed.saturating_sub(exit_elapsed.unwrap_or_default()),
        )
    });
    let opened = opened * (1. - pull);
    let (progress, animating) = exit_elapsed.map_or((opened, opening), |exit_elapsed| {
        exit.sample(opened, 0., exit_elapsed)
    });
    (opened, progress, animating)
}
