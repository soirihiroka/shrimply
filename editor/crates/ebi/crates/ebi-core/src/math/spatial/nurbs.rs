//! Non-uniform rational splines. Positions and point attributes share one
//! local basis. Only the active span's coefficients are needed at a time.
use super::*;

pub(super) fn weight(value: Option<&Value>) -> Result<f64, String> {
    let w = value.map_or(Ok(1.), |v| super::super::to_f64(v.number()?.value))?;
    if w < 0. {
        return Err("spline weights must be nonnegative".into());
    }
    Ok(w)
}

pub(super) struct Basis {
    order: usize,
    controls: usize,
    knots: Vec<f64>,
    spans: Vec<usize>,
}

impl Basis {
    pub(super) fn new(
        controls: usize,
        order: usize,
        cyclic: bool,
        mode: &str,
        custom: Option<&crate::Values>,
    ) -> Result<Option<Self>, String> {
        let d = order - 1;
        let bezier = matches!(mode, "bezier" | "endpoint_bezier");
        if !bezier && !matches!(mode, "normal" | "endpoint" | "custom") {
            return Err(
                "expected normal, endpoint, bezier, endpoint_bezier or custom knots".into(),
            );
        }
        if (mode == "custom") != custom.is_some() {
            return Err(
                "custom knot mode requires a knot vector and generated modes omit it".into(),
            );
        }
        // A topology edit can temporarily leave an underdetermined spline.
        // Such curves retain their original controls as evaluated points.
        if controls < order
            || (mode == "bezier" && controls == order)
            || (bezier && cyclic && !controls.is_multiple_of(d))
        {
            if custom.is_some() {
                return Err("custom NURBS require at least as many controls as their order".into());
            }
            return Ok(None);
        }
        let size = controls + order;
        let mut knots = Vec::with_capacity(size + if cyclic { d } else { 0 });
        if let Some(values) = custom {
            if values.len() != size {
                return Err("expected control count + order custom knots".into());
            }
            for value in values {
                let knot = super::super::to_f64(value.number()?.value)?;
                if knots.last().is_some_and(|&last| knot < last) {
                    return Err("NURBS knots must be finite and nondecreasing".into());
                }
                knots.push(knot);
            }
        } else {
            // Start with one interval per control. Repeated knots remove
            // intervals, while endpoint modes concentrate knots at the ends.
            for i in 0..size {
                let k = match mode {
                    "normal" => i,
                    "bezier" => (i + d.saturating_sub(2)) / d,
                    "endpoint" if !cyclic => i.saturating_sub(d).min(controls - d),
                    "endpoint_bezier" if !cyclic => (i.min(controls).saturating_sub(1)) / d,
                    _ => {
                        // Periodic endpoint splines repeat their knot intervals
                        // after a complete pass around the control polygon.
                        let j = i % controls;
                        let (period, local) = if bezier {
                            (controls / d, j.div_ceil(d))
                        } else {
                            (controls + 1 - d, usize::from(j > 0) + j.saturating_sub(d))
                        };
                        (i / controls) * period + local
                    }
                };
                knots.push(k as f64);
            }
        }
        if cyclic {
            let period = knots[size - 1] - knots[d];
            if custom.is_some() {
                // A cyclic control polygon also needs periodic knot intervals.
                // Otherwise duplicating the first point hides a jump at the seam.
                let tolerance = 32. * f64::EPSILON * period;
                if (0..d).any(|i| (knots[i + controls] - knots[i] - period).abs() > tolerance)
                    || (0..=d).any(|i| knots[i] == knots[i + d])
                {
                    return Err("cyclic NURBS need periodic knots and an unclamped seam".into());
                }
            }
            for i in order..order + d {
                knots.push(knots[i] + period);
            }
        }
        let spans = (d..knots.len() - order)
            .filter(|&i| knots[i] < knots[i + 1])
            .collect::<Vec<_>>();
        if spans.is_empty() || !knots.last().unwrap().is_finite() {
            return Err("NURBS knot vector has no finite parameter range".into());
        }
        Ok(Some(Self {
            order,
            controls,
            knots,
            spans,
        }))
    }

    pub(super) fn knots(&self) -> &[f64] {
        &self.knots[..self.controls + self.order]
    }

    pub(super) fn count(&self, resolution: usize) -> usize {
        self.spans.len() * resolution + 1
    }

    pub(super) fn charge(&self, cost: &mut NativeCost, count: usize) {
        cost.work = cost
            .work
            .saturating_add(count.saturating_mul(self.order).saturating_mul(self.order));
        cost.bytes += (self.knots.len() + self.order) * size_of::<f64>()
            + self.spans.len() * size_of::<usize>();
    }

    // With a resolution, sample each nonempty knot interval separately.
    // With just a count, space samples evenly across the parameter domain.
    pub(super) fn evaluate<const N: usize>(
        &self,
        count: usize,
        resolution: Option<usize>,
        weights: &[f64],
        control: impl Fn(usize) -> [f64; N],
        mut emit: impl FnMut([f64; N]),
    ) {
        let d = self.order - 1;
        let mut basis = vec![0.; self.order];
        let mut interval = 0;
        let first = self.knots[self.spans[0]];
        let last = self.knots[self.spans[self.spans.len() - 1] + 1];
        let cyclic = self.knots.len() > self.controls + self.order;
        for sample in 0..count {
            let k = if cyclic && sample == count - 1 {
                0
            } else {
                sample
            };
            let u = if k == count - 1 {
                interval = self.spans.len() - 1;
                last
            } else if let Some(steps) = resolution {
                interval = k / steps;
                let span = self.spans[interval];
                self.knots[span]
                    + (self.knots[span + 1] - self.knots[span]) * (k % steps) as f64 / steps as f64
            } else {
                let t = first + (last - first) * k as f64 / (count - 1) as f64;
                if k == 0 {
                    interval = 0;
                }
                while interval + 1 < self.spans.len() && self.knots[self.spans[interval + 1]] <= t {
                    interval += 1;
                }
                t
            };
            let span = self.spans[interval];
            // Elevate the piecewise constant basis one degree at a time.
            // Every denominator straddles this strictly positive interval.
            basis[0] = 1.;
            for level in 1..=d {
                let mut carry = 0.;
                for (j, b) in basis[..level].iter_mut().enumerate() {
                    let low = self.knots[span + 1 + j - level];
                    let high = self.knots[span + 1 + j];
                    let value = *b;
                    *b = carry + value * ((high - u) / (high - low));
                    carry = value * ((u - low) / (high - low));
                }
                basis[level] = carry;
            }
            let start = span - d;
            let mut denom = 0.;
            let mut sample = [0.; N];
            for (j, b) in basis.iter().enumerate() {
                let i = (start + j) % self.controls;
                let factor = b * weights[i];
                denom += factor;
                for (out, x) in sample.iter_mut().zip(control(i)) {
                    *out += x * factor;
                }
            }
            // A span supported entirely by zero weights emits zero fields.
            if denom > 0. {
                for x in &mut sample {
                    *x /= denom;
                }
            }
            emit(sample);
        }
    }
}
