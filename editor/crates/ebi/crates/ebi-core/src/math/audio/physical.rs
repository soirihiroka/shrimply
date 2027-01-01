//! Modal strings and air columns. The const generic is the number of active
//! parameter derivatives. Only the fit path carries a Jacobian.
mod airway;
pub mod drum;
mod dual;
use airway::Airway;
pub use airway::{Hole, VOCAL, Vowel, WIND};
mod fit;
use super::control;
use crate::audio::RATE;
use dual::D;
pub use fit::{Fit, Take, fit_many};
use serde::{Deserialize, Serialize};
use std::{
    f64::consts::{PI, TAU},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Driver {
    Strike(u8),
    Pick,
    Hammer,
    Bow,
    Jet,
    Reed,
    Lip,
    Vocal(Vowel, Vowel),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instrument {
    pub driver: Driver,
    #[serde(default)]
    pub studio: bool,
    pub params: Box<[f64]>,
    pub reference_hz: f64,
    pub holes: Arc<[Hole]>,
    pub articulation: Option<Arc<[f32]>>,
    pub motion: Option<Arc<[f32]>>,
}

impl Instrument {
    pub fn validate(&self) -> Result<(), String> {
        let controls = self.driver.parameters();
        if self.params.len() != controls.len()
            || self
                .params
                .iter()
                .zip(controls)
                .any(|(&x, p)| !(p.min..=p.max).contains(&x))
        {
            return Err("invalid physical instrument parameters".into());
        }
        if matches!(self.driver, Driver::Jet | Driver::Reed | Driver::Lip) {
            if !(0.0..=13000.).contains(&self.reference_hz) || self.reference_hz == 0. {
                return Err("invalid bore reference pitch".into());
            }
            if self.holes.len() > 12
                || self.holes.iter().any(|h| {
                    !(0.01..=0.99).contains(&h.position)
                        || !(0.5..=30.).contains(&h.diameter_mm)
                        || !(0.0..=1.).contains(&h.opening)
                })
            {
                return Err("invalid tone hole geometry".into());
            }
            if self.params[6] < self.min_length() {
                return Err("list tone holes in increasing order with at least 7.15 mm between holes and both ends".into());
            }
        } else if !self.holes.is_empty() {
            return Err("tone holes require a wind instrument".into());
        }
        Ok(())
    }
    // The fractional interpolator needs two samples on each section.
    fn min_length(&self) -> f64 {
        let mut left = 0.;
        let mut shortest: f64 = 1.;
        for right in self.holes.iter().map(|h| h.position).chain([1.]) {
            shortest = shortest.min(right - left);
            left = right;
        }
        2. * airway::MM_PER_SAMPLE / shortest.max(f64::EPSILON)
    }
}

pub struct Parameter {
    pub name: &'static str,
    pub min: f64,
    pub max: f64,
    pub default: f64,
}
const fn param(name: &'static str, min: f64, max: f64, default: f64) -> Parameter {
    Parameter {
        name,
        min,
        max,
        default,
    }
}
pub const STRING: [Parameter; 13] = [
    param("position", 0.015, 0.985, 0.19),
    param("pickup", 0.01, 0.99, 0.24),
    param("stiffness", 0., 0.01, 0.00012),
    param("loss", 0.08, 60., 2.1),
    param("damping", 0., 1., 0.36),
    param("hardness", 0., 1., 0.52),
    param("coupling", 0., 1., 0.),
    param("unison_cents", -40., 40., 3.),
    param("contact_ms", 0., 15., 0.),
    param("force", 0.01, 2., 1.),
    param("bridge", 0., 1., 0.46),
    param("body_scale", 0.5, 2., 1.),
    param("body_decay", 0.25, 4., 1.),
];
impl Driver {
    pub fn parameters(self) -> &'static [Parameter] {
        match self {
            Self::Strike(_) => &drum::PARAMETERS,
            Self::Pick | Self::Hammer | Self::Bow => &STRING,
            Self::Vocal(..) => &VOCAL,
            _ => &WIND,
        }
    }
}
pub fn frequency(note: f64) -> f64 {
    440. * ((note - 69.) / 12.).exp2()
}
// Start from a half-wave open pipe or a quarter-wave valve pipe.
// Allow for valve loading and a nominal 6 mm radiation correction.
pub fn bore_length(driver: Driver, hz: f64) -> f64 {
    let fraction = match driver {
        Driver::Jet => 0.5,
        Driver::Reed => 0.244,
        Driver::Lip => 0.266,
        _ => unreachable!(),
    };
    (airway::SOUND_SPEED_MM_S * fraction / hz - 6.).clamp(WIND[6].min, WIND[6].max)
}
const MODES: usize = 48;
const FS: f64 = RATE as f64;

struct Mode<const N: usize> {
    ratio: D<N>,
    radius: D<N>,
    coupling: D<N>,
    pickup: D<N>,
    bridge: f64,
    real: D<N>,
    imag: D<N>,
    cos: D<N>,
    sin: D<N>,
}

// 63-tap Blackman-windowed half-band FIR. Symmetry and the zero
// alternate taps leave only 16 multiplies per 48 kHz output sample.
struct Decimator<const N: usize> {
    ring: [D<N>; 64],
    pos: usize,
}
impl<const N: usize> Decimator<N> {
    fn pair(&mut self, a: D<N>, b: D<N>) -> D<N> {
        static TAPS: std::sync::LazyLock<[f64; 16]> = std::sync::LazyLock::new(|| {
            std::array::from_fn(|i| {
                let n = (2 * i + 1) as f64;
                let w = PI * n / 32.;
                (0.42 + 0.5 * w.cos() + 0.08 * (2. * w).cos()) * (n * PI * 0.5).sin() / (n * PI)
            })
        });
        self.ring[self.pos] = a;
        self.ring[self.pos + 1] = b;
        self.pos = (self.pos + 2) % 64;
        let c = self.pos + 32;
        let mut y = self.ring[c % 64] * 0.5;
        for (i, &h) in TAPS.iter().enumerate() {
            let n = i * 2 + 1;
            y = y + (self.ring[(c + n) % 64] + self.ring[(c - n) % 64]) * h;
        }
        y
    }
}
pub(super) struct Bank<const N: usize> {
    instrument: Instrument,
    body: Body<N>,
    decimator: Decimator<N>,
}
enum Body<const N: usize> {
    String(Box<StringBank<N>>),
    Air(Box<Airway<N>>),
    Strike(Box<drum::Strike<N>>),
}
impl<const N: usize> Bank<N> {
    pub(super) fn new(instrument: &Instrument, seed: u32, active: &[usize]) -> Self {
        let driver = instrument.driver;
        let params: Box<[_]> = instrument
            .params
            .iter()
            .enumerate()
            .map(|(i, &x)| D::variable(x, i, active))
            .collect();
        let body = match driver {
            Driver::Pick | Driver::Hammer | Driver::Bow => Body::String(Box::new(StringBank::new(
                driver,
                params.as_ref().try_into().unwrap(),
            ))),
            Driver::Strike(key) => Body::Strike(Box::new(drum::Strike::new(
                key,
                &params,
                seed,
                instrument.studio,
            ))),
            _ => Body::Air(Box::new(Airway::new(instrument, params, seed))),
        };
        Self {
            instrument: instrument.clone(),
            body,
            decimator: Decimator {
                ring: [D::constant(0.); 64],
                pos: 0,
            },
        }
    }
    fn sample(&mut self, step: D<N>, index: i64, span: i64) -> [D<N>; 2] {
        let default = if matches!(self.instrument.driver, Driver::Strike(_)) {
            0.
        } else {
            1.
        };
        let motion = self
            .instrument
            .motion
            .as_ref()
            .map_or(default, |lane| f64::from(control(lane, index, span)));
        let mono = match &mut self.body {
            Body::String(s) if self.instrument.driver == Driver::Bow => {
                let mut sample = || s.sample(step * 0.5, Driver::Bow, motion, index);
                self.decimator.pair(sample(), sample())
            }
            Body::String(s) => s.sample(step, self.instrument.driver, motion, index),
            Body::Strike(d) => {
                let mono = if self.instrument.studio {
                    let mut sub = |i| d.tick(i, step * 0.5, motion);
                    self.decimator.pair(sub(index * 2), sub(index * 2 + 1))
                } else {
                    d.tick(index, step, motion)
                };
                return d.capture(mono);
            }
            Body::Air(w) => {
                let [a, b] = w.pair(&self.instrument, step * 0.5, motion, index, span);
                self.decimator.pair(a, b)
            }
        };
        [mono; 2]
    }
}
// Passive bridge: each matching mode in an initially silent string
// receives the opposite of the coupling force on the driven string.
struct Resonator<const N: usize> {
    x: D<N>,
    v: D<N>,
    c: D<N>,
    s: D<N>,
}
impl<const N: usize> Resonator<N> {
    fn silent() -> Self {
        let z = D::constant(0.);
        Self {
            x: z,
            v: z,
            c: z,
            s: z,
        }
    }
    fn advance(&mut self, impulse: D<N>) {
        let v = self.v + impulse;
        (self.x, self.v) = (self.c * self.x + self.s * v, self.c * v - self.s * self.x);
    }
}

// The driving point is the bridge. These modes stay put when the player
// frets a string. The first few modes represent air and top-plate motion.
struct Soundboard<const N: usize> {
    modes: [Resonator<N>; 8],
    cross: D<N>,
    through: D<N>,
    velocity: D<N>,
    weights: [f64; 8],
}
impl<const N: usize> Soundboard<N> {
    fn new(driver: Driver, rate: f64, params: &[D<N>]) -> Self {
        let bands = match driver {
            Driver::Pick => [
                (102., 195.),
                (195., 147.),
                (286., 100.),
                (405., 98.),
                (528., 87.),
                (692., 80.),
                (976., 69.),
                (1480., 52.),
            ],
            Driver::Hammer => [
                (91., 150.),
                (157., 105.),
                (274., 76.),
                (480., 58.),
                (628., 65.),
                (855., 53.),
                (1210., 49.),
                (2040., 32.),
            ],
            Driver::Bow => [
                (277., 108.),
                (465., 92.),
                (551., 72.),
                (735., 62.),
                (1090., 48.),
                (1610., 41.),
                (2490., 28.),
                (3150., 22.),
            ],
            _ => unreachable!(),
        };
        let [bridge, scale, decay] = [params[10], params[11], params[12]];
        let modes = bands.map(|(hz, ms)| {
            let a = D::constant(hz * TAU / rate) / scale;
            let r = (D::constant(-6907.755 / (ms * rate)) / decay).exp();
            Resonator {
                c: r * a.cos(),
                s: r * a.sin(),
                ..Resonator::silent()
            }
        });
        // Rotate the two projected velocities. Both attachment vectors
        // have norm <= 1, so the junction cannot add kinetic energy.
        let angle = bridge * (206. / rate);
        Self {
            modes,
            cross: angle.sin(),
            through: angle.cos() - 1.,
            velocity: D::constant(0.),
            weights: [0.44, 0.47, 0.4, 0.34, 0.30, 0.28, 0.24, 0.22],
        }
    }
    fn advance(&mut self, impulse: D<N>) {
        self.velocity = D::constant(0.);
        for (mode, weight) in self.modes.iter_mut().zip(self.weights) {
            mode.advance(impulse * weight);
            self.velocity = self.velocity + mode.v * weight;
        }
    }
}

struct StringBank<const N: usize> {
    board: Soundboard<N>,
    bridge_speed: D<N>,
    modes: Box<[Mode<N>]>,
    params: [D<N>; STRING.len()],
    sympathetic: Box<[Resonator<N>]>,
    detune: D<N>,
    smoothing: D<N>,
    felt: D<N>,
    previous_step: f64,
    contact: D<N>,
}
impl<const N: usize> StringBank<N> {
    fn new(driver: Driver, params: [D<N>; STRING.len()]) -> Self {
        let k = D::constant;
        let rate = if driver == Driver::Bow { FS * 2. } else { FS };
        let mut energy = k(1e-10);
        let mut modes: Box<[Mode<N>]> = (1..=MODES)
            .map(|index| {
                let n = index as f64;
                let (ratio, radius, coupling, pickup, excitation) = {
                    let [position, pickup, stiffness, loss, damping, hardness, ..] = params;
                    // Pinned stiff string, normalized so changing B preserves f1.
                    let ratio = ((stiffness * (n * n) + 1.) / (stiffness + 1.)).sqrt() * n;
                    let radius = ((loss + damping * (0.18 * (n * n - 1.))) * (-1. / rate)).exp();
                    let shape = (position * (PI * n)).sin();
                    let read = (pickup * (PI * n)).sin();
                    let width = k(0.18) - hardness * 0.171;
                    let contact = shape * (width * width * (-n * n)).exp();
                    let excitation = match driver {
                        Driver::Pick => contact * (1. / n),
                        Driver::Hammer => contact,
                        _ => k(0.),
                    };
                    let weight = if driver == Driver::Bow {
                        contact
                    } else {
                        excitation * read
                    };
                    energy = energy + weight * weight;
                    (ratio, radius, contact, read, excitation)
                };
                Mode {
                    ratio,
                    radius,
                    coupling,
                    pickup,
                    bridge: 0.48 / (1. + 0.19 * n),
                    real: excitation,
                    imag: k(0.),
                    cos: k(0.),
                    sin: k(0.),
                }
            })
            .collect();
        {
            let norm = energy.sqrt();
            for m in &mut modes {
                m.coupling = m.coupling / norm;
                m.real = m.real / norm;
            }
        }
        let bridge_speed = modes.iter().fold(k(0.), |sum, m| sum + m.real * m.bridge);
        Self {
            board: Soundboard::new(driver, rate, &params),
            bridge_speed,
            modes,
            sympathetic: if params[6].v > 0. || params[6].g.iter().any(|x| *x != 0.) {
                (0..MODES).map(|_| Resonator::silent()).collect()
            } else {
                Box::default()
            },
            detune: (params[7] * (std::f64::consts::LN_2 / 1200.)).exp(),
            smoothing: k(1.) / (params[8] * (rate * 0.0002) + 1.),
            felt: k(0.),
            params,
            previous_step: 0.,
            contact: k(0.),
        }
    }

    fn retune(&mut self, step: D<N>) {
        self.previous_step = step.v;
        for (i, mode) in self.modes.iter_mut().enumerate() {
            let angle = mode.ratio * step * TAU;
            // Taper at Nyquist so a bend does not fold a high partial back in.
            let radius = |phase: D<N>| {
                if phase.v < PI - 0.05 {
                    mode.radius
                } else {
                    mode.radius * (phase * (-20.) + PI * 20.).positive()
                }
            };
            let r = radius(angle);
            mode.cos = angle.cos() * r;
            mode.sin = angle.sin() * r;
            if let Some(other) = self.sympathetic.get_mut(i) {
                let beta = angle * self.detune;
                let r = radius(beta);
                other.c = beta.cos() * r;
                other.s = beta.sin() * r;
            }
        }
    }

    fn sample(&mut self, step: D<N>, driver: Driver, motion: f64, index: i64) -> D<N> {
        if index % 8 == 0 && self.previous_step != step.v {
            self.retune(step);
        }
        let k = D::constant;
        let force = if driver == Driver::Bow {
            // Friction opposes slip. High relative velocity releases the
            // contact, while near zero slip entrains the string to the bow.
            let slip = k(0.29 * motion) - self.contact;
            let scaled = slip / (self.params[5] * 0.26 + 0.045);
            slip * 0.5 * self.params[9] / (scaled * scaled * scaled * scaled + 1.)
        } else {
            k(0.)
        };
        let impulse =
            self.board.velocity * self.board.cross - self.bridge_speed * self.board.through;
        self.board.advance(
            self.bridge_speed * self.board.cross + self.board.velocity * self.board.through,
        );
        self.bridge_speed = k(0.);
        let mut out = k(0.);
        let mut velocity = k(0.);
        for (i, m) in self.modes.iter_mut().enumerate() {
            m.real = m.real - impulse * m.bridge;
            if let Some(other) = self.sympathetic.get_mut(i) {
                let transfer = (m.real - other.v) * self.params[6] * 0.00023;
                m.real = m.real - transfer;
                other.advance(transfer);
                let signal = if driver == Driver::Pick {
                    other.x
                } else {
                    other.v
                };
                out = out + signal * m.pickup * 0.73;
            }
            let x = match driver {
                Driver::Pick | Driver::Hammer => m.real,
                _ => m.real + m.coupling * force,
            };
            (m.real, m.imag) = (m.cos * x - m.sin * m.imag, m.sin * x + m.cos * m.imag);
            let signal = if driver == Driver::Pick {
                m.imag
            } else {
                m.real
            };
            self.bridge_speed = self.bridge_speed + m.real * m.bridge;
            out = out + signal * m.pickup;
            if driver == Driver::Bow {
                velocity = velocity + m.real * m.coupling;
            }
        }
        self.contact = velocity;
        out = out + self.board.velocity * 1.35;
        // Compliant contact spreads the excitation over a short interval.
        // For a linear string filtering the impulse commutes with the modes.
        let signal = if driver == Driver::Bow {
            out
        } else {
            out * self.params[9]
        };
        self.felt = self.felt + (signal - self.felt) * self.smoothing;
        self.felt
    }
}
impl Bank<0> {
    pub(super) fn restrike(&mut self, previous: &mut Self, overlap: f64) {
        if let (Body::Strike(hit), Body::Strike(ringing)) = (&mut self.body, &mut previous.body) {
            hit.restrike(ringing, overlap);
        }
    }
    pub(super) fn tick(&mut self, step: f32, index: i64, span: i64) -> [f32; 2] {
        self.sample(D::constant(f64::from(step)), index, span)
            .map(|s| s.v as f32)
    }
}
