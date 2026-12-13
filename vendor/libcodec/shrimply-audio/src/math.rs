// SPDX-License-Identifier: LGPL-3.0-or-later

//! Shared DSP math: FFT-accelerated IMDCT, codec windows, and numeric helpers.

use std::f64::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};

use num_complex::Complex;
use num_traits::Float;
use rustfft::{Fft, FftPlanner};

type FftCache = Mutex<Vec<(usize, Arc<dyn Fft<f32>>)>>;

/// Cache planned forward FFT instances by length so repeated decoder opens avoid re-planning.
fn cached_fft_forward(n: usize) -> Arc<dyn Fft<f32>> {
    static CACHE: OnceLock<FftCache> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, fft)) = guard.iter().find(|(len, _)| *len == n) {
        return Arc::clone(fft);
    }
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    guard.push((n, Arc::clone(&fft)));
    fft
}

/// Reusable N/4-complex-FFT accelerated IMDCT engine (zero allocations per call).
///
/// Computes for `n = 0..N`:
/// `out[n] = scale * sum_{k=0..N/2-1} spec[k] * cos(2*pi/N * (n + 0.5 + N/4) * (k + 0.5))`
///
/// Supports any `N` divisible by 4 (64, 128, 256, 512, 1024, 2048, 4096, 8192 for AAC/Vorbis,
/// and 120, 240, 480, 960 for Opus CELT).
pub struct Imdct {
    n: usize,
    n4: usize,
    fft: Arc<dyn Fft<f32>>,
    pre_twiddle: Vec<Complex<f32>>,
    post_twiddle: Vec<Complex<f32>>,
    buf: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}

impl Imdct {
    pub fn new(n: usize, scale: f32) -> Self {
        assert!(n >= 4 && n.is_multiple_of(4));
        let n4 = n / 4;
        let fft = cached_fft_forward(n4);
        let scratch_len = fft.get_inplace_scratch_len();

        let mut pre_twiddle = Vec::with_capacity(n4);
        let mut post_twiddle = Vec::with_capacity(n4);

        let two_pi_over_n = 2.0 * PI / (n as f64);
        // Standard N/4 FFT IMDCT (Sorensen / Sporer / FFmpeg `tx_imdct` formulation):
        // Pre-twiddle angle:  theta_k = 2*pi/N * (k + 1/8)
        // Post-twiddle angle: phi_m   = 2*pi/N * (m + 1/8)
        // Scale is folded into post-twiddle so there is no extra pass.
        let s = scale as f64;
        for k in 0..n4 {
            let angle = two_pi_over_n * (k as f64 + 0.125);
            let (sin_a, cos_a) = angle.sin_cos();
            pre_twiddle.push(Complex::new(cos_a as f32, sin_a as f32));
            post_twiddle.push(Complex::new((cos_a * s) as f32, (sin_a * s) as f32));
        }

        Self {
            n,
            n4,
            fft,
            pre_twiddle,
            post_twiddle,
            buf: vec![Complex::new(0.0, 0.0); n4],
            scratch: vec![Complex::new(0.0, 0.0); scratch_len],
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.n
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }

    /// Pre-twiddle + N/4 complex FFT into `self.buf[..n4]`.
    #[inline(always)]
    fn run_fft(&mut self, spec: &[f32]) {
        let n2 = self.n / 2;
        let n4 = self.n4;
        let spec = &spec[..n2];
        let pre = &self.pre_twiddle[..n4];
        let buf = &mut self.buf[..n4];
        for (k, (slot, tw)) in buf.iter_mut().zip(pre.iter()).enumerate() {
            let xr = spec[2 * k];
            let xi = spec[n2 - 1 - 2 * k];
            *slot = Complex::new(xr * tw.re + xi * tw.im, xi * tw.re - xr * tw.im);
        }
        self.fft.process_with_scratch(buf, &mut self.scratch);
    }

    /// Pre-twiddle + N/4 complex FFT into `self.buf[..n4]` with fused `a * b` spectrum product (Vorbis).
    #[inline(always)]
    fn run_fft_mul(&mut self, a: &[f32], b: &[f32]) {
        let n2 = self.n / 2;
        let n4 = self.n4;
        let a = &a[..n2];
        let b = &b[..n2];
        let pre = &self.pre_twiddle[..n4];
        let buf = &mut self.buf[..n4];
        for (k, (slot, tw)) in buf.iter_mut().zip(pre.iter()).enumerate() {
            let xr = a[2 * k] * b[2 * k];
            let j = n2 - 1 - 2 * k;
            let xi = a[j] * b[j];
            *slot = Complex::new(xr * tw.re + xi * tw.im, xi * tw.re - xr * tw.im);
        }
        self.fft.process_with_scratch(buf, &mut self.scratch);
    }

    /// Core N/4 FFT + post-twiddle writing middle half `out[N/4..3N/4)`.
    #[inline(always)]
    fn process_middle(&mut self, spec: &[f32], out: &mut [f32]) {
        let n2 = self.n / 2;
        let n4 = self.n4;
        let out = &mut out[..self.n];
        self.run_fft(spec);

        let n34 = 3 * n4;
        let buf = &self.buf[..n4];
        let post = &self.post_twiddle[..n4];
        let mid = &mut out[n4..n34];
        for (m, (b, tw)) in buf.iter().zip(post.iter()).enumerate() {
            let zr = b.re * tw.re + b.im * tw.im;
            let zi = b.im * tw.re - b.re * tw.im;

            mid[2 * m] = zi;
            mid[n2 - 1 - 2 * m] = -zr;
        }
    }

    /// Run IMDCT from `spec` (length `N/2`) into `out` (length `N`).
    pub fn process(&mut self, spec: &[f32], out: &mut [f32]) {
        self.process_middle(spec, out);
        let n4 = self.n4;
        let n34 = 3 * n4;
        for j in 0..n4 {
            out[n4 - 1 - j] = -out[n4 + j];
            out[n34 + j] = out[n34 - 1 - j];
        }
    }

    /// Run IMDCT producing only the right half `out[N/2..N)` (used for seek warmup packets).
    pub fn process_right_half(&mut self, spec: &[f32], out: &mut [f32]) {
        self.process_middle(spec, out);
        let n4 = self.n4;
        let n34 = 3 * n4;
        for j in 0..n4 {
            out[n34 + j] = out[n34 - 1 - j];
        }
    }

    /// Fused IMDCT + CELT 120-sample overlap-add directly into `dst[0..N/2 + 120]`
    /// (zero intermediate `N`-sample buffer, zero mirror pass, zero memcpy!).
    pub fn process_celt_overlap(&mut self, spec: &[f32], dst: &mut [f32], win: &[f32]) {
        let n2 = self.n / 2;
        let n4 = self.n4;
        assert!(n4 >= 60 && dst.len() >= n2 + 120 && win.len() >= 120);
        let win = &win[..120];
        self.run_fft(spec);

        let buf = &self.buf[..n4];
        let post = &self.post_twiddle[..n4];
        let dst = &mut dst[..n2 + 120];

        // Case 1: `m in 0..30` -> even indices `j = 2*m` in left/right 120-sample overlap windows.
        for m in 0..30 {
            let b = buf[m];
            let tw = post[m];
            let zr = b.re * tw.re + b.im * tw.im;
            let zi = b.im * tw.re - b.re * tw.im;
            let j = 2 * m;
            dst[59 - j] -= zi * win[59 - j];
            dst[60 + j] += zi * win[60 + j];
            let nr = -zr;
            dst[n2 + 59 - j] = nr * win[60 + j];
            dst[n2 + 60 + j] = nr * win[59 - j];
        }

        // Case 2: `m in 30..(n4 - 30)` -> flat unwindowed interior written directly to `dst`.
        for m in 30..(n4 - 30) {
            let b = buf[m];
            let tw = post[m];
            let zr = b.re * tw.re + b.im * tw.im;
            let zi = b.im * tw.re - b.re * tw.im;
            dst[60 + 2 * m] = zi;
            dst[60 + n2 - 1 - 2 * m] = -zr;
        }

        // Case 3: `m in (n4 - 30)..n4` -> odd indices `j = 2*(n4 - 1 - m) + 1` in overlap windows.
        for q in 0..30 {
            let m = n4 - 1 - q;
            let b = buf[m];
            let tw = post[m];
            let zr = b.re * tw.re + b.im * tw.im;
            let zi = b.im * tw.re - b.re * tw.im;
            let j = 2 * q + 1;
            let nr = -zr;
            dst[59 - j] -= nr * win[59 - j];
            dst[60 + j] += nr * win[60 + j];
            dst[n2 + 59 - j] = zi * win[60 + j];
            dst[n2 + 60 + j] = zi * win[59 - j];
        }
    }

    /// Fused IMDCT + windowing + overlap-add for symmetric long blocks (AAC `ONLY_LONG_SEQ`),
    /// eliminating the intermediate `N`-sample buffer write/read and outer-quarter mirror pass!
    /// `w_prev` is `[0..N/2)` rising window; `w_cur_rev` is `[0..N/2)` falling window (`w_cur[N/2 - 1 - i]`).
    pub fn process_windowed_overlap(
        &mut self,
        spec: &[f32],
        ov: &mut [f32],
        out: Option<&mut [f32]>,
        w_prev: &[f32],
        w_cur_rev: &[f32],
    ) {
        self.run_fft(spec);
        self.finish_windowed_overlap(ov, out, w_prev, w_cur_rev);
    }

    /// Fused `a * b` + IMDCT + windowing + overlap-add (Vorbis `floor * residue` in one pass!).
    pub fn process_windowed_overlap_mul(
        &mut self,
        a: &[f32],
        b: &[f32],
        ov: &mut [f32],
        out: Option<&mut [f32]>,
        w_prev: &[f32],
        w_cur_rev: &[f32],
    ) {
        self.run_fft_mul(a, b);
        self.finish_windowed_overlap(ov, out, w_prev, w_cur_rev);
    }

    #[inline(always)]
    fn finish_windowed_overlap(
        &mut self,
        ov: &mut [f32],
        out: Option<&mut [f32]>,
        w_prev: &[f32],
        w_cur_rev: &[f32],
    ) {
        let n2 = self.n / 2;
        let n4 = self.n4;
        let n8 = n4 / 2;
        assert!(self.n.is_multiple_of(8));

        let buf = &self.buf[..n4];
        let post = &self.post_twiddle[..n4];
        let (ov_lo, ov_hi) = ov[..n2].split_at_mut(n4);
        let (wc_lo, wc_hi) = w_cur_rev[..n2].split_at(n4);
        let (ov_lo_p, _) = ov_lo.as_chunks_mut::<2>();
        let (ov_hi_p, _) = ov_hi.as_chunks_mut::<2>();
        let (wc_lo_p, _) = wc_lo.as_chunks::<2>();
        let (wc_hi_p, _) = wc_hi.as_chunks::<2>();

        if let Some(dst) = out {
            let (dst_lo, dst_hi) = dst[..n2].split_at_mut(n4);
            let (wp_lo, wp_hi) = w_prev[..n2].split_at(n4);
            let (dst_lo_p, _) = dst_lo.as_chunks_mut::<2>();
            let (dst_hi_p, _) = dst_hi.as_chunks_mut::<2>();
            let (wp_lo_p, _) = wp_lo.as_chunks::<2>();
            let (wp_hi_p, _) = wp_hi.as_chunks::<2>();

            // Pairing `m` with `r = n8 - 1 - m` makes every load/store a contiguous `[f32; 2]` pair!
            for m in 0..n8 {
                let r = n8 - 1 - m;
                let b1 = buf[n8 + m];
                let t1 = post[n8 + m];
                let zr1 = b1.re * t1.re + b1.im * t1.im;
                let zi1 = b1.im * t1.re - b1.re * t1.im;

                let b0 = buf[r];
                let t0 = post[r];
                let nr0 = -(b0.re * t0.re + b0.im * t0.im);
                let zi0 = b0.im * t0.re - b0.re * t0.im;

                let ol = ov_lo_p[m];
                let wpl = wp_lo_p[m];
                let wcl = wc_lo_p[m];
                dst_lo_p[m] = [ol[0] + zr1 * wpl[0], ol[1] - zi0 * wpl[1]];
                ov_lo_p[m] = [zi1 * wcl[0], nr0 * wcl[1]];

                let oh = ov_hi_p[r];
                let wph = wp_hi_p[r];
                let wch = wc_hi_p[r];
                dst_hi_p[r] = [oh[0] + zi0 * wph[0], oh[1] - zr1 * wph[1]];
                ov_hi_p[r] = [nr0 * wch[0], zi1 * wch[1]];
            }
        } else {
            // Warmup-only: compute ONLY the right-half overlap `ov[0..N/2)` (half the post-twiddle!).
            for m in 0..n8 {
                let r = n8 - 1 - m;
                let b1 = buf[n8 + m];
                let t1 = post[n8 + m];
                let zi1 = b1.im * t1.re - b1.re * t1.im;

                let b0 = buf[r];
                let t0 = post[r];
                let nr0 = -(b0.re * t0.re + b0.im * t0.im);

                let wcl = wc_lo_p[m];
                ov_lo_p[m] = [zi1 * wcl[0], nr0 * wcl[1]];

                let wch = wc_hi_p[r];
                ov_hi_p[r] = [nr0 * wch[0], zi1 * wch[1]];
            }
        }
    }
}

/// Sine window of length `n`: `sin(pi / n * (i + 0.5))`.
pub fn sine_window(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| ((PI / n as f64) * (i as f64 + 0.5)).sin() as f32)
        .collect()
}

/// Vorbis slope window of length `n`: `sin(pi/2 * sin^2(pi / n * (i + 0.5)))`.
pub fn vorbis_window(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let s = ((PI / n as f64) * (i as f64 + 0.5)).sin();
            (0.5 * PI * s * s).sin() as f32
        })
        .collect()
}

/// Modified Bessel function of the first kind `I_0(x)` (used for Kaiser/KBD windows).
pub fn bessel_i0(x: f64) -> f64 {
    let half = 0.5 * x;
    let mut sum = 1.0;
    let mut term = 1.0;
    for k in 1..32 {
        term *= (half / k as f64).powi(2);
        sum += term;
        if term < sum * 1e-16 {
            break;
        }
    }
    sum
}

/// Kaiser-Bessel Derived (KBD) half-window of length `half_n` (ISO 14496-3 AAC-LC).
/// Returns the rising half `0..half_n`; the falling half is its reverse.
pub fn kbd_half_window(half_n: usize, alpha: f64) -> Vec<f32> {
    let denom = bessel_i0(PI * alpha);
    let mut cum = Vec::with_capacity(half_n + 1);
    let mut acc = 0.0;
    for n in 0..=half_n {
        let ratio = 2.0 * (n as f64) / (half_n as f64) - 1.0;
        let arg = PI * alpha * (1.0 - ratio * ratio).max(0.0).sqrt();
        acc += bessel_i0(arg) / denom;
        cum.push(acc);
    }
    let total = cum[half_n];
    (0..half_n)
        .map(|n| (cum[n] / total).sqrt() as f32)
        .collect()
}

/// Replace non-finite float samples (NaN / Inf) with `0.0`.
#[inline(always)]
pub fn sanitize_sample<T: Float>(x: T) -> T {
    if x.is_finite() { x } else { T::zero() }
}

/// Greatest common divisor of two `u32` values (always >= 1).
#[inline]
pub fn gcd_u32(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a.max(1)
}

/// Fast inline `2^x` for `f32` (~1 ULP accuracy on `[-126, 127]`, zero `libm` calls).
#[inline(always)]
#[allow(clippy::excessive_precision)]
pub fn exp2_f32_fast(x: f32) -> f32 {
    let x = x.clamp(-126.0, 127.0);
    let n = x.floor();
    let f = x - n;
    let pow2_n = f32::from_bits(((n as i32 + 127) as u32) << 23);
    let poly = 1.0
        + f * (0.693_153_073_0
            + f * (0.240_153_617_0
                + f * (0.055_826_318_0 + f * (0.008_989_339_7 + f * 0.001_877_576_7))));
    pow2_n * poly
}

/// Fast inline `(sin(x), cos(x))` for small angles `x in [0, pi/4]` (0 ULP in `f32`, zero `libm` calls).
#[inline(always)]
#[allow(clippy::excessive_precision)]
pub fn sincos_small_f32(x: f32) -> (f32, f32) {
    let x2 = x * x;
    let s = x
        * (1.0
            + x2 * (-1.666_666_667e-1
                + x2 * (8.333_333_333e-3 + x2 * (-1.984_126_984e-4 + x2 * 2.755_731_922e-6))));
    let c = 1.0
        + x2 * (-0.5 + x2 * (4.166_666_667e-2 + x2 * (-1.388_888_889e-3 + x2 * 2.480_158_730e-5)));
    (s, c)
}

/// Fill one phase row of a normalized Kaiser-windowed sinc interpolation kernel.
pub fn fill_kaiser_sinc_row(row: &mut [f32], frac: f64, cutoff: f64, beta: f64, denom: f64) {
    let half = (row.len() / 2) as f64;
    let mut sum = 0.0f64;
    for (t, slot) in row.iter_mut().enumerate() {
        let x = (t as f64 - half + 1.0) - frac;
        let w_arg = x / half;
        let win = if w_arg.abs() >= 1.0 {
            0.0
        } else {
            bessel_i0(beta * (1.0 - w_arg * w_arg).sqrt()) / denom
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

/// Signed zigzag decode used by FLAC Rice residuals: `0->0, 1->-1, 2->1, 3->-2, ...`
#[inline(always)]
pub fn unzigzag_i32(v: u32) -> i32 {
    ((v >> 1) as i32) ^ -((v & 1) as i32)
}

/// Fast Lee 32-point unnormalized DCT-II:
/// `out[m] = sum_{k=0..31} x[k] * cos(pi / 32 * m * (k + 0.5))` for `m = 0..32`.
///
/// Uses only 80 multiplications (12.8x fewer than direct 32x32 matrixing for MP3 polyphase synthesis).
#[inline]
#[allow(clippy::excessive_precision)]
pub fn fast_dct32(x: &[f32; 32], out: &mut [f32; 32]) {
    const INV2COS32: [f32; 16] = [
        0.500_602_998_2,
        0.505_470_959_9,
        0.515_447_309_9,
        0.531_042_591_1,
        0.553_103_896_0,
        0.582_934_968_2,
        0.622_504_123_0,
        0.674_808_341_5,
        0.744_536_271_0,
        0.839_349_645_4,
        0.972_568_237_9,
        1.169_439_933_4,
        1.484_164_616_3,
        2.057_781_010_0,
        3.407_608_418_5,
        10.190_008_123_5,
    ];
    let mut a = [0.0f32; 16];
    let mut b = [0.0f32; 16];
    for i in 0..16 {
        let u = x[i];
        let v = x[31 - i];
        a[i] = u + v;
        b[i] = (u - v) * INV2COS32[i];
    }
    let mut ea = [0.0f32; 16];
    let mut eb = [0.0f32; 16];
    fast_dct16(&a, &mut ea);
    fast_dct16(&b, &mut eb);
    for k in 0..15 {
        out[2 * k] = ea[k];
        out[2 * k + 1] = eb[k] + eb[k + 1];
    }
    out[30] = ea[15];
    out[31] = eb[15];
}

#[inline(always)]
#[allow(clippy::excessive_precision)]
fn fast_dct16(x: &[f32; 16], out: &mut [f32; 16]) {
    const INV2COS16: [f32; 8] = [
        0.502_419_286_2,
        0.522_498_614_9,
        0.566_944_034_8,
        0.646_821_783_4,
        0.788_154_623_5,
        1.060_677_686_0,
        1.722_447_098_2,
        5.101_148_618_7,
    ];
    let mut a = [0.0f32; 8];
    let mut b = [0.0f32; 8];
    for i in 0..8 {
        let u = x[i];
        let v = x[15 - i];
        a[i] = u + v;
        b[i] = (u - v) * INV2COS16[i];
    }
    let mut ea = [0.0f32; 8];
    let mut eb = [0.0f32; 8];
    fast_dct8(&a, &mut ea);
    fast_dct8(&b, &mut eb);
    for k in 0..7 {
        out[2 * k] = ea[k];
        out[2 * k + 1] = eb[k] + eb[k + 1];
    }
    out[14] = ea[7];
    out[15] = eb[7];
}

#[inline(always)]
#[allow(clippy::excessive_precision)]
fn fast_dct8(x: &[f32; 8], out: &mut [f32; 8]) {
    const INV2COS8: [f32; 4] = [
        0.509_795_579_1,
        0.601_344_886_9,
        0.899_976_223_1,
        2.562_915_447_7,
    ];
    let a = [x[0] + x[7], x[1] + x[6], x[2] + x[5], x[3] + x[4]];
    let b = [
        (x[0] - x[7]) * INV2COS8[0],
        (x[1] - x[6]) * INV2COS8[1],
        (x[2] - x[5]) * INV2COS8[2],
        (x[3] - x[4]) * INV2COS8[3],
    ];
    let ea = fast_dct4(a);
    let eb = fast_dct4(b);
    out[0] = ea[0];
    out[1] = eb[0] + eb[1];
    out[2] = ea[1];
    out[3] = eb[1] + eb[2];
    out[4] = ea[2];
    out[5] = eb[2] + eb[3];
    out[6] = ea[3];
    out[7] = eb[3];
}

#[inline(always)]
#[allow(clippy::excessive_precision)]
fn fast_dct4(x: [f32; 4]) -> [f32; 4] {
    const C0: f32 = 0.541_196_100_1; // 1 / (2 * cos(pi / 8))
    const C1: f32 = 1.306_562_964_9; // 1 / (2 * cos(3 * pi / 8))
    const C2: f32 = std::f32::consts::FRAC_1_SQRT_2; // 1 / (2 * cos(pi / 4))
    let a0 = x[0] + x[3];
    let a1 = x[1] + x[2];
    let b0 = (x[0] - x[3]) * C0;
    let b1 = (x[1] - x[2]) * C1;
    let ea0 = a0 + a1;
    let ea1 = (a0 - a1) * C2;
    let eb0 = b0 + b1;
    let eb1 = (b0 - b1) * C2;
    [ea0, eb0 + eb1, ea1, eb1]
}

/// Fast 36-point IMDCT for MP3 Layer III long blocks.
///
/// Computes `raw[i] = sum_{k=0..17} x[k] * cos(pi / 72 * (2*i + 19) * (2*k + 1))` for `i = 0..36`,
/// returning the 18 unique values `raw[0..9]` and `raw[18..27]` (using symmetry
/// `raw[17 - i] = -raw[i]` and `raw[35 - i] = raw[18 + i]`), then directly applies windowing
/// and overlap-add into `out18` and `ov`.
#[inline]
#[allow(clippy::excessive_precision)]
pub fn fast_imdct36_windowed(
    x: &[f32],
    ov: &mut [f32],
    out18: Option<&mut [f32; 18]>,
    win: &[f32; 36],
) {
    // Recurrence step: 2*cos(phi)*A(phi) = s[0] + sum_{k=1..17} s[k]*cos(2*k*phi)
    // where s[0] = x[0], s[k] = x[k] + x[k-1], because cos(36*phi) == 0.
    // Splitting even/odd k yields two 9-point cosine transforms with angles m*(2*i+19)*pi/18.
    let mut e_in = [0.0f32; 9];
    let mut o_in = [0.0f32; 9];
    e_in[0] = x[0];
    o_in[0] = x[1] + x[0];
    for m in 1..9 {
        let s_even = x[2 * m] + x[2 * m - 1];
        let s_odd = x[2 * m + 1] + x[2 * m];
        e_in[m] = s_even;
        o_in[m] = s_odd + (x[2 * m - 1] + x[2 * m - 2]);
    }

    // Wait: notice m*(2*i + 19)*pi/18 = m*pi + m*(2*i + 1)*pi/18 = (-1)^m * cos(m*(2*i+1)*pi/18)!
    // Negating odd-m inputs converts directly into standard 9-point DCT-III:
    //   C[i] = a[0] + sum_{m=1..8} a'[m] * cos(m * (2*i + 1) * pi / 18)
    for m in (1..9).step_by(2) {
        e_in[m] = -e_in[m];
        o_in[m] = -o_in[m];
    }

    let e_out = fast_dct3_9(&e_in);
    let o_out = fast_dct3_9(&o_in);

    // inv_2cos_phi[i]   = 1 / (2 * cos(pi/72 * (2*i + 19)))
    // inv_2cos_phi2[i]  = 1 / (2 * cos(pi/72 * (2*i + 55)))  [for 18 + i]
    // inv_2cos_2phi[i]  = 1 / (2 * cos(pi/36 * (2*i + 19)))  [dividing out 2*cos(2*phi) from o_out]
    const INV_2COS_PHI_LO: [f32; 9] = [
        0.740_093_616_5,
        0.821_339_815_9,
        0.930_579_498_4,
        1.082_840_285_1,
        1.306_562_964_9,
        1.662_754_761_7,
        2.310_113_157_7,
        3.830_648_787_8,
        11.462_792_813_0,
    ];
    const INV_2COS_PHI_HI: [f32; 9] = [
        -0.678_170_852_5,
        -0.630_236_207_0,
        -0.592_844_523_7,
        -0.563_690_973_4,
        -0.541_196_100_1,
        -0.524_264_562_6,
        -0.512_139_757_2,
        -0.504_314_480_3,
        -0.500_476_342_6,
    ];
    const INV_2COS_2PHI: [f32; 9] = [
        -5.736_856_622_8,
        -1.931_851_652_6,
        -1.183_100_791_6,
        -0.871_723_397_8,
        -std::f32::consts::FRAC_1_SQRT_2,
        -0.610_387_294_4,
        -0.551_688_959_5,
        -0.517_638_090_2,
        -0.501_909_918_8,
    ];

    if let Some(out) = out18 {
        for i in 0..9 {
            let e = e_out[i];
            let o = o_out[i] * INV_2COS_2PHI[i];
            let r_lo = (e + o) * INV_2COS_PHI_LO[i];
            let r_hi = (e - o) * INV_2COS_PHI_HI[i];

            // Symmetry: raw[i] = r_lo, raw[17 - i] = -r_lo, raw[18 + i] = r_hi, raw[35 - i] = r_hi.
            out[i] = r_lo * win[i] + ov[i];
            out[17 - i] = (-r_lo) * win[17 - i] + ov[17 - i];
            ov[i] = r_hi * win[18 + i];
            ov[17 - i] = r_hi * win[35 - i];
        }
    } else {
        for i in 0..9 {
            let e = e_out[i];
            let o = o_out[i] * INV_2COS_2PHI[i];
            let r_hi = (e - o) * INV_2COS_PHI_HI[i];
            ov[i] = r_hi * win[18 + i];
            ov[17 - i] = r_hi * win[35 - i];
        }
    }
}

/// Fast 9-point unnormalized DCT-III:
/// `out[i] = a[0] + sum_{m=1..8} a[m] * cos(m * (2*i + 1) * pi / 18)` for `i = 0..9`.
///
/// Exploits symmetric folding around `i = 4` (only 13 multiplications total!).
#[inline(always)]
#[allow(clippy::excessive_precision)]
fn fast_dct3_9(a: &[f32; 9]) -> [f32; 9] {
    // Notice for i vs 8 - i:
    //   cos(m * (2*(8-i) + 1) * pi / 18) = cos(m * pi - m * (2*i + 1) * pi / 18) = (-1)^m * cos(...)
    // So even-m terms are SYMMETRIC (out[i] and out[8-i] share them),
    // and odd-m terms are ANTISYMMETRIC (+ for out[i], - for out[8-i], and 0 for out[4])!
    // Even better: m=3 gives cos((2*i+1)*pi/6) = +/- sqrt(3)/2 or 0,
    //              m=6 gives cos((2*i+1)*pi/3) = +/- 0.5 or -1.
    const C1: f32 = 0.984_807_753_0; // cos(1*pi/18) = cos(10 deg)
    const C2: f32 = 0.939_692_620_8; // cos(2*pi/18) = cos(20 deg)
    const C3: f32 = 0.866_025_403_8; // cos(3*pi/18) = cos(30 deg)
    const C4: f32 = 0.766_044_443_1; // cos(4*pi/18) = cos(40 deg)
    const C5: f32 = 0.642_787_609_7; // cos(5*pi/18) = cos(50 deg)
    const C7: f32 = 0.342_020_143_3; // cos(7*pi/18) = cos(70 deg)
    const C8: f32 = 0.173_648_177_7; // cos(8*pi/18) = cos(80 deg)

    // Even terms (m = 0, 2, 4, 6, 8) for i = 0, 1, 2, 3, 4:
    let t0 = a[0] + 0.5 * a[6];
    let e0 = t0 + C2 * a[2] + C4 * a[4] + C8 * a[8];
    let e1 = (a[0] - a[6]) + 0.5 * (a[2] - a[4] - a[8]); // m*(3)*pi/18 = m*pi/6: cos(pi/3)=0.5, cos(2pi/3)=-0.5, cos(pi)=-1, cos(4pi/3)=-0.5
    let e2 = t0 - C8 * a[2] - C2 * a[4] + C4 * a[8];
    let e3 = t0 - C4 * a[2] + C8 * a[4] - C2 * a[8];
    let e4 = a[0] - a[2] + a[4] - a[6] + a[8];

    // Odd terms (m = 1, 3, 5, 7) for i = 0, 1, 2, 3 (and 0 at i = 4):
    let a3c = C3 * a[3];
    let o0 = C1 * a[1] + a3c + C5 * a[5] + C7 * a[7];
    let o1 = C3 * (a[1] - a[5] - a[7]); // cos(pi/6)=C3, cos(pi/2)=0, cos(5pi/6)=-C3, cos(7pi/6)=-C3
    let o2 = C5 * a[1] - a3c - C7 * a[5] + C1 * a[7];
    let o3 = C7 * a[1] - a3c + C1 * a[5] - C5 * a[7];

    [
        e0 + o0,
        e1 + o1,
        e2 + o2,
        e3 + o3,
        e4,
        e3 - o3,
        e2 - o2,
        e1 - o1,
        e0 - o0,
    ]
}

/// Dual 32-tap FIR dot product `(dot(hl, w), dot(hr, w))` with sound WASM SIMD128 acceleration.
#[inline(always)]
pub fn dual_dot_f32_32(hl: &[f32; 32], hr: &[f32; 32], w: &[f32; 32]) -> (f32, f32) {
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    // SAFETY: Fixed-size `[f32; 32]` array references guarantee 32 elements for all `t = 0, 4, ..., 28`.
    unsafe {
        use core::arch::wasm32::*;
        let mut acc_l = f32x4_splat(0.0);
        let mut acc_r = f32x4_splat(0.0);
        let lp = hl.as_ptr();
        let rp = hr.as_ptr();
        let wp = w.as_ptr();
        let mut t = 0usize;
        while t < 32 {
            let wv = v128_load(wp.add(t) as *const v128);
            let lv = v128_load(lp.add(t) as *const v128);
            let rv = v128_load(rp.add(t) as *const v128);
            acc_l = f32x4_add(acc_l, f32x4_mul(lv, wv));
            acc_r = f32x4_add(acc_r, f32x4_mul(rv, wv));
            t += 4;
        }
        let sl = (f32x4_extract_lane::<0>(acc_l) + f32x4_extract_lane::<1>(acc_l))
            + (f32x4_extract_lane::<2>(acc_l) + f32x4_extract_lane::<3>(acc_l));
        let sr = (f32x4_extract_lane::<0>(acc_r) + f32x4_extract_lane::<1>(acc_r))
            + (f32x4_extract_lane::<2>(acc_r) + f32x4_extract_lane::<3>(acc_r));
        return (sl, sr);
    }

    #[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
    {
        let mut al = [0.0f32; 8];
        let mut ar = [0.0f32; 8];
        for c in 0..4 {
            let base = c * 8;
            for k in 0..8 {
                let wk = w[base + k];
                al[k] += hl[base + k] * wk;
                ar[k] += hr[base + k] * wk;
            }
        }
        let sl = ((al[0] + al[4]) + (al[1] + al[5])) + ((al[2] + al[6]) + (al[3] + al[7]));
        let sr = ((ar[0] + ar[4]) + (ar[1] + ar[5])) + ((ar[2] + ar[6]) + (ar[3] + ar[7]));
        (sl, sr)
    }
}

/// 16-tap FIR dot product (Opus SILK 12k/16k -> 48kHz upsampling) with sound WASM SIMD128 acceleration.
#[inline(always)]
pub fn dot_f32_16(h: &[f32; 16], w: &[f32; 16]) -> f32 {
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    // SAFETY: Fixed-size `[f32; 16]` array references guarantee 16 elements.
    unsafe {
        use core::arch::wasm32::*;
        let hp = h.as_ptr();
        let wp = w.as_ptr();
        let p0 = f32x4_mul(v128_load(hp as *const v128), v128_load(wp as *const v128));
        let p1 = f32x4_mul(
            v128_load(hp.add(4) as *const v128),
            v128_load(wp.add(4) as *const v128),
        );
        let p2 = f32x4_mul(
            v128_load(hp.add(8) as *const v128),
            v128_load(wp.add(8) as *const v128),
        );
        let p3 = f32x4_mul(
            v128_load(hp.add(12) as *const v128),
            v128_load(wp.add(12) as *const v128),
        );
        let sum = f32x4_add(f32x4_add(p0, p1), f32x4_add(p2, p3));
        return (f32x4_extract_lane::<0>(sum) + f32x4_extract_lane::<1>(sum))
            + (f32x4_extract_lane::<2>(sum) + f32x4_extract_lane::<3>(sum));
    }

    #[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
    {
        let mut a = [0.0f32; 8];
        for c in 0..2 {
            let base = c * 8;
            for k in 0..8 {
                a[k] += h[base + k] * w[base + k];
            }
        }
        ((a[0] + a[4]) + (a[1] + a[5])) + ((a[2] + a[6]) + (a[3] + a[7]))
    }
}

/// Dual 16-tap FIR dot product sharing one input window `h` against two filter rows `(w1, w2)`
/// (Opus SILK 16 kHz -> 48 kHz 3x upsampling phases 1 and 2) with sound WASM SIMD128 acceleration.
#[inline(always)]
pub fn dual_dot_f32_16_shared_x(h: &[f32; 16], w1: &[f32; 16], w2: &[f32; 16]) -> (f32, f32) {
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    // SAFETY: Fixed-size `[f32; 16]` array references guarantee 16 elements.
    unsafe {
        use core::arch::wasm32::*;
        let hp = h.as_ptr();
        let w1p = w1.as_ptr();
        let w2p = w2.as_ptr();
        let mut a1 = f32x4_splat(0.0);
        let mut a2 = f32x4_splat(0.0);
        let mut t = 0usize;
        while t < 16 {
            let hv = v128_load(hp.add(t) as *const v128);
            a1 = f32x4_add(a1, f32x4_mul(hv, v128_load(w1p.add(t) as *const v128)));
            a2 = f32x4_add(a2, f32x4_mul(hv, v128_load(w2p.add(t) as *const v128)));
            t += 4;
        }
        let s1 = (f32x4_extract_lane::<0>(a1) + f32x4_extract_lane::<1>(a1))
            + (f32x4_extract_lane::<2>(a1) + f32x4_extract_lane::<3>(a1));
        let s2 = (f32x4_extract_lane::<0>(a2) + f32x4_extract_lane::<1>(a2))
            + (f32x4_extract_lane::<2>(a2) + f32x4_extract_lane::<3>(a2));
        return (s1, s2);
    }

    #[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
    {
        let mut a1 = [0.0f32; 8];
        let mut a2 = [0.0f32; 8];
        for c in 0..2 {
            let base = c * 8;
            for k in 0..8 {
                let hk = h[base + k];
                a1[k] += hk * w1[base + k];
                a2[k] += hk * w2[base + k];
            }
        }
        let s1 = ((a1[0] + a1[4]) + (a1[1] + a1[5])) + ((a1[2] + a1[6]) + (a1[3] + a1[7]));
        let s2 = ((a2[0] + a2[4]) + (a2[1] + a2[5])) + ((a2[2] + a2[6]) + (a2[3] + a2[7]));
        (s1, s2)
    }
}

/// 512-tap MP3 synthesis window applied across 32 output PCM samples with sound WASM SIMD128 acceleration.
#[inline]
pub fn mp3_synth_window_32(v: &[f32; 1024], off: usize, w: &[f32; 512], out: &mut [f32; 32]) {
    assert!(off & 63 == 0 && off < 1024);
    let b0 = off;
    let b1 = (off + 128) & 1023;
    let b2 = (off + 256) & 1023;
    let b3 = (off + 384) & 1023;
    let b4 = (off + 512) & 1023;
    let b5 = (off + 640) & 1023;
    let b6 = (off + 768) & 1023;
    let b7 = (off + 896) & 1023;

    let bases_a = [b0, b1, b2, b3, b4, b5, b6, b7];
    let bases_b = [
        (b0 + 96) & 1023,
        (b1 + 96) & 1023,
        (b2 + 96) & 1023,
        (b3 + 96) & 1023,
        (b4 + 96) & 1023,
        (b5 + 96) & 1023,
        (b6 + 96) & 1023,
        (b7 + 96) & 1023,
    ];

    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    // SAFETY: `off` is asserted to be a multiple of 64 `< 1024`, so every `base` in `bases_a` and
    // `bases_b` is `<= 992` (`base + 32 <= 1024`), `w` is `[f32; 512]`, and `out` is `[f32; 32]`.
    unsafe {
        use core::arch::wasm32::*;
        let vp = v.as_ptr();
        let wp = w.as_ptr();
        let op = out.as_mut_ptr();
        let mut j = 0usize;
        while j < 32 {
            let mut acc = f32x4_splat(0.0);
            for i in 0..8 {
                let wi = i << 6;
                let ua = v128_load(vp.add(bases_a[i] + j) as *const v128);
                let wa = v128_load(wp.add(wi + j) as *const v128);
                let ub = v128_load(vp.add(bases_b[i] + j) as *const v128);
                let wb = v128_load(wp.add(wi + 32 + j) as *const v128);
                acc = f32x4_add(acc, f32x4_add(f32x4_mul(ua, wa), f32x4_mul(ub, wb)));
            }
            v128_store(op.add(j) as *mut v128, acc);
            j += 4;
        }
        return;
    }

    #[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
    {
        let (u0a, u0b) = (
            &v[bases_a[0]..bases_a[0] + 32],
            &v[bases_b[0]..bases_b[0] + 32],
        );
        let (u1a, u1b) = (
            &v[bases_a[1]..bases_a[1] + 32],
            &v[bases_b[1]..bases_b[1] + 32],
        );
        let (u2a, u2b) = (
            &v[bases_a[2]..bases_a[2] + 32],
            &v[bases_b[2]..bases_b[2] + 32],
        );
        let (u3a, u3b) = (
            &v[bases_a[3]..bases_a[3] + 32],
            &v[bases_b[3]..bases_b[3] + 32],
        );
        let (u4a, u4b) = (
            &v[bases_a[4]..bases_a[4] + 32],
            &v[bases_b[4]..bases_b[4] + 32],
        );
        let (u5a, u5b) = (
            &v[bases_a[5]..bases_a[5] + 32],
            &v[bases_b[5]..bases_b[5] + 32],
        );
        let (u6a, u6b) = (
            &v[bases_a[6]..bases_a[6] + 32],
            &v[bases_b[6]..bases_b[6] + 32],
        );
        let (u7a, u7b) = (
            &v[bases_a[7]..bases_a[7] + 32],
            &v[bases_b[7]..bases_b[7] + 32],
        );
        for j in 0..32 {
            out[j] = u0a[j] * w[j]
                + u0b[j] * w[32 + j]
                + u1a[j] * w[64 + j]
                + u1b[j] * w[96 + j]
                + u2a[j] * w[128 + j]
                + u2b[j] * w[160 + j]
                + u3a[j] * w[192 + j]
                + u3b[j] * w[224 + j]
                + u4a[j] * w[256 + j]
                + u4b[j] * w[288 + j]
                + u5a[j] * w[320 + j]
                + u5b[j] * w[352 + j]
                + u6a[j] * w[384 + j]
                + u6b[j] * w[416 + j]
                + u7a[j] * w[448 + j]
                + u7b[j] * w[480 + j];
        }
    }
}

/// Stereo M/S butterfly `(L, R) = ((M + S) * scale, (M - S) * scale)` with WASM SIMD128 acceleration.
#[inline]
pub fn stereo_ms_butterfly(left: &mut [f32], right: &mut [f32], scale: f32) {
    let n = left.len().min(right.len());
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    // SAFETY: `i + 4 <= n <= left.len().min(right.len())`.
    unsafe {
        use core::arch::wasm32::*;
        let sc = f32x4_splat(scale);
        let lp = left.as_mut_ptr();
        let rp = right.as_mut_ptr();
        let mut i = 0usize;
        while i + 4 <= n {
            let m = v128_load(lp.add(i) as *const v128);
            let s = v128_load(rp.add(i) as *const v128);
            v128_store(lp.add(i) as *mut v128, f32x4_mul(f32x4_add(m, s), sc));
            v128_store(rp.add(i) as *mut v128, f32x4_mul(f32x4_sub(m, s), sc));
            i += 4;
        }
        while i < n {
            let m = left[i];
            let s = right[i];
            left[i] = (m + s) * scale;
            right[i] = (m - s) * scale;
            i += 1;
        }
        return;
    }

    #[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
    for (l, r) in left[..n].iter_mut().zip(right[..n].iter_mut()) {
        let m = *l;
        let s = *r;
        *l = (m + s) * scale;
        *r = (m - s) * scale;
    }
}

/// Convert packed little-endian `i16` samples to normalized `f32` (`[-1.0, 1.0)`) with WASM SIMD128.
#[inline]
pub fn pcm_i16le_to_f32(raw: &[u8], out: &mut [f32]) {
    const INV_I16: f32 = 1.0 / 32768.0;
    let count = (raw.len() / 2).min(out.len());
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    // SAFETY: `i + 8 <= count` guarantees `raw` has `16` bytes and `out` has `8` f32s.
    unsafe {
        use core::arch::wasm32::*;
        let scale = f32x4_splat(INV_I16);
        let rp = raw.as_ptr();
        let op = out.as_mut_ptr();
        let mut i = 0usize;
        while i + 8 <= count {
            let v = v128_load(rp.add(i * 2) as *const v128);
            let lo = f32x4_mul(f32x4_convert_i32x4(i32x4_extend_low_i16x8(v)), scale);
            let hi = f32x4_mul(f32x4_convert_i32x4(i32x4_extend_high_i16x8(v)), scale);
            v128_store(op.add(i) as *mut v128, lo);
            v128_store(op.add(i + 4) as *mut v128, hi);
            i += 8;
        }
        while i < count {
            out[i] = i16::from_le_bytes([raw[i * 2], raw[i * 2 + 1]]) as f32 * INV_I16;
            i += 1;
        }
        return;
    }

    #[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
    for (chunk, slot) in raw[..count * 2]
        .as_chunks::<2>()
        .0
        .iter()
        .zip(&mut out[..count])
    {
        *slot = i16::from_le_bytes(*chunk) as f32 * INV_I16;
    }
}

/// Branchless SIMD-friendly in-place NaN/Inf sanitization for `f32` slices.
#[inline]
pub fn sanitize_f32_slice(dst: &mut [f32]) {
    const EXP_MASK: u32 = 0x7F80_0000;
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    let has_nonfinite = {
        use core::arch::wasm32::*;
        let count = dst.len();
        let mask = u32x4_splat(EXP_MASK);
        let mut any = u32x4_splat(0);
        let ptr = dst.as_ptr();
        let mut i = 0usize;
        // SAFETY: `i + 4 <= count == dst.len()`.
        unsafe {
            while i + 4 <= count {
                let v = v128_load(ptr.add(i) as *const v128);
                any = v128_or(any, u32x4_eq(v128_and(v, mask), mask));
                i += 4;
            }
        }
        let mut bad = v128_any_true(any);
        while i < count {
            bad |= (dst[i].to_bits() & EXP_MASK) == EXP_MASK;
            i += 1;
        }
        bad
    };
    #[cfg(not(all(target_arch = "wasm32", target_feature = "simd128")))]
    let has_nonfinite = {
        let mut any = 0u32;
        for &v in dst.iter() {
            any |= u32::from((v.to_bits() & EXP_MASK) == EXP_MASK);
        }
        any != 0
    };

    if has_nonfinite {
        for v in dst.iter_mut() {
            if !v.is_finite() {
                *v = 0.0;
            }
        }
    }
}

/// Convert packed little-endian `f32` samples with branchless NaN/Inf sanitization.
#[inline]
pub fn pcm_f32le_to_f32(raw: &[u8], out: &mut [f32]) {
    let count = (raw.len() / 4).min(out.len());
    let dst = &mut out[..count];
    #[cfg(target_endian = "little")]
    // SAFETY: `count * 4 <= raw.len()`, `count <= out.len()`, `raw` and `out` do not overlap,
    // and every 32-bit pattern is a valid `f32` value (non-finite values are sanitized below).
    unsafe {
        core::ptr::copy_nonoverlapping(raw.as_ptr(), dst.as_mut_ptr() as *mut u8, count * 4);
    }
    #[cfg(target_endian = "big")]
    for (chunk, slot) in raw[..count * 4]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(dst.iter_mut())
    {
        *slot = f32::from_le_bytes(*chunk);
    }
    sanitize_f32_slice(dst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_dct32_matches_direct() {
        let mut x = [0.0f32; 32];
        for (i, v) in x.iter_mut().enumerate() {
            *v = ((i as f32 + 1.0) * 0.43).sin() * 0.8 + ((i as f32) * 1.17).cos() * 0.2;
        }
        let mut fast = [0.0f32; 32];
        fast_dct32(&x, &mut fast);
        let mut max_err = 0.0f32;
        for (m, &fm) in fast.iter().enumerate() {
            let mut sum = 0.0f64;
            for (k, &xk) in x.iter().enumerate() {
                sum += xk as f64 * (PI / 32.0 * m as f64 * (k as f64 + 0.5)).cos();
            }
            max_err = max_err.max((fm - sum as f32).abs());
        }
        assert!(max_err < 1e-4, "fast_dct32 max_err={max_err}");
    }

    #[test]
    fn fast_imdct36_matches_direct() {
        let mut x = [0.0f32; 18];
        for (k, v) in x.iter_mut().enumerate() {
            *v = ((k as f32 + 0.5) * 0.61).sin() - 0.3 * ((k as f32) * 1.37).cos();
        }
        let mut win = [0.0f32; 36];
        for (i, w) in win.iter_mut().enumerate() {
            *w = (PI / 36.0 * (i as f64 + 0.5)).sin() as f32;
        }
        let mut ov_fast = [0.1f32; 18];
        let mut out_fast = [0.0f32; 18];
        fast_imdct36_windowed(&x, &mut ov_fast, Some(&mut out_fast), &win);

        let mut ov_ref = [0.1f32; 18];
        let mut out_ref = [0.0f32; 18];
        let mut raw = [0.0f32; 36];
        for (i, slot) in raw.iter_mut().enumerate() {
            let mut sum = 0.0f64;
            for (k, &xk) in x.iter().enumerate() {
                sum += xk as f64 * (PI / 72.0 * (2 * i + 1 + 18) as f64 * (2 * k + 1) as f64).cos();
            }
            *slot = sum as f32;
        }
        for i in 0..18 {
            out_ref[i] = raw[i] * win[i] + ov_ref[i];
            ov_ref[i] = raw[18 + i] * win[18 + i];
        }
        let mut max_err = 0.0f32;
        for i in 0..18 {
            max_err = max_err
                .max((out_fast[i] - out_ref[i]).abs())
                .max((ov_fast[i] - ov_ref[i]).abs());
        }
        assert!(max_err < 1e-4, "fast_imdct36 max_err={max_err}");
    }

    #[test]
    fn imdct_matches_direct_cosine_sum() {
        for &n in &[64usize, 120, 240, 256, 480, 960, 2048] {
            let scale = 2.0 / n as f32;
            let mut imdct = Imdct::new(n, scale);
            let spec: Vec<f32> = (0..n / 2)
                .map(|k| ((k as f32 * 0.37).sin() * 0.7) + ((k as f32 * 1.13).cos() * 0.3))
                .collect();
            let mut fast = vec![0.0f32; n];
            imdct.process(&spec, &mut fast);

            let mut max_err = 0.0f32;
            for (idx, &got) in fast.iter().enumerate() {
                let mut sum = 0.0f64;
                for (k, &x) in spec.iter().enumerate() {
                    let angle = (2.0 * PI / n as f64)
                        * (idx as f64 + 0.5 + n as f64 * 0.25)
                        * (k as f64 + 0.5);
                    sum += x as f64 * angle.cos();
                }
                let expected = (sum * scale as f64) as f32;
                max_err = max_err.max((got - expected).abs());
            }
            assert!(max_err < 1e-4, "IMDCT N={n} max_err={max_err}");
        }
    }
}
