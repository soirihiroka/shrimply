use crate::Timing;
use panko::Color;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverscrollMode {
    None,
    Edge,
    Displace,
    Stretch,
}

#[derive(Clone, Copy)]
pub struct ScrollBehavior {
    pub overshoot_limit: Option<f32>,
    pub refresh_threshold: f32,
    pub pull_multiplier: f32,
    pub displace_content: bool,
    pub stretch_content: bool,
    pub rebound: Timing,
    pub swipe_refresh: Option<SwipeRefresh>,
}

/// Classic circular refresh overlay. Its pull resistance and release timing
/// are independent of the viewport's ordinary edge bounce.
#[derive(Clone, Copy)]
pub struct SwipeRefresh {
    pub drag_rate: f32,
    pub settle: Timing,
    pub scale_down: Timing,
}

impl ScrollBehavior {
    pub const fn overscroll_mode(self) -> OverscrollMode {
        if self.overshoot_limit.is_none() {
            OverscrollMode::None
        } else if self.displace_content {
            OverscrollMode::Displace
        } else if self.stretch_content {
            OverscrollMode::Stretch
        } else {
            OverscrollMode::Edge
        }
    }

    pub const fn is_elastic(self) -> bool {
        matches!(
            self.overscroll_mode(),
            OverscrollMode::Displace | OverscrollMode::Stretch
        )
    }

    pub(crate) const DEFAULT: Self = Self {
        overshoot_limit: None,
        refresh_threshold: 64.0,
        pull_multiplier: 1.0,
        displace_content: true,
        stretch_content: false,
        swipe_refresh: None,
        rebound: Timing {
            duration: Duration::from_millis(200),
            easing: panko_interpolation::ease_out_cubic,
        },
    };
}

impl Default for ScrollBehavior {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy)]
pub struct ScrollEffect {
    /// Negative at the bottom, positive at the top.
    pub overscroll: f32,
    pub pull_progress: f32,
    pub refreshing: bool,
}

#[derive(Clone, Copy)]
pub struct ScrollVisual {
    pub edge: Option<(f32, Color)>,
    pub indicator: Option<RefreshIndicator>,
}

#[derive(Clone, Copy)]
pub enum RefreshGlyph {
    Circular,
    RadialBars,
    Expressive,
}

#[derive(Clone, Copy)]
pub struct RefreshIndicator {
    pub travel: f32,
    pub diameter: f32,
    pub surface: Color,
    pub foreground: Color,
    pub progress: f32,
    pub refreshing: bool,
    pub glyph: RefreshGlyph,
}

impl RefreshIndicator {
    /// The native wheel stays centered in a two-diameter content inset.
    pub const RADIAL_INSET: f32 = 2. * crate::SpinnerStyle::Radial.default_diameter();
}

pub(crate) fn resolve(
    effect: ScrollEffect,
    behavior: ScrollBehavior,
    foreground: Color,
    surface: Color,
    glyph: RefreshGlyph,
    override_metrics: Option<(f32, f32)>,
) -> ScrollVisual {
    let pulling_top = effect.overscroll > 0.0 && (effect.pull_progress > 0.0 || effect.refreshing);
    let edge = (behavior.overscroll_mode() == OverscrollMode::Edge
        && effect.overscroll != 0.0
        && !pulling_top)
        .then_some((effect.overscroll, foreground));
    let indicator = (effect.pull_progress > 0.0 || effect.refreshing).then(|| {
        let progress = if effect.refreshing {
            1.0
        } else {
            effect.pull_progress
        };
        let (base_travel, diameter) = override_metrics.unwrap_or(if surface.is_transparent() {
            (32.0, 18.0)
        } else {
            (behavior.refresh_threshold, 40.0)
        });
        let (travel, progress) =
            if matches!(glyph, RefreshGlyph::Expressive) || behavior.swipe_refresh.is_some() {
                let distance = if effect.overscroll > 0. {
                    effect.overscroll
                } else {
                    progress * base_travel
                };
                let travel = crate::math::refresh_travel(distance, base_travel);
                // The classic badge scales around its resting center on completion.
                let position = if effect.refreshing && behavior.swipe_refresh.is_some() {
                    travel.max(base_travel)
                } else {
                    travel
                };
                (position, travel / base_travel)
            } else if matches!(glyph, RefreshGlyph::RadialBars) {
                // The wheel stays centered in its inset as the content moves.
                (
                    base_travel,
                    crate::math::ease_in_out(f64::from(progress)) as f32,
                )
            } else if behavior.displace_content {
                (effect.overscroll.max(0.0), progress)
            } else {
                (base_travel * progress, progress)
            };
        RefreshIndicator {
            travel,
            diameter,
            surface,
            foreground,
            progress,
            refreshing: effect.refreshing,
            glyph,
        }
    });
    ScrollVisual { edge, indicator }
}
