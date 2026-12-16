use panko::Vec2;

pub(super) enum Interpolation {
    Constant,
    Linear,
    Bezier,
}

pub(super) struct OpacityKey {
    pub value: f32,
    pub interpolation: Interpolation,
    pub left: Vec2,
    pub right: Vec2,
}

pub(super) fn opacity(percent: f32) -> u8 {
    (percent * f32::from(u8::MAX) / 100.) as u8
}

impl OpacityKey {
    pub fn interpolate(&self, next: &Self, elapsed: u32, span: u32) -> f32 {
        let span = span as f32;
        let x = elapsed as f32;
        match self.interpolation {
            Interpolation::Constant => self.value,
            Interpolation::Linear => self.value + (next.value - self.value) * x / span,
            Interpolation::Bezier => {
                // Krita stores relative handles. Shorten them to keep time monotone.
                let tangent = |v: Vec2| {
                    if v.x < 0. {
                        Vec2::ZERO
                    } else if v.x > span {
                        v * (span / v.x)
                    } else {
                        v
                    }
                };
                let a = Vec2::new(0., self.value);
                let b = a + tangent(self.right);
                let d = Vec2::new(span, next.value);
                let c = d - tangent(-next.left);
                let (mut lo, mut hi) = (0., 1.);
                loop {
                    let t = (lo + hi) * 0.5;
                    let u = 1. - t;
                    let point = a * (u * u * u)
                        + b * (3. * u * u * t)
                        + c * (3. * u * t * t)
                        + d * (t * t * t);
                    // Match KisScalarKeyframeChannel's 0.05-frame tolerance.
                    if (point.x - x).abs() <= 0.05 || t == lo || t == hi {
                        return point.y;
                    }
                    if point.x < x { lo = t } else { hi = t }
                }
            }
        }
    }
}
