// SPDX-License-Identifier: LGPL-3.0-or-later

//! Fast channel downmixing and polyphase Kaiser-windowed sinc resampler.
//!
//! When `src_rate == dst_rate`, bypasses resampling completely with zero overhead.

use std::f64::consts::PI;

use crate::math::{bessel_i0, sanitize_sample};

const SINC_TAPS: usize = 32; // 16 taps per side — >95 dB stopband attenuation, AVX2-friendly
const SINC_PHASES: usize = 256;
const KAISER_BETA: f64 = 7.5;
const SQRT1_2: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Mix planar multi-channel audio (`channels[ch][frame]`) directly into an interleaved stereo slice.
#[inline]
pub fn downmix_planar_to_stereo_slice(channels: &[&[f32]], frames: usize, out: &mut [f32]) {
    let dst = &mut out[..frames * 2];
    match channels.len() {
        0 => dst.fill(0.0),
        1 => {
            let c0 = &channels[0][..frames];
            for (&s, pair) in c0.iter().zip(dst.chunks_exact_mut(2)) {
                pair[0] = s;
                pair[1] = s;
            }
        }
        2 => {
            let l = &channels[0][..frames];
            let r = &channels[1][..frames];
            for ((&lv, &rv), pair) in l.iter().zip(r.iter()).zip(dst.chunks_exact_mut(2)) {
                pair[0] = lv;
                pair[1] = rv;
            }
        }
        6 => {
            // Standard 5.1 (FL, FR, FC, LFE, BL, BR) -> ITU-R BS.775 stereo downmix.
            let (fl, fr, fc, bl, br) = (
                &channels[0][..frames],
                &channels[1][..frames],
                &channels[2][..frames],
                &channels[4][..frames],
                &channels[5][..frames],
            );
            let norm = 1.0 / (1.0 + 2.0 * SQRT1_2);
            for (i, pair) in dst.chunks_exact_mut(2).enumerate() {
                let c = fc[i] * SQRT1_2;
                pair[0] = (fl[i] + c + bl[i] * SQRT1_2) * norm;
                pair[1] = (fr[i] + c + br[i] * SQRT1_2) * norm;
            }
        }
        n => {
            let scale = 1.0 / (n as f32).sqrt();
            for (i, pair) in dst.chunks_exact_mut(2).enumerate() {
                let mut l = 0.0f32;
                let mut r = 0.0f32;
                for (ch, plane) in channels.iter().enumerate() {
                    let s = plane[i];
                    if ch % 2 == 0 {
                        l += s;
                    } else {
                        r += s;
                    }
                }
                pair[0] = l * scale;
                pair[1] = r * scale;
            }
        }
    }
}

/// Mix planar multi-channel audio (`channels[ch][frame]`) to interleaved stereo `[L, R, ...]`.
pub fn downmix_planar_to_stereo(channels: &[&[f32]], frames: usize, out: &mut Vec<f32>) {
    let start = out.len();
    out.resize(start + frames * 2, 0.0);
    downmix_planar_to_stereo_slice(channels, frames, &mut out[start..]);
}

/// Mix interleaved multi-channel audio to interleaved stereo `[L, R, ...]`.
pub fn downmix_interleaved_to_stereo(
    interleaved: &[f32],
    channels: usize,
    out: &mut Vec<f32>,
) {
    if channels == 0 {
        return;
    }
    let frames = interleaved.len() / channels;
    out.reserve(frames * 2);
    match channels {
        1 => {
            for &s in &interleaved[..frames] {
                let s = sanitize_sample(s);
                out.push(s);
                out.push(s);
            }
        }
        2 => {
            let start = out.len();
            out.extend_from_slice(&interleaved[..frames * 2]);
            for s in &mut out[start..] {
                *s = sanitize_sample(*s);
            }
        }
        6 => {
            let norm = 1.0 / (1.0 + 2.0 * SQRT1_2);
            for frame in interleaved[..frames * 6].chunks_exact(6) {
                let c = frame[2] * SQRT1_2;
                out.push(sanitize_sample((frame[0] + c + frame[4] * SQRT1_2) * norm));
                out.push(sanitize_sample((frame[1] + c + frame[5] * SQRT1_2) * norm));
            }
        }
        n => {
            let scale = 1.0 / (n as f32).sqrt();
            for frame in interleaved[..frames * n].chunks_exact(n) {
                let mut l = 0.0f32;
                let mut r = 0.0f32;
                for (ch, &s) in frame.iter().enumerate() {
                    if ch % 2 == 0 {
                        l += s;
                    } else {
                        r += s;
                    }
                }
                out.push(sanitize_sample(l * scale));
                out.push(sanitize_sample(r * scale));
            }
        }
    }
}

/// Stateful stereo resampler with zero-allocation reset on seek.
pub struct StereoResampler {
    src_rate: u32,
    dst_rate: u32,
    /// Polyphase filter bank `[phase][tap]` (length `SINC_PHASES * SINC_TAPS`).
    table: Vec<f32>,
    /// History of recent input stereo frames (interleaved L, R).
    history: Vec<f32>,
    /// Fractional read cursor in input frame coordinates (relative to `history[0]`).
    phase_pos: f64,
    step: f64,
}

impl StereoResampler {
    pub fn new(src_rate: u32, dst_rate: u32) -> Self {
        let step = src_rate as f64 / dst_rate.max(1) as f64;
        if src_rate == dst_rate {
            return Self {
                src_rate,
                dst_rate,
                table: Vec::new(),
                history: Vec::new(),
                phase_pos: 0.0,
                step: 1.0,
            };
        }

        let cutoff = (0.94 * (dst_rate as f64 / src_rate as f64).min(1.0)).min(0.98);
        let half = (SINC_TAPS / 2) as f64;
        let denom = bessel_i0(KAISER_BETA);
        let mut table = vec![0.0f32; (SINC_PHASES + 1) * SINC_TAPS];

        for p in 0..=SINC_PHASES {
            let frac = p as f64 / SINC_PHASES as f64;
            let row = &mut table[p * SINC_TAPS..(p + 1) * SINC_TAPS];
            let mut sum = 0.0f64;
            for (t, slot) in row.iter_mut().enumerate() {
                let x = (t as f64 - half + 1.0) - frac;
                let w_arg = x / half;
                let win = if w_arg.abs() >= 1.0 {
                    0.0
                } else {
                    bessel_i0(KAISER_BETA * (1.0 - w_arg * w_arg).sqrt()) / denom
                };
                let sinc = if x.abs() < 1e-12 {
                    cutoff
                } else {
                    (PI * cutoff * x).sin() / (PI * x)
                };
                let v = sinc * win;
                *slot = v as f32;
                sum += v;
            }
            if sum.abs() > 1e-12 {
                let inv = (1.0 / sum) as f32;
                for slot in row.iter_mut() {
                    *slot *= inv;
                }
            }
        }

        let mut resampler = Self {
            src_rate,
            dst_rate,
            table,
            history: Vec::with_capacity(4096 * 2),
            phase_pos: 0.0,
            step,
        };
        resampler.reset();
        resampler
    }

    #[inline]
    pub fn is_passthrough(&self) -> bool {
        self.src_rate == self.dst_rate
    }

    /// Zero-allocation reset for seeking.
    #[inline]
    pub fn reset(&mut self) {
        self.history.clear();
        if !self.is_passthrough() {
            // Prime half-filter latency with zeros so sample 0 aligns with output sample 0.
            let half = SINC_TAPS / 2 - 1;
            self.history.resize(half * 2, 0.0);
            self.phase_pos = half as f64;
        } else {
            self.phase_pos = 0.0;
        }
    }

    /// Resample interleaved stereo `input` and append stereo frames into `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.is_passthrough() {
            out.extend_from_slice(input);
            return;
        }
        if input.is_empty() {
            return;
        }
        self.history.extend_from_slice(input);
        let avail_frames = self.history.len() / 2;
        let half = SINC_TAPS / 2;
        let limit = avail_frames.saturating_sub(half + 1);
        let max_pos = limit as f64;

        while self.phase_pos < max_pos {
            let idx = self.phase_pos.floor() as usize;
            let frac = self.phase_pos - idx as f64;
            let phase_f = frac * SINC_PHASES as f64;
            let p0 = (phase_f as usize).min(SINC_PHASES - 1);
            let alpha = (phase_f - p0 as f64) as f32;

            let row0 = &self.table[p0 * SINC_TAPS..(p0 + 1) * SINC_TAPS];
            let row1 = &self.table[(p0 + 1) * SINC_TAPS..(p0 + 2) * SINC_TAPS];
            let base = (idx + 1 - half) * 2;
            let hist = &self.history[base..base + SINC_TAPS * 2];

            let mut acc_l0 = 0.0f32;
            let mut acc_r0 = 0.0f32;
            let mut acc_l1 = 0.0f32;
            let mut acc_r1 = 0.0f32;
            for t in 0..SINC_TAPS {
                let sl = hist[t * 2];
                let sr = hist[t * 2 + 1];
                let w0 = row0[t];
                let w1 = row1[t];
                acc_l0 += sl * w0;
                acc_r0 += sr * w0;
                acc_l1 += sl * w1;
                acc_r1 += sr * w1;
            }
            out.push(acc_l0 + (acc_l1 - acc_l0) * alpha);
            out.push(acc_r0 + (acc_r1 - acc_r0) * alpha);
            self.phase_pos += self.step;
        }

        // Compact consumed history while retaining `half` lookbehind frames.
        let consumed = (self.phase_pos.floor() as usize).saturating_sub(half);
        if consumed > 0 {
            self.history.drain(..consumed * 2);
            self.phase_pos -= consumed as f64;
        }
    }

    /// Flush remaining buffered frames at EOF.
    pub fn flush(&mut self, out: &mut Vec<f32>) {
        if self.is_passthrough() {
            return;
        }
        let pad = vec![0.0f32; (SINC_TAPS / 2 + 1) * 2];
        self.process(&pad, out);
    }
}
