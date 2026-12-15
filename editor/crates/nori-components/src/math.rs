use crate::canvas::{Affine2, Rect, Vec2, vec2};

pub(crate) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub(crate) fn is_empty(rect: Rect) -> bool {
    rect.size().min_element() <= 0.
}

pub(crate) fn transform_rect(transform: Affine2, rect: Rect) -> Rect {
    let corners = [
        rect.min,
        vec2(rect.max.x, rect.min.y),
        rect.max,
        vec2(rect.min.x, rect.max.y),
    ]
    .map(|p| transform.transform_point2(p));
    quad_bounds(corners)
}

pub(crate) fn canvas_size(size: Vec2) -> [u32; 2] {
    size.ceil().max(Vec2::ONE).as_uvec2().to_array()
}

pub(crate) fn hbar(rect: Rect, y: f32, h: f32) -> Rect {
    Rect::from_xywh(rect.left(), y, rect.width(), h)
}

pub(crate) fn square_at(center: Vec2, side: f32) -> Rect {
    Rect::from_center_size(center, Vec2::splat(side))
}

pub(crate) fn viewport_reveal(raw: Rect, hit: &mut Rect, viewport: Option<Rect>) -> f32 {
    let Some(vp) = viewport.filter(|vp| vp.height() > 0.) else {
        return 0.;
    };
    let reveal_y = (raw.top() - vp.top()).min(0.) + (raw.bottom() - vp.bottom()).max(0.);
    if hit.height() <= 0. {
        let edge = raw.top().clamp(vp.top(), vp.bottom());
        hit.min.y = edge;
        hit.max.y = edge;
    }
    reveal_y
}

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
    let (start, width) = fraction.map_or_else(
        || {
            let phase = (activity_elapsed().as_millis() % 2000) as f32 / 1000.;
            ((1. - (phase - 1.).abs()) * 0.75, 0.25)
        },
        |fraction| (0., fraction),
    );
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

pub(crate) fn tooltip_bounds(viewport: Rect, anchor: Rect, size: Vec2) -> Rect {
    const GAP: f32 = 4.;
    let below = anchor.bottom() + GAP;
    let y = if below + size.y <= viewport.bottom() {
        below
    } else {
        anchor.top() - GAP - size.y
    };
    let origin = vec2(anchor.center().x - size.x / 2., y);
    Rect::from_min_size(origin.min(viewport.max - size).max(viewport.min), size)
}

/// A tap toggles the current value. After horizontal motion exceeds tap
/// slop, the pointer selects the destination end of the switch instead.
pub(crate) struct SwitchDrag {
    origin: f32,
    last_x: f32,
    track: Rect,
    dragging: bool,
}

impl SwitchDrag {
    pub fn new(origin: f32, track: Rect) -> Self {
        Self {
            origin,
            last_x: origin,
            track,
            dragging: false,
        }
    }

    pub fn update(&mut self, x: f32) -> Option<f32> {
        const TAP_SLOP: f32 = 3.;
        self.last_x = x;
        self.dragging |= (x - self.origin).abs() >= TAP_SLOP;
        self.fraction()
    }

    pub fn fraction(&self) -> Option<f32> {
        self.dragging.then(|| {
            // Wide capsule-thumb switches (macOS Liquid Glass 36x16) travel
            // one third of their track width rather than `width - height`.
            let travel = if self.track.width() > self.track.height() * 2. {
                (self.track.width() / 3.).max(1.)
            } else {
                (self.track.width() - self.track.height()).max(1.)
            };
            (0.5 + (self.last_x - self.track.center().x) / travel).clamp(0., 1.)
        })
    }
}

// AdwSwipeTracker uses the nearest snap point for a slow release. A fling
// from the open stop toward the only other stop commits the dismissal.
pub(crate) fn dismiss_sheet(fraction: f64, speed: f32) -> bool {
    const FLING: f32 = 300.;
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

pub(crate) fn usable_quad(quad: [[f32; 2]; 4]) -> bool {
    let [tl, tr, _, bl] = quad.map(Vec2::from);
    quad.iter().flatten().all(|v| (0.0..=1.0).contains(v)) && (tr - tl).perp_dot(bl - tl) > 0.0
}

pub(crate) fn slice_quad([tl, tr, br, bl]: [Vec2; 4], s: f32, e: f32) -> [Vec2; 4] {
    [
        tl.lerp(tr, s),
        tl.lerp(tr, e),
        bl.lerp(br, e),
        bl.lerp(br, s),
    ]
}

pub(crate) fn quad_distance(quad: [Vec2; 4], point: Vec2) -> f32 {
    let edges = (0..4).map(|i| (quad[i], quad[(i + 1) % 4]));
    if edges
        .clone()
        .all(|(a, b)| (b - a).perp_dot(point - a) >= 0.0)
    {
        return 0.0;
    }
    edges
        .map(|(a, b)| panko_geometry::distance_to_segment(point, a, b))
        .fold(f32::INFINITY, f32::min)
}

pub(crate) fn line_band_distance([tl, tr, br, bl]: [Vec2; 4], point: Vec2) -> f32 {
    let n = ((tr - tl) + (br - bl)).normalize_or_zero().perp();
    let p = point.dot(n);
    (tl.dot(n).min(tr.dot(n)) - p)
        .max(p - bl.dot(n).max(br.dot(n)))
        .max(0.0)
}

pub(crate) fn quad_bounds(quad: [Vec2; 4]) -> Rect {
    let min = quad.into_iter().reduce(Vec2::min).unwrap_or(Vec2::ZERO);
    let max = quad.into_iter().reduce(Vec2::max).unwrap_or(Vec2::ZERO);
    Rect::from_min_max(min, max)
}

/// AOSP LocalFloatingToolbarPopup placement: prefer above selection with 8dp
/// vertical margin and 16dp horizontal viewport margin; fall back below handles.
pub(crate) fn floating_toolbar_bounds(
    viewport: Rect,
    anchor: Rect,
    size: Vec2,
    handle_clearance: f32,
) -> Rect {
    const V_MARGIN: f32 = 8.0;
    const H_MARGIN: f32 = 16.0;
    let min_x = viewport.left() + H_MARGIN;
    let max_x = (viewport.right() - H_MARGIN - size.x).max(min_x);
    let x = (anchor.center().x - size.x * 0.5).clamp(min_x, max_x);
    let min_y = viewport.top() + V_MARGIN;
    let max_y = (viewport.bottom() - V_MARGIN - size.y).max(min_y);
    let above = anchor.top() - V_MARGIN - size.y;
    let below = anchor.bottom() + handle_clearance + V_MARGIN;
    let y = if above >= min_y {
        above
    } else if below <= max_y {
        below
    } else {
        above.clamp(min_y, max_y)
    };
    Rect::from_min_size(vec2(x, y), size)
}

/// AOSP Magnifier placement: default_magnifier_vertical_offset (-42dp) above
/// the source point, clamped within the visible viewport.
pub(crate) fn magnifier_bounds(
    viewport: Rect,
    source: Vec2,
    size: Vec2,
    vertical_offset: f32,
) -> Rect {
    const MARGIN: f32 = 8.0;
    let min = viewport.min + Vec2::splat(MARGIN);
    let max = (viewport.max - Vec2::splat(MARGIN) - size).max(min);
    let origin = (source + vec2(0.0, vertical_offset) - size * 0.5).clamp(min, max);
    Rect::from_min_size(origin, size)
}
