/// AdwClamp's cubic curve has unit slope where tightening begins.
pub fn clamp_size(size: f32, threshold: f32, maximum: f32) -> f32 {
    let lower = threshold.min(maximum);
    if size <= lower || maximum == lower {
        return size.min(maximum);
    }
    let span = maximum - lower;
    let t = ((size - lower) / (3. * span)).min(1.);
    (lower + span * panko_interpolation::ease_out_cubic(f64::from(t)) as f32).floor()
}

pub(crate) fn ripple_progress(enter: f32, exit: f32) -> f32 {
    0.5 * (panko_interpolation::cubic_bezier(enter, 0.4, 0., 0.2, 1.) + exit)
}
