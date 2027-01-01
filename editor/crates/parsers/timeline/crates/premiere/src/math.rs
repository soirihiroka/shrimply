use panko_core::{Fraction, Time, fraction_new};

const TICKS_PER_SECOND: i64 = 254_016_000_000;

pub(super) fn tick_time(ticks: i64) -> Time {
    Time::from_fraction(ticks, TICKS_PER_SECOND)
}

pub(super) fn tick_frame_rate(ticks_per_frame: i64) -> Option<Fraction> {
    (ticks_per_frame > 0).then(|| fraction_new(TICKS_PER_SECOND, ticks_per_frame))
}

pub(super) fn timebase_frame_rate(timebase: i64, ntsc: bool) -> Option<Fraction> {
    if timebase <= 0 {
        return None;
    }
    if ntsc {
        Some(fraction_new(timebase.checked_mul(1_000)?, 1_001))
    } else {
        Some(fraction_new(timebase, 1))
    }
}
