use super::{Style, Timing};
use panko::Vec2;
use std::time::Duration;

/// The desktop period and idle timeout apply to Adwaita. Disabling
/// blinking through either setting keeps the caret steady in every theme.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CursorBlink {
    pub style: Style,
    pub period: Duration,
    pub timeout: Duration,
}

impl Default for CursorBlink {
    fn default() -> Self {
        Self {
            style: Style::Adwaita,
            period: Duration::from_millis(1200),
            timeout: Duration::from_secs(10),
        }
    }
}

impl CursorBlink {
    /// Opacity and time until the next change. Zero requests the next frame.
    pub fn sample(self, elapsed: Duration, after_edit: bool) -> (f32, Option<Duration>) {
        if self.period.is_zero() || self.timeout.is_zero() {
            return (1., None);
        }
        // Each step holds its opacity until the given microsecond in the cycle.
        let steps: &[(u64, f32)] = match self.style {
            Style::Adwaita => return self.gtk_blink(elapsed, after_edit),
            // AOSP Editor.shouldRenderCursor, default 500 ms blink interval.
            Style::MaterialExpressive => &[(500_000, 1.), (1_000_000, 0.)],
            // macOS OpacityCaretAnimator keyframes, including the 37.5 ms steps.
            Style::LiquidGlass => &[
                (537_500, 1.),
                (575_000, 0.75),
                (612_500, 0.5),
                (650_000, 0.25),
                (887_500, 0.),
                (925_000, 0.25),
                (962_500, 0.5),
                (1_000_000, 0.75),
            ],
        };
        let phase = Duration::new(0, elapsed.subsec_nanos());
        let &(end, alpha) = steps
            .iter()
            .find(|&&(end, _)| Duration::from_micros(end) > phase)
            .unwrap();
        (alpha, Some(Duration::from_micros(end) - phase))
    }

    // GtkText.compute_blink and add_blink_timeout delay the cycle after edits.
    fn gtk_blink(self, elapsed: Duration, after_edit: bool) -> (f32, Option<Duration>) {
        if elapsed >= self.timeout {
            return (1., None);
        }
        let delay = if after_edit {
            self.period / 2
        } else {
            Duration::ZERO
        };
        let quarter = self.period / 4;
        let next = |time: Duration| Some(time.min(self.timeout - elapsed));
        if elapsed < delay {
            return (1., next(delay - elapsed + quarter));
        }
        let ticks = (elapsed - delay).as_nanos() % self.period.as_nanos();
        let phase = ticks as f32 / self.period.as_nanos() as f32;
        let remaining = |end: f32| next(self.period.mul_f32((end - phase).max(0.)));
        match phase {
            p if p < 0.25 => (1., remaining(0.25)),
            p if p < 0.5 => (2. - 4. * p, Some(Duration::ZERO)),
            p if p < 0.75 => (0., remaining(0.75)),
            p => (4. * p - 3., Some(Duration::ZERO)),
        }
    }
}

// AdwDialog AUTO breakpoints, min natural width and AdwBottomSheet top padding.
pub(super) fn adwaita_bottom_sheet(window: Vec2, natural: Vec2, requested: bool) -> Option<Vec2> {
    if !requested && window.x > 450. && window.y > 360. {
        return None;
    }
    let top = 30. + (120. - 30.) * (window.y - 720.).max(0.) / (1440. - 720.);
    Some(Vec2::new(
        natural.x.max(360.).min(window.x),
        natural.y.min((window.y - top.floor()).max(0.)),
    ))
}

// Use Android's compact window classes and BottomSheetDefaults.SheetMaxWidth.
pub(super) fn material_bottom_sheet(window: Vec2, natural: Vec2, requested: bool) -> Option<Vec2> {
    (requested || window.x < 600. || window.y < 480.)
        .then(|| Vec2::new(window.x.min(640.), window.y.min(natural.y)))
}

fn accelerate_decelerate(t: f64) -> f64 {
    f64::from(panko_interpolation::ease_in_out_sine(t as f32))
}

// SwipeRefreshLayout uses DecelerateInterpolator(2) for the return
// and the default accelerate-decelerate curve for the opaque scale-down.
pub(super) const SWIPE_REFRESH: crate::SwipeRefresh = crate::SwipeRefresh {
    drag_rate: 0.5,
    settle: Timing {
        duration: Duration::from_millis(200),
        easing: |t| 1. - (1. - t).powi(4),
    },
    scale_down: Timing {
        duration: Duration::from_millis(150),
        easing: accelerate_decelerate,
    },
};

// AndroidX SwitchCompat ObjectAnimator and MaterialSwitch's pressed vector.
pub(super) const SWITCH_SLIDE: Timing = Timing {
    duration: Duration::from_millis(250),
    easing: accelerate_decelerate,
};
pub(super) const SWITCH_PRESS: Timing = Timing {
    duration: Duration::from_millis(100),
    easing: |t| f64::from(panko_interpolation::cubic_bezier(t as f32, 0.2, 0., 0., 1.)),
};

// Material 3 Expressive's Fast Spatial and Fast Effects springs. The time
// window lets Nori retire the animation after the spring has settled.
const SPATIAL_DURATION: Duration = Duration::from_millis(450);
const EFFECTS_DURATION: Duration = Duration::from_millis(150);

pub(super) const FAST_SPATIAL: Timing = Timing {
    duration: SPATIAL_DURATION,
    easing: |progress| {
        damped_response(
            SPATIAL_DURATION.as_secs_f64() * progress,
            800.0_f64.sqrt(),
            0.6,
        )
    },
};

pub(super) const FAST_EFFECTS: Timing = Timing {
    duration: EFFECTS_DURATION,
    easing: |progress| {
        let phase = 3800.0_f64.sqrt() * EFFECTS_DURATION.as_secs_f64() * progress;
        critical(phase)
    },
};

// SettingsLib SPA AnimatedNavGraphBuilder.slideOutEffect uses FastOutSlowIn.
pub(super) const MATERIAL_PAGE: Timing = Timing {
    duration: Duration::from_millis(300),
    easing: |t| {
        f64::from(panko_interpolation::cubic_bezier(
            t as f32, 0.4, 0., 0.2, 1.,
        ))
    },
};

// AdwNavigationView uses a critically damped unit mass with stiffness
// 1000. At 300 ms the remaining displacement is below 0.001.
pub(super) const NAVIGATION: Timing = Timing {
    duration: Duration::from_millis(300),
    easing: |t| critical(t * 0.3 * 1000_f64.sqrt()),
};

// Crisp critically-damped edge overshoot decay (~240ms to <1px, ~360ms to <0.1px).
pub const OVERSHOOT_MAX_DISTANCE: f64 = 100.;
pub const OVERSHOOT_VISIBLE_DISTANCE: f64 = 0.1;
pub fn overshoot_distance(distance: f64, elapsed: Duration) -> f64 {
    distance * (1. - critical(22. * elapsed.as_secs_f64()))
}
pub(super) const REBOUND: Timing = Timing {
    duration: Duration::from_millis(380),
    easing: |t| critical(22. * 0.38 * t),
};

// The native switch shares a damped response between travel and
// collapse on a click. Preserve the small overshoot before settling.
pub(crate) const GLASS_SWITCH: Timing = Timing {
    duration: Duration::from_millis(650),
    easing: |t| {
        glass_progress(
            GLASS_SWITCH.duration.mul_f64(t),
            Duration::from_millis(470),
            0.7,
        )
    },
};
pub const GLASS_DRAIN: Timing = Timing {
    duration: Duration::from_millis(290),
    easing: smoothstep,
};
pub const GLASS_TRACK: Timing = Timing {
    duration: Duration::from_millis(240),
    easing: |t| {
        f64::from(panko_interpolation::cubic_bezier(
            t as f32, 0.28, 0.58, 0.45, 1.,
        ))
    },
};
// The 12 frames of lift and drag release at 60 Hz follow ease-in-out.
pub const SWITCH_LIFT: Timing = Timing {
    duration: Duration::from_millis(200),
    easing: ease_in_out,
};

pub(crate) fn ease_in_out(t: f64) -> f64 {
    f64::from(panko_interpolation::cubic_bezier(
        t as f32, 0.42, 0., 0.58, 1.,
    ))
}

const SLIDER_DAMPING: f64 = 0.75;

// Slider lift and collapse use the same 300 Hz integrator as button
// feedback. The measured first five ticks reach 6.124% of full lift.
pub const GLASS_LIFT: Timing = Timing {
    duration: GLASS_LIFT_SETTLE,
    easing: |t| glass_progress(GLASS_LIFT_SETTLE.mul_f64(t), GLASS_PERIOD, SLIDER_DAMPING),
};

/// Uninterrupted lift from rest. For interactive controls use GlassSliderLift.
pub const GLASS_LIFT_IN: Timing = Timing {
    duration: GLASS_LIFT_SETTLE.saturating_add(SLIDER_START),
    easing: |t| {
        glass_progress(
            GLASS_LIFT_IN
                .duration
                .mul_f64(t)
                .saturating_sub(SLIDER_START),
            GLASS_PERIOD,
            SLIDER_DAMPING,
        )
    },
};

/// Native cap opacity and face size usually follow the same spring.
/// The size can settle earlier, so a late re-grab restarts growth
/// from rest while the opacity still carries momentum.
#[derive(Default)]
pub struct GlassSliderLift {
    opacity: LiftSpring,
    face: Option<LiftSpring>,
    rail: LiftSpring,
}

impl GlassSliderLift {
    pub fn retarget(&mut self, pressed: bool, elapsed: Duration) -> bool {
        if self.opacity.pressed == pressed {
            return false;
        }
        let current = self.face.as_ref().unwrap_or(&self.opacity);
        // Layer traces show the transform settling around tick 40.
        // Once it has settled, the next transform starts ten ticks
        // behind an opacity reversal that is still in flight.
        let settled = current.face_settled(elapsed);
        let interrupted = self.opacity.retarget(pressed, elapsed, settled);
        // The rail starts fading on release even if the cap hasn't moved
        // yet. Carry the velocity at input time across a quick re-grab.
        self.rail = LiftSpring {
            initial: self.rail.state(elapsed),
            pressed,
            delay: if pressed && !interrupted {
                SLIDER_START
            } else {
                Duration::ZERO
            },
            lead: glass_duration(5),
            presented: Duration::ZERO,
        };
        if !interrupted {
            self.face = None;
        } else if settled {
            self.face = Some(LiftSpring {
                initial: (f64::from(!pressed), 0.),
                delay: self.opacity.delay + glass_duration(10),
                ..self.opacity
            });
        } else if let Some(face) = &mut self.face {
            face.retarget(pressed, elapsed, settled);
        }
        true
    }

    pub fn sample(&mut self, elapsed: Duration) -> (f32, f32, f32, bool) {
        let (rail, fading) = self.rail.sample(elapsed);
        // Core Animation interpolates the rail's background alpha and
        // opacity together. Its slight overshoot is visible on the fill.
        let base = GLASS_INACTIVE_ALPHA / GLASS_RAIL_ALPHA;
        let fill = rail.max(0.) * (base + (1. - base) * rail);
        let (lift, running) = self.opacity.sample(elapsed);
        let (growth, resizing) = self
            .face
            .as_mut()
            .map_or((lift, false), |face| face.sample(elapsed));
        let face = self.face.as_ref().unwrap_or(&self.opacity);
        let settled = face.face_settled(elapsed);
        let growth = if settled {
            f32::from(face.pressed)
        } else {
            growth.clamp(0., 1.)
        };
        (
            lift.clamp(0., 1.),
            growth,
            fill,
            running || fading || (!settled && resizing),
        )
    }
}

#[derive(Default)]
struct LiftSpring {
    initial: (f64, f64),
    pressed: bool,
    delay: Duration,
    lead: Duration,
    presented: Duration,
}

impl LiftSpring {
    fn face_settled(&self, elapsed: Duration) -> bool {
        glass_ticks(elapsed.max(self.presented).saturating_sub(self.delay)) >= 40
    }

    fn state(&self, elapsed: Duration) -> (f64, f64) {
        let target = f64::from(self.pressed);
        let time = elapsed.saturating_sub(self.delay);
        if time >= GLASS_LIFT_SETTLE || self.initial == (target, 0.) {
            (target, 0.)
        } else {
            glass_spring(
                self.initial,
                target,
                time,
                phase_per_tick(GLASS_PERIOD),
                SLIDER_DAMPING,
            )
        }
    }

    fn retarget(&mut self, pressed: bool, elapsed: Duration, settled: bool) -> bool {
        // Do not rewind a pose already submitted for display or spend
        // its presentation lead twice when input arrives between paints.
        let target = (f64::from(self.pressed), 0.);
        let interrupted = self.initial != target && elapsed < GLASS_LIFT_SETTLE;
        self.initial = self.state(elapsed.max(self.presented));
        // Fit to paired 2×, 60 Hz captures in 300 Hz simulation ticks.
        // Cold press and idle release start five and eight ticks after paint.
        // Reversals continue the in-flight sample, with the remaining
        // presentation lead deducted even across multiple input events.
        if interrupted {
            self.presented = self.presented.saturating_sub(elapsed);
            // After the transform retires, the next input sees only
            // the display queue, not the preceding reversal's forecast.
            if settled {
                self.presented = self.presented.min(glass_duration(7));
            }
            self.delay = self.presented;
            self.lead = glass_duration(if pressed { 20 } else { 17 });
        } else {
            // A release with a frame still queued starts about one
            // refresh earlier than one after the renderer went idle.
            let queued = self.presented.saturating_sub(elapsed) >= glass_duration(5);
            self.presented = Duration::ZERO;
            self.delay = glass_duration(if pressed {
                14
            } else if queued {
                12
            } else {
                17
            });
            self.lead = glass_duration(9);
        }
        self.pressed = pressed;
        interrupted
    }

    fn sample(&mut self, elapsed: Duration) -> (f32, bool) {
        self.presented = self.presented.max(elapsed.saturating_add(self.lead));
        let state = self.state(self.presented);
        (state.0 as f32, state != (f64::from(self.pressed), 0.))
    }
}

fn glass_progress(elapsed: Duration, period: Duration, damping: f64) -> f64 {
    glass_spring((0., 0.), 1., elapsed, phase_per_tick(period), damping).0
}

pub(super) const GLASS_RAIL_ALPHA: f32 = 25. / 255.;
pub(super) const GLASS_INACTIVE_ALPHA: f32 = 12. / 255.;

/// Core Animation composites each continuous mask independently. A flat
/// fill with the same center color leaves the curved ends too transparent.
/// The pressed overlay's opacity multiplier can exceed one during slider overshoot.
pub fn glass_track_layers(
    neutral: panko::Color,
    accent: panko::Color,
    active: bool,
    opacity: f32,
) -> [panko::Color; 4] {
    let pressed = neutral.alpha_multiply(opacity);
    if active {
        [
            accent,
            neutral.alpha_multiply(accent.a),
            accent.alpha_multiply(0.75),
            pressed,
        ]
    } else {
        [neutral, accent, panko::Color::TRANSPARENT, pressed]
    }
}

/// Flatten an active switch track for consumers without layered masks.
pub fn glass_switch_track(
    palette: crate::Palette,
    off: panko::Color,
    lift: f32,
    position: f32,
) -> panko::Color {
    let accent = palette.primary.alpha_multiply(position.clamp(0., 1.));
    glass_track_layers(off, accent, true, lift.clamp(0., 1.))
        .into_iter()
        .fold(off.alpha_multiply(1. - accent.a), |dst, src| {
            src.blend_over::<false>(dst, panko::LayerBlendMode::Normal, src.a)
        })
}

// Apple Liquid Glass interactive spring (slight tactile bounce on press/release).
pub(crate) const APPLE_SPRING: Timing = Timing {
    duration: Duration::from_millis(380),
    easing: |t| damped_response(0.38 * t, 22.0, 0.72),
};

// Apple NSScrollView/UIScrollView elastic rubber-band spring-back (critically damped, smooth).
pub(crate) const APPLE_REBOUND: Timing = Timing {
    duration: Duration::from_millis(400),
    easing: |t| critical(16.0 * 0.40 * t),
};

/// Apple UIScrollView/NSScrollView asymptotic rubber-band resistance curve.
pub fn rubber_band(pull: f32, limit: f32, coefficient: f32) -> f32 {
    let d = pull.abs();
    let c = coefficient.max(0.01);
    let max = limit.max(1.0);
    ((c * d * max) / (max + c * d)).copysign(-pull)
}

/// Inverse of [`rubber_band`], recovering the pull distance for an active displacement.
pub fn rubber_band_inverse(overscroll: f32, limit: f32, coefficient: f32) -> f32 {
    if overscroll == 0.0 {
        return 0.0;
    }
    let c = coefficient.max(0.01);
    let max = limit.max(1.0);
    let y = overscroll.abs().min(max * 0.98);
    ((y * max) / (c * (max - y))).copysign(-overscroll)
}

/// Time to peak for [`edge_bounce`] (`1 / EDGE_BOUNCE_OMEGA`).
pub const EDGE_BOUNCE_PEAK: Duration = Duration::from_millis(68);
const EDGE_BOUNCE_OMEGA: f32 = 14.5;

/// Critically damped impulse response for momentum impacting a scroll boundary.
/// `velocity` is signed logical px/s (positive at top edge, negative at bottom edge).
pub fn edge_bounce(velocity: f32, limit: f32, coefficient: f32, elapsed: Duration) -> f32 {
    let t = elapsed.as_secs_f32();
    let raw = velocity * t * (-EDGE_BOUNCE_OMEGA * t).exp();
    rubber_band(-raw, limit, coefficient)
}

/// Native glass buttons and toolbar groups gain 2.5 pt across all control sizes.
const GLASS_PRESS_GROWTH: f32 = 2.5;

// The presentation layer retires the transform before the contact light.
// A quick tap can leave the light with enough velocity to outlast a long hold.
const GLASS_PERIOD: Duration = Duration::from_millis(250);
const GLASS_LIFT_SETTLE: Duration = Duration::from_millis(350);
pub const GLASS_PRESS_SETTLE: Duration = Duration::from_millis(860);

const GLASS_HZ: u32 = 300;

fn phase_per_tick(period: Duration) -> f64 {
    std::f64::consts::TAU / (period * GLASS_HZ).as_secs_f64()
}

const SLIDER_PHASE: f64 = std::f64::consts::FRAC_1_SQRT_2;
const SLIDER_SETTLE: Duration = Duration::from_millis(150);
const SLIDER_START: Duration = glass_duration(4);

const fn glass_duration(ticks: u32) -> Duration {
    Duration::from_nanos(ticks as u64 * 1_000_000_000 / GLASS_HZ as u64)
}

/// Residual fraction of a slider step. LiftLayer travels 78.9529% in five
/// ticks and 97.2041% in ten, independently of control size and lift.
pub fn glass_slider_lag(elapsed: Duration) -> f32 {
    if elapsed >= SLIDER_SETTLE {
        return 0.;
    }
    glass_spring((1., 0.), 0., elapsed, SLIDER_PHASE, 1.).0 as f32
}

fn spring_tick(state: &mut (f64, f64), target: f64, phase: f64, damping: f64) {
    let (x, velocity) = state;
    *x += *velocity;
    *velocity += phase * phase * (target - *x) - 2. * damping * phase * *velocity;
}

fn glass_ticks(elapsed: Duration) -> u32 {
    (elapsed.as_secs_f64() * f64::from(GLASS_HZ)).round() as u32
}

/// Deformation and pivot of the moving slider face, in units of its resting size.
#[derive(Default)]
pub struct GlassSliderMotion {
    tick: u32,
    changed: Option<u32>,
    tracking: bool,
    lag: (f64, f64),
    drive: [Vec2; 3],
    stretch: (f64, f64),
    pivot: (f64, f64),
}

impl GlassSliderMotion {
    pub fn push(&mut self, delta: f32) {
        // LiftLayer accepts a retarget for about 155 ms after a tracking
        // sample and 185 ms after a start from rest. Coalesce samples
        // received before the pending step without restarting its clock.
        if self.changed.is_none_or(|start| self.tick > start) {
            self.tracking = self.changed.is_some_and(|start| {
                self.tick - start <= glass_ticks(SLIDER_SETTLE) + if self.tracking { 2 } else { 8 }
            });
            self.changed = Some(if self.tracking {
                self.tick
            } else {
                self.tick.saturating_add(3)
            });
        }
        self.lag.0 += f64::from(delta);
        // Stretch follows total travel. Pivot changes sign on reversal.
        self.drive[0] += Vec2::new(delta.abs(), delta);
    }

    pub fn release(&mut self) {
        self.drive = Default::default();
    }

    /// Elapsed time is measured from the first event, including when
    /// several input samples arrive before the next paint.
    pub fn advance(&mut self, elapsed: Duration, travel: f32) {
        let end = glass_ticks(elapsed);
        if end <= self.tick {
            return;
        }
        let Some(start) = self
            .changed
            .filter(|&start| end.saturating_sub(start) < GLASS_HZ)
        else {
            *self = Self {
                tick: end,
                ..Self::default()
            };
            return;
        };
        // Fit to LiftLayer and CASDFElementLayer step responses over 4–220 pt.
        // Each movement contributes u(1-u) exp(-2u) at normalized age u.
        // Integrate their sum before saturation so coalescing a drag does
        // not independently saturate every input sample.
        const CROSSING: Duration = Duration::from_millis(94);
        const LIMIT: f32 = 0.168;
        const GAIN: f32 = 0.049;
        let step = 1. / (CROSSING * GLASS_HZ).as_secs_f32();
        let decay = (-2. * step).exp();
        let phase = phase_per_tick(Duration::from_millis(444));
        let [mass, first, second] = &mut self.drive;
        // The fitted response starts 5 ms into the drive.
        let mid = Duration::from_millis(5).div_duration_f32(CROSSING);
        let gain = (-2. * mid).exp() * GAIN * travel / LIMIT;
        for tick in self.tick..end {
            if tick >= start {
                spring_tick(&mut self.lag, 0., SLIDER_PHASE, 1.);
            }
            // Track the first two moments of the decaying impulse train.
            let force = (*first * (1. - 2. * mid) - *second + *mass * (mid * (1. - mid))) * gain;
            let target = |x: f32| f64::from(LIMIT * x.tanh());
            spring_tick(&mut self.stretch, target(force.x), phase, 0.554);
            spring_tick(&mut self.pivot, target(force.y), phase, 0.554);
            *second = (*second + (*first * 2. + *mass * step) * step) * decay;
            *first = (*first + *mass * step) * decay;
            *mass *= decay;
        }
        self.tick = end;
    }

    pub fn sample(&self) -> Option<(Vec2, f32)> {
        let age = self.tick.saturating_sub(self.changed?);
        let lag = if age >= glass_ticks(SLIDER_SETTLE) {
            0.
        } else if self.tracking {
            // A live position spring is already updating at the next
            // display sample. Predict one refresh without advancing input.
            glass_spring(self.lag, 0., glass_duration(5), SLIDER_PHASE, 1.).0 as f32
        } else {
            self.lag.0 as f32
        };
        Some((Vec2::new(self.stretch.0 as f32, self.pivot.0 as f32), lag))
    }
}

/// Integrate the sampled macOS spring at its native 300 Hz, independent of
/// display refresh. Velocity is measured in displacement per simulation tick.
fn glass_spring(
    mut state: (f64, f64),
    target: f64,
    elapsed: Duration,
    phase: f64,
    damping: f64,
) -> (f64, f64) {
    for _ in 0..glass_ticks(elapsed.min(GLASS_PRESS_SETTLE)) {
        spring_tick(&mut state, target, phase, damping);
    }
    state
}

/// Position and velocity at a change of direction. A new press can
/// interrupt the release of this surface without resetting either spring.
#[derive(Clone, Copy, Default)]
pub struct GlassMotion {
    lift: (f64, f64),
    light: (f64, f64),
}

const GLASS_FADE: Duration = Duration::from_millis(500);

impl GlassMotion {
    pub fn advance(self, pressed: bool, elapsed: Duration) -> Self {
        let target = f64::from(pressed);
        let period = if pressed {
            Duration::from_millis(100)
        } else {
            GLASS_FADE
        };
        Self {
            lift: glass_spring(
                self.lift,
                target,
                elapsed,
                phase_per_tick(GLASS_PERIOD),
                0.629,
            ),
            light: glass_spring(self.light, target, elapsed, phase_per_tick(period), 1.),
        }
    }

    pub fn sample(self, width: f32, pressed: bool, elapsed: Duration) -> (f32, f32, f32, bool) {
        let scale = |x: f64| 1. + GLASS_PRESS_GROWTH * x as f32 / width.max(1.);
        if pressed && elapsed >= GLASS_LIFT_SETTLE {
            return (scale(1.), 1., 1., false);
        }
        if elapsed >= GLASS_PRESS_SETTLE {
            return (1., 0., 1., false);
        }
        let motion = self.advance(pressed, elapsed);
        let size = if elapsed < GLASS_LIFT_SETTLE {
            scale(motion.lift.0)
        } else {
            1.
        };
        // The local light expands from rest on each release.
        let spread = if pressed {
            1.
        } else {
            glass_spring((1., 0.), 4., elapsed, phase_per_tick(GLASS_FADE), 1.).0 as f32
        };
        (size, motion.light.0 as f32, spread, true)
    }
}

impl crate::RefreshIndicator {
    /// UIRefreshControl reserves this much free pan before applying resistance,
    /// independent of the wheel size used for painting.
    pub const FREE_PULL: f32 = 60.;

    /// Across 300 and 402 pt widths the trigger scales with viewport height
    /// down to 372 pt. Reveal starts at the first tracked pan sample, while
    /// activation uses absolute displacement from the content edge.
    pub fn pull_progress(viewport: f32, origin: f32, distance: f32) -> f32 {
        let threshold = viewport.max(372.) * (225. / 1136.);
        if distance >= threshold {
            1.
        } else {
            ((distance - origin) / threshold).max(0.)
        }
    }

    /// UIRefreshControl shrinks the replicator as the inset collapses.
    pub const DISMISS: Timing = Timing {
        duration: Duration::from_millis(300),
        easing: ease_in_out,
    };

    /// Measured from UIRefreshControl spring stiffness across nine pulls.
    /// Programmatic activation has no pan and uses stiffness 5.
    pub fn turn(elapsed: Duration, speed: f32) -> f32 {
        if elapsed >= Duration::from_secs(4) {
            return 1.;
        }
        let stiffness = (f64::from(speed) * (29. / 600.)).max(5.);
        critical(stiffness.sqrt() * elapsed.as_secs_f64()) as f32
    }
}

/// Programmatic activation or the separate dismissal turn.
pub fn refresh_spin_progress(elapsed: Duration, exiting: bool) -> f32 {
    if exiting {
        crate::RefreshIndicator::DISMISS.sample(0., 1., elapsed).0 as f32
    } else {
        crate::RefreshIndicator::turn(elapsed, 0.)
    }
}

fn smoothstep(t: f64) -> f64 {
    t * t * (3. - 2. * t)
}

/// AOSP SettingsLib/Spa AnimatedNavGraphBuilder.kt for Settings pages.
/// AndroidX Material3 NavigationTransitions.kt for peer sections and predictive Back.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MaterialNavigation {
    Forward,
    Backward,
    FadeThrough,
}

#[derive(Clone, Copy)]
pub struct PagePose {
    pub offset: Vec2,
    pub scale: f32,
    pub opacity: f32,
    pub veil: f32,
}

impl PagePose {
    const REST: Self = Self {
        offset: Vec2::ZERO,
        scale: 1.,
        opacity: 1.,
        veil: 0.,
    };

    fn towards(self, target: Self, t: f32) -> Self {
        Self {
            offset: self.offset.lerp(target.offset, t).round(),
            scale: self.scale + (target.scale - self.scale) * t,
            opacity: self.opacity + (target.opacity - self.opacity) * t,
            veil: self.veil + (target.veil - self.veil) * t,
        }
    }
}

impl MaterialNavigation {
    // Material3 HorizontalSharedAxisNavigationTransitions.predictiveBackTransform
    // and FadeThroughNavigationTransitions.predictiveBackTransform, in device pixels.
    pub fn preview(
        self,
        size: Vec2,
        density: f32,
        progress: f32,
        right: bool,
        delta_y: f32,
    ) -> [PagePose; 2] {
        // At gesture start the current page covers the entire parent.
        // Rasterize just that layer before the first reveal.
        if progress == 0. {
            return [
                PagePose::REST,
                PagePose {
                    opacity: 0.,
                    ..PagePose::REST
                },
            ];
        }
        let shrink = 0.15 * progress;
        let half = size.y / 2.;
        let max_y = (half * shrink - 8. * density).max(0.);
        let ratio = (delta_y.abs() / half).min(1.);
        let y = (max_y * (1. - (1. - ratio).powi(2)) * delta_y.signum()).trunc();
        let mut front = PagePose {
            offset: Vec2::new(0., y),
            scale: 1. - shrink,
            ..PagePose::REST
        };
        if self == Self::FadeThrough {
            return [
                front,
                PagePose {
                    scale: 0.8,
                    opacity: 0.,
                    ..PagePose::REST
                },
            ];
        }
        let pivot = if right { 0.5 } else { 0.9 };
        front.offset.x = ((pivot - 0.5) * shrink * size.x).trunc();
        [
            front,
            PagePose {
                offset: Vec2::new(-(size.x / 5.).trunc(), y),
                scale: front.scale - 0.05,
                veil: 1.,
                ..PagePose::REST
            },
        ]
    }

    pub fn sample(
        self,
        elapsed: Duration,
        width_px: f32,
        preview: Option<[PagePose; 2]>,
    ) -> Option<[PagePose; 2]> {
        use panko_interpolation::cubic_bezier;
        let rest = PagePose::REST;
        if self == Self::FadeThrough {
            // Compose scaleIn/scaleOut use Spring.StiffnessMediumLow, no bounce.
            const FADE_OUT: Duration = Duration::from_millis(90);
            const FADE_IN: Duration = Duration::from_millis(210);
            let t = critical(400_f64.sqrt() * elapsed.as_secs_f64()) as f32;
            let [from, to] = preview.unwrap_or([rest, PagePose { scale: 0.8, ..rest }]);
            let mut exit = from.towards(
                PagePose {
                    scale: 1.05,
                    ..rest
                },
                t,
            );
            let mut enter = to.towards(rest, t);
            if elapsed >= FADE_OUT + FADE_IN && (enter.scale - 1.).abs() <= 0.002 {
                return None;
            }
            exit.opacity = 1. - elapsed.div_duration_f32(FADE_OUT).min(1.);
            enter.opacity = elapsed
                .saturating_sub(FADE_OUT)
                .div_duration_f32(FADE_IN)
                .min(1.);
            return Some([exit, enter]);
        }

        // SettingsLib's slideOut uses tween's FastOutSlowIn default. Content
        // enters after the outgoing fade, using LinearOutSlowIn for both tracks.
        const OUT: Duration = Duration::from_millis(75);
        const IN: Duration = MATERIAL_PAGE.duration;
        if elapsed >= OUT + IN {
            return None;
        }
        let step = Vec2::X * (width_px / 5.).trunc();
        let travel = if self == Self::Backward { -step } else { step };
        let [from, to] = preview.unwrap_or([
            rest,
            PagePose {
                offset: travel,
                opacity: 0.,
                ..rest
            },
        ]);
        let slide = MATERIAL_PAGE.sample(0., 1., elapsed).0 as f32;
        let fade = cubic_bezier(elapsed.div_duration_f32(OUT).min(1.), 0.4, 0., 1., 1.);
        let enter = cubic_bezier(
            elapsed.saturating_sub(OUT).div_duration_f32(IN),
            0.,
            0.,
            0.2,
            1.,
        );
        let mut exit = from.towards(
            PagePose {
                offset: -travel,
                ..rest
            },
            slide,
        );
        exit.opacity = 1. - fade;
        Some([exit, to.towards(rest, enter)])
    }
}

fn critical(phase: f64) -> f64 {
    1. - (1. + phase) * (-phase).exp()
}

// Floating sheet opening spring from libadwaita's adw-floating-sheet.c.
pub(crate) fn adwaita_dialog_open(progress: f64) -> f64 {
    damped_response(0.35 * progress, 500.0_f64.sqrt(), 0.62)
}

// SwiftUI's zero-bounce response. The perceptual duration sets the
// frequency. Continue sampling the tail until subpixel displacement.
pub(crate) const SHEET: Timing = Timing {
    duration: Duration::from_millis(180),
    easing: |t| {
        let phase = std::f64::consts::TAU * t * 180. / 115.;
        critical(phase)
    },
};

// Start at rest and leave the last part of the slide for a gentle landing.
pub(super) fn glass_sheet_open(t: f64) -> f64 {
    f64::from(panko_interpolation::cubic_bezier(
        t as f32, 0.24, 0., 0.18, 1.,
    ))
}

// Alert zoom computes its own scale from linear progress.
pub(super) const MACOS_ALERT: Timing = Timing {
    duration: Duration::from_millis(260),
    easing: std::convert::identity,
};

fn damped_response(elapsed: f64, frequency: f64, damping: f64) -> f64 {
    let damped_frequency = frequency * (1.0 - damping * damping).sqrt();
    let phase = damped_frequency * elapsed;
    1.0 - (-damping * frequency * elapsed).exp()
        * (phase.cos() + damping * frequency / damped_frequency * phase.sin())
}
pub(crate) fn material_dialog_enter(progress: f64) -> f64 {
    f64::from(panko_interpolation::cubic_bezier(
        progress as f32,
        0.05,
        0.7,
        0.1,
        1.0,
    ))
}

pub(crate) fn material_dialog_exit(progress: f64) -> f64 {
    f64::from(panko_interpolation::cubic_bezier(
        progress as f32,
        0.3,
        0.0,
        0.8,
        0.15,
    ))
}

// AOSP core/res/res/anim/btn_radio_to_{on,off}_mtrl_*_animation.xml.
// The group scale also scales the stroke around the path of radius 9.
pub(super) fn radio_timing(selected: bool) -> Timing {
    Timing {
        duration: Duration::from_millis(if selected { 498 } else { 499 }),
        easing: |t| t,
    }
}

pub(super) fn radio_geometry(selected: bool, selection: f32) -> (f32, f32, f32) {
    let progress = if selected { selection } else { 1. - selection };
    let ms = progress * radio_timing(selected).duration.as_millis() as f32;
    let segment = |start: f32, duration: f32, x2| {
        panko_interpolation::cubic_bezier(((ms - start) / duration).clamp(0., 1.), 0.4, 0., x2, 1.)
    };
    let (scale, stroke, dot) = if selected {
        let close = segment(0., 166., 0.2);
        let swap = segment(166., 16., 0.2);
        let settle = segment(182., 316., 0.2);
        (
            1. - 0.5 * close + 0.4 * swap + 0.1 * settle,
            2. + 16. * (segment(0., 166., 0.4) - swap),
            1.5 * swap - 0.5 * settle,
        )
    } else {
        let close = segment(0., 183., 0.2);
        let swap = segment(183., 16., 0.2);
        let settle = segment(199., 300., 0.2);
        (
            1. - 0.1 * close - 0.4 * segment(183., 16., 0.4) + 0.5 * segment(199., 300., 0.4),
            2. + 16. * (swap - settle),
            1. + 0.4 * close - 1.4 * swap,
        )
    };
    ((18. + stroke) * scale, stroke * scale, 10. * dot)
}

// Material pull-to-refresh adds diminishing travel for two more threshold lengths.
pub(crate) fn refresh_travel(distance: f32, threshold: f32) -> f32 {
    let tension = (distance / threshold - 1.).clamp(0., 2.);
    distance.clamp(0., threshold) + threshold * tension * (1. - tension * 0.25)
}

// Android EdgeEffect spring constants for both release and fling absorption.
const STRETCH_FREQUENCY: f64 = 24.657;
const STRETCH_DAMPING: f64 = 0.98;
pub(super) const STRETCH_REBOUND: Timing = Timing {
    duration: Duration::from_millis(380),
    easing: |t| {
        damped_response(
            t * STRETCH_REBOUND.duration.as_secs_f64(),
            STRETCH_FREQUENCY,
            STRETCH_DAMPING,
        )
    },
};

pub fn stretch_impulse(initial: f32, velocity: f32, elapsed: Duration) -> f32 {
    let t = elapsed.as_secs_f32();
    let decay = (STRETCH_FREQUENCY * STRETCH_DAMPING) as f32;
    let frequency = (STRETCH_FREQUENCY * (1. - STRETCH_DAMPING.powi(2)).sqrt()) as f32;
    // EdgeEffect.onAbsorb retains the current pull and multiplies the incoming
    // velocity before solving the damped spring in updateSpring.
    let (sin, cos) = (frequency * t).sin_cos();
    let distance =
        (-decay * t).exp() * (initial * cos + (decay * initial + 13. * velocity) * sin / frequency);
    let edge = if initial == 0. { velocity } else { initial };
    if distance * edge > 0. { distance } else { 0. }
}

/// Android EdgeEffect combines a small linear stretch with a rapidly saturating
/// response. Keep the touched edge fixed and clip the opposite end.
pub fn scroll_stretch(distance: f32, viewport: f32) -> f32 {
    let fraction = (distance.abs() / viewport.max(1.)).min(1.);
    (0.016 * fraction + 0.016 * (1. - (-fraction * std::f32::consts::E / 0.33).exp()))
        .copysign(distance)
}

/// Material loading indicator contours, sampled on shared rays so even the
/// concave lobes interpolate without crossing or changing the path topology.
pub fn loading_indicator(progress: f32, elapsed: Option<Duration>) -> [Vec2; 120] {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
    const SAMPLES: usize = 120;
    const SHAPES: usize = 7;
    const STEP_MS: u128 = 650;
    const TURN_MS: u128 = 4666;
    // Circle followed by the indeterminate Soft Burst, Cookie 9, Pentagon,
    // Pill, Sunny, Cookie 4 and Oval. Cache the unit outlines once.
    static CONTOURS: std::sync::LazyLock<[[Vec2; SAMPLES]; SHAPES + 1]> =
        std::sync::LazyLock::new(|| {
            let mut shapes = [[Vec2::ZERO; SAMPLES]; SHAPES + 1];
            for i in 0..SAMPLES {
                let angle = i as f32 * TAU / SAMPLES as f32;
                let dir = Vec2::from_angle(angle);
                let (y, x) = (angle + FRAC_PI_4).sin_cos();
                let pentagon = (angle + FRAC_PI_2) * 5.;
                let radii = [
                    1.,
                    0.875 + 0.125 * (10. * angle).cos(),
                    0.94 + 0.06 * (9. * angle).sin(),
                    0.94 + 0.07 * pentagon.cos() + 0.01 * (2. * pentagon).cos(),
                    0.97 / (x.powi(4) + (y / 0.62).powi(4)).sqrt().sqrt(),
                    0.92 + 0.08 * (8. * angle).cos(),
                    0.84 - 0.16 * (4. * angle).cos(),
                    (x * x + (y / 0.64).powi(2)).sqrt().recip(),
                ];
                for (shape, radius) in shapes.iter_mut().zip(radii) {
                    shape[i] = dir * radius;
                }
            }
            shapes
        });
    let (from, to, mix, angle) = if let Some(elapsed) = elapsed {
        let ms = elapsed.as_millis();
        let step = ms / STEP_MS;
        let t = Duration::from_millis((ms % STEP_MS) as u64);
        let spring = damped_response(t.as_secs_f64(), 200_f64.sqrt(), 0.6) as f32;
        let turn = TAU * (ms % TURN_MS) as f32 / TURN_MS as f32;
        let rotate = FRAC_PI_2 * ((step % 4) as f32 + spring) + turn;
        (
            (step % SHAPES as u128) as usize + 1,
            ((step + 1) % SHAPES as u128) as usize + 1,
            spring,
            rotate - PI * progress.max(1.),
        )
    } else {
        (0, 1, progress.clamp(0., 1.), -progress * PI)
    };
    let rotation = Vec2::from_angle(angle);
    std::array::from_fn(|i| rotation.rotate(CONTOURS[from][i].lerp(CONTOURS[to][i], mix)))
}
