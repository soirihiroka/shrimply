//! Inverse rendering of an isolated voice. Differentiate the time-domain
//! simulation forwards and the overlapping spectral windows backwards.
use super::super::{Envelope, frame};
use super::{Bank, D, FS, Instrument, MODES, Parameter, param};
use crate::{
    Fraction,
    audio::{Source, Voice},
};
use rustfft::{Fft, FftPlanner, num_complex::Complex64};
use std::sync::Arc;

const N: usize = 8;
const BLOCK: usize = crate::audio::RATE as usize / 500;
const EXTRA: [Parameter; 2] = [param("note", 0., 127., 69.), param("gain", 0., 8., 0.2)];
type Sample = D<N>;
struct Spectrum {
    forward: Arc<dyn Fft<f64>>,
    backward: Arc<dyn Fft<f64>>,
    window: Box<[f64]>,
    weights: Box<[f64]>,
    target: Vec<Box<[f64]>>,
    energy: f64,
}

impl Spectrum {
    fn new(n: usize, wave: &[f64], planner: &mut FftPlanner<f64>) -> Self {
        let window: Box<[_]> = (0..n)
            .map(|i| (std::f64::consts::PI * i as f64 / n as f64).sin().powi(2))
            .collect();
        // Give equal logarithmic bandwidths comparable influence above
        // the lower midrange. Mirror weights for the negative FFT bins.
        let mut weights: Box<[_]> = (0..n)
            .map(|i| {
                let hz = i.min(n - i) as f64 * FS / n as f64;
                1. / (hz + 300.)
            })
            .collect();
        let total = weights.iter().sum::<f64>();
        for w in &mut weights {
            *w *= n as f64 / total;
        }
        let forward = planner.plan_fft_forward(n);
        let backward = planner.plan_fft_inverse(n);
        let mut target = Vec::new();
        let mut energy = 0.;
        let mut buf = vec![Complex64::default(); n];
        for start in (0..wave.len() + n / 2).step_by(n / 2) {
            for (i, x) in buf.iter_mut().enumerate() {
                x.re = window[i]
                    * wave
                        .get((start + i).wrapping_sub(n / 2))
                        .copied()
                        .unwrap_or_default();
                x.im = 0.;
            }
            forward.process(&mut buf);
            energy += buf.iter().map(|x| x.norm_sqr()).sum::<f64>();
            target.push(buf.iter().map(|x| x.norm()).collect());
        }
        Self {
            forward,
            backward,
            window,
            weights,
            target,
            energy: energy.max(1e-10),
        }
    }
    fn loss(&self, wave: &[Sample], gradient: &mut [f64]) -> f64 {
        let n = self.window.len();
        let mut buf = vec![Complex64::default(); n];
        let mut scratch = vec![
            Complex64::default();
            self.forward
                .get_inplace_scratch_len()
                .max(self.backward.get_inplace_scratch_len())
        ];
        let scale = 0.05 / (self.target.len() * n) as f64;
        let floor = 0.00001 * n as f64;
        let mut loss = 0.;
        for (j, target) in self.target.iter().enumerate() {
            let index = |i: usize| (j * n / 2 + i).wrapping_sub(n / 2);
            for (i, x) in buf.iter_mut().enumerate() {
                x.re = self.window[i] * wave.get(index(i)).map_or(0., |s| s.v);
                x.im = 0.;
            }
            self.forward.process_with_scratch(&mut buf, &mut scratch);
            for ((z, &t), &w) in buf.iter_mut().zip(target.iter()).zip(&self.weights) {
                let scale = scale * w;
                let a = z.norm();
                let delta = a - t;
                let log = ((a + floor) / (t + floor)).ln();
                loss += delta * delta / self.energy + scale * log * log;
                *z *= 2. * (delta / self.energy + scale * log / (a + floor)) / a.max(1e-12);
            }
            // rustfft's unnormalized inverse is the adjoint of the forward transform.
            self.backward.process_with_scratch(&mut buf, &mut scratch);
            for (i, z) in buf.iter().enumerate() {
                if let Some(g) = gradient.get_mut(index(i)) {
                    *g += self.window[i] * z.re;
                }
            }
        }
        loss
    }
}

pub struct Fit {
    pub voice: Voice,
    pub initial_loss: f64,
    pub loss: f64,
    pub params: Vec<(&'static str, f64, f64)>,
}
fn fit_work(duration: Fraction, iterations: usize) -> Result<usize, String> {
    let n = frame(duration)?;
    if !(256..=i64::from(crate::audio::RATE) * 4).contains(&n) || iterations > 256 {
        return Err("fit_voice needs 256 frames to 4s and at most 256 iterations".into());
    }
    Ok(n as usize * (iterations + 1) * (MODES / 8))
}

fn render(
    voice: &Voice,
    model: &Instrument,
    n: usize,
    active: &[usize],
) -> Result<Vec<Sample>, String> {
    let env = Envelope::new(voice)?;
    let step = ((Sample::variable(f64::from(voice.pitch), model.params.len(), active) + (-69.))
        * (std::f64::consts::LN_2 / 12.))
        .exp()
        * (440. / FS);
    let gain = Sample::variable(f64::from(voice.gain), model.params.len() + 1, active)
        * std::f64::consts::FRAC_1_SQRT_2;
    let mut bank = Bank::<N>::new(model, voice.seed, active);
    let mut low = [Sample::constant(0.); 2];
    let mut dc = low;
    let filter = f64::from(super::super::lowpass(voice.cutoff));
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let data = bank.sample(step, i as i64, (n - 1) as i64);
        let level = env.level(i as i64, voice, (n - 1) as i64) * env.release((n - i) as i64);
        let fade = super::super::end_fade((n - i) as i64);
        let mut mono = Sample::constant(0.);
        for (ch, x) in data.into_iter().enumerate() {
            low[ch] = low[ch] + (x - low[ch]) * filter;
            dc[ch] = dc[ch] + (low[ch] - dc[ch]) * 0.002;
            let sample = (low[ch] - dc[ch]) * gain * f64::from(level * fade);
            let excess = (sample * sample.v.signum() - 0.7).positive();
            let limited = if excess.v > 0. {
                (excess / (excess * (1. / 0.3) + 1.) + 0.7) * sample.v.signum()
            } else {
                sample
            };
            mono = mono + limited * 0.5;
        }
        samples.push(mono);
    }
    Ok(samples)
}

pub struct Take<'a> {
    pub initial: &'a Voice,
    pub target: &'a Source,
    pub duration: Fraction,
}

struct Observation {
    voice: Voice,
    frames: usize,
    power: Box<[f64]>,
    spectra: [Spectrum; 3],
}

impl Observation {
    fn new(take: &Take<'_>, planner: &mut FftPlanner<f64>) -> Result<Self, String> {
        let Take {
            initial,
            target,
            duration,
        } = *take;
        initial.validate_controls()?;
        let Source::Sample { frames, rate, .. } = target else {
            return Err("fit_voice target must be a WAV".into());
        };
        if initial.pan != 0.
            || initial.drive != 0.
            || initial.send != 0.
            || !initial.effects.is_empty()
            || initial.pitch_curve.is_some()
            || !initial.route.is_empty()
            || initial.vibrato != 0.
            || initial.bend != 0.
            || !(0.0..=127.0).contains(&initial.pitch)
        {
            return Err(
                "fit a dry, centered, steady-pitch voice before applying effects or bends".into(),
            );
        }
        let n = frame(duration)? as usize;
        if *rate != crate::audio::RATE || frames.len() < n {
            return Err("provide a 48 kHz WAV at least as long as the initial voice".into());
        }
        let reference: Vec<_> = frames[..n]
            .iter()
            .map(|x| f64::from(x[0] + x[1]) * 0.5)
            .collect();
        if reference.iter().all(|x| x.abs() < 1e-6) {
            return Err("cannot fit a silent mono mix".into());
        }

        let spectra = [512, 2048, 8192].map(|size| Spectrum::new(size, &reference, planner));
        Ok(Self {
            voice: initial.clone(),
            frames: n,
            power: reference
                .chunks(BLOCK)
                .map(|x| x.iter().map(|s| s * s).sum::<f64>() + 1e-8 * x.len() as f64)
                .collect(),
            spectra,
        })
    }

    fn evaluate(
        &mut self,
        params: &[f64],
        active: &[usize],
        initial: bool,
    ) -> Result<(f64, [f64; N]), String> {
        let voice = &mut self.voice;
        let Source::Physical(model) = &mut voice.source else {
            unreachable!()
        };
        let count = model.params.len();
        for &i in active {
            if i == count {
                voice.pitch = params[i] as f32;
            } else if i == count + 1 {
                voice.gain = params[i] as f32;
            } else {
                model.params[i] = params[i];
            }
        }
        let Source::Physical(model) = &voice.source else {
            unreachable!()
        };
        let n = self.frames;
        let y = render(voice, model, n, active)?;
        if initial && y.iter().all(|x| x.v.abs() < 1e-10) {
            return Err("fit_voice needs a non-silent voice, check gain and motion".into());
        }
        let mut adjoint = vec![0.; n];
        let mut loss = self
            .spectra
            .iter()
            .map(|s| s.loss(&y, &mut adjoint))
            .sum::<f64>();
        // Retain short attack and decay differences that can disappear
        // inside a spectral window. Compare log RMS in 2 ms blocks.
        let scale = 0.1 / n.div_ceil(BLOCK) as f64;
        for ((x, &expected), grad) in y
            .chunks(BLOCK)
            .zip(&self.power)
            .zip(adjoint.chunks_mut(BLOCK))
        {
            let floor = 1e-8 * x.len() as f64;
            let power = x.iter().map(|s| s.v * s.v).sum::<f64>() + floor;
            let residual = 0.5 * (power / expected).ln();
            loss += scale * residual * residual;
            for (g, s) in grad.iter_mut().zip(x) {
                *g += 2. * scale * residual * s.v / power;
            }
        }
        let mut grad = [0.; N];
        for (s, g) in y.iter().zip(adjoint) {
            for (out, d) in grad.iter_mut().zip(s.g) {
                *out += d * g;
            }
        }
        Ok((loss, grad))
    }
}

impl Take<'_> {
    pub fn work(&self, iterations: usize) -> Result<usize, String> {
        let base = fit_work(self.duration, iterations)?;
        let scale = match &self.initial.source {
            Source::Physical(model) if model.studio => match model.driver {
                super::Driver::Strike(k) if super::drum::dense_plate(k) => {
                    2 * super::drum::STUDIO_MODES / MODES
                }
                _ => 2,
            },
            _ => 1,
        };
        Ok(base * scale)
    }
}

pub fn fit_many(takes: &[Take<'_>], names: &[&str], iterations: usize) -> Result<Fit, String> {
    if !(1..=8).contains(&takes.len()) {
        return Err("provide 1 to 8 takes".into());
    }
    let initial = takes[0].initial;
    let Source::Physical(model) = &initial.source else {
        return Err("fit_voice needs a physical voice".into());
    };
    let mut min_length = 0.0_f64;
    for take in takes {
        take.work(iterations)?;
        let Source::Physical(other) = &take.initial.source else {
            return Err("fit_voice needs a physical voice".into());
        };
        if other.driver != model.driver {
            return Err("use the same physical driver and drum key in each take".into());
        }
        if matches!(
            other.driver,
            super::Driver::Jet | super::Driver::Reed | super::Driver::Lip
        ) {
            min_length = min_length.max(other.min_length());
        }
    }
    let controls: Vec<_> = model.driver.parameters().iter().chain(&EXTRA).collect();
    let mut active = Vec::new();
    for &name in names {
        let i = controls
            .iter()
            .position(|p| p.name == name)
            .ok_or_else(|| format!("unknown fit parameter {name}"))?;
        if active.contains(&i) {
            return Err(format!("duplicate fit parameter {name}"));
        }
        active.push(i);
    }
    if !(1..=N).contains(&names.len()) {
        return Err(format!("select 1..{N} parameters"));
    }
    let mut planner = FftPlanner::new();
    let mut observations = takes
        .iter()
        .map(|t| Observation::new(t, &mut planner))
        .collect::<Result<Vec<_>, _>>()?;
    let mut params = model.params.to_vec();
    params.extend([f64::from(initial.pitch), f64::from(initial.gain)]);
    if let Some(i) = controls.iter().position(|p| p.name == "length_mm")
        && active.contains(&i)
    {
        params[i] = params[i].max(min_length);
    }
    let mut best = Fit {
        voice: initial.clone(),
        initial_loss: 0.,
        loss: f64::INFINITY,
        params: Vec::new(),
    };
    let mut m = [0.; N];
    let mut v = [0.; N];
    let weight = 1. / observations.len() as f64;
    for t in 0..=iterations {
        let mut loss = 0.;
        let mut grad = [0.; N];
        for obs in &mut observations {
            let (value, derivatives) = obs.evaluate(&params, &active, t == 0)?;
            loss += value * weight;
            for (g, d) in grad.iter_mut().zip(derivatives) {
                *g += d * weight;
            }
        }
        if !loss.is_finite() || !grad.iter().all(|g| g.is_finite()) {
            return Err("non-finite physical gradient, reduce excitation".into());
        }
        if t == 0 {
            best.initial_loss = loss;
        }
        if loss < best.loss {
            best.loss = loss;
            best.voice = observations[0].voice.clone();
            best.params = active
                .iter()
                .enumerate()
                .map(|(j, &i)| (controls[i].name, params[i], grad[j]))
                .collect();
        }
        if t == iterations || loss < 1e-10 {
            break;
        }
        // Bias-corrected Adam in physical units with cosine annealing.
        let anneal = 0.505 + 0.495 * (std::f64::consts::PI * t as f64 / iterations as f64).cos();
        for (j, &i) in active.iter().enumerate() {
            let p = controls[i];
            let step = match p.name {
                "note" => 0.08,
                "length_mm" | "tract_mm" => 0.55,
                "diameter_mm" => 0.22,
                "port_hz" => 1.25,
                "mic_height" | "mic_spacing" => 0.002,
                "bend_degrees" => 4.,
                "response" | "pressure" | "embouchure" | "adduction" => 0.009,
                "stiffness" => 0.000035,
                "loss" => 0.32,
                "position" | "pickup" => 0.012,
                "gain" => 0.032,
                _ => 0.045,
            };
            m[j] = 0.9 * m[j] + 0.1 * grad[j];
            v[j] = 0.999 * v[j] + 0.001 * grad[j] * grad[j];
            let a = m[j] / (1. - 0.9_f64.powi(t as i32 + 1));
            let b = v[j] / (1. - 0.999_f64.powi(t as i32 + 1));
            let min = if p.name == "length_mm" {
                p.min.max(min_length)
            } else {
                p.min
            };
            params[i] = (params[i] - anneal * step * a / (b.sqrt() + 1e-10)).clamp(min, p.max);
        }
    }
    Ok(best)
}
