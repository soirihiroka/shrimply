//! Windowed sinc interpolation for samples, export and inter-sample peaks.
use super::{PI, frame, noise, sample_step};
use crate::audio::{RATE, Stereo};
use panko_media::audio::LoudnessMeter;

const TAPS: usize = 48;
const HALF: usize = TAPS / 2;
const PHASES: usize = 256;
type Kernel = [f32; TAPS];

fn kernel(t: f32, cutoff: f32) -> Kernel {
    let taps: Kernel = std::array::from_fn(|i| {
        let d = (i as f32 - (HALF - 1) as f32 - t) * PI;
        let w = d / HALF as f32;
        let sinc = if d == 0. {
            cutoff
        } else {
            (d * cutoff).sin() / d
        };
        sinc * (0.42 + 0.5 * w.cos() + 0.08 * (2. * w).cos())
    });
    let sum = taps.iter().sum::<f32>();
    taps.map(|x| x / sum)
}

pub(super) struct Sinc(Box<[Kernel]>);
impl Sinc {
    pub fn new(step: f32) -> Self {
        let cutoff = if step > 1. { 0.955 / step } else { 1. };
        Self(
            (0..PHASES)
                .map(|i| kernel(i as f32 / PHASES as f32, cutoff))
                .collect(),
        )
    }
    pub fn read(&self, data: &[Stereo], index: i64, phase: u32, looping: bool) -> Stereo {
        let weights = &self.0[(phase >> 24) as usize];
        let start = index - (HALF - 1) as i64;
        let mut sum = [0.; 2];
        for (i, &weight) in weights.iter().enumerate() {
            let at = start + i as i64;
            let Some(&[l, r]) = data.get(if looping {
                at.rem_euclid(data.len() as i64) as usize
            } else {
                at as usize
            }) else {
                continue;
            };
            sum[0] += weight * l;
            sum[1] += weight * r;
        }
        sum
    }
}

// A circular history retains exactly one filter window. The first output
// sample is aligned with input zero, independent of the host block size.
pub struct Converter {
    target: u32,
    table: Option<Sinc>,
    history: [Stereo; TAPS],
    input: u64,
    next: u64,
}
impl Converter {
    pub fn new(target: u32) -> Self {
        Self {
            target,
            table: (target != RATE).then(|| Sinc::new(RATE as f32 / target as f32)),
            history: [[0.; 2]; TAPS],
            input: 0,
            next: 0,
        }
    }
    pub fn push(&mut self, x: Stereo, mut emit: impl FnMut(Stereo)) {
        let Some(table) = &self.table else {
            return emit(x);
        };
        self.history[self.input as usize % TAPS] = x;
        self.input += 1;
        if self.input <= HALF as u64 {
            return;
        }
        let target = u64::from(self.target);
        while self.next / target < self.input - HALF as u64 {
            let index = self.next / target;
            let phase = (((self.next % target) << 32) / target) as u32;
            emit(table.read(&self.history, index as i64, phase, true));
            self.next += u64::from(RATE);
        }
    }
    pub fn finish(&mut self, mut emit: impl FnMut(Stereo)) {
        if self.table.is_some() {
            for _ in 0..HALF {
                self.push([0.; 2], &mut emit)
            }
        }
    }
}

pub struct Meter {
    loudness: LoudnessMeter,
    history: [Stereo; TAPS],
    position: usize,
    phases: [Kernel; 3],
    pub peak: f32,
    pub true_peak: f32,
}
impl Meter {
    pub fn new(rate: u32) -> Self {
        Self {
            loudness: LoudnessMeter::new(rate),
            history: [[0.; 2]; TAPS],
            position: 0,
            phases: [0.25, 0.5, 0.75].map(|t| kernel(t, 1.)),
            peak: 0.,
            true_peak: 0.,
        }
    }
    pub fn push(&mut self, x: Stereo) {
        self.loudness.push(x);
        self.peak = self.peak.max(x[0].abs()).max(x[1].abs());
        self.interpolate(x);
    }
    fn interpolate(&mut self, x: Stereo) {
        self.history[self.position] = x;
        self.position = (self.position + 1) % TAPS;
        for phase in &self.phases {
            let mut y = [0.; 2];
            for (i, &w) in phase.iter().enumerate() {
                let [l, r] = self.history[(self.position + i) % TAPS];
                y[0] += w * l;
                y[1] += w * r;
            }
            self.true_peak = self.true_peak.max(y[0].abs()).max(y[1].abs())
        }
    }
    pub fn finish(mut self) -> (Option<f32>, f32, f32) {
        for _ in 0..HALF {
            self.interpolate([0.; 2]);
        }
        (
            self.loudness.integrated(),
            self.peak,
            self.true_peak.max(self.peak),
        )
    }
}

pub fn pcm(x: f32, bits: u16, mut dither: Option<&mut u32>) -> i32 {
    let scale = (1u32 << (bits - 1)) as f32;
    let tpdf = dither
        .take()
        .map_or(0., |seed| (noise(seed) - noise(seed)) * 0.5);
    (x * scale + tpdf).round().clamp(-scale, scale - 1.) as i32
}

// Independent pitch and transport. Crossfade two Hann grains whose
// centers advance on the unpitched source clock, at half-window hops.
pub(super) struct Reader {
    filter: Option<Sinc>,
    dynamic: bool,
    hop: i64,
    stride: i128,
    pos: [i128; 2],
    search: i64,
}
impl Reader {
    pub fn new(
        rate: u32,
        grains: Option<&crate::audio::Grains>,
        speed: f32,
        dynamic: bool,
    ) -> Result<Self, String> {
        let (hop, stride) = if let Some(g) = grains {
            let stretch = crate::math::to_f64(g.stretch)? as f32;
            (
                (frame(g.window)? / 2).max(1),
                i128::from(sample_step(rate as f32 / RATE as f32 / stretch)),
            )
        } else {
            (0, 0)
        };
        Ok(Self {
            filter: (!dynamic && (speed != 1. || grains.is_some())).then(|| Sinc::new(speed)),
            dynamic,
            hop,
            stride,
            pos: [0; 2],
            search: i64::from(rate / 100).clamp(1, 1024),
        })
    }
    // Align overlapping waveforms near the center of the crossfade. The
    // search always starts from the transport clock so pitch cannot move it.
    fn align(&self, samples: &[Stereo], looping: bool, delta: i128) -> i128 {
        let read = |i: i64| {
            let j = if looping {
                i.rem_euclid(samples.len() as i64)
            } else {
                i
            };
            samples.get(j as usize).copied().unwrap_or_default()
        };
        let [old, new] = self
            .pos
            .map(|x| ((x + delta * i128::from(self.hop / 2)) >> 32) as i64);
        let span = ((delta * i128::from(self.hop)) >> 32).clamp(32, 2048) as i64;
        let search = self.search.min(span / 2);
        let points: [_; 64] = std::array::from_fn(|i| {
            let offset = (2 * i as i64 - 63) * span / 192;
            (read(old + offset), new + offset)
        });
        let score = |lag: i64| {
            let mut energy = 1e-15;
            let mut dot = 0.;
            for &([l, r], i) in &points {
                let [a, b] = read(i + lag);
                dot += l * a + r * b;
                energy += l * l + r * r + a * a + b * b;
            }
            2. * dot / energy - 0.001 * (lag as f32 / search as f32).abs()
        };
        let mut best = 0;
        let mut high = score(0);
        for lag in -search..=search {
            let v = score(lag);
            if v > high {
                best = lag;
                high = v
            }
        }
        if high < 0.33 {
            return 0;
        }
        // Sub-sample peak of the three correlation values.
        let a = score(best - 1);
        let b = score(best + 1);
        let offset = (b - a) * 0.5 / (2. * high - a - b).max(1e-8);
        let frac = self.pos[0] as u32 as i128 - self.pos[1] as u32 as i128;
        (i128::from(best) << 32) + (offset.clamp(-0.5, 0.5) * super::PHASE_SCALE) as i128 + frac
    }
    pub fn tick(&mut self, samples: &[Stereo], looping: bool, index: i64, step: f32) -> Stereo {
        let delta = i128::from(sample_step(step));
        // Share six cutoff tables per octave across all modulated readers.
        let filter = if self.dynamic {
            static BANK: [std::sync::OnceLock<Sinc>; 121] =
                [const { std::sync::OnceLock::new() }; 121];
            let bucket = ((step.max(1.).log2() * 6.).ceil() as usize).min(BANK.len() - 1);
            Some(BANK[bucket].get_or_init(|| Sinc::new((bucket as f32 / 6.).exp2())))
        } else {
            self.filter.as_ref()
        };
        let read = |p: &mut i128| {
            let i = (*p >> 32) as i64;
            let phase = *p as u32;
            *p += delta;
            if !looping && (i < 0 || i >= samples.len() as i64) {
                return [0.; 2];
            }
            if phase == 0 && step == 1. {
                return samples[i.rem_euclid(samples.len() as i64) as usize];
            }
            filter.unwrap().read(samples, i, phase, looping)
        };
        if self.hop == 0 {
            return read(&mut self.pos[0]);
        }
        let x = index % self.hop;
        if x == 0 {
            self.pos[0] = if index == 0 { 0 } else { self.pos[1] };
            self.pos[1] = i128::from(index + self.hop) * self.stride - i128::from(self.hop) * delta;
            if self.pos[0] != self.pos[1] {
                self.pos[1] += self.align(samples, looping, delta);
            }
        }
        let w = 0.5 - 0.5 * (PI * x as f32 / self.hop as f32).cos();
        let [a, b] = self.pos.each_mut().map(read);
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * w)
    }
}
