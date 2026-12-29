//! Reduced percussion model. Excite circular membrane or plate modes at
//! the strike radius and couple the fundamental to a second resonator.
use super::super::noise;
use super::{D, FS, PI, Parameter, TAU, param};

const BENDING_MODES: usize = 112;
const SCATTER_MODES: usize = 128;
pub(super) fn dense_plate(key: u8) -> bool {
    cymbal(key).is_some() && pad(key) != 53
}
pub(super) const STUDIO_MODES: usize = BENDING_MODES + SCATTER_MODES;
pub(super) const PARAMETERS: [Parameter; 22] = [
    param("velocity", 0., 1., 1.),
    param("tone", 0., 1., 0.6),
    param("ring", 0.1, 4., 1.),
    param("tension", 0.25, 4., 1.),
    param("mass", 0.25, 4., 1.),
    param("radius", 0.5, 2., 1.),
    param("position", 0., 1., 0.32),
    param("hardness", 0., 1., 0.55),
    param("coupling", 0., 1., 0.28),
    param("shell_ratio", 0.25, 4., 1.46),
    param("wires", 0., 2., 1.),
    param("damping", 0., 1., 0.38),
    param("wire_gap", 0., 1., 0.22),
    param("wire_tension", 0.2, 4., 1.),
    param("rim", 0., 1., 0.),
    param("flex", 0., 1., 0.52),
    param("grip", 0., 1., 0.),
    param("air_load", 0., 1., 0.38),
    param("port_hz", 25., 400., 78.),
    param("overhead", 0., 1., 0.),
    param("mic_height", 0.35, 3., 1.15),
    param("mic_spacing", 0., 2., 0.86),
];
// MIDI kit from B1. Repeat the two-octave playing surface from C4 for typing keys.
pub fn pad(key: u8) -> u8 {
    if (35..=59).contains(&key) {
        key
    } else {
        36 + (key % 24 + 12) % 24
    }
}
pub fn label(key: u8) -> &'static str {
    match pad(key) {
        35 | 36 => "Kick",
        37 => "Rim",
        38 | 40 => "Snare",
        39 => "Clap",
        41 => "Low floor tom",
        43 => "Floor tom",
        45 => "Low tom",
        47 => "Mid tom",
        48 => "High tom",
        50 => "High rack tom",
        42 => "Closed hat",
        44 => "Pedal hat",
        46 => "Open hat",
        49 | 57 => "Crash",
        51 | 59 => "Ride",
        52 => "China",
        53 => "Bell",
        54 => "Tambourine",
        55 => "Splash",
        56 => "Cowbell",
        58 => "Shaker",
        _ => unreachable!(),
    }
}
pub fn hat(key: u8) -> bool {
    matches!(pad(key), 42 | 44 | 46)
}
// These pads strike the same physical object at different locations.
pub(crate) fn cymbal(key: u8) -> Option<u8> {
    Some(match pad(key) {
        42 | 44 | 46 => 42,
        51 | 53 => 51,
        k @ (49 | 52 | 55 | 57 | 59) => k,
        _ => return None,
    })
}
pub fn tail(key: u8) -> u32 {
    match pad(key) {
        42 => 460,
        44 => 300,
        58 => 390,
        37 | 39 => 440,
        49 | 51..=53 | 57 | 59 => 3900,
        46 => 2100,
        54 | 55 => 1380,
        _ => 950,
    }
}

struct Mode<const N: usize> {
    frequency: D<N>,
    loss: D<N>,
    x: D<N>,
    v: D<N>,
    c: D<N>,
    s: D<N>,
}
impl<const N: usize> Mode<N> {
    fn new(frequency: D<N>, loss: D<N>, v: D<N>) -> Self {
        let z = D::constant(0.);
        Self {
            frequency,
            loss,
            x: z,
            v,
            c: z,
            s: z,
        }
    }
    fn tune(&mut self, step: D<N>) {
        let phase = self.frequency * step * (TAU / 440.);
        let taper = if phase.v < PI * 0.91 {
            self.loss
        } else {
            self.loss * (phase * (-1. / (PI * 0.09)) + 1. / 0.09).positive()
        };
        self.c = phase.cos() * taper;
        self.s = phase.sin() * taper;
    }
    fn tick(&mut self, retention: D<N>) -> D<N> {
        (self.x, self.v) = (
            (self.x * self.c + self.v * self.s) * retention,
            (self.v * self.c - self.x * self.s) * retention,
        );
        self.x
    }
}
// A bundle of slightly mismatched wires against the underside of the
// resonant head. Coordinates are measured in velocity-samples. Each wire
// can leave the head and come back into contact independently.
struct Wire<const N: usize> {
    x: D<N>,
    v: D<N>,
    spring: D<N>,
    gap: D<N>,
}
struct Snare<const N: usize> {
    wires: [Wire<N>; 6],
    loading: D<N>,
    activity: D<N>,
}
impl<const N: usize> Snare<N> {
    fn new(amount: D<N>, tension: D<N>, gap: D<N>) -> Self {
        let z = D::constant(0.);
        Self {
            wires: std::array::from_fn(|i| {
                let freq = [219., 251., 306., 345., 412., 483.][i];
                Wire {
                    x: z,
                    v: z,
                    spring: tension * (TAU * freq / FS).powi(2),
                    gap: gap * (0.55 + 0.19 * i as f64),
                }
            }),
            loading: amount * 0.105,
            activity: z,
        }
    }
    fn collide(&mut self, head: &mut Mode<N>, step: D<N>, dt: f64) -> D<N> {
        // Mode x stores angular frequency times displacement. The low
        // frequency floor bounds travel even during deep pitch bends.
        let omega = head.frequency * step * (TAU / (440. * dt));
        let skin = head.x * self.loading / (omega * omega + 0.0001).sqrt();
        let mut impulse = D::constant(0.);
        for w in &mut self.wires {
            let overlap = (skin - w.x - w.gap).positive();
            // Non-adhesive compliant impact with bounded stiffness.
            let speed = head.v * self.loading - w.v;
            let contact =
                (overlap * 0.046 + speed * 0.18).positive() * (overlap / (overlap + 0.065));
            w.v = w.v * (1. - 0.004 * dt) + (contact - w.x * w.spring) * dt;
            w.x = w.x + w.v * dt;
            impulse = impulse + contact * dt;
        }
        head.v = head.v - impulse * self.loading;
        self.activity = self.activity * (1. - 0.012 * dt) + impulse;
        (self.activity * 2.4).tanh()
    }
}

// Pressure couples opposite motions of the two heads. A vent stores kinetic
// energy in its moving plug of air. Rotate normalized coordinates so the
// junction itself neither creates nor destroys energy, even at high tuning.
struct Cavity<const N: usize> {
    pressure: D<N>,
    flow: D<N>,
    drive: (D<N>, D<N>),
    vent: (D<N>, D<N>),
    leakage: f64,
    radiation: D<N>,
}
impl<const N: usize> Cavity<N> {
    fn new(load: D<N>, port: D<N>, hz: f64, rate: f64) -> Self {
        let rotation = |phase: D<N>| (phase.cos(), phase.sin());
        Self {
            pressure: D::constant(0.),
            flow: D::constant(0.),
            drive: rotation(load * (TAU * hz / rate)),
            vent: rotation(port * (TAU / rate)),
            leakage: (-1. / (0.036 * rate)).exp(),
            radiation: load * 0.65,
        }
    }

    fn tick(&mut self, front: &mut D<N>, back: &mut D<N>, retain: D<N>) -> D<N> {
        use std::f64::consts::FRAC_1_SQRT_2;
        let relative = (*front - *back) * FRAC_1_SQRT_2;
        let (c, s) = self.drive;
        let impulse = (relative * (c - 1.) - self.pressure * s) * FRAC_1_SQRT_2;
        *front = *front + impulse;
        *back = *back - impulse;
        let pressure = self.pressure * c + relative * s;
        let (c, s) = self.vent;
        self.pressure = (pressure * c - self.flow * s) * retain;
        self.flow = (self.flow * c + pressure * s) * self.leakage * retain;
        self.flow * self.radiation
    }
}

// Image sources for the floor and side walls. Dimensions in metres, with
// the capsule pair aimed down at the kit. The fractional part of each
// propagation time stays on the derivative path for microphone fitting.
struct Path<const N: usize> {
    delay: usize,
    taps: [D<N>; 2],
}
struct Overheads<const N: usize> {
    mix: D<N>,
    paths: [[Path<N>; 4]; 2],
    history: Box<[D<N>]>,
    cursor: usize,
    air: D<N>,
    pole: D<N>,
}
impl<const N: usize> Overheads<N> {
    fn new(key: u8, mix: D<N>, height: D<N>, spacing: D<N>) -> Self {
        let x = match key {
            42 | 44 | 46 | 49 => -0.58,
            37..=40 | 50 => -0.21,
            41 | 43 | 45 | 51 | 53 | 57 | 59 => 0.61,
            _ => 0.,
        };
        let mut len = 0;
        let paths = [-0.5, 0.5].map(|side| {
            let mic = spacing * side;
            // A 4.6 m wide room, with the kit 2 m from its left wall.
            [
                (x, 0., 1.),
                (x, 1.5, 0.47),
                (-4. - x, 0., 0.44),
                (5.2 - x, 0., 0.38),
            ]
            .map(|(source, extra, reflection)| {
                let dx = mic - source;
                let dy = height + extra;
                let distance = (dx * dx + dy * dy).sqrt();
                let samples = distance * (FS * 1000. / super::airway::SOUND_SPEED_MM_S);
                let delay = samples.v.floor() as usize;
                len = len.max(delay + 2);
                let fraction = samples - delay as f64;
                let gain = (dy / distance + 1.) * (0.5 * reflection) / (distance + 0.2);
                Path {
                    delay,
                    taps: [gain * (D::constant(1.) - fraction), gain * fraction],
                }
            })
        });
        Self {
            mix,
            paths,
            history: vec![D::constant(0.); len].into_boxed_slice(),
            cursor: 0,
            air: D::constant(0.),
            pole: (height * (-0.55) - 1.25).exp(),
        }
    }
    fn tick(&mut self, close: D<N>) -> [D<N>; 2] {
        self.air = close + (self.air - close) * self.pole;
        self.history[self.cursor] = self.air;
        let len = self.history.len();
        let out = std::array::from_fn(|ch| {
            let mut wet = D::constant(0.);
            for path in &self.paths[ch] {
                let i = self.cursor + len - path.delay;
                let j = if i >= len { i - len } else { i };
                let k = if j == 0 { len - 1 } else { j - 1 };
                wet = wet + self.history[j] * path.taps[0] + self.history[k] * path.taps[1];
            }
            close + (wet - close) * self.mix
        });
        self.cursor = (self.cursor + 1) % len;
        out
    }
}

pub(super) struct Strike<const N: usize> {
    cavity: Option<Cavity<N>>,
    mics: Option<Overheads<N>>,
    dt: f64,
    noise_gain: f64,
    snare: Option<Snare<N>>,
    flex: D<N>,
    velocity: D<N>,
    grip: D<N>,
    remaining: D<N>,
    modes: Box<[Mode<N>]>,
    haze: Box<[(Mode<N>, D<N>, D<N>)]>,
    stick: D<N>,
    wire_rise: f64,
    bloom: f64,
    bloom_rate: f64,
    plate: bool,
    head: Mode<N>,
    shell: Mode<N>,
    coupling: D<N>,
    bend: D<N>,
    bend_loss: f64,
    wires: D<N>,
    wire_loss: D<N>,
    impact: D<N>,
    impact_loss: D<N>,
    hp: f64,
    lp: D<N>,
    low: D<N>,
    high: D<N>,
    clap: bool,
    rattle: bool,
    seed: u32,
    last_step: f64,
}
impl<const N: usize> Strike<N> {
    pub(super) fn new(key: u8, params: &[D<N>], seed: u32, studio: bool) -> Self {
        let k = pad(key);
        let dt = if studio { 0.5 } else { 1. };
        let rate = FS / dt;
        let skin = matches!(k, 35 | 36 | 38 | 40 | 41 | 43 | 45 | 47 | 48 | 50);
        let [
            v,
            t,
            ring_time,
            tension,
            mass,
            radius,
            position,
            hardness,
            coupling,
            shell_ratio,
            wires,
            damping,
            wire_gap,
            wire_tension,
            rim,
            flex,
            grip,
            air_load,
            port_hz,
            overhead,
            mic_height,
            mic_spacing,
        ]: [D<N>; PARAMETERS.len()] = params.try_into().unwrap();
        let mut seed = seed.max(1);
        let a = D::constant;
        // Fundamental, bend ratio, membrane level, modal level, wire level, wire band.
        let (hz, bend, body, ring, buzz, lo, hi) = match k {
            35 | 36 => (
                if k == 35 { 62. } else { 77. },
                0.24,
                1.38,
                0.69,
                0.28,
                175.,
                1450.,
            ),
            37 => (435., 0.05, 0.28, 0.67, 0.65, 900., 6500.),
            38 | 40 => (
                if k == 38 { 196. } else { 233. },
                0.088,
                0.95,
                0.89,
                0.86,
                630.,
                5250.,
            ),
            39 => (630., 0., 0., 0.045, 1.8, 580., 4300.),
            41 | 43 | 45 | 47 | 48 | 50 => (
                84. * 2f64.powf((k - 41) as f64 / 7.),
                0.135,
                1.,
                0.71,
                0.39,
                340.,
                4100.,
            ),
            42 => (333., 0.017, 0.25, 0.12, 0.66, 4500., 14200.),
            44 => (406., 0.012, 0.21, 0.12, 0.56, 3100., 9600.),
            46 => (553., 0.025, 0.25, 0.1, 0.6, 3500., 11700.),
            53 | 56 => (
                if k == 56 { 548. } else { 830. },
                0.,
                0.43,
                0.65,
                0.09,
                2800.,
                14000.,
            ),
            54 | 58 => (
                4240.,
                0.,
                0.,
                if k == 58 { 0.11 } else { 0.21 },
                0.7,
                4200.,
                16700.,
            ),
            51 | 59 => (
                if k == 51 { 622. } else { 716. },
                0.012,
                0.091,
                0.23,
                0.54,
                2500.,
                9900.,
            ),
            52 => (302., 0.048, 0.16, 0.23, 0.74, 1300., 8200.),
            55 => (735., 0.015, 0.13, 0.12, 0.59, 2800., 13500.),
            57 => (366., 0.028, 0.19, 0.15, 0.6, 1600., 8900.),
            _ => (426., 0.026, 0.22, 0.14, 0.68, 1850., 9200.),
        };
        let plate = hat(k) || matches!(k, 49 | 51 | 52 | 54 | 55 | 57..=59);
        let snare = matches!(k, 38 | 40);
        let kick = k <= 36;
        let ride = matches!(k, 51 | 59);
        let crash = matches!(k, 49 | 52 | 55 | 57);
        let tuning = (tension / mass).sqrt() / radius;
        let fundamental = tuning * hz;
        let seconds = ring_time * (tail(k) as f64 * 0.001);
        let loss = |time: D<N>| (a(-6.908 / rate) / time).exp();
        let level = v * (v * 0.5 + 0.5);
        let random = |seed: &mut u32| f64::from(noise(seed));
        // Low-order circular modes. The split partners model imperfect rim
        // symmetry. A second membrane and enclosed air load the lower modes.
        let ratios = if matches!(k, 53 | 56) {
            [1.48, 1.86, 2.45, 2.79, 3.12, 4.24, 5.31, 6.56]
        } else {
            [1.55, 2.08, 2.32, 2.65, 2.92, 3.21, 3.65, 4.14]
        };
        let dense = studio && dense_plate(k);
        let mut modes: Vec<_> = (0..if dense {
            BENDING_MODES
        } else if plate {
            28
        } else {
            16
        })
            .map(|i| {
                let r = if plate {
                    1.15 + (i as f64 + 0.42 * random(&mut seed)) * if dense { 0.115 } else { 0.46 }
                } else {
                    ratios[i / 2] * (1. + 0.013 * random(&mut seed))
                };
                let freq = fundamental * r;
                let patch = (hardness * (-0.145) + 0.155) * r;
                let shape = (position * (r * PI * 0.5)).sin();
                let weight = shape * (patch * patch * (-1.)).exp();
                let scatter = if plate {
                    random(&mut seed) * if dense { 0.315 } else { 0.63 }
                } else if i % 2 == 0 {
                    0.75 + random(&mut seed) * 0.18
                } else {
                    0.24 + random(&mut seed) * 0.21
                };
                let strength = level * weight * (t * 0.36 + 0.4) * (ring * scatter);
                let duration = if plate {
                    0.42
                } else if snare || k == 37 {
                    0.34
                } else {
                    0.69
                };
                Mode::new(
                    freq,
                    loss(seconds * duration / (damping * (0.092 * r * r) + 1.)),
                    strength,
                )
            })
            .collect();
        if snare || k == 37 || matches!(k, 41 | 43 | 45 | 47 | 48 | 50) {
            for (i, hz) in [431., 827., 1292., 2043., 3241.].into_iter().enumerate() {
                let n = i as f64;
                modes.push(Mode::new(
                    a(hz) / radius,
                    loss(seconds * (0.18 / (1. + n * 0.38))),
                    level * rim * (hardness * 0.55 + 0.41) * (0.77 / (1. + n * 0.42)),
                ));
            }
        }
        // A diffuse, high-order modal field driven by transient scattering.
        // Each band has its own bandwidth, energy envelope and random force.
        // High modes damp first. The plate builds up after the stick transient.
        let (center, width, count) = if hat(k) {
            (4900., 3500., 22)
        } else if plate {
            (3150., 2450., 28)
        } else if snare || k == 39 {
            (2110., 1580., 14)
        } else if kick {
            (490., 370., 6)
        } else {
            (1220., 970., 8)
        };
        let count = if dense { SCATTER_MODES } else { count };
        let haze = (0..count)
            .map(|i| {
                let z = (i as f64 + 0.5 + 0.38 * random(&mut seed)) / count as f64 * 2. - 1.;
                // Large plates also radiate short, bright modes above the initial wash.
                let f = if crash {
                    700. + 11000. * ((z + 1.) * 0.5).powf(1.35)
                } else {
                    center + z * width
                };
                let frequency = tuning * (f * (0.94 + random(&mut seed) * 0.058));
                let bw = if plate { 0.0028 } else { 0.013 } * (1.45 + random(&mut seed)) * dt;
                let modal = Mode::new(frequency, a(1. - bw), a(0.));
                let weight = if plate {
                    0.88
                } else if kick {
                    0.35
                } else {
                    0.68
                };
                let strength = level
                    * wires
                    * (weight * buzz * (bw / count as f64).sqrt() * 2.8)
                    * (t * (0.6 * z) + 1.);
                let life = if crash {
                    1.36
                } else if ride {
                    0.93
                } else if plate {
                    1.42
                } else if snare {
                    0.64
                } else {
                    0.36
                };
                (
                    modal,
                    strength,
                    loss(seconds * life / (damping * (z * z * 1.3 + 0.42) + 0.76)),
                )
            })
            .collect();
        let noise_time = if snare {
            0.41
        } else if kick {
            0.15
        } else if plate {
            0.72
        } else {
            0.24
        };
        let rise_seconds = if crash {
            0.072
        } else if k == 46 {
            0.018
        } else if snare {
            0.004
        } else {
            0.002
        };
        let air = (t * 0.58 + 0.42) * (v * 0.3 + 0.7) * (-TAU * hi / rate);
        Self {
            dt,
            noise_gain: (rate / FS).sqrt(),
            cavity: skin.then(|| {
                Cavity::new(
                    air_load,
                    port_hz,
                    if kick {
                        62.
                    } else if snare {
                        156.
                    } else {
                        94.
                    },
                    rate,
                )
            }),
            mics: (overhead.v > 0. || overhead.g.iter().any(|&g| g != 0.))
                .then(|| Overheads::new(k, overhead, mic_height, mic_spacing)),
            snare: snare.then(|| Snare::new(wires, wire_tension, wire_gap)),
            velocity: v,
            flex,
            grip,
            remaining: a(1.),
            modes: modes.into_boxed_slice(),
            haze,
            stick: a(0.),
            wire_rise: 0.,
            bloom: 0.,
            bloom_rate: 1. - (-1. / (rise_seconds * rate)).exp(),
            plate,
            head: Mode::new(
                fundamental,
                loss(
                    seconds
                        * if snare {
                            0.53
                        } else if crash {
                            0.27
                        } else if plate {
                            0.72
                        } else {
                            0.91
                        }
                        / (damping * 1.2 + 0.8),
                ),
                level * (position * (PI * 0.5)).cos() * body,
            ),
            shell: Mode::new(
                fundamental * shell_ratio * if kick { 1.08 } else { 0.93 },
                loss(seconds * if snare { 0.28 } else { 0.59 }),
                level * (ring * if plate { 0.16 } else { 0.62 }),
            ),
            coupling: coupling * dt,
            bend: v * bend,
            bend_loss: (-6.908 / (rate * if kick { 0.29 } else { 0.36 })).exp(),
            wires: level * wires * (buzz * if plate { 0.73 } else { 0.59 }),
            wire_loss: loss(seconds * noise_time),
            impact: v
                * v
                * (hardness * 0.56 + 0.15)
                * if ride {
                    1.42
                } else if kick {
                    0.18
                } else {
                    0.71
                },
            impact_loss: loss((hardness * (-0.014) + 0.033) * if ride { 2.9 } else { 1. }),
            hp: 1. - (-TAU * lo / rate).exp(),
            lp: a(1.) - air.exp(),
            low: a(0.),
            high: a(0.),
            clap: k == 39,
            rattle: matches!(k, 54 | 58),
            seed,
            last_step: 0.,
        }
    }

    pub(super) fn capture(&mut self, mono: D<N>) -> [D<N>; 2] {
        self.mics.as_mut().map_or([mono; 2], |m| m.tick(mono))
    }

    // A fresh contact partially arrests the previous plate velocity at
    // the stick. Exchange motion with the new stroke without adding energy.
    pub(super) fn restrike(&mut self, ringing: &mut Self, overlap: f64) {
        let transfer = self.velocity
            * ringing.velocity
            * self.flex
            * self.remaining
            * ringing.remaining
            * (0.38 * overlap);
        for (a, b) in self.modes.iter_mut().zip(&mut ringing.modes) {
            let dv = (a.v - b.v) * transfer;
            a.v = a.v - dv;
            b.v = b.v + dv;
        }
    }

    pub(super) fn tick(&mut self, i: i64, step: D<N>, choke: f64) -> D<N> {
        if i % 8 == 0 {
            if self.last_step != step.v {
                for m in &mut self.modes {
                    m.tune(step)
                }
                for (m, _, _) in &mut self.haze {
                    m.tune(step)
                }
                self.shell.tune(step);
                self.last_step = step.v;
            }
            self.head.tune(step * (self.bend + 1.));
        }
        self.bend = self.bend * self.bend_loss;
        // Opposite forces across a dissipative junction model energy
        // transfer between the batter head and the resonating shell.
        let force = (self.head.v - self.shell.v) * self.coupling * 0.00026;
        self.head.v = self.head.v - force;
        self.shell.v = self.shell.v + force;
        let activity = self
            .snare
            .as_mut()
            .map(|s| s.collide(&mut self.shell, step, self.dt));
        // Hand contact removes vibration from the state, with greater
        // losses for short-wavelength modes. Reopening never restores it.
        let pressure = (self.grip * (104. / FS) + choke * (285. / FS)) * self.dt;
        let retain = D::constant(1.) - pressure;
        let treble = retain - pressure * 0.54;
        let body = retain + pressure * 0.24;
        self.remaining = self.remaining * retain;
        let port = self.cavity.as_mut().map_or(D::constant(0.), |c| {
            c.tick(&mut self.head.v, &mut self.shell.v, body)
        });
        let mut out = self.head.tick(body) + self.shell.tick(body) + port;
        if self.plate && !self.rattle {
            // The cymbal flexes under the stick. An amplitude-dependent
            // orthogonal rotation transfers energy between bending modes
            // without the runaway energy of explicit cubic forces.
            let z = (self.head.x + self.shell.x) * self.flex * (0.36 * self.dt);
            let b = z * 2. / (z * z + 1.);
            let a = D::constant(1.) - z * b;
            let offset = (i as usize / 8) % 2;
            for [left, right] in self.modes[offset..].as_chunks_mut::<2>().0 {
                let (x, y) = (left.v, right.v);
                left.v = x * a - y * b;
                right.v = x * b + y * a;
            }
        }
        let x = f64::from(noise(&mut self.seed));
        for mode in &mut self.modes {
            if self.rattle && x > 1. - 0.032 * self.dt {
                mode.v = mode.v + self.wires * (0.026 * x)
            }
            out = out + mode.tick(retain);
        }
        let x = x * self.noise_gain;
        self.bloom += (1. - self.bloom) * self.bloom_rate;
        self.wire_rise += (1. - self.wire_rise) * (0.003 * self.dt);
        self.low = self.low + (D::constant(x) - self.low) * self.lp;
        self.high = self.high + (self.low - self.high) * self.hp;
        let mut diffuse = D::constant(0.);
        for (mode, strength, loss) in &mut self.haze {
            mode.v = mode.v + *strength * f64::from(noise(&mut self.seed));
            diffuse = diffuse + mode.tick(treble);
            *strength = *strength * *loss * treble;
        }
        let mut wire = self.wires;
        let i = (i as f64 * self.dt) as i64;
        if self.clap && i < 1850 {
            let p = if i < 527 {
                i
            } else if i < 1240 {
                i - 527
            } else {
                i - 1240
            };
            wire = wire * (2.5 * (-0.005 * p as f64).exp());
        }
        let texture = if let Some(contact) = activity {
            // An impact excites the unresolved high wire modes. Leave a
            // quiet scrape between impacts, particularly on ghost notes.
            diffuse = diffuse * (contact * 0.84 + 0.24);
            contact * 0.86 + 0.15
        } else {
            (self.head.v * self.head.v * 4. + 0.01).sqrt().tanh() * 0.43 + 0.62
        };
        let buzz = (self.low - self.high) * wire * texture * self.wire_rise;
        self.stick = self.stick + (self.low - self.stick) * self.lp;
        let hit = if self.plate {
            D::constant(x) - self.stick * 0.52
        } else {
            self.stick
        };
        out = out + diffuse * self.bloom + buzz + hit * self.impact;
        self.wires = self.wires * self.wire_loss * treble;
        self.impact = self.impact * self.impact_loss * retain;
        out * 0.75
    }
}
