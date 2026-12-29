use crate::canvas::{Affine2, Rect, Vec2, vec2};
use nori::animation::Instant;
use std::time::Duration;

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

pub fn progress_bar(bounds: Rect, fraction: Option<f32>) -> Rect {
    match fraction {
        Some(f) => Rect::from_min_size(bounds.min, vec2(bounds.width() * f, bounds.height())),
        None => progress_pulse(bounds, 0.25),
    }
}

pub(crate) fn progress_pulse(bounds: Rect, fraction: f32) -> Rect {
    let phase = (activity_elapsed().as_millis() % 2000) as f32 / 1000.;
    let width = bounds.width() * fraction;
    Rect::from_xywh(
        bounds.left() + (bounds.width() - width) * (1. - (phase - 1.).abs()),
        bounds.top(),
        width,
        bounds.height(),
    )
}

// AndroidX LinearIndeterminateProgressEasing and the two staggered sweeps.
fn emphasized_accelerate(t: f32) -> f32 {
    nori::animation::cubic_bezier(t, 0.3, 0., 0.8, 0.15)
}

pub(crate) fn progress_lines(fraction: Option<f32>, elapsed: Duration) -> [[f32; 2]; 2] {
    if let Some(f) = fraction {
        return [[0., f], [0., 0.]];
    }
    let ms = (elapsed.as_millis() % 1750) as f32;
    let line = |start: f32, duration: f32| {
        let edge =
            |delay: f32| emphasized_accelerate(((ms - start - delay) / duration).clamp(0., 1.));
        [edge(250.), edge(0.)]
    };
    // Draw left to right, with the second sweep behind the first.
    [line(650., 850.), line(0., 1000.)]
}

pub(crate) fn wave_amplitude(
    motion: &mut nori::animation::Transition,
    fraction: Option<f32>,
) -> f32 {
    use nori::animation::{Timing, Transition, cubic_bezier};
    let Some(f) = fraction else {
        *motion = Transition::new(1.);
        return 1.;
    };
    if f == 0. || f == 1. {
        *motion = Transition::default();
        return 0.;
    }
    // Material 3 flattens the ends of a determinate run over DurationLong2.
    let wavy = f > 0.1 && f < 0.95;
    let timing = Timing {
        duration: Duration::from_millis(500),
        easing: if wavy {
            |t| cubic_bezier(t as f32, 0.2, 0., 0., 1.) as f64
        } else {
            |t| emphasized_accelerate(t as f32) as f64
        },
    };
    motion.advance(Instant::now(), f64::from(wavy), timing);
    motion.value() as f32
}

/// Alternating quadratic half-waves. Trim the first and last curves before
/// stroking so the rounded caps follow the moving wave at both ends.
pub(crate) fn progress_wave(
    bounds: Rect,
    wavelength: f32,
    amplitude: f32,
    elapsed: Duration,
) -> ika::draw::Path {
    use lyon_path::{geom::QuadraticBezierSegment, math::point};
    let mut path = ika::draw::Path::builder();
    let step = wavelength * 0.5;
    let phase = elapsed.subsec_nanos() as f32 / 1_000_000_000.;
    let y = bounds.center().y;
    let mut x = bounds.left() - phase * wavelength;
    let mut offset = bounds.height() * amplitude;
    while x < bounds.right() {
        let next = x + step;
        if next > bounds.left() {
            let curve = QuadraticBezierSegment {
                from: point(x, y),
                ctrl: point(x + step * 0.5, y + offset),
                to: point(next, y),
            };
            let start = ((bounds.left() - x) / step).max(0.);
            let end = ((bounds.right() - x) / step).min(1.);
            let segment = curve.split_range(start..end);
            if x <= bounds.left() {
                path.begin(segment.from);
            }
            path.quadratic_bezier_to(segment.ctrl, segment.to);
        }
        x = next;
        offset = -offset;
    }
    path.end(false);
    path.build()
}

pub(crate) fn activity_elapsed() -> Duration {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed()
}

pub(crate) const SPOKES: f32 = 8.;

/// macOS ProgressView samples at 30 Hz, but the crossfade advances unevenly.
/// Positions measured from the spokes' relative opacity, in 1/256 turns.
pub(crate) fn radial_phase(elapsed: Duration) -> (f32, Duration) {
    const PHASE: [u8; 24] = [
        0, 10, 20, 30, 43, 56, 68, 78, 88, 99, 112, 125, 136, 146, 156, 166, 176, 186, 196, 206,
        216, 226, 236, 246,
    ];
    const TURN: u128 = Duration::from_millis(800).as_nanos();
    const STEPS: u128 = PHASE.len() as u128;
    let ticks = elapsed.as_nanos() % TURN * STEPS;
    let head = f32::from(PHASE[(ticks / TURN) as usize]) * (SPOKES / 256.);
    let wait = (TURN - ticks % TURN).div_ceil(STEPS);
    (head, Duration::from_nanos(wait as u64))
}

pub(crate) fn radial_alpha(head: f32, index: f32) -> f32 {
    // Fade over seven spokes and brighten over one. The measured dimmest
    // spoke is 8/70 as bright as the peak at the start of the turn.
    let age = (head - index).rem_euclid(SPOKES);
    let fade = (age / (SPOKES - 1.)).min(SPOKES - age);
    0.56 * lerp(1., 8. / 70., fade)
}

pub(crate) fn tooltip_bounds(
    viewport: Rect,
    anchor: Rect,
    size: Vec2,
    pointer: Option<Vec2>,
) -> Rect {
    let (size, x, below, above) = if let Some(point) = pointer {
        // At 2× NSToolTipPanel rounds out to whole points except within
        // 1/8 pt of an integral pointer coordinate. Include the panel inset.
        let point = Vec2::from_array(point.to_array().map(|p| {
            let aligned = p.round();
            if (p - aligned).abs() < 0.125 {
                aligned
            } else {
                p
            }
        }));
        let size = (size.round() + point.ceil() - point.floor()).min(viewport.size());
        let gap = 18.;
        (
            size,
            point.x.floor().min(viewport.right() - size.x - 1.),
            point.y.floor() + gap + 1.,
            point.y.ceil() - gap + 1.,
        )
    } else {
        (
            size,
            anchor.center().x - size.x / 2.,
            anchor.bottom() + 4.,
            anchor.top() - 4.,
        )
    };
    let y = if below + size.y <= viewport.bottom() {
        below
    } else {
        above - size.y
    };
    let origin = vec2(x, y);
    Rect::from_min_size(origin.min(viewport.max - size).max(viewport.min), size)
}

/// Over the outer 2% of the range SwiftUI blends full-width progress
/// into the thumb's inset travel, independently of rail thickness.
pub(crate) fn glass_slider(
    length: f32,
    inset: f32,
    fraction: f32,
    motion: HandleMotion,
    pixels: f32,
) -> (f32, f32) {
    let travel = length - 2. * inset;
    if travel <= 0. {
        return (length * fraction, length * 0.5);
    }
    let snap = |x: f32| (x * pixels).round() / pixels;
    let f = (fraction - motion.lag).clamp(0., 1.);
    let center = inset + travel * f;
    let ramp = (f.min(1. - f) / 0.02).min(1.);
    let fill = snap(lerp(length * f, center, ramp)).min(length);
    let position = if motion.lag == 0. {
        snap(center)
    } else {
        center
    };
    (fill, position - inset * motion.pivot)
}

#[derive(Clone, Copy, Default)]
pub(crate) struct HandleMotion {
    pub stretch: f32,
    pub lag: f32,
    pivot: f32,
}

// The switch's vertical strain is measured over 25 pt. Horizontal
// strain uses the resting width, with the same minimum on mini.
const SWITCH_SPAN: f32 = 25.;

impl HandleMotion {
    pub fn switch_transform(self, width: f32) -> (Vec2, f32) {
        let ratio = SWITCH_SPAN / width.max(SWITCH_SPAN);
        let scale = Vec2::ONE + vec2(ratio, -1.) * self.stretch;
        (scale, -0.5 * width * ratio * self.pivot)
    }
}

/// A change in handle position stretches the lens along the rail,
/// then compresses it. Overlapping motions add during a reversal.
/// Sample elapsed time directly so the rebound is independent of frame rate.
pub(crate) struct JellyState {
    last_fraction: f32,
    movements: Vec<(Instant, f32)>,
    release: Option<Rebound>,
    released_at: Option<Instant>,
    slider: Option<(Instant, nori_theme::GlassSliderMotion)>,
}

struct Rebound {
    start: Instant,
    deformation: Vec2,
    velocity: Vec2,
}

impl Rebound {
    // Successive release peaks retain 11.5% of the previous amplitude.
    fn sample(&self, now: Instant) -> (Vec2, Vec2) {
        let t = now.saturating_duration_since(self.start).as_secs_f32();
        let half_period = 0.266;
        let omega = std::f32::consts::PI / half_period;
        let decay = -0.115_f32.ln() / half_period;
        let (sin, cos) = (omega * t).sin_cos();
        let wave = (self.velocity + self.deformation * decay) / omega;
        let fade = (-decay * t).exp();
        let pose = (self.deformation * cos + wave * sin) * fade;
        let velocity = (wave * cos - self.deformation * sin) * (omega * fade) - pose * decay;
        (pose, velocity)
    }
}

impl JellyState {
    pub fn new(fraction: f32) -> Self {
        Self {
            last_fraction: fraction,
            movements: Vec::new(),
            release: None,
            released_at: None,
            slider: None,
        }
    }

    // Range units keep a resize from injecting a false drag impulse.
    pub fn update(&mut self, fraction: f32, now: Instant, dragging: bool) {
        let delta = fraction - self.last_fraction;
        // A host update after release establishes the next grab's baseline.
        self.last_fraction = fraction;
        if dragging && delta != 0. {
            self.movements.push((now, delta));
        }
    }

    pub fn release(&mut self, now: Instant, slider: bool) {
        if slider {
            // Only nonzero deltas are enqueued by update. A zero impulse
            // ends the drive in event order, even on a re-grab before paint.
            self.movements.push((now, 0.));
        } else {
            self.released_at = Some(now);
        }
    }

    pub fn step(&mut self, travel: f32, now: Instant, slider: bool) -> (HandleMotion, bool) {
        if slider {
            return self.slider_motion(travel, now);
        }
        if let Some(end) = self.released_at.take() {
            let (deformation, velocity) = self.switch_motion(travel, end);
            self.release = Some(Rebound {
                start: end,
                deformation,
                velocity,
            });
        }
        let (deformation, _) = self.switch_motion(travel, now);
        let pose = deformation.clamp(Vec2::splat(-0.15), vec2(0.10, 0.15));
        let motion = HandleMotion {
            stretch: pose.x,
            pivot: pose.y,
            lag: 0.,
        };
        (motion, !self.movements.is_empty() || self.release.is_some())
    }

    fn slider_motion(&mut self, travel: f32, now: Instant) -> (HandleMotion, bool) {
        if self.slider.is_none()
            && let Some(&(first, _)) = self.movements.first()
        {
            self.slider = Some((first, Default::default()));
        }
        let Some((origin, spring)) = self.slider.as_mut() else {
            return (HandleMotion::default(), false);
        };
        for (start, delta) in self.movements.drain(..) {
            spring.advance(start.saturating_duration_since(*origin), travel);
            if delta == 0. {
                spring.release();
            } else {
                spring.push(delta);
            }
        }
        spring.advance(now.saturating_duration_since(*origin), travel);
        let Some((pose, lag)) = spring.sample() else {
            self.slider = None;
            return (HandleMotion::default(), false);
        };
        (
            HandleMotion {
                stretch: pose.x,
                pivot: pose.y,
                lag,
            },
            true,
        )
    }

    fn switch_motion(&mut self, travel: f32, now: Instant) -> (Vec2, Vec2) {
        if self.release.as_ref().is_some_and(|r| {
            now.saturating_duration_since(r.start) >= std::time::Duration::from_millis(800)
        }) {
            self.release = None;
        }
        // X is the stretch. Y is the signed translation about the leading
        // edge. They respond in opposite directions during a reversal.
        let (mut deformation, mut velocity) = self
            .release
            .as_ref()
            .map_or((Vec2::ZERO, Vec2::ZERO), |r| r.sample(now));
        self.movements.retain(|&(start, delta)| {
            let Some(age) = now.checked_duration_since(start) else {
                return true;
            };
            let elapsed = age.as_secs_f32();
            let (peak, end) = (0.08, 0.50);
            if elapsed >= end {
                return false;
            }
            if self.release.as_ref().is_some_and(|r| start <= r.start) {
                return false;
            }
            let distance = delta.abs() * travel / SWITCH_SPAN;
            let (grow, squeeze) = (0.053 * distance, -0.042 * distance);
            let (from, to, t, duration) = if elapsed < peak {
                (0., grow, elapsed, peak)
            } else if elapsed < 0.30 {
                (grow, squeeze, elapsed - peak, 0.30 - peak)
            } else {
                (squeeze, 0., elapsed - 0.30, end - 0.30)
            };
            let phase = std::f32::consts::PI * t / duration;
            let axis = vec2(1., delta.signum());
            deformation += axis * lerp(from, to, 0.5 - 0.5 * phase.cos());
            velocity += axis * ((to - from) * std::f32::consts::FRAC_PI_2 * phase.sin() / duration);
            true
        });
        if self.release.as_ref().is_some_and(|r| {
            self.movements.is_empty() && r.deformation == Vec2::ZERO && r.velocity == Vec2::ZERO
        }) {
            self.release = None;
        }
        (deformation, velocity)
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

/// AppKit grows the alert past its resting size, then settles over the last
/// 40% of the sheet timeline. Dismissal shrinks linearly from the current size.
pub(crate) fn alert_zoom(size: Vec2, opened: f64, progress: f64) -> (Vec2, Vec2) {
    const PEAK: f64 = 0.6;
    let opening = if opened <= PEAK {
        0.9 + 0.12 * (0.2 + 0.8 * opened / PEAK).powi(3)
    } else {
        let t = (opened - PEAK) / (1. - PEAK);
        1. + 0.02 * (std::f64::consts::PI * 0.2 * t).cos() * (1. - t).powf(1.5)
    };
    let scale = if progress == opened {
        opening
    } else {
        0.9 + (opening - 0.9) * progress / opened
    };
    if scale == 1. {
        return (Vec2::ONE, Vec2::ZERO);
    }

    // AppKit snaps the entire window, including 75 pt of shadow on each
    // side. It rounds down unless within 1/8 pt of the next whole point.
    let snap = |x: f64| (x - 0.875).ceil();
    let [(sx, dx), (sy, dy)] = size.to_array().map(|length| {
        let window = f64::from(length) + 2. * 75.;
        let scaled = snap(window * scale);
        let offset = (scaled - window) * 0.5;
        ((scaled / window) as f32, (offset - snap(offset)) as f32)
    });
    (vec2(sx, sy), vec2(dx, dy))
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

/// Widen the safe pointer path from the source glyph to the popup's entire facing
/// edge. A narrow vertical strip loses diagonal movement toward a popup action.
#[cfg(feature = "lsp")]
pub(crate) fn approaching_hint(origin: Vec2, point: Vec2, popup: Rect) -> bool {
    let gap = origin.clamp(popup.min, popup.max) - origin;
    if gap == Vec2::ZERO {
        return popup.contains(point);
    }
    let axis = usize::from(gap.y.abs() >= gap.x.abs());
    let t = ((point[axis] - origin[axis]) / gap[axis]).clamp(0., 1.);
    Rect::from_min_max(origin.lerp(popup.min, t), origin.lerp(popup.max, t))
        .outset(Vec2::splat(6.))
        .contains(point)
}

/// Find space near a symbol without covering it or an existing editor popup.
#[cfg(feature = "lsp")]
pub(crate) fn hint_room(
    view: Rect,
    anchor: Rect,
    occupied: &[Rect],
    beside: bool,
    min: Vec2,
) -> Option<Rect> {
    let gap = Vec2::splat(4.);
    let mut rooms = vec![view];
    for obstacle in std::iter::once(anchor).chain(occupied.iter().copied().filter(|r| *r != anchor))
    {
        let obstacle = obstacle.outset(gap);
        let mut next = Vec::new();
        for room in rooms {
            if is_empty(clipped(room, Some(obstacle))) {
                next.push(room);
                continue;
            }
            let [mut above, mut below, mut left, mut right] = [room; 4];
            above.max.y = obstacle.top();
            below.min.y = obstacle.bottom();
            left.max.x = obstacle.left();
            right.min.x = obstacle.right();
            for candidate in [above, below, left, right] {
                if candidate.size().cmpge(min).all() && !next.contains(&candidate) {
                    next.push(candidate);
                }
            }
        }
        rooms = next;
    }
    let score = |room: &Rect| {
        let side = room.right() <= anchor.left() || room.left() >= anchor.right();
        let near = anchor.center().clamp(room.min, room.max);
        // Prefer the top for signatures and the side for completion details.
        let align = if side == beside { 1. } else { 0.65 };
        let distance = (near - near.clamp(anchor.min, anchor.max)).length();
        align * room.width().min(360.) * room.height().min(88.) / (1. + distance / 400.)
    };
    rooms
        .into_iter()
        .max_by(|a, b| score(a).total_cmp(&score(b)))
}

pub(crate) struct ToastMotion {
    pub scale: f32,
    pub slide: f32,
    pub opacity: f32,
    pub content: f32,
    pub animating: bool,
}

pub(crate) fn toast_motion(
    style: nori_theme::Style,
    elapsed: Duration,
    exit_elapsed: Option<Duration>,
) -> ToastMotion {
    use nori::animation::cubic_bezier;
    use nori_theme::Style;
    let exiting = exit_elapsed.is_some();
    let progress = |delay, duration| {
        exit_elapsed
            .unwrap_or(elapsed)
            .saturating_sub(Duration::from_millis(delay))
            .div_duration_f32(Duration::from_millis(duration))
            .min(1.)
    };
    match style {
        // AdwToastOverlay slides in, then shrinks and fades on dismissal.
        Style::Adwaita => {
            let t = progress(0, 300);
            let ease = cubic_bezier(t, 0.25, 0.1, 0.25, 1.);
            ToastMotion {
                scale: if exiting { 1. - 0.05 * ease } else { 1. },
                slide: if exiting { 0. } else { 1. - ease },
                opacity: if exiting { 1. - ease.powi(3) } else { 1. },
                content: 1.,
                animating: t < 1.,
            }
        }
        Style::LiquidGlass => {
            let (_, lift, animating) = open_exit_progress(
                nori_theme::GLASS_LIFT,
                nori_theme::GLASS_TRACK,
                Some(elapsed),
                exit_elapsed,
                0.,
            );
            let lift = lift as f32;
            ToastMotion {
                scale: lerp(0.94, 1., lift),
                slide: (1. - lift) * 0.25,
                opacity: lift.clamp(0., 1.),
                content: 1.,
                animating,
            }
        }
        // SystemUI ToastDefaultAnimation staggers the surface and foreground.
        Style::MaterialExpressive if exiting => {
            let t = progress(0, 250);
            ToastMotion {
                scale: 1. - 0.1 * cubic_bezier(t, 0.3, 0., 1., 1.),
                slide: 0.,
                opacity: 1. - progress(150, 100),
                content: 1. - progress(0, 166),
                animating: t < 1.,
            }
        }
        Style::MaterialExpressive => {
            let t = progress(0, 333);
            ToastMotion {
                scale: 0.9 + 0.1 * cubic_bezier(t, 0., 0., 0., 1.),
                slide: 0.,
                opacity: progress(0, 66),
                content: progress(50, 283),
                animating: t < 1.,
            }
        }
    }
}

// Color grading wheel & bipolar range helpers.
// Tight-frame RGB unit axes at 110 deg (R), -10 deg (G), -130 deg (B) in screen coords.
pub(crate) const WHEEL_AXIS_R: Vec2 = vec2(-0.342_020_14, -0.939_692_6);
pub(crate) const WHEEL_AXIS_G: Vec2 = vec2(0.984_807_7, 0.173_648_18);
pub(crate) const WHEEL_AXIS_B: Vec2 = vec2(-0.642_787_61, 0.766_044_44);

/// Clamp a 2D wheel point to the unit disc.
pub(crate) fn clamp_unit_disc(point: Vec2) -> Vec2 {
    let len = point.length();
    if len > 1. {
        point / len
    } else if len.is_finite() {
        point
    } else {
        Vec2::ZERO
    }
}

/// Convert an RGB triplet into `(unit_disc_point, master_average)` for a grading wheel.
pub(crate) fn rgb_to_wheel(rgb: [f32; 3], scale: f32) -> (Vec2, f32) {
    let master = (rgb[0] + rgb[1] + rgb[2]) / 3.;
    let dr = rgb[0] - master;
    let dg = rgb[1] - master;
    let db = rgb[2] - master;
    let raw = (WHEEL_AXIS_R * dr + WHEEL_AXIS_G * dg + WHEEL_AXIS_B * db)
        * (2. / (3. * scale.max(f32::EPSILON)));
    (clamp_unit_disc(raw), master)
}

/// Reconstruct an RGB triplet from `(unit_disc_point, master_average)` and clamp to `[min, max]`.
pub(crate) fn wheel_to_rgb(point: Vec2, master: f32, scale: f32, min: f32, max: f32) -> [f32; 3] {
    let p = clamp_unit_disc(point);
    [
        (master + scale * p.dot(WHEEL_AXIS_R)).clamp(min, max),
        (master + scale * p.dot(WHEEL_AXIS_G)).clamp(min, max),
        (master + scale * p.dot(WHEEL_AXIS_B)).clamp(min, max),
    ]
}

/// Sample the display RGB hue color at a 2D point inside the grading color wheel.
pub(crate) fn wheel_puck_color(point: Vec2, neutral: panko::Color) -> panko::Color {
    let p = clamp_unit_disc(point);
    let r = p.length();
    if r <= 1e-4 {
        return neutral;
    }
    let dir = p / r;
    let c = [
        dir.dot(WHEEL_AXIS_R),
        dir.dot(WHEEL_AXIS_G),
        dir.dot(WHEEL_AXIS_B),
    ];
    let lo = c[0].min(c[1]).min(c[2]);
    let hi = c[0].max(c[1]).max(c[2]);
    let span = (hi - lo).max(1e-4);
    let hue = panko::Color::new(
        (c[0] - lo) / span,
        (c[1] - lo) / span,
        (c[2] - lo) / span,
        1.,
    );
    neutral.lerp(hue, r.powf(0.85) * 0.85)
}

/// Map a value in `[min, max]` with center `neutral` to a normalized slider fraction `[0, 1]`
/// where `neutral` sits at `0.5`.
pub(crate) fn centered_to_fraction(value: f32, min: f32, neutral: f32, max: f32) -> f32 {
    let v = value.clamp(min, max);
    if v <= neutral {
        let span = (neutral - min).max(f32::EPSILON);
        0.5 * ((v - min) / span)
    } else {
        let span = (max - neutral).max(f32::EPSILON);
        0.5 + 0.5 * ((v - neutral) / span)
    }
    .clamp(0., 1.)
}

/// Inverse of `centered_to_fraction`.
pub(crate) fn fraction_to_centered(fraction: f32, min: f32, neutral: f32, max: f32) -> f32 {
    let t = fraction.clamp(0., 1.);
    if t <= 0.5 {
        lerp(min, neutral, t * 2.)
    } else {
        lerp(neutral, max, (t - 0.5) * 2.)
    }
}

fn srgb_channel_to_linear(c: f32) -> f32 {
    let c = c.clamp(0., 1.);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

const WB_R_SLOPE: f32 = 0.36;
const WB_B_SLOPE: f32 = 0.36;
const WB_G_SLOPE: f32 = 0.30;

/// Relative RGB gains for `(kelvin, tint)` around 5600 K neutral across the full 2000–15000 K range.
pub fn kelvin_tint_gains(kelvin: f32, tint: f32) -> [f32; 3] {
    let kelvin = if kelvin.is_finite() {
        kelvin.clamp(2000., 15000.)
    } else {
        5600.
    };
    let tint = if tint.is_finite() {
        tint.clamp(-100., 100.)
    } else {
        0.
    };
    let k = (kelvin - 5600.) / 5600.;
    let r = (1. + k * WB_R_SLOPE).max(0.2);
    let b = (1. - k * WB_B_SLOPE).max(0.2);
    let g = (1. - (tint / 100.) * WB_G_SLOPE).max(0.2);
    let norm = (0.2126 * r + 0.7152 * g + 0.0722 * b).max(1e-4);
    [r / norm, g / norm, b / norm]
}

/// Compute `(kelvin, tint)` that neutralizes a sampled sRGB color `[r, g, b]` to gray.
pub(crate) fn white_balance_from_srgb(srgb: [f32; 3]) -> (f32, f32) {
    if !srgb.iter().all(|c| c.is_finite()) {
        return (5600.0, 0.0);
    }
    let lr = srgb_channel_to_linear(srgb[0]).max(0.02);
    let lg = srgb_channel_to_linear(srgb[1]).max(0.02);
    let lb = srgb_channel_to_linear(srgb[2]).max(0.02);
    let target_rb = (lb / lr).clamp(0.25, 4.0);
    let k_min = (2000.0 - 5600.0) / 5600.0;
    let k_max = (15000.0 - 5600.0) / 5600.0;
    let k = ((target_rb - 1.0) / (WB_R_SLOPE + WB_B_SLOPE * target_rb)).clamp(k_min, k_max);
    let kelvin = (5600.0 * (1.0 + k)).clamp(2000.0, 15000.0);
    let r_gain = (1.0 + k * WB_R_SLOPE).max(0.2);
    let b_gain = (1.0 - k * WB_B_SLOPE).max(0.2);
    let g_target = 0.5 * (lr * r_gain + lb * b_gain) / lg;
    let tint = ((1.0 - g_target) / WB_G_SLOPE * 100.0).clamp(-100.0, 100.0);
    (kelvin, tint)
}
