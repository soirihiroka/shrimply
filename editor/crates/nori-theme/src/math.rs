use super::Timing;
use panko::Vec2;
use std::time::Duration;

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

// AndroidX SwitchCompat ObjectAnimator and MaterialSwitch's pressed vector.
pub(super) const SWITCH_SLIDE: Timing = Timing {
    duration: Duration::from_millis(250),
    easing: |t| (1. - (std::f64::consts::PI * t).cos()) * 0.5,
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

// macOS AppKit NSSheetMoveHelper / NSWindow.beginSheet timing curves:
// CoreAnimation default S-curve on slide-down (~280ms) and ease-in-out on slide-up (~220ms).
pub(crate) const MACOS_SHEET_OPEN: Timing = Timing {
    duration: Duration::from_millis(280),
    easing: |t| {
        f64::from(panko_interpolation::cubic_bezier(
            t as f32, 0.25, 0.1, 0.25, 1.0,
        ))
    },
};
pub(crate) const MACOS_SHEET_CLOSE: Timing = Timing {
    duration: Duration::from_millis(220),
    easing: |t| {
        f64::from(panko_interpolation::cubic_bezier(
            t as f32, 0.42, 0.0, 0.58, 1.0,
        ))
    },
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
