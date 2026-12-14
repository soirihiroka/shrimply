//! Writer compatibility compares active occurrences, without expanding repeat clocks.
use super::Interval;
use crate::{Fraction, math};

const MAX_OVERLAP_STEPS: usize = 1024;
// Equal clocks either meet in the current/next period or a finite limit ends them.
const SAME_PERIOD_OVERLAP_STEPS: usize = 3;
#[derive(Clone, Copy)]
struct Pulse {
    start: Fraction,
    width: Fraction,
    period: Option<Fraction>,
    until: Option<Fraction>,
}
impl Pulse {
    fn new(interval: Interval) -> Result<Self, String> {
        if !math::finite(&interval.start)
            || !math::finite(&interval.end)
            || interval.start < 0.into()
            || interval.end < interval.start
        {
            return Err("writer overlap requires finite nonnegative ordered intervals".into());
        }
        if interval
            .cycle
            .is_some_and(|cycle| interval.start < cycle.start() || interval.end > cycle.end())
        {
            return Err("writer overlap interval lies outside its repeat cycle".into());
        }
        Ok(Self {
            start: interval.start,
            width: math::sub(interval.end, interval.start)?,
            period: interval
                .cycle
                .map(|cycle| math::sub(cycle.end(), cycle.start()))
                .transpose()?,
            until: interval.cycle.and_then(crate::cycle::Cycle::until),
        })
    }
    // The first occurrence active at time, or beginning after it. Point writers
    // occupy their exact timestamp; positive writers occupy [start, end).
    fn next(self, time: Fraction) -> Result<Option<(Fraction, Fraction)>, String> {
        let zero = Fraction::from(0);
        let mut start = self.start;
        if let Some(period) = self.period
            && time > start
        {
            let phase = math::rem(math::sub(time, start)?, period)?;
            start = math::sub(time, phase)?;
            if phase >= self.width && !(self.width == zero && phase == zero) {
                start = math::add(start, period)?;
            }
        }
        let mut end = math::add(start, self.width)?;
        if self
            .until
            .is_some_and(|until| start > until || start == until && self.width > zero)
        {
            return Ok(None);
        }
        if let Some(until) = self.until {
            end = end.min(until);
        }
        if time > end || time == end && self.width > zero {
            return Ok(None);
        }
        Ok(Some((start, end)))
    }
}
fn intersects((a, b): (Fraction, Fraction), (c, d): (Fraction, Fraction)) -> bool {
    match (a == b, c == d) {
        (true, true) => a == c,
        (true, false) => c <= a && a < d,
        (false, true) => a <= c && c < b,
        (false, false) => a < d && c < b,
    }
}
fn gcd_u64(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

// Rational periods form an exact lattice: gcd(n1/d1, n2/d2) = gcd(n1, n2) / lcm(d1, d2).
fn lattice_possible(a: Pulse, b: Pulse) -> Result<bool, String> {
    let pa = a.period.expect("periodic pulse");
    let pb = b.period.expect("periodic pulse");
    let (Some((n1, d1)), Some((n2, d2))) = (
        panko_core::fraction_ratio_i128(pa),
        panko_core::fraction_ratio_i128(pb),
    ) else {
        return Err("temporal overlap proof requires finite rational periods".into());
    };
    let (n1, d1, n2, d2) = (n1 as u64, d1 as u64, n2 as u64, d2 as u64);
    let g_num = gcd_u64(n1, n2);
    let lcm_den = (d1 / gcd_u64(d1, d2))
        .checked_mul(d2)
        .ok_or("temporal overlap proof exceeded its arithmetic work budget")?;
    let gcd = Fraction::new(g_num, lcm_den);
    let zero = Fraction::from(0);
    let mut phase = math::rem(math::sub(b.start, a.start)?, gcd)?;
    if phase < zero {
        phase = math::add(phase, gcd)?;
    }
    Ok(phase == zero || phase < a.width || math::sub(gcd, phase)? < b.width)
}
impl Interval {
    /// Exact half-open writer intersection, including finite repeat limits.
    /// Distinct finite clocks that cannot be proved within the bounded solver
    /// fail explicitly instead of accepting potentially conflicting writers.
    pub fn overlaps(self, other: Self) -> Result<bool, String> {
        let (a, b) = (Pulse::new(self)?, Pulse::new(other)?);
        if a.period.is_none() || b.period.is_none() {
            let (fixed, periodic) = if a.period.is_none() { (a, b) } else { (b, a) };
            let fixed = (fixed.start, math::add(fixed.start, fixed.width)?);
            return Ok(periodic
                .next(fixed.0)?
                .is_some_and(|next| intersects(fixed, next)));
        }
        if !lattice_possible(a, b)? {
            return Ok(false);
        }
        if a.until.is_none() && b.until.is_none() {
            return Ok(true);
        }
        let steps = if a.period == b.period {
            SAME_PERIOD_OVERLAP_STEPS
        } else {
            MAX_OVERLAP_STEPS
        };
        let mut time = a.start.max(b.start);
        for _ in 0..steps {
            let (Some(left), Some(right)) = (a.next(time)?, b.next(time)?) else {
                return Ok(false);
            };
            if intersects(left, right) {
                return Ok(true);
            }
            let next = left.0.max(right.0);
            if next <= time {
                return Err("temporal overlap solver did not advance".into());
            }
            time = next;
        }
        Err("temporal overlap proof exceeded its work budget for distinct finite repeat clocks; align their periods or separate their active windows".into())
    }
}
