//! Exact onset scheduling, oscillators and stereo mix DSP.
use crate::{
    Fraction,
    audio::{Event, RATE, Source, Stereo, Voice},
    plan::MAX_PLAN_NODES,
};
use panko_interpolation::rational::arithmetic;
pub use physical::drum;
use std::f32::consts::{PI, TAU};
use wide::f32x8;
mod convolution;
pub mod physical;
mod rack;
pub mod resample;
mod routing;
pub(crate) use routing::Graph;

const SR: f32 = RATE as f32;
// MIDI 0 is about 8.176 Hz. Bound the plucked string delay line.
const MIN_STRING_HZ: f32 = 8.;
pub fn frame(time: Fraction) -> Result<i64, String> {
    panko_core::fraction_ceil_i64(arithmetic("*", time, RATE.into())?)
        .ok_or_else(|| "audio sample index overflow".into())
}

pub(crate) struct Trigger {
    pub first: i64,
    bus: usize,
    start: i64,
    end: i64,
    voice: std::sync::Arc<Voice>,
    glide: i64,
    span: i64,
}

impl Trigger {
    pub fn schedule(
        event: &Event,
        duration: Fraction,
        queue: &mut Vec<Self>,
        bus: usize,
    ) -> Result<(), String> {
        let end = arithmetic("+", event.start, event.duration)?;
        let (first, last) = event.clip.map_or((event.start, end), |(a, b)| {
            (a.max(event.start), b.min(end))
        });
        if first >= last {
            return Ok(());
        }
        let limit = event
            .cycle
            .and_then(|c| c.until())
            .map_or(duration, |d| d.min(duration));
        let mut offset = Fraction::from(0);
        for _ in 0..=MAX_PLAN_NODES {
            let at = arithmetic("+", first, offset)?;
            if at >= limit {
                return Ok(());
            }
            let first = frame(at)?.max(0);
            let end = frame(arithmetic("+", last, offset)?.min(limit))?;
            if end > first {
                if queue.len() >= MAX_PLAN_NODES {
                    break;
                }
                queue.push(Self {
                    bus,
                    first,
                    start: frame(arithmetic("+", event.start, offset)?)?,
                    end,
                    voice: event.voice.clone(),
                    glide: frame(event.voice.glide.unwrap_or(event.duration))?,
                    span: frame(event.duration)?.max(2) - 1,
                });
            }
            let Some(cycle) = event.cycle else {
                return Ok(());
            };
            offset = arithmetic("+", offset, arithmetic("-", cycle.end(), cycle.start())?)?;
        }
        Err("audio repeat exceeds the event budget".into())
    }
}

fn wavetable(table: &[f32], phase: f32) -> f32 {
    let at = phase * table.len() as f32;
    let i = at as usize % table.len();
    table[i] + (table[(i + 1) % table.len()] - table[i]) * at.fract()
}

fn noise(seed: &mut u32) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    *seed as i32 as f32 / i32::MAX as f32
}

// Polynomial band-limited step for discontinuous oscillators.
fn blep(t: f32, delta: f32) -> f32 {
    if t < delta {
        -(t / delta - 1.).powi(2)
    } else if t > 1. - delta {
        ((t - 1.) / delta + 1.).powi(2)
    } else {
        0.
    }
}

struct StringLoop {
    delay: Box<[f32]>,
    cursor: usize,
    prev: f32,
}
impl StringLoop {
    fn new(pick: f32, seed: &mut u32, period: f32) -> Self {
        // Excite a string at a fractional position. The initial displacement determines
        // the harmonic nulls. A short band-limited pick transient supplies the attack.
        let mut delay = vec![0.; (SR / MIN_STRING_HZ).ceil() as usize + 2].into_boxed_slice();
        let mut transient = 0.;
        for (i, s) in delay.iter_mut().rev().enumerate() {
            let x = (i as f32 / period).fract();
            transient = 0.62 * transient + 0.38 * noise(seed);
            *s = 1.6
                * (if x < pick {
                    x / pick
                } else {
                    (1. - x) / (1. - pick)
                } - 0.5)
                + transient * 0.72;
        }
        Self {
            delay,
            cursor: 0,
            prev: 0.,
        }
    }
    fn tick(&mut self, period: f32, damp: f32) -> f32 {
        let n = self.delay.len();
        let lag = period - 0.5 * damp;
        let j = (self.cursor + n - lag as usize) % n;
        let raw = self.delay[j] + lag.fract() * (self.delay[(j + n - 1) % n] - self.delay[j]);
        let filtered = raw + (self.prev - raw) * 0.5 * damp;
        self.prev = raw;
        self.delay[self.cursor] = filtered * (0.9995 - 0.017 * damp);
        self.cursor = (self.cursor + 1) % n;
        raw
    }
}

struct Envelope {
    attack: f32,
    decay: f32,
    release: f32,
}
impl Envelope {
    fn new(v: &Voice) -> Result<Self, String> {
        Ok(Self {
            attack: frame(v.attack)?.max(1) as f32,
            decay: frame(v.decay)?.max(1) as f32,
            release: frame(v.release)?.max(1) as f32,
        })
    }
    fn level(&self, index: i64, v: &Voice, span: i64) -> f32 {
        let i = index as f32;
        let level = if i < self.attack {
            smooth_gate(i / self.attack)
        } else {
            v.sustain + (1. - v.sustain) * (1. - (i - self.attack) / self.decay).max(0.).powi(2)
        };
        v.gain_curve
            .as_ref()
            .map_or(level, |c| level * control(c, index, span))
    }
    fn release(&self, left: i64) -> f32 {
        smooth_gate(((left - 1) as f32 / self.release).min(1.))
    }
}
// A zero slope at each gate boundary avoids sharp corners at note-on and damper closure.
fn smooth_gate(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
fn lowpass(cutoff: f32) -> f32 {
    1. - (-TAU * cutoff / SR).exp()
}
fn end_fade(remaining: i64) -> f32 {
    smooth_gate(((remaining - 1) as f32 / (SR * 0.01)).min(1.))
}
pub(crate) struct Note {
    trigger: Trigger,
    rack: Box<[rack::Processor]>,
    seed: u32,
    phase: f32,
    mod_phase: f32,
    speed: f32,
    steps: [f32; 8],
    reader: Option<Box<resample::Reader>>,

    string: Option<StringLoop>,
    envelope: Envelope,
    physical: Option<Box<physical::Bank<0>>>,
    glide: f32,
    pan: Stereo,
    low: Stereo,
    dc: Stereo,
    filter: f32,
}

// A fixed normalized lookup table keeps curve evaluation out of the sample loop.
pub const CONTROL_SEGMENTS: usize = 128;
pub fn control_points(
    curve: &crate::curve::Curve,
    range: std::ops::RangeInclusive<f32>,
) -> Result<std::sync::Arc<[f32]>, String> {
    (0..=CONTROL_SEGMENTS)
        .map(|i| {
            let progress = Fraction::new(i as u64, CONTROL_SEGMENTS as u64);
            let x = super::to_f64(curve.at(progress)?.number()?.value)? as f32;
            if !range.contains(&x) {
                return Err(format!("automation value {x} outside {range:?}"));
            }
            Ok(x)
        })
        .collect()
}
fn control(data: &[f32], index: i64, span: i64) -> f32 {
    let p = (index as f32 / span as f32).min(1.) * CONTROL_SEGMENTS as f32;
    let i = (p as usize).min(CONTROL_SEGMENTS - 1);
    data[i] + (p - i as f32) * (data[i + 1] - data[i])
}

impl Note {
    pub fn bus(&self) -> usize {
        self.trigger.bus
    }
    pub fn percussion(&self) -> bool {
        self.trigger.voice.source.drum_key().is_some()
    }
    fn cymbal(&self) -> Option<u8> {
        let voice = &self.trigger.voice;
        let key = voice.source.drum_key()?;
        if let Source::Physical(model) = &voice.source
            && model.params[0] > 0.
            && voice.gain > 0.
            && voice
                .gain_curve
                .as_ref()
                .is_none_or(|levels| levels.iter().any(|&v| v > 0.))
        {
            drum::cymbal(key)
        } else {
            None
        }
    }
    pub fn strike<'a>(&mut self, active: impl Iterator<Item = (&'a mut Note, i64)>) {
        let Some(pad) = self.cymbal() else { return };
        for (other, at) in active {
            if self.bus() != other.bus() || other.cymbal() != Some(pad) {
                continue;
            }
            if drum::hat(pad) {
                other.release(at);
            } else if let (Some(a), Some(b)) = (&mut self.physical, &mut other.physical) {
                let g = self.trigger.voice.gain;
                let level =
                    other.trigger.voice.gain * other.envelope.release(other.trigger.end - at);
                a.restrike(b, f64::from(level.min(g) / level.max(g)));
            }
        }
    }
    pub fn held(voice: std::sync::Arc<Voice>) -> Result<Self, String> {
        let end = voice.source.drum_key().map_or(i64::MAX, |key| {
            i64::from(drum::tail(key)) * i64::from(RATE) / 1000
        });
        Self::new(Trigger {
            voice,
            first: 0,
            bus: 0,
            start: 0,
            end,
            span: end,
            glide: 1,
        })
    }
    pub fn release(&mut self, at: i64) {
        self.trigger.end = self.trigger.end.min(at + self.envelope.release as i64);
    }
    pub fn new(trigger: Trigger) -> Result<Self, String> {
        let v = trigger.voice.as_ref();
        if let Source::Tables { cycles, .. } = &v.source
            && (cycles.is_empty() || cycles.iter().any(|c| c.len() < 2))
        {
            return Err("invalid wavetable".into());
        }
        v.validate_controls()?;
        let hz = 440. * pitch_ratio(v.pitch - 69.);
        let mut seed = v.seed.max(1);
        let string = matches!(v.source, Source::Pluck)
            .then(|| StringLoop::new(v.width, &mut seed, SR / hz.clamp(MIN_STRING_HZ, SR * 0.45)));
        let speed = match &v.source {
            Source::Sample { rate, frames, .. } => {
                if frames.is_empty() {
                    return Err("missing PCM data, reload the sample source".into());
                }
                *rate as f32 / SR * pitch_ratio(v.pitch)
            }
            _ => hz / SR,
        };
        let angle = (v.pan + 1.) * PI / 4.;
        let mut note = Self {
            rack: v
                .effects
                .iter()
                .map(rack::Processor::new)
                .collect::<Result<_, _>>()?,
            seed,
            phase: 0.,
            mod_phase: 0.,
            speed,
            steps: [speed; 8],
            reader: match &v.source {
                Source::Sample { grains, rate, .. } => Some(Box::new(resample::Reader::new(
                    *rate,
                    grains.as_ref(),
                    speed,
                    v.bend != 0. || v.vibrato != 0. || v.pitch_curve.is_some(),
                )?)),
                _ => None,
            },
            string,
            envelope: Envelope::new(v)?,
            physical: if let Source::Physical(model) = &v.source {
                Some(Box::new(physical::Bank::new(model, v.seed, &[])))
            } else {
                None
            },
            glide: trigger.glide.max(1) as f32,
            pan: [angle.cos(), angle.sin()],
            low: [0.; 2],
            dc: [0.; 2],
            filter: lowpass(v.cutoff),
            trigger,
        };
        // A left crop retains oscillator, filter, and string state from the true note onset.
        let skip = note.trigger.first - note.trigger.start;
        if skip > i64::from(RATE) * 120 {
            return Err("sound preroll exceeds two minutes".into());
        }
        for i in 0..skip {
            note.process(i, 1.);
        }
        Ok(note)
    }

    fn tick(&mut self, index: i64) -> Stereo {
        let v = self.trigger.voice.as_ref();
        let lane = index as usize % 8;
        if lane == 0 && (v.bend != 0. || v.vibrato != 0. || v.pitch_curve.is_some()) {
            let i = f32x8::from_array([0., 1., 2., 3., 4., 5., 6., 7.]) + index as f32;
            let mut pitch = (i / self.glide).min(f32x8::ONE) * v.bend;
            if let Some(table) = &v.pitch_curve {
                pitch += f32x8::from_array(std::array::from_fn(|j| {
                    control(table, index + j as i64, self.trigger.span)
                }));
            }
            if v.vibrato != 0. {
                pitch += (i * (TAU * v.rate / SR)).sin() * v.vibrato;
            }
            self.steps = ((pitch / 12.).exp2() * self.speed).to_array();
        }
        let step = self.steps[lane];
        let mut data = if let Source::Sample {
            frames, looping, ..
        } = &v.source
        {
            self.reader
                .as_mut()
                .unwrap()
                .tick(frames, *looping, index, step)
        } else if let Some(bank) = self.physical.as_mut() {
            bank.tick(step.min(0.45), index, self.trigger.span)
        } else {
            let step = step.min(0.45);
            let mut p = self.phase;
            self.phase = (p + step).fract();
            if v.fm != 0. || v.fm_curve.is_some() {
                let depth = v
                    .fm_curve
                    .as_ref()
                    .map_or(v.fm, |c| control(c, index, self.trigger.span));
                p = (p + depth * (TAU * self.mod_phase).sin() / TAU).rem_euclid(1.);
                self.mod_phase = (self.mod_phase + step * v.ratio).fract();
            }
            let sample = match &v.source {
                Source::Physical(_) | Source::Sample { .. } => unreachable!(),
                Source::Sine => (TAU * p).sin(),
                Source::Triangle => 1. - 4. * (p - 0.5).abs(),
                Source::Saw => 2. * p - 1. - blep(p, step),
                Source::Pulse => {
                    (if p < v.width { 1. } else { -1. }) + blep(p, step)
                        - blep((p + 1. - v.width).fract(), step)
                }
                Source::Noise => noise(&mut self.seed),
                Source::Pluck => self
                    .string
                    .as_mut()
                    .unwrap()
                    .tick(1. / step.max(MIN_STRING_HZ / SR), v.damping),
                Source::Tables { cycles, morph } => {
                    let position = morph.as_ref().map_or_else(
                        || (index as f32 / self.trigger.span as f32).min(1.),
                        |c| control(c, index, self.trigger.span),
                    );
                    let pos = position.clamp(0., 1.) * (cycles.len() - 1) as f32;
                    let j = pos as usize;
                    let a = wavetable(&cycles[j], p);
                    let b = wavetable(&cycles[(j + 1).min(cycles.len() - 1)], p);
                    a + (b - a) * pos.fract()
                }
                Source::Harmonics(h) => {
                    let phase = TAU * p;
                    let (mut curr, cos) = phase.sin_cos();
                    let (mut prev, mut out) = (0., 0.);
                    for (k, &amp) in h.iter().enumerate() {
                        if step * (k + 1) as f32 >= 0.5 {
                            break;
                        }
                        out += amp * curr;
                        (prev, curr) = (curr, 2. * cos * curr - prev);
                    }
                    out
                }
            };
            [sample; 2]
        };
        let stereo = matches!(v.source, Source::Sample { .. } | Source::Physical(_));
        for (c, x) in data.iter_mut().take(if stereo { 2 } else { 1 }).enumerate() {
            self.low[c] += self.filter * (*x - self.low[c]);
            self.dc[c] += 0.002 * (self.low[c] - self.dc[c]);
            *x = self.low[c] - self.dc[c];
            if v.drive > 0. {
                *x = (*x * (1. + v.drive)).tanh();
            }
        }
        if stereo { data } else { [data[0]; 2] }
    }

    fn process(&mut self, index: i64, release: f32) -> Stereo {
        let data = self.tick(index);
        let v = self.trigger.voice.as_ref();
        let env = self.envelope.level(index, v, self.trigger.span);
        if self.rack.is_empty() {
            return std::array::from_fn(|c| data[c] * (env * release) * (self.pan[c] * v.gain));
        }
        // Pan the exciter so cross-channel feedback can travel across the stereo field.
        let mut out = std::array::from_fn(|c| data[c] * env * self.pan[c]);
        for effect in &mut self.rack {
            out = effect.process(out, index, self.trigger.span, None);
        }
        out.map(|x| x * release * v.gain)
    }
    pub fn mix(&mut self, at: i64, dry: &mut Stereo, send: &mut Stereo) -> bool {
        let left = self.trigger.end - at;
        let release = self.envelope.release(left);
        let data = self.process(at - self.trigger.start, release);
        let v = self.trigger.voice.as_ref();
        for (c, x) in data.into_iter().enumerate() {
            dry[c] += x;
            send[c] += v.send * x;
        }
        left > 1
    }
}

// Orthogonal feedback matrix with different prime-length delays, damped returns.
pub(crate) struct Room {
    lines: [Vec<f32>; 4],
    low: [f32; 4],
    cursor: usize,
}
impl Default for Room {
    fn default() -> Self {
        Self {
            lines: [1429, 1789, 2131, 2591].map(|n| vec![0.; n]),
            low: [0.; 4],
            cursor: 0,
        }
    }
}
impl Room {
    pub fn mix(&mut self, dry: Stereo, send: Stereo, remaining: i64) -> Stereo {
        let mut sum = 0.;
        for (line, low) in self.lines.iter().zip(&mut self.low) {
            *low += 0.56 * (line[self.cursor % line.len()] - *low);
            sum += *low;
        }
        for (i, line) in self.lines.iter_mut().enumerate() {
            let j = self.cursor % line.len();
            line[j] = send[i % 2] + 0.66 * (self.low[i] - 0.5 * sum);
        }
        self.cursor += 1;
        let fade = end_fade(remaining);
        std::array::from_fn(|c| (dry[c] + 0.38 * (self.low[c] - self.low[c + 2])) * fade)
    }
}

const PHASE_SCALE: f32 = (1u64 << 32) as f32;
fn sample_step(step: f32) -> u64 {
    ((step * PHASE_SCALE) as u64).max(1)
}
fn pitch_ratio(semitones: f32) -> f32 {
    (semitones / 12.).exp2()
}
pub fn sample_duration(frames: usize, rate: u32, pitch: f32) -> Result<Fraction, String> {
    let original = Fraction::new(frames as u64, u64::from(rate));
    if pitch == 0. {
        return Ok(original);
    }
    // Use the same Q32.32 phase increment as playback. Keeping shifted lengths
    // on one output grid prevents denominator growth across differently tuned notes.
    let step = sample_step(rate as f32 / SR * pitch_ratio(pitch));
    let output = ((frames as u128) << 32).div_ceil(u128::from(step));
    let count = u64::try_from(output).map_err(|_| "shifted sample length overflow")?;
    Ok(Fraction::new(count, u64::from(RATE)))
}

pub struct Arrangement {
    pub order: Vec<(usize, Fraction)>,
    pub scale: Fraction,
}

/// Select the closest complete exit, then remap absolute boundaries only once.
/// The first and last entries are anchors. Every inner entry is a valid exit.
pub fn fit(lengths: &[Fraction], target: Fraction) -> Result<Arrangement, String> {
    if lengths.len() < 3 || target <= 0.into() {
        return Err("Arrange needs phrases and a positive duration".into());
    }
    let last = lengths.len() - 1;
    let mut order = vec![(0, 0.into())];
    let mut cursor = lengths[0];
    let mut total = arithmetic("+", cursor, lengths[last])?;
    if lengths[1..last].iter().any(|d| *d <= 0.into()) {
        return Err("phrase duration must be positive".into());
    }
    for i in (1..last).cycle() {
        if total >= target {
            break;
        }
        let next = arithmetic("+", total, lengths[i])?;
        if total > 0.into() && arithmetic("-", next, target)? > arithmetic("-", target, total)? {
            break;
        }
        if order.len() >= MAX_PLAN_NODES {
            return Err("too many phrase repeats".into());
        }
        order.push((i, cursor));
        cursor = arithmetic("+", cursor, lengths[i])?;
        total = next;
    }
    order.push((last, cursor));
    Ok(Arrangement {
        order,
        scale: arithmetic("/", target, total)?,
    })
}

impl Event {
    pub fn placed(
        &self,
        start: Fraction,
        offset: Fraction,
        scale: Fraction,
        clip: Option<(Fraction, Fraction)>,
        cycle: Option<super::cycle::Cycle>,
    ) -> Result<Self, String> {
        let place = |t| {
            arithmetic(
                "+",
                start,
                arithmetic("*", arithmetic("+", offset, t)?, scale)?,
            )
        };
        let outer_clip = clip;
        let clip = if let Some((a, b)) = self.clip {
            let (a, b) = (place(a)?, place(b)?);
            Some(clip.map_or((a, b), |(x, y)| (a.max(x), b.min(y))))
        } else {
            clip
        };
        let cycle = match (self.cycle, cycle) {
            (Some(_), Some(_)) => return Err("nested audio repeat clocks are unsupported".into()),
            (Some(c), None) => {
                let scaled = super::cycle::Cycle::new(place(c.start())?, place(c.end())?)?;
                let limit = place(c.until().ok_or("Arrange requires bounded phrase loops")?)?;
                Some(
                    scaled.limited(
                        outer_clip.map_or(limit, |(_, b)| limit.min(b).max(scaled.start())),
                    )?,
                )
            }
            (None, cycle) => cycle,
        };
        Ok(Self {
            voice: self.voice.clone(),
            start: place(self.start)?,
            duration: arithmetic("*", self.duration, scale)?,
            clip,
            cycle,
        })
    }
}

/// Soft knee only above -3 dB. Keep the normal range linear, including WAV playback.
pub(crate) fn limit(samples: &mut [f32]) {
    let (blocks, rest) = samples.as_chunks_mut::<8>();
    let run = |block: [f32; 8]| {
        let x = f32x8::from_array(block);
        let excess = (x.abs() - 0.7).max(f32x8::ZERO);
        (x.abs().min(f32x8::splat(0.7)) + excess / (1. + excess * (1. / 0.3)))
            .copysign(x)
            .to_array()
    };
    for block in blocks {
        *block = run(*block);
    }
    if !rest.is_empty() {
        let mut tmp = [0.; 8];
        tmp[..rest.len()].copy_from_slice(rest);
        rest.copy_from_slice(&run(tmp)[..rest.len()]);
    }
}

/// Split each quarter at the requested swing fraction, preserving both ends.
/// Integrate a piecewise-constant tempo map in exact beat time.
pub fn beat_time(
    beat: Fraction,
    swing: Fraction,
    map: &[(Fraction, Fraction)],
) -> Result<Fraction, String> {
    let zero = Fraction::from(0);
    let one = Fraction::from(1);
    if beat < zero || swing <= zero || swing >= one || map.first().is_none_or(|p| p.0 != zero) {
        return Err("use a nonnegative beat, 0 < swing < 1 and a tempo at beat zero".into());
    }
    let whole = beat.floor();
    let subdivision = arithmetic("*", arithmetic("-", beat, whole)?, 2.into())?;
    let fraction = if subdivision <= one {
        arithmetic("*", subdivision, swing)?
    } else {
        arithmetic(
            "+",
            swing,
            arithmetic(
                "*",
                arithmetic("-", subdivision, one)?,
                arithmetic("-", one, swing)?,
            )?,
        )?
    };
    let at = arithmetic("+", whole, fraction)?;
    let mut time = zero;
    for (i, &(start, bpm)) in map.iter().enumerate() {
        let end = map.get(i + 1).map_or(at, |p| p.0.min(at));
        if bpm < one || bpm > 1000.into() || i > 0 && start <= map[i - 1].0 {
            return Err("tempo beats must increase with BPM in 1..1000".into());
        }
        if at > start {
            let elapsed = arithmetic(
                "*",
                arithmetic("-", end, start)?,
                arithmetic("/", 60.into(), bpm)?,
            )?;
            time = arithmetic("+", time, elapsed)?;
        }
    }
    Ok(time)
}
