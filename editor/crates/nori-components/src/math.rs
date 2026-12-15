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

/// Snap both edges after any sheet translation or fractional scroll offset.
pub(crate) fn snap_separator(transform: Affine2, bounds: Rect) -> Rect {
    let matrix = transform.matrix2;
    let scale = vec2(matrix.x_axis.x, matrix.y_axis.y);
    if matrix.x_axis.y != 0. || matrix.y_axis.x != 0. || scale.min_element() <= 0. {
        return bounds;
    }
    let end = transform.transform_point2(bounds.max);
    let max = bounds.max + (end.round() - end) / scale;
    let size = (bounds.size() * scale).round() / scale;
    Rect::from_min_max(max - size, max)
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

/// The 13 pt clear symbol is a disk with a transparent, 1.2 pt diagonal cross.
pub(crate) fn search_clear_path(center: Vec2) -> ika::draw::Path {
    let at = |offset: Vec2| lyon_path::math::point(center.x + offset.x, center.y + offset.y);
    let mut path = ika::draw::Path::builder();
    path.add_circle(at(Vec2::ZERO), 6.5, lyon_path::Winding::Positive);
    let mut axis = Vec2::X;
    let inset = 1.2 * std::f32::consts::FRAC_1_SQRT_2;
    path.begin(at(axis * inset));
    for _ in 0..4 {
        let normal = axis.perp();
        let tip = 2.9 * (axis + normal);
        path.line_to(at(tip - normal * inset));
        path.line_to(at(tip - axis * inset));
        path.line_to(at(normal * inset));
        axis = normal;
    }
    path.close();
    path.build()
}

/// Reveal the two segments of the Material check in proportion to their lengths.
pub(crate) fn check_path(bounds: Rect, fraction: f32) -> ika::draw::Path {
    let point = |x, y| bounds.min + bounds.size() * vec2(x, y);
    let start = point(0.25, 0.5);
    let turn = point(0.4, 0.65);
    let end = point(0.75, 0.3);
    // Both legs are at 45 degrees, so the first covers 0.15 / 0.50 of the path.
    const BEND: f32 = 0.3;
    if fraction <= BEND {
        ika::draw::polyline(&[start, start.lerp(turn, fraction / BEND)], false)
    } else {
        let tip = turn.lerp(end, (fraction - BEND) / (1. - BEND));
        ika::draw::polyline(&[start, turn, tip], false)
    }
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

pub fn clipped(rect: Rect, clip: Option<Rect>) -> Rect {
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
pub fn progress_bar(bounds: Rect, fraction: Option<f32>) -> Rect {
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

/// The slider thumb travels between its resting centers. Over the last
/// track radius the fill also covers the inset, reaching either rail end.
pub(crate) fn glass_slider(length: f32, inset: f32, fraction: f32, radius: f32) -> (f32, f32) {
    let travel = length - 2. * inset;
    if travel <= 0. {
        return (length * fraction, length * 0.5);
    }
    let ramp = radius.min(travel * 0.5);
    let value = travel * fraction;
    let leading = (1. - value / ramp).max(0.);
    let trailing = (1. - (travel - value) / ramp).max(0.);
    (value + inset * (1. - leading + trailing), inset + value)
}

/// A change in handle position stretches the lens along the rail,
/// then compresses it. Overlapping motions add during a reversal.
/// Sample elapsed time directly so the rebound is independent of frame rate.
pub(crate) struct JellyState {
    last_pos: f32,
    movements: Vec<(nori::animation::Instant, f32)>,
}

impl JellyState {
    pub fn new(pos: f32) -> Self {
        Self {
            last_pos: pos,
            movements: Default::default(),
        }
    }

    pub fn step(&mut self, pos: f32, now: nori::animation::Instant) -> (f32, bool) {
        let distance = (pos - self.last_pos).abs();
        if distance > 0.01 {
            self.last_pos = pos;
            self.movements.push((now, distance));
        }
        // Measured slider motion peaks at 100 ms, reverses at 300 ms
        // and settles by 600 ms. Use half-cosines with zero end velocity.
        let mut stretch = 0.;
        self.movements.retain(|&(start, delta)| {
            let elapsed = now.saturating_duration_since(start).as_secs_f32();
            if elapsed >= 0.60 {
                return false;
            }
            let (from, to, phase) = if elapsed < 0.10 {
                (0., 0.625, elapsed / 0.10)
            } else if elapsed < 0.30 {
                (0.625, -1., (elapsed - 0.10) / 0.20)
            } else {
                (-1., 0., (elapsed - 0.30) / 0.30)
            };
            let progress = 0.5 - 0.5 * (std::f32::consts::PI * phase).cos();
            stretch += delta * lerp(from, to, progress);
            true
        });
        (
            (stretch / 800.).clamp(-0.15, 0.10),
            !self.movements.is_empty(),
        )
    }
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

pub(crate) fn scroll_transform(viewport: Rect, stretch: f32) -> Affine2 {
    let anchor = if stretch > 0. {
        viewport.top()
    } else {
        viewport.bottom()
    };
    Affine2::from_scale_angle_translation(
        vec2(1., 1. + stretch.abs()),
        0.,
        vec2(0., -anchor * stretch.abs()),
    )
}

/// Material ButtonGroupDefaults.ExpandedRatio, limited by neighbor padding.
pub(crate) fn expand_segment(slots: &mut [Rect], index: usize, press: f32) {
    let last = slots.len() - 1;
    let neighbors = if index == 0 || index == last { 1. } else { 2. };
    let growth =
        (slots[index].width() * 0.15 / neighbors).min(crate::button::HORIZONTAL_PADDING) * press;
    if index > 0 {
        slots[index - 1].max.x -= growth;
        slots[index].min.x -= growth;
    }
    if index < last {
        slots[index + 1].min.x += growth;
        slots[index].max.x += growth;
    }
}
