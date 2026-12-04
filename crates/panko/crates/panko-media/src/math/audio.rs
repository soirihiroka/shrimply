//! Sample-rate dependent filters and peak limiting.
//!
//! The state-variable filter and limiter response are adapted from FunDSP 0.23.
//! See `LICENSE-FunDSP` in this crate.

use std::f32::consts::{LN_10, PI};

/// Convert a decibel level to amplitude, including levels below the noise floor.
pub fn decibels_to_amplitude(decibels: f32) -> f32 {
    libm::expf((decibels / 20.0) * LN_10)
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

impl FilterCoefficients {
    fn new(response: FilterResponse, sample_rate: f32, cutoff: f32, q: f32, gain: f32) -> Self {
        let frequency = libm::tanf(PI * cutoff / sample_rate);
        let damping = 1.0 / q;
        let (g, k, mix) = match response {
            FilterResponse::LowPass => (frequency, damping, [0., 0., 1.]),
            FilterResponse::HighPass => (frequency, damping, [1., -damping, -1.]),
            FilterResponse::Bell => {
                let a = libm::sqrtf(gain);
                let k = 1.0 / (q * a);
                (frequency, k, [1., k * (a * a - 1.), 0.])
            }
            FilterResponse::LowShelf => {
                let a = libm::sqrtf(gain);
                (
                    frequency / libm::sqrtf(a),
                    damping,
                    [1., damping * (a - 1.), a * a - 1.],
                )
            }
            FilterResponse::HighShelf => {
                let a = libm::sqrtf(gain);
                (
                    frequency * libm::sqrtf(a),
                    damping,
                    [a * a, damping * (1. - a) * a, 1. - a * a],
                )
            }
        };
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
            self.cutoff = cutoff;
            self.q = q;
            self.coefficients =
                FilterCoefficients::new(self.response, self.sample_rate, cutoff, q, self.gain);
        }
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
        self.cursor += 1;
        if self.cursor == self.delay.len() {
            self.cursor = 0;
        }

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
    let sigmoid = 1.0 / (1.0 + libm::exp(0.0 - response));
    let fitted = sigmoid * 1.13228543863477 - 0.1322853859;
    (1.0 - 0.9999999_f64.min(fitted)) as f32
}
