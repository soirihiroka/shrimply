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

/// UIRefreshControl samples a blend of the previous two pan intervals.
/// The delivered scroll deltas may combine multiple input samples.
#[derive(Default)]
pub(crate) struct RefreshPan {
    delta: f32,
    period: f32,
    velocity: f32,
    pub speed: f32,
}

impl RefreshPan {
    pub const TIMEOUT: f32 = 0.1;

    pub fn record(&mut self, delta: f32, interval: Option<f32>) {
        const CURRENT: f32 = 0.2;
        if let Some(dt) = interval
            && self.delta != 0.
        {
            // Estimate coalescing from successive displacements. Adapt the
            // sample period over eight events, limiting dispatch jitter.
            let count = (delta / self.delta)
                .round()
                .clamp(1., (Self::TIMEOUT / self.period).round().max(1.));
            // Only carry the per-sample displacement into the next event
            // when the delivery time also supports a combined packet.
            self.delta = if dt >= 1.5 * self.period {
                delta / count
            } else {
                delta
            };
            let sample = dt / count;
            // A gap of two or more periods can be a missing event.
            if sample < 2. * self.period {
                let limit = self.period * 0.4;
                self.period =
                    (self.period + (sample - self.period).clamp(-limit, limit) / 8.).max(1. / 240.);
            }
            let velocity = delta / (count * self.period);
            self.speed = (1. - CURRENT) * self.velocity + CURRENT * velocity;
            self.velocity = velocity;
        } else {
            self.period = 1. / 60.;
            self.velocity = CURRENT * delta / self.period;
            self.speed = self.velocity;
            self.delta = delta;
        }
    }
}
