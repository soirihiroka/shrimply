//! Playback display and control timing shared by native preview adapters.
use std::cell::Cell;
use web_time::{Duration, Instant};

pub const STEP_REPEAT_TICK: Duration = Duration::from_millis(200);
pub const LOADING_INDICATOR_DELAY: Duration = Duration::from_nanos(1_000_000_000 / 24);

#[derive(Default)]
pub struct LoadingIndicator {
    started: Cell<Option<Instant>>,
}

impl LoadingIndicator {
    pub fn update(&self, loading: bool) -> bool {
        if !loading {
            self.started.set(None);
            return false;
        }
        let started = self.started.get().unwrap_or_else(|| {
            let now = Instant::now();
            self.started.set(Some(now));
            now
        });
        started.elapsed() >= LOADING_INDICATOR_DELAY
    }
}

pub fn playback_lagging(
    playing: bool,
    requested: panko_core::Time,
    displayed: Option<panko_core::Time>,
    tolerance: panko_core::Time,
) -> bool {
    playing && displayed.is_none_or(|displayed| requested.abs_diff(displayed) > tolerance)
}

pub fn playback_speed_label(speed: shrimply_timeline_value::Fraction) -> String {
    let (num, den) = (
        shrimply_timeline_value::fraction_numerator(speed),
        shrimply_timeline_value::fraction_denominator(speed),
    );
    let sign = if num < 0 { "-" } else { "" };
    let mag = num.unsigned_abs();
    if den == 1 {
        format!("{sign}x{mag}")
    } else {
        format!("{sign}x{mag}/{den}")
    }
}

pub fn rendered_frame_rate_label(render_elapsed: Duration) -> Option<String> {
    panko_core::frame_rate_from_duration(render_elapsed).map(|rate| {
        panko_core::fraction_round_nonnegative_u64(rate)
            .min(999)
            .to_string()
    })
}
