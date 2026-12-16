use panko_core::{Fraction, fraction_new, frame_rate_from_f64};

pub fn frame_rate(rate: f64) -> Option<Fraction> {
    // Some editors store nominal or fractional NTSC rates as IEEE doubles.
    for numerator in [24_000, 30_000, 48_000, 60_000, 120_000] {
        if (rate - f64::from(numerator) / 1001.0).abs() < 0.001 {
            return Some(fraction_new(i64::from(numerator), 1001));
        }
    }
    frame_rate_from_f64(rate)
}

pub(super) fn gain_db(level: f32) -> f32 {
    (20.0 * level.log10()).clamp(-60.0, 36.0)
}
