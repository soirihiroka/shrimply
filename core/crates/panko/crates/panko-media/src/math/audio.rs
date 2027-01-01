//! Sample-rate dependent filters and peak limiting.
//!
//! The state-variable filter and limiter response are adapted from FunDSP 0.23.
//! See `LICENSE-FunDSP` in this crate.

use std::f32::consts::{LN_10, PI};

/// Convert a decibel level to amplitude, including levels below the noise floor.
pub fn decibels_to_amplitude(decibels: f32) -> f32 {
    libm::expf((decibels / 20.0) * LN_10)
}

/// A linked stereo gain envelope driven by the audible Primary mix.
pub struct Ducking {
    threshold: f32,
    reduction: f32,
    attack: f32,
    release: f32,
    hold: u64,
    remaining: u64,
    amount: f32,
}

impl Ducking {
    pub fn new(rate: u32) -> Self {
        let frames = |ms| {
            panko_core::Time::from_fraction(ms, 1000)
                .as_sample_frame(rate)
                .max(1)
        };
        Self {
            threshold: decibels_to_amplitude(-40.0),
            reduction: 1.0 - decibels_to_amplitude(-12.0),
            attack: 1.0 / frames(50) as f32,
            hold: frames(150),
            release: 1.0 / frames(400) as f32,
            remaining: 0,
            amount: 0.0,
        }
    }

    /// After this much history either the last trigger has released or a
    /// later trigger has taken over, independent of the previous gain.
    pub fn history(&self) -> u64 {
        self.hold + self.attack.recip().ceil() as u64 + self.release.recip().ceil() as u64
    }

    pub fn advance(&mut self, peak: f32, frames: u64) -> f32 {
        let active = if peak >= self.threshold {
            self.remaining = self.hold;
            frames
        } else {
            let active = frames.min(self.remaining);
            self.remaining -= active;
            active
        };
        self.amount = (self.amount + self.attack * active as f32).min(1.0);
        self.amount = (self.amount - self.release * (frames - active) as f32).max(0.0);
        1.0 - self.reduction * self.amount
    }

    pub fn mix(&mut self, primary: &mut [f32], background: &[f32]) {
        for (out, bg) in primary
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(background.as_chunks::<2>().0)
        {
            let gain = self.advance(out[0].abs().max(out[1].abs()), 1);
            out[0] += bg[0] * gain;
            out[1] += bg[1] * gain;
        }
    }
}

#[derive(Clone, Copy)]
pub enum FilterResponse {
    LowPass,
    HighPass,
    Bell,
    LowShelf,
    HighShelf,
}

pub struct StateVariableFilter {
    response: FilterResponse,
    sample_rate: f32,
    cutoff: f32,
    q: f32,
    gain: f32,
    coefficients: FilterCoefficients,
    state: [f32; 2],
}

struct FilterCoefficients {
    integration: [f32; 3],
    mix: [f32; 3],
}

fn svf_prototype(
    response: FilterResponse,
    sample_rate: f32,
    cutoff: f32,
    q: f32,
    gain: f32,
) -> (f32, f32, [f32; 3]) {
    let frequency = libm::tanf(PI * cutoff / sample_rate);
    let damping = 1.0 / q;
    let a = libm::sqrtf(gain);
    match response {
        FilterResponse::LowPass => (frequency, damping, [0., 0., 1.]),
        FilterResponse::HighPass => (frequency, damping, [1., -damping, -1.]),
        FilterResponse::Bell => {
            let k = 1.0 / (q * a);
            (frequency, k, [1., k * (a * a - 1.), 0.])
        }
        FilterResponse::LowShelf => (
            frequency / libm::sqrtf(a),
            damping,
            [1., damping * (a - 1.), a * a - 1.],
        ),
        FilterResponse::HighShelf => (
            frequency * libm::sqrtf(a),
            damping,
            [a * a, damping * (1. - a) * a, 1. - a * a],
        ),
    }
}

impl FilterCoefficients {
    fn new(response: FilterResponse, sample_rate: f32, cutoff: f32, q: f32, gain: f32) -> Self {
        let (g, k, mix) = svf_prototype(response, sample_rate, cutoff, q, gain);
        let a1 = 1.0 / (1.0 + g * (g + k));
        let a2 = g * a1;
        Self {
            integration: [a1, a2, g * a2],
            mix,
        }
    }
}

impl StateVariableFilter {
    pub fn new(response: FilterResponse, sample_rate: u32, cutoff: f32, q: f32, gain: f32) -> Self {
        let sample_rate = sample_rate as f32;
        Self {
            response,
            sample_rate,
            cutoff,
            q,
            gain,
            coefficients: FilterCoefficients::new(response, sample_rate, cutoff, q, gain),
            state: [0.; 2],
        }
    }

    pub fn set_cutoff_q(&mut self, cutoff: f32, q: f32) {
        if self.cutoff != cutoff || self.q != q {
            (self.cutoff, self.q) = (cutoff, q);
            self.coefficients =
                FilterCoefficients::new(self.response, self.sample_rate, cutoff, q, self.gain);
        }
    }

    pub fn set_params(&mut self, cutoff: f32, q: f32, gain: f32) {
        if self.cutoff != cutoff || self.q != q || self.gain != gain {
            (self.cutoff, self.q, self.gain) = (cutoff, q, gain);
            self.coefficients =
                FilterCoefficients::new(self.response, self.sample_rate, cutoff, q, gain);
        }
    }

    pub fn reset(&mut self) {
        self.state = [0.; 2];
    }

    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        let [a1, a2, a3] = self.coefficients.integration;
        let [m0, m1, m2] = self.coefficients.mix;
        let [s1, s2] = self.state;
        let v3 = input - s2;
        let v1 = a1 * s1 + a2 * v3;
        let v2 = s2 + a2 * s1 + a3 * v3;
        self.state = [2. * v1 - s1, 2. * v2 - s2];
        m0 * input + m1 * v1 + m2 * v2
    }
}

pub struct StereoLimiter {
    delay: Vec<[f32; 2]>,
    // Each delayed frame has a leaf. The root holds the largest peak.
    peak_tree: Vec<f32>,
    leaf_offset: usize,
    cursor: usize,
    remaining: usize,
    follower: [f32; 3],
    smoothing: [f32; 2],
    current_smoothing: [f32; 2],
}

impl StereoLimiter {
    pub fn new(sample_rate: u32, lookahead_seconds: f32, release_seconds: f32) -> Self {
        const FOLLOW_TIME_SCALE: f32 = 0.4;
        let frames =
            (libm::round(f64::from(sample_rate) * f64::from(lookahead_seconds)) as usize).max(1);
        let leaf_offset = frames.next_power_of_two();
        let smoothing = [lookahead_seconds, release_seconds]
            .map(|time| halfway_coefficient(time * FOLLOW_TIME_SCALE * sample_rate as f32));
        Self {
            delay: vec![[0.; 2]; frames],
            peak_tree: vec![0.; leaf_offset * 2],
            leaf_offset,
            cursor: 0,
            remaining: frames,
            follower: [0.; 3],
            smoothing,
            current_smoothing: [1.; 2],
        }
    }

    pub fn latency_frames(&self) -> usize {
        self.delay.len()
    }

    #[inline]
    pub fn process(&mut self, input: [f32; 2]) -> [f32; 2] {
        const PEAK_HEADROOM: f32 = 1.10;
        let mut index = self.leaf_offset + self.cursor;
        self.peak_tree[index] = 0.0_f32.max(input[0].abs()).max(input[1].abs());
        while index > 1 {
            let peak = self.peak_tree[index].max(self.peak_tree[index ^ 1]);
            index /= 2;
            self.peak_tree[index] = peak;
        }
        let peak = self.peak_tree[1];
        let output = std::mem::replace(&mut self.delay[self.cursor], input);
        self.cursor = (self.cursor + 1) % self.delay.len();

        if self.remaining != 0 {
            self.remaining -= 1;
            if self.remaining == 0 {
                self.follower = [peak; 3];
            }
            return [0.; 2];
        }

        let mut level = 1.0_f32.max(peak * PEAK_HEADROOM);
        let [attack, release] = self.current_smoothing;
        for pole in &mut self.follower {
            *pole =
                *pole + 0.0_f32.max(level - *pole) * attack - 0.0_f32.max(*pole - level) * release;
            level = *pole;
        }
        self.current_smoothing = self.smoothing;
        let gain = 1.0 / level;
        output.map(|sample| sample * gain)
    }
}

/// Three cascaded one-pole filters reach half amplitude after this response time.
fn halfway_coefficient(samples: f32) -> f32 {
    let response = libm::log(1.0_f64.max(f64::from(samples))) - 0.861624594696583;
    let sigmoid = 1.0 / (1.0 + libm::exp(-response));
    let fitted = sigmoid * 1.13228543863477 - 0.1322853859;
    (1.0 - 0.9999999_f64.min(fitted)) as f32
}

/// Analytical magnitude response in dB of a `StateVariableFilter` at `freq_hz`.
pub fn svf_magnitude_db(
    response: FilterResponse,
    sample_rate: f32,
    cutoff: f32,
    q: f32,
    gain_db: f32,
    freq_hz: f32,
) -> f32 {
    let sr = sample_rate.max(1.0);
    let cutoff = cutoff.clamp(1.0, sr * 0.49);
    let q = q.max(0.05);
    let w = libm::tanf(PI * freq_hz.clamp(1.0, sr * 0.49) / sr);
    let (g, k, [m0, m1, m2]) =
        svf_prototype(response, sr, cutoff, q, decibels_to_amplitude(gain_db));
    // Continuous-time analog prototype evaluated at s = j * w / g.
    let u = w / g.max(1e-6);
    let u2 = u * u;
    // H(s) = m0 + (m1*s + m2) / (s^2 + k*s + 1) = ((m0*(1-u^2)+m2) + j*(m0*k + m1)*u) / ((1-u^2) + j*k*u)
    let dr = 1.0 - u2;
    let di = k * u;
    let nr = m0 * dr + m2;
    let ni = (m0 * k + m1) * u;
    let mag2 = (nr * nr + ni * ni) / (dr * dr + di * di).max(1e-12);
    10.0 * libm::log10f(mag2.max(1e-12))
}

#[derive(Clone, Copy)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Biquad {
    fn new(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

fn k_weighting_filters(sample_rate: u32) -> (Biquad, Biquad) {
    let fs = f64::from(sample_rate.max(8_000));
    // ITU-R BS.1770-4 Stage 1: high-shelf pre-filter (+3.999843853973347 dB at 1681.974450955533 Hz)
    let db = 3.999_843_853_973_347_f64;
    let f0 = 1_681.974_450_955_533_f64;
    let q = 0.707_175_236_955_419_6_f64;
    let k = libm::tan(std::f64::consts::PI * f0 / fs);
    let vh = libm::pow(10.0, db / 20.0);
    let vb = libm::pow(vh, 0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let stage1 = Biquad::new(
        vh + vb * k / q + k * k,
        2.0 * (k * k - vh),
        vh - vb * k / q + k * k,
        a0,
        2.0 * (k * k - 1.0),
        1.0 - k / q + k * k,
    );
    // ITU-R BS.1770-4 Stage 2: RLB high-pass filter (38.13547087602444 Hz)
    let f0_hp = 38.135_470_876_024_44_f64;
    let q_hp = 0.500_327_037_323_877_3_f64;
    let k_hp = libm::tan(std::f64::consts::PI * f0_hp / fs);
    let a0_hp = 1.0 + k_hp / q_hp + k_hp * k_hp;
    let stage2 = Biquad::new(
        1.0,
        -2.0,
        1.0,
        a0_hp,
        2.0 * (k_hp * k_hp - 1.0),
        1.0 - k_hp / q_hp + k_hp * k_hp,
    );
    (stage1, stage2)
}

/// ITU-R BS.1770-4 / EBU R128 integrated loudness (LUFS) for interleaved stereo audio.
/// Returns `None` when the signal contains no blocks above the -70 LUFS absolute gate.
pub fn integrated_loudness_lufs(interleaved_stereo: &[f32], sample_rate: u32) -> Option<f32> {
    let mut meter = LoudnessMeter::new(sample_rate);
    for &frame in interleaved_stereo.as_chunks::<2>().0 {
        meter.push(frame);
    }
    meter.integrated()
}

/// Streaming version of integrated_loudness_lufs. Retains one energy per 100 ms.
pub struct LoudnessMeter {
    first: [Biquad; 2],
    second: [Biquad; 2],
    hop: usize,
    energies: Vec<f64>,
    acc: f64,
    count: usize,
}
impl LoudnessMeter {
    pub fn new(sample_rate: u32) -> Self {
        let (s1, s2) = k_weighting_filters(sample_rate);
        Self {
            first: [s1; 2],
            second: [s2; 2],
            hop: if sample_rate == 0 {
                0
            } else {
                (sample_rate / 10).max(1) as usize
            },
            energies: Vec::new(),
            acc: 0.,
            count: 0,
        }
    }
    pub fn push(&mut self, frame: [f32; 2]) {
        for (i, x) in frame.into_iter().enumerate() {
            let sample = self.second[i].process(self.first[i].process(f64::from(x)));
            self.acc += sample * sample;
        }
        self.count += 1;
        if self.count == self.hop {
            self.energies.push(self.acc / self.count as f64);
            self.acc = 0.;
            self.count = 0;
        }
    }
    pub fn integrated(&self) -> Option<f32> {
        let hop = self.hop;
        let hop_energy = &self.energies;
        let frames = hop_energy.len() * hop + self.count;
        if hop == 0 || frames == 0 {
            return None;
        }
        let acc = self.acc;
        let block_hops = 4;
        let mut blocks = Vec::new();
        if hop_energy.len() >= block_hops {
            for window in hop_energy.windows(block_hops) {
                let z: f64 = window.iter().sum::<f64>() / block_hops as f64;
                if z > 0.0 {
                    let lufs = -0.691 + 10.0 * libm::log10(z);
                    if lufs > -70.0 {
                        blocks.push((z, lufs));
                    }
                }
            }
        } else if frames > 0 {
            // Short clip (< 400 ms): measure the whole clip as a single block.
            let total_energy = hop_energy.iter().sum::<f64>() * hop as f64 + acc;
            let z = total_energy / frames as f64;
            if z > 0.0 {
                let lufs = -0.691 + 10.0 * libm::log10(z);
                if lufs > -70.0 {
                    blocks.push((z, lufs));
                }
            }
        }

        if blocks.is_empty() {
            return None;
        }
        let abs_mean = blocks.iter().map(|&(z, _)| z).sum::<f64>() / blocks.len() as f64;
        let rel_threshold = -0.691 + 10.0 * libm::log10(abs_mean) - 10.0;
        let (sum, n) = blocks
            .iter()
            .filter(|&&(_, lufs)| lufs > rel_threshold)
            .fold((0.0_f64, 0_usize), |(s, c), &(z, _)| (s + z, c + 1));
        if n == 0 {
            return None;
        }
        let integrated = -0.691 + 10.0 * libm::log10(sum / n as f64);
        integrated.is_finite().then_some(integrated as f32)
    }
}
