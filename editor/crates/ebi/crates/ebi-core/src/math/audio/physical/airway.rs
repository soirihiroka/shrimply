//! Pressure waveguides. Pressure and volume flow use the inlet's characteristic
//! impedance as reference. Tube dimensions are in mm. No periodic input signal.
use super::super::noise;
use super::{D, Driver, FS, Instrument, Parameter, TAU, control, param};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

const SR: f64 = FS * 2.;
pub(super) const SOUND_SPEED_MM_S: f64 = 343_000.;
pub(super) const MM_PER_SAMPLE: f64 = SOUND_SPEED_MM_S / SR;

pub const WIND: [Parameter; 13] = [
    param("pressure", 0.01, 2., 0.8),
    param("embouchure", 0., 1., 0.45),
    param("closure", 0., 1., 0.),
    param("air", 0., 1., 0.08),
    param("resonance", 0., 1., 0.6),
    param("flare", 0., 1., 0.35),
    param("length_mm", 30., 12000., 390.),
    param("diameter_mm", 4., 60., 16.),
    param("taper", 0.35, 4., 1.),
    param("bend_degrees", 0., 1080., 0.),
    param("response", 0.45, 2., 1.),
    param("wall_loss", 0.25, 4., 1.),
    param("radiation", 0.2, 3., 1.),
];

pub const VOCAL: [Parameter; 11] = [
    param("pressure", 0.01, 2., 0.8),
    param("adduction", 0., 1., 0.6),
    param("air", 0., 1., 0.06),
    param("tract_mm", 125., 215., 170.),
    param("jaw", 0., 1., 0.5),
    param("tongue", 0., 1., 0.5),
    param("rounding", 0., 1., 0.5),
    param("velum", 0., 1., 0.),
    param("nasal_mm", 65., 150., 105.),
    param("frication", 0., 1., 0.),
    param("voicing", 0., 1., 1.),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hole {
    pub position: f64,
    pub diameter_mm: f64,
    pub opening: f64,
    pub opening_curve: Option<Arc<[f32]>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Vowel {
    A,
    E,
    I,
    O,
    U,
    Neutral,
}

const TRACT: usize = 10;
impl Vowel {
    // Approximate oral cross-sections in cm² from glottis to lips.
    fn areas(self) -> [f64; TRACT] {
        match self {
            Self::A => [0.65, 1.1, 0.52, 0.36, 1.2, 3.5, 5.5, 6., 5., 4.2],
            Self::E => [0.65, 1.5, 2., 2.8, 3.2, 2.3, 1.1, 0.74, 1.4, 2.2],
            Self::I => [0.65, 1.7, 3.3, 4.4, 4.2, 2.5, 0.6, 0.18, 0.38, 1.7],
            Self::O => [0.65, 1., 0.75, 1.3, 2.4, 4., 3.6, 3.8, 2.3, 0.55],
            Self::U => [0.65, 1.8, 2.9, 2.6, 1.15, 0.33, 0.7, 2.4, 1.8, 0.22],
            Self::Neutral => [1.5; TRACT],
        }
    }
}

// Passive fractional delay by four-point Lagrange interpolation. The integer
// index selects adjacent history samples, the fractional part carries dL.
struct Delay<const N: usize> {
    data: Box<[D<N>]>,
    cursor: usize,
}
impl<const N: usize> Delay<N> {
    fn new(max_delay: f64) -> Self {
        Self {
            data: vec![D::constant(0.); max_delay.ceil() as usize + 4].into_boxed_slice(),
            cursor: 0,
        }
    }
    fn push(&mut self, x: D<N>) {
        self.data[self.cursor] = x;
        self.cursor += 1;
        if self.cursor == self.data.len() {
            self.cursor = 0;
        }
    }
    fn read(&self, d: D<N>) -> D<N> {
        let len = self.data.len();
        let d = if d.v < 2. || d.v > (len - 3) as f64 {
            D::constant(d.v.clamp(2., (len - 3) as f64))
        } else {
            d
        };
        let n = d.v as usize;
        let t = d - n as f64;
        let at = |offset| self.data[(self.cursor + len - n + 1 - offset) % len];
        let [a, b, c, e] = [at(0), at(1), at(2), at(3)];
        let u = D::constant(1.) - t;
        b * u
            + c * t
            + u * t
                * ((b * 2. - a - c) * (2. / 6.)
                    + (c * 2. - b - e) * (1. / 6.)
                    + (a - b * 3. + c * 3. - e) * t * (1. / 6.))
    }
}

struct Section<const N: usize> {
    outward: Delay<N>,
    inward: Delay<N>,
    fraction: f64,
    area: D<N>,
    vent_flow: D<N>,
    vent_memory: D<N>,
    last_open: f64,
}

// Damped mass-spring valve in natural-frequency time. Integrate the
// oscillator with the implicit midpoint rule at constant pressure force.
struct Valve<const N: usize> {
    x: D<N>,
    v: D<N>,
}
impl<const N: usize> Valve<N> {
    fn advance(&mut self, w: D<N>, damping: D<N>, force: D<N>) {
        let half = w * 0.5;
        let vm = (self.v + half * (force - self.x)) / (half * (damping + half) + 1.);
        self.x = self.x + vm * w;
        self.v = vm * 2. - self.v;
    }
}

// Solve U = area * sign(dp) * sqrt(|dp|), dp = P_lung - 2P_in - U.
// Rationalization avoids subtracting nearly equal square roots at closure.
fn bernoulli<const N: usize>(drop: D<N>, area: D<N>) -> D<N> {
    let half = area * 0.5;
    area * drop / ((drop * drop.v.signum() + half * half + 1e-10).sqrt() + half)
}
// A compliant contact rounds the corner at closure. Abrupt clipping
// here produces spurious high partials that fold into the audible band.
// Widths are expressed in each valve's normalized displacement units.
const REED_CONTACT: f64 = 0.18;
const TISSUE_CONTACT: f64 = 0.02;
fn opening<const N: usize>(x: D<N>, width: f64) -> D<N> {
    (x + (x * x + width * width).sqrt()) * 0.5
}

pub(super) struct Airway<const N: usize> {
    sections: Box<[Section<N>]>,
    params: Box<[D<N>]>,
    seed: u32,
    valve: Valve<N>,
    jet: Delay<N>,
    nose: Option<(Delay<N>, Delay<N>, D<N>)>,
    edge: D<N>,
    velocity: [D<N>; 3],
    bell: D<N>,
    breath: D<N>,
    hiss: f64,
    tract: [[D<N>; TRACT]; 2],
}
impl<const N: usize> Airway<N> {
    pub fn new(model: &Instrument, params: Box<[D<N>]>, seed: u32) -> Self {
        let k = D::constant;
        let zero = k(0.);
        let mut tract = [[zero; TRACT]; 2];
        let vocal = if let Driver::Vocal(start, end) = model.driver {
            for (row, vowel) in tract.iter_mut().zip([start, end]) {
                for (i, a) in vowel.areas().into_iter().enumerate() {
                    let adjustment = match i {
                        3..=5 => params[5] - 0.5,
                        6..=7 => (params[4] - params[5]) * 1.5,
                        8..=9 => (params[4] - 0.5) - (params[6] - 0.5) * 2.,
                        _ => zero,
                    };
                    row[i] = adjustment.exp() * a;
                }
            }
            true
        } else {
            false
        };
        let count = if vocal {
            TRACT
        } else if model.holes.is_empty() {
            4
        } else {
            model.holes.len() + 1
        };
        let mut left = 0.;
        let sections = (0..count)
            .map(|i| {
                let right = if !model.holes.is_empty() {
                    model.holes.get(i).map_or(1., |h| h.position)
                } else {
                    (i + 1) as f64 / count as f64
                };
                let fraction = right - left;
                let area = if vocal {
                    tract[0][i]
                } else {
                    let diameter = params[7] * ((params[8] - 1.) * ((left + right) * 0.5) + 1.);
                    diameter * diameter
                };
                left = right;
                let line = || {
                    Delay::new(
                        fraction * if vocal { VOCAL[3].max } else { WIND[6].max } / MM_PER_SAMPLE,
                    )
                };
                Section {
                    fraction,
                    area,
                    outward: line(),
                    inward: line(),
                    vent_flow: zero,
                    vent_memory: zero,
                    last_open: 0.,
                }
            })
            .collect();
        Self {
            sections,
            params,
            seed: seed.max(1),
            valve: Valve { x: zero, v: zero },
            nose: vocal.then(|| {
                let line = || Delay::new(VOCAL[8].max / MM_PER_SAMPLE);
                (line(), line(), zero)
            }),
            jet: Delay::new(if model.driver == Driver::Jet {
                4096.
            } else {
                0.
            }),
            edge: zero,
            velocity: [zero; 3],
            bell: zero,
            breath: zero,
            hiss: 0.,
            tract,
        }
    }
    pub fn pair(
        &mut self,
        model: &Instrument,
        step: D<N>,
        motion: f64,
        index: i64,
        span: i64,
    ) -> [D<N>; 2] {
        let k = D::constant;
        let p = &self.params;
        let pressure = p[0];
        let vocal = matches!(model.driver, Driver::Vocal(..));
        let (length, loss, radiation, air) = if vocal {
            if let Some(lane) = &model.articulation {
                let x = f64::from(control(lane, index, span));
                for (i, s) in self.sections.iter_mut().enumerate() {
                    s.area = self.tract[0][i] * (1. - x) + self.tract[1][i] * x;
                }
            }
            (
                p[3] * (1. / MM_PER_SAMPLE),
                k(0.94),
                self.sections.last().unwrap().area.sqrt() * 1.6,
                p[2],
            )
        } else {
            let [
                _,
                _,
                _,
                air,
                resonance,
                flare,
                bore,
                diameter,
                taper,
                bend,
                ..,
            ] = p[..]
            else {
                unreachable!()
            };
            let length = bore * (model.reference_hz / SOUND_SPEED_MM_S) / step;
            let loss = ((resonance * 0.83 - 1. - bend * 0.0004) * (k(1.) + length * 0.002) * p[11]
                / diameter)
                .exp();
            let radiation = p[12] * diameter * taper * (flare * 0.55 + 0.61) * (1. / MM_PER_SAMPLE);
            (length, loss, radiation, air)
        };
        // Tissue losses act along the vocal tract even when a constriction
        // isolates a resonance from the radiating lips.
        let wall = if vocal { 0.987 } else { 1. };
        std::array::from_fn(|_| {
            let rise = (pressure * motion - self.breath) * 0.006;
            self.breath = self.breath + rise;
            let breath = self.breath;
            self.hiss += 0.146 * (f64::from(noise(&mut self.seed)) - self.hiss);
            let turbulence = air * breath * (self.hiss * 0.05);
            let incoming = self.sections[0]
                .inward
                .read(length * self.sections[0].fraction);
            let drop = breath - incoming * 2.;
            let valve = &mut self.valve;
            let outgoing = match model.driver {
                Driver::Jet => {
                    // Jet convects across the mouth before splitting at the labium.
                    // The time derivative of the split flow drives the pressure jump.
                    let speed = (breath + 0.01).sqrt();
                    let delay = length * p[10] * 0.16 / speed;
                    let deflection = self.jet.read(delay);
                    let edge = ((deflection * 1.4 + p[1] * 0.9 - 0.45) * speed).tanh();
                    // Breath onset also injects volume when the jet is centered.
                    let drive =
                        ((edge - self.edge) * breath / speed * 0.04 + rise * 0.065) * length;
                    self.edge = edge;
                    let u = drive - incoming * 2. + turbulence;
                    // Vortex shedding at the edge dissipates flow quadratically.
                    let flow = u * 2. / ((u * (u.v.signum() * 0.66) + 1.).sqrt() + 1.);
                    // A finite-width jet smooths rapid perturbations in transit.
                    let lag = length * 0.108 / speed + 1.;
                    let mut v = flow;
                    for stage in &mut self.velocity {
                        *stage = *stage + (v - *stage) / lag;
                        v = *stage;
                    }
                    self.jet.push(v);
                    incoming + flow * (k(1.) - p[2] * 0.035)
                }
                Driver::Reed | Driver::Lip => {
                    let reed = model.driver == Driver::Reed;
                    let aperture = if reed {
                        opening(k(1.) - valve.x * (p[1] * 0.56 + 0.84), REED_CONTACT)
                    } else {
                        opening(valve.x + p[1] * 0.25 - 0.14, TISSUE_CONTACT)
                    };
                    let flow = bernoulli(drop, aperture * if reed { 0.58 } else { 0.85 });
                    let omega = step * p[10] * (TAU * if reed { 6.5 } else { 0.68 });
                    valve.advance(omega, if reed { k(0.55) } else { k(0.14) }, drop - flow);
                    incoming * (p[2] * 0.028 + 0.972) + flow + turbulence * aperture
                }
                Driver::Vocal(..) => {
                    // Mucosal wave approximation. Lower and upper margins lead
                    // and lag displacement; converging folds receive opening work.
                    let gap = valve.x + 0.26 - p[1] * 0.25;
                    let lower = opening(gap + valve.v * 0.22, TISSUE_CONTACT);
                    let upper = opening(gap - valve.v * 0.22, TISSUE_CONTACT);
                    let area = lower * upper * 2. / (lower + upper + 0.001);
                    let flow = bernoulli(drop, area * 0.34);
                    let load = drop - flow;
                    let force = load * ((lower - upper) / (lower + upper + 0.09) * 0.6 + 0.1)
                        + opening(k(0.) - gap, TISSUE_CONTACT) * 0.8;
                    valve.advance(
                        step * (TAU * 0.943),
                        k(0.19) + valve.x * valve.x * 3.,
                        force,
                    );
                    incoming + flow * p[10] + turbulence * (area + 0.08)
                }
                _ => unreachable!(),
            };
            // Pressure continuity and conserved volume flow at every junction.
            // An open finger hole is a shunt inertance vented to atmosphere.
            let mut right = outgoing;
            let mut radiated = k(0.);
            for i in 0..self.sections.len() {
                let (left, rest) = self.sections.split_at_mut(i + 1);
                let s = &mut left[i];
                let f = s.outward.read(length * s.fraction);
                s.outward.push(right * wall);
                if let Some(next) = rest.first() {
                    let b = next.inward.read(length * next.fraction);
                    let incident = (s.area * f + next.area * b) * 2.;
                    let area = s.area + next.area;
                    let pressure = if i == 3
                        && let Some((outward, inward, nostril)) = &mut self.nose
                    {
                        // Three-port pressure junction with a variable velopharyngeal opening.
                        let travel = p[8] * (1. / MM_PER_SAMPLE);
                        let returning = inward.read(travel);
                        let arrival = outward.read(travel);
                        let opening = p[7] * 1.4;
                        let pressure = (incident + returning * opening * 2.) / (area + opening);
                        outward.push((pressure - returning) * 0.95);
                        *nostril = *nostril + (arrival - *nostril) * 0.31;
                        inward.push(*nostril * (-0.82));
                        radiated = radiated + (arrival - *nostril) * p[7] * 0.82;
                        pressure
                    } else if let Some(h) = model.holes.get(i) {
                        let open = h
                            .opening_curve
                            .as_ref()
                            .map_or(h.opening, |lane| f64::from(control(lane, index, span)));
                        // Trapezoidal shunt inertance, including end correction.
                        let admittance = h.diameter_mm.powi(2) * open * 0.5 * MM_PER_SAMPLE
                            / (3. + 0.75 * h.diameter_mm);
                        // On closing, shed the flow through the occluded area.
                        let kept = if open < s.last_open {
                            open / s.last_open
                        } else {
                            1.
                        };
                        let memory = s.vent_memory * (kept * 0.999);
                        s.last_open = open;
                        let pressure = (incident - memory) / (area + admittance);
                        let flow = pressure * admittance + memory;
                        s.vent_memory = flow + pressure * admittance;
                        radiated = radiated + (flow - s.vent_flow) / area;
                        s.vent_flow = flow;
                        pressure
                    } else {
                        incident / area
                    };
                    s.inward.push((pressure - f) * wall);
                    right = pressure - b;
                    if vocal && i == 7 {
                        // Unvoiced turbulence at the front constriction.
                        right = right + p[9] * breath * (self.hiss * 0.016);
                    }
                } else {
                    // The open end inverts pressure. The end correction sets the
                    // low-pass reflection delay and its complementary radiation.
                    self.bell = self.bell + (f - self.bell) / (radiation + 1.);
                    s.inward.push(self.bell * loss * (-wall));
                    radiated = radiated + f - self.bell;
                }
            }
            radiated
                * match model.driver {
                    Driver::Vocal(..) => 215.,
                    Driver::Lip => 14.,
                    Driver::Jet => 8.,
                    _ => 3.,
                }
        })
    }
}
