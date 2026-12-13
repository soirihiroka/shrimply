use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_4, TAU};

use panko_media::math::audio::{
    FilterResponse::{self, Bell, HighPass, HighShelf, LowPass, LowShelf},
    StateVariableFilter, StereoLimiter, decibels_to_amplitude,
};
use shrimply_audio_modifiers::{
    AudioModifierEffect as Eff, DenoiseEngine, FilterMode, PitchQuality, ReverbMode,
};
use shrimply_project_document::project::{AudioItem, Time};
use shrimply_property_model::timeline_value::{TimelineBase, TimelineValue};
use shrimply_rubberband::{BLOCK_SIZE as PITCH_BLOCK_SIZE, LiveShifter, Shift, Window};

use super::CHANNELS;

mod denoise;
use denoise::{DeepFilterNetState, RnnoiseState};

const DELAY_SMOOTH_SECONDS: f32 = 0.01;
const REVERB_ROOM_SCALE_MIN: f32 = 0.7;
const REVERB_ROOM_SCALE_MAX: f32 = 1.5;
const REVERB_ALLPASS_FEEDBACK: f32 = 0.5;
const CHORUS_PHASE_OFFSETS: [[f32; 2]; CHANNELS] = [
    [0.0, std::f32::consts::PI],
    [std::f32::consts::FRAC_PI_2, std::f32::consts::PI * 1.5],
];
const REVERB_COMB_DELAYS: [[f32; 4]; CHANNELS] = [
    [0.025_306, 0.026_939, 0.028_957, 0.030_748],
    [0.025_828, 0.027_460, 0.029_478, 0.031_270],
];
const REVERB_ALLPASS_DELAYS: [[f32; 2]; CHANNELS] = [[0.012_608, 0.01], [0.013_129, 0.010_522]];
const EQ_BANDS: [(FilterResponse, f32, f32); 3] =
    [(LowShelf, 100.0, 1.0), (Bell, 1_000.0, 1.0), (HighShelf, 10_000.0, 1.0)];
const CLOSE_UP_BANDS: [(FilterResponse, f32, f32, f32); 3] = [
    (LowShelf, 120.0, 1.0, 8.0),
    (Bell, 4_000.0, FRAC_1_SQRT_2, 3.0),
    (HighShelf, 9_000.0, FRAC_1_SQRT_2, 2.0),
];
const VOICE_COLOR_BANDS: [(FilterResponse, f32, f32, f32); 3] = [
    (LowShelf, 180.0, 1.0, -1.5),
    (Bell, 3_200.0, FRAC_1_SQRT_2, 1.8),
    (Bell, 7_500.0, 1.2, -1.2),
];

struct Cached<K: PartialEq + Copy, V: Copy>(K, V);

impl<K: PartialEq + Copy, V: Copy> Cached<K, V> {
    fn get(&mut self, key: K, compute: impl FnOnce(K) -> V) -> V {
        if key != self.0 {
            self.0 = key;
            self.1 = compute(key);
        }
        self.1
    }
}

struct FilterBank<const N: usize>([StateVariableFilter; N]);

impl<const N: usize> FilterBank<N> {
    fn from_scaled(sr: u32, specs: [(FilterResponse, f32, f32, f32); N], amount: f32) -> Self {
        Self(specs.map(|(resp, freq, q, gain_db)| {
            StateVariableFilter::new(resp, sr, freq, q, decibels_to_amplitude(gain_db * amount))
        }))
    }

    fn process(&mut self, mut sample: f32) -> f32 {
        for filter in &mut self.0 {
            sample = filter.process(sample);
        }
        sample
    }
}

struct DelayLine {
    samples: Vec<f32>,
    write: usize,
    filtered: f32,
    delay: f32,
    feedback: f32,
}

impl DelayLine {
    fn new(frames: usize) -> Self {
        Self {
            samples: vec![0.0; frames.max(2)],
            write: 0,
            filtered: 0.0,
            delay: 0.0,
            feedback: 0.0,
        }
    }

    fn for_seconds(max_seconds: f32, sr: u32) -> Self {
        Self::new((max_seconds * sr as f32).ceil() as usize + 2)
    }

    fn read(&self, delay_frames: f32) -> f32 {
        let mut pos = self.write as f32 - delay_frames;
        if pos < 0.0 {
            pos += self.samples.len() as f32;
        }
        debug_assert!(pos >= 0.0 && pos < self.samples.len() as f32);
        let before = pos as usize;
        let after = if before + 1 == self.samples.len() { 0 } else { before + 1 };
        lerp(self.samples[before], self.samples[after], pos - before as f32)
    }

    fn write(&mut self, sample: f32) {
        self.samples[self.write] = sample;
    }

    fn advance(&mut self) {
        self.write += 1;
        if self.write == self.samples.len() {
            self.write = 0;
        }
    }

    fn comb(&mut self, input: f32, damping: f32) -> f32 {
        let delayed = self.read(self.delay);
        smooth(&mut self.filtered, delayed, damping);
        self.write(input + self.filtered * self.feedback);
        self.advance();
        delayed
    }

    fn allpass(&mut self, input: f32) -> f32 {
        let delayed = self.read(self.delay);
        self.write(input + delayed * REVERB_ALLPASS_FEEDBACK);
        self.advance();
        delayed - input
    }
}

pub(super) struct FrameClock {
    start: Time,
    sample_rate: u32,
    frame: usize,
    cached: Option<Time>,
}

impl FrameClock {
    pub(super) fn time(&mut self) -> Time {
        *self.cached.get_or_insert_with(|| {
            self.start.saturating_add(Time::from_fraction(
                self.frame.min(i64::MAX as usize) as i64,
                i64::from(self.sample_rate.max(1)),
            ))
        })
    }

    pub(super) fn eval(&mut self, value: &TimelineValue<f32>, min: f32, max: f32) -> f32 {
        match &value.base {
            TimelineBase::Const(v) => v.clamp(min, max),
            TimelineBase::Keyframes(_) => value.value_at(self.time()).clamp(min, max),
        }
    }
}

pub(super) fn for_each_frame(
    samples: &mut [f32],
    start: Time,
    sample_rate: u32,
    mut f: impl FnMut(&mut FrameClock, &mut [f32; CHANNELS]),
) {
    for (frame, ch) in samples.as_chunks_mut::<CHANNELS>().0.iter_mut().enumerate() {
        let mut clock = FrameClock { start, sample_rate, frame, cached: None };
        f(&mut clock, ch);
    }
}

#[inline]
pub(super) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn smooth(state: &mut f32, target: f32, coeff: f32) {
    *state += coeff * (target - *state);
}

#[inline]
fn smooth_coeff(seconds: f32, sr: u32) -> f32 {
    crate::math::audio_smoothing_coefficient(seconds, sr)
}

#[inline]
fn lowpass_coeff(a_hz: f32, b_hz: f32, amount: f32, sr: u32) -> f32 {
    let cutoff = crate::math::audio_geometric_lerp(a_hz, b_hz, amount).min(sr as f32 * 0.45);
    crate::math::audio_lowpass_coefficient(cutoff, sr)
}

fn apply_stereo_gains(
    samples: &mut [f32],
    param: &TimelineValue<f32>,
    (min, max): (f32, f32),
    start: Time,
    sr: u32,
    gains: impl Fn(f32) -> (f32, f32),
) {
    let mut cache = Cached(f32::NAN, (1.0, 1.0));
    for_each_frame(samples, start, sr, |clock, ch| {
        let (l, r) = cache.get(clock.eval(param, min, max), &gains);
        ch[0] *= l;
        ch[1] *= r;
    });
}

pub(super) struct Processor {
    states: Vec<EffectState>,
    sample_rate: u32,
}

enum EffectState {
    Stateless,
    Equalizer([FilterBank<3>; CHANNELS]),
    Filter([StateVariableFilter; CHANNELS]),
    NoiseGate { env: f32, gain: f32, open: bool },
    Bitcrusher { held: [f32; CHANNELS], phase: f32 },
    Chorus { delay: [DelayLine; CHANNELS], phase: f32 },
    Compressor(f32),
    Limiter(StereoLimiter, f32),
    Reverb(Box<ReverbState>),
    CloseUp { channels: [FilterBank<3>; CHANNELS], makeup: Cached<f32, f32> },
    VoiceColor { channels: [FilterBank<4>; CHANNELS], amount: f32, env_sq: f32, gain: f32, warmup: usize },
    Echo { delay: [DelayLine; CHANNELS], delay_frames: f32, warmup: usize },
    Distortion {
        tone: [f32; CHANNELS],
        dry_pow: f32,
        wet_pow: f32,
        comp: f32,
        drive: Cached<f32, f32>,
        tone_coeff: Cached<f32, f32>,
    },
    Rnnoise(Box<RnnoiseState>),
    DeepFilterNet(Box<DeepFilterNetState>),
    Pitch(Box<PitchState>),
}

struct ReverbState {
    pre_delay: [DelayLine; CHANNELS],
    combs: [[DelayLine; 4]; CHANNELS],
    allpasses: [[DelayLine; 2]; CHANNELS],
    pre_delay_frames: f32,
    classic_key: (f32, f32),
    damping: Cached<f32, f32>,
    capture_input: [DelayLine; CHANNELS],
    capture_filtered: [[f32; panko_media::AUDIO_ROOM_REFLECTIONS]; CHANNELS],
    capture_delay_frames: [f32; panko_media::AUDIO_ROOM_REFLECTIONS],
    capture_gains: [f32; panko_media::AUDIO_ROOM_REFLECTIONS],
    capture_filter_coeff: f32,
    capture_late_gain: f32,
    capture_norm: f32,
    capture_key: (f32, f32, f32),
    warmup_frames: usize,
}

struct PitchState {
    shifter: LiveShifter<CHANNELS>,
    input: [[f32; CHANNELS]; PITCH_BLOCK_SIZE],
    output: [[f32; CHANNELS]; PITCH_BLOCK_SIZE],
    input_len: usize,
    pending: Shift,
}

impl Processor {
    pub(super) fn new(item: &AudioItem, sr: u32) -> Result<Self, String> {
        let mut states = Vec::with_capacity(item.modifiers.len());
        for modifier in &item.modifiers {
            if !modifier.enabled {
                states.push(EffectState::Stateless);
                continue;
            }
            states.push(match &modifier.effect {
                Eff::Equalizer(v) => {
                    let gains = [v.low_db.fallback(), v.mid_db.fallback(), v.high_db.fallback()]
                        .map(decibels_to_amplitude);
                    EffectState::Equalizer(std::array::from_fn(|_| {
                        FilterBank(std::array::from_fn(|i| {
                            let (r, f, q) = EQ_BANDS[i];
                            StateVariableFilter::new(r, sr, f, q, gains[i])
                        }))
                    }))
                }
                Eff::Filter(v) => {
                    let resp = match v.mode {
                        FilterMode::LowPass => LowPass,
                        FilterMode::HighPass => HighPass,
                    };
                    EffectState::Filter(std::array::from_fn(|_| {
                        StateVariableFilter::new(resp, sr, 5_000.0, FRAC_1_SQRT_2, 1.0)
                    }))
                }
                Eff::NoiseGate(_) => EffectState::NoiseGate { env: 0.0, gain: 0.0, open: false },
                Eff::Bitcrusher(_) => EffectState::Bitcrusher { held: [0.0; CHANNELS], phase: 1.0 },
                Eff::Chorus(_) => EffectState::Chorus {
                    delay: std::array::from_fn(|_| DelayLine::for_seconds(0.04, sr)),
                    phase: 0.0,
                },
                Eff::Compressor(_) => EffectState::Compressor(0.0),
                Eff::Limiter(v) => {
                    let ms = v.release_ms.fallback().clamp(1.0, 8_000.0);
                    EffectState::Limiter(StereoLimiter::new(sr, 0.005, ms / 1_000.0), ms)
                }
                Eff::Reverb(v) => EffectState::Reverb(Box::new(ReverbState::new(
                    sr,
                    v.room_size.fallback(),
                    v.pre_delay_ms.fallback(),
                    v.mode,
                ))),
                Eff::CloseUp(v) => {
                    let d = v.distance_cm.fallback().clamp(3.0, 100.0);
                    let amount = crate::math::audio_proximity_amount(d);
                    EffectState::CloseUp {
                        channels: std::array::from_fn(|_| FilterBank::from_scaled(sr, CLOSE_UP_BANDS, amount)),
                        makeup: Cached(d, db_gain(4.0 * amount)),
                    }
                }
                Eff::VoiceColor(v) => {
                    let amount = v.amount.fallback().clamp(0.0, 1.0);
                    let cutoff = crate::math::audio_geometric_lerp(20.0, 60.0, amount);
                    EffectState::VoiceColor {
                        channels: std::array::from_fn(|_| {
                            let [body, pres, encl] = FilterBank::from_scaled(sr, VOICE_COLOR_BANDS, amount).0;
                            let rumble = StateVariableFilter::new(HighPass, sr, cutoff, FRAC_1_SQRT_2, 1.0);
                            FilterBank([rumble, body, pres, encl])
                        }),
                        amount,
                        env_sq: 0.0,
                        gain: 1.0,
                        warmup: if v.auto_level { (1.5 * sr as f32) as usize } else { 0 },
                    }
                }
                Eff::Echo(v) => {
                    let ms = v.delay_ms.fallback().clamp(1.0, 2_000.0);
                    EffectState::Echo {
                        delay: std::array::from_fn(|_| DelayLine::for_seconds(2.0, sr)),
                        delay_frames: ms * sr as f32 / 1_000.0,
                        warmup: (ms / 1_000.0 * sr as f32) as usize,
                    }
                }
                Eff::Distortion(v) => {
                    let db = v.drive_db.fallback().clamp(0.0, 48.0);
                    EffectState::Distortion {
                        tone: [0.0; CHANNELS],
                        dry_pow: 0.0,
                        wet_pow: 0.0,
                        comp: db_gain(-db),
                        drive: Cached(db, db_gain(db)),
                        tone_coeff: Cached(f32::NAN, 0.0),
                    }
                }
                Eff::Denoise(v) => match v.engine {
                    DenoiseEngine::Rnnoise => {
                        if sr != 48_000 {
                            return Err(format!("RNNoise requires 48000 Hz audio, got {sr} Hz"));
                        }
                        EffectState::Rnnoise(Box::new(RnnoiseState::new()))
                    }
                    DenoiseEngine::DeepFilterNet => EffectState::DeepFilterNet(Box::new(
                        DeepFilterNetState::new(sr)
                            .map_err(|e| format!("could not initialize DeepFilterNet: {e}"))?,
                    )),
                },
                Eff::Pitch(v) => EffectState::Pitch(Box::new(PitchState::new(sr, v))),
                Eff::Cache(_) | Eff::Gain(_) | Eff::Pan(_) | Eff::StereoWidth(_) | Eff::Tremolo(_) | Eff::VoiceChange(_) => {
                    EffectState::Stateless
                }
            });
        }
        Ok(Self { states, sample_rate: sr })
    }

    pub(super) fn warmup_frames(&self) -> usize {
        self.states
            .iter()
            .map(|state| match state {
                EffectState::Limiter(..) => self.sample_rate as usize / 200,
                EffectState::Rnnoise(_) => nnnoiseless::DenoiseState::FRAME_SIZE,
                EffectState::DeepFilterNet(s) => s.warmup_frames(),
                EffectState::Pitch(_) => latency_frames(state),
                EffectState::Reverb(s) => s.warmup_frames,
                EffectState::VoiceColor { warmup, .. } | EffectState::Echo { warmup, .. } => *warmup,
                EffectState::Chorus { .. } => (0.04 * self.sample_rate as f32).ceil() as usize,
                _ => 0,
            })
            .max()
            .unwrap_or(0)
    }

    pub(super) fn latency_frames(&self) -> usize {
        self.states.iter().map(latency_frames).sum()
    }

    pub(super) fn process(
        &mut self,
        samples: &mut [f32],
        item: &AudioItem,
        local_start: Time,
    ) -> Result<(), String> {
        if self.states.len() != item.modifiers.len() {
            return Err("audio modifier processor does not match the item chain".to_string());
        }
        let sr = self.sample_rate;
        let sr_f = sr.max(1) as f32;
        let mut upstream_latency: usize = 0;
        for (modifier, state) in item.modifiers.iter().zip(&mut self.states) {
            if !modifier.enabled {
                continue;
            }
            let state_latency = latency_frames(state);
            let start = local_start.saturating_sub(Time::from_fraction(
                upstream_latency.min(i64::MAX as usize) as i64,
                i64::from(sr),
            ));
            let _measurement = shrimply_profiling::measure(effect_label(&modifier.effect));
            match (&modifier.effect, state) {
                (Eff::Cache(_) | Eff::VoiceChange(_), EffectState::Stateless) => {}
                (Eff::Gain(v), _) => apply_stereo_gains(samples, &v.decibels, (-60.0, 36.0), start, sr, |db| {
                    let g = db_gain(db);
                    (g, g)
                }),
                (Eff::Pan(v), _) => apply_stereo_gains(samples, &v.position, (-1.0, 1.0), start, sr, |pos| {
                    let a = (pos + 1.0) * FRAC_PI_4;
                    (a.cos() * 2.0_f32.sqrt(), a.sin() * 2.0_f32.sqrt())
                }),
                (Eff::StereoWidth(v), _) => for_each_frame(samples, start, sr, |clock, ch| {
                    let w = clock.eval(&v.width, 0.0, 2.0);
                    (ch[0], ch[1]) = crate::math::audio_stereo_width(ch[0], ch[1], w);
                }),
                (Eff::Tremolo(v), _) => for_each_frame(samples, start, sr, |clock, ch| {
                    let t = clock.time();
                    let g = crate::math::audio_tremolo_gain(
                        t,
                        clock.eval(&v.rate_hz, 0.1, 20.0),
                        clock.eval(&v.depth, 0.0, 1.0),
                    );
                    ch[0] *= g;
                    ch[1] *= g;
                }),
                (Eff::Equalizer(_), EffectState::Equalizer(banks)) => {
                    for frame in samples.as_chunks_mut::<CHANNELS>().0 {
                        for (s, b) in frame.iter_mut().zip(banks.iter_mut()) {
                            *s = b.process(*s);
                        }
                    }
                }
                (Eff::Filter(v), EffectState::Filter(filters)) => {
                    let max_cut = (sr as f32 * 0.45).clamp(20.0, 20_000.0);
                    let mut last = (f32::NAN, f32::NAN);
                    for_each_frame(samples, start, sr, |clock, ch| {
                        let pair = (clock.eval(&v.cutoff_hz, 20.0, max_cut), clock.eval(&v.resonance, 0.5, 10.0));
                        if pair != last {
                            filters.iter_mut().for_each(|f| f.set_cutoff_q(pair.0, pair.1));
                            last = pair;
                        }
                        for (s, f) in ch.iter_mut().zip(filters.iter_mut()) {
                            *s = f.process(*s);
                        }
                    });
                }
                (Eff::NoiseGate(v), EffectState::NoiseGate { env, gain, open }) => {
                    let mut thresh = Cached(f32::NAN, (0.0, 0.0));
                    let mut att = Cached(f32::NAN, 0.0);
                    let mut rel = Cached(f32::NAN, 0.0);
                    for_each_frame(samples, start, sr, |clock, ch| {
                        let (open_th, close_th) = thresh.get(clock.eval(&v.threshold_db, -80.0, 0.0), |db| {
                            (decibels_to_amplitude(db), decibels_to_amplitude(db - 3.0))
                        });
                        let att_c = att.get(clock.eval(&v.attack_ms, 0.1, 500.0), |ms| smooth_coeff(ms / 1_000.0, sr));
                        let rel_c = rel.get(clock.eval(&v.release_ms, 1.0, 2_000.0), |ms| smooth_coeff(ms / 1_000.0, sr));
                        let level = ch[0].abs().max(ch[1].abs());
                        if level >= *env { *env = level; } else { smooth(env, level, rel_c); }
                        *open = *env >= if *open { close_th } else { open_th };
                        smooth(gain, if *open { 1.0 } else { 0.0 }, if *open { att_c } else { rel_c });
                        ch[0] *= *gain;
                        ch[1] *= *gain;
                    });
                }
                (Eff::Bitcrusher(v), EffectState::Bitcrusher { held, phase }) => {
                    for_each_frame(samples, start, sr, |clock, ch| {
                        let bits = clock.eval(&v.resolution_bits, 2.0, 24.0);
                        let rate = clock.eval(&v.sample_rate_hz, 1_000.0, sr as f32);
                        let mix = clock.eval(&v.mix, 0.0, 1.0);
                        let dry = *ch;
                        if *phase >= 1.0 {
                            *phase -= phase.floor();
                            for (h, d) in held.iter_mut().zip(dry) {
                                *h = crate::math::audio_quantize_sample(d, bits);
                            }
                        }
                        *phase += rate / sr_f;
                        for ((s, d), h) in ch.iter_mut().zip(dry).zip(*held) {
                            *s = lerp(d, h, mix);
                        }
                    });
                }
                (Eff::Chorus(v), EffectState::Chorus { delay, phase }) => {
                    for_each_frame(samples, start, sr, |clock, ch| {
                        let rate = clock.eval(&v.rate_hz, 0.05, 5.0);
                        let depth = clock.eval(&v.depth_ms, 0.0, 10.0);
                        let delay_ms = clock.eval(&v.delay_ms, 5.0, 30.0);
                        let mix = clock.eval(&v.mix, 0.0, 1.0);
                        let dry = *ch;
                        for c in 0..CHANNELS {
                            delay[c].write(dry[c]);
                            let wet = CHORUS_PHASE_OFFSETS[c]
                                .iter()
                                .map(|&off| {
                                    let ms = crate::math::audio_chorus_delay_ms(delay_ms, depth, *phase + off)
                                        .clamp(1_000.0 / sr_f, 40.0);
                                    delay[c].read(ms * sr as f32 / 1_000.0)
                                })
                                .sum::<f32>()
                                / CHORUS_PHASE_OFFSETS[c].len() as f32;
                            delay[c].advance();
                            ch[c] = lerp(dry[c], wet, mix);
                        }
                        *phase = (*phase + TAU * rate / sr_f).rem_euclid(TAU);
                    });
                }
                (Eff::Compressor(v), EffectState::Compressor(env)) => {
                    let mut att = Cached(f32::NAN, 0.0);
                    let mut rel = Cached(f32::NAN, 0.0);
                    for_each_frame(samples, start, sr, |clock, ch| {
                        let thresh = clock.eval(&v.threshold_db, -60.0, 0.0);
                        let ratio = clock.eval(&v.ratio, 1.0, 20.0);
                        let att_c = att.get(clock.eval(&v.attack_ms, 0.01, 2_000.0), |ms| (-1.0 / (ms / 1_000.0 * sr as f32)).exp());
                        let rel_c = rel.get(clock.eval(&v.release_ms, 0.01, 9_000.0), |ms| (-1.0 / (ms / 1_000.0 * sr as f32)).exp());
                        let level = ch[0].abs().max(ch[1].abs());
                        let coeff = if level > *env { att_c } else { rel_c };
                        *env = level + coeff * (*env - level);
                        let env_db = 20.0 * env.max(1.0e-9).log10();
                        let red = if env_db > thresh { thresh + (env_db - thresh) / ratio - env_db } else { 0.0 };
                        let gain = db_gain(red + clock.eval(&v.makeup_db, 0.0, 36.0));
                        let scaled = lerp(1.0, gain, clock.eval(&v.mix, 0.0, 1.0));
                        ch[0] *= scaled;
                        ch[1] *= scaled;
                    });
                }
                (Eff::Limiter(v), EffectState::Limiter(unit, release_ms)) => {
                    let next_ms = v.release_ms.value_at(start).clamp(1.0, 8_000.0);
                    if (next_ms - *release_ms).abs() > f32::EPSILON {
                        *unit = StereoLimiter::new(sr, 0.005, next_ms / 1_000.0);
                        *release_ms = next_ms;
                    }
                    let mut ceil_cache = Cached(f32::NAN, 1.0);
                    for_each_frame(samples, start, sr, |clock, ch| {
                        let ceil = ceil_cache.get(clock.eval(&v.ceiling_db, -24.0, 0.0), |db| db_gain(db).max(f32::EPSILON));
                        *ch = unit.process(ch.map(|s| s / ceil)).map(|s| s * ceil);
                    });
                }
                (Eff::CloseUp(v), EffectState::CloseUp { channels, makeup }) => {
                    let ceiling = db_gain(-1.0);
                    for_each_frame(samples, start, sr, |clock, ch| {
                        let g = makeup.get(clock.eval(&v.distance_cm, 3.0, 100.0), |d| {
                            db_gain(4.0 * crate::math::audio_proximity_amount(d))
                        });
                        for (s, bank) in ch.iter_mut().zip(channels.iter_mut()) {
                            let colored = bank.process(*s) * g;
                            *s = if g > 1.0 { crate::math::audio_soft_ceiling(colored, ceiling) } else { colored };
                        }
                    });
                }
                (Eff::VoiceColor(v), EffectState::VoiceColor { channels, amount, env_sq, gain, .. }) => {
                    let (lvl_att, lvl_rel) = (smooth_coeff(0.02, sr), smooth_coeff(0.3, sr));
                    let (g_red, g_rec) = (smooth_coeff(0.05, sr), smooth_coeff(1.5, sr));
                    let (target_lvl, g_min, g_max, ceil) =
                        (db_gain(-18.0), db_gain(-6.0), db_gain(6.0), db_gain(-1.0));
                    for_each_frame(samples, start, sr, |clock, ch| {
                        let a = clock.eval(&v.amount, 0.0, 1.0);
                        if a != *amount {
                            let cut = crate::math::audio_geometric_lerp(20.0, 60.0, a);
                            channels.iter_mut().for_each(|b| b.0[0].set_cutoff_q(cut, FRAC_1_SQRT_2));
                            *amount = a;
                        }
                        for (s, bank) in ch.iter_mut().zip(channels.iter_mut()) {
                            *s = crate::math::audio_soft_clip(bank.process(*s), a);
                        }
                        if v.auto_level {
                            let lvl_sq = (ch[0] * ch[0] + ch[1] * ch[1]) * 0.5;
                            smooth(env_sq, lvl_sq, if lvl_sq > *env_sq { lvl_att } else { lvl_rel });
                            let target = (target_lvl / env_sq.max(1.0e-9).sqrt()).clamp(g_min, g_max);
                            smooth(gain, target, if target < *gain { g_red } else { g_rec });
                            for s in ch.iter_mut() {
                                *s = crate::math::audio_soft_ceiling(*s * *gain, ceil);
                            }
                        }
                    });
                }
                (Eff::Echo(v), EffectState::Echo { delay, delay_frames, .. }) => {
                    let smoothing = smooth_coeff(DELAY_SMOOTH_SECONDS, sr);
                    for_each_frame(samples, start, sr, |clock, ch| {
                        let ms = clock.eval(&v.delay_ms, 1.0, 2_000.0);
                        let fb = clock.eval(&v.feedback, 0.0, 0.95);
                        let mix = clock.eval(&v.mix, 0.0, 1.0);
                        smooth(delay_frames, ms * sr as f32 / 1_000.0, smoothing);
                        let dry = *ch;
                        let wet: [f32; CHANNELS] = std::array::from_fn(|c| delay[c].read(*delay_frames));
                        if v.ping_pong {
                            delay[0].write((dry[0] + dry[1]) * 0.5 + wet[1] * fb);
                            delay[1].write(wet[0] * fb);
                        } else {
                            for c in 0..CHANNELS {
                                delay[c].write(dry[c] + wet[c] * fb);
                            }
                        }
                        for c in 0..CHANNELS {
                            delay[c].advance();
                            ch[c] = dry[c] + wet[c] * mix;
                        }
                    });
                }
                (Eff::Distortion(v), EffectState::Distortion { tone, dry_pow, wet_pow, comp, drive, tone_coeff }) => {
                    let (lvl_c, comp_c) = (smooth_coeff(0.05, sr), smooth_coeff(0.1, sr));
                    for_each_frame(samples, start, sr, |clock, ch| {
                        let drv = drive.get(clock.eval(&v.drive_db, 0.0, 48.0), db_gain);
                        let tc = tone_coeff.get(clock.eval(&v.tone, 0.0, 1.0), |t| lowpass_coeff(800.0, 20_000.0, t, sr));
                        let dry = *ch;
                        for (t, d) in tone.iter_mut().zip(dry) {
                            smooth(t, (d * drv).clamp(-1.0, 1.0), tc);
                        }
                        let wet = *tone;
                        smooth(dry_pow, (dry[0] * dry[0] + dry[1] * dry[1]) * 0.5, lvl_c);
                        smooth(wet_pow, (wet[0] * wet[0] + wet[1] * wet[1]) * 0.5, lvl_c);
                        if *dry_pow > f32::EPSILON && *wet_pow > f32::EPSILON {
                            let target = (*dry_pow / *wet_pow).sqrt().clamp(0.003_981_071_7, 4.0);
                            smooth(comp, target, comp_c);
                        }
                        let mix = clock.eval(&v.mix, 0.0, 1.0);
                        for c in 0..CHANNELS {
                            ch[c] = lerp(dry[c], wet[c] * *comp, mix).clamp(-1.0, 1.0);
                        }
                    });
                }
                (Eff::Reverb(v), EffectState::Reverb(s)) => s.process(samples, v, start, sr),
                (Eff::Pitch(v), EffectState::Pitch(s)) => s.process(samples, v, start, sr),
                (Eff::Denoise(v), EffectState::Rnnoise(s)) => s.process(samples, v, start, sr),
                (Eff::Denoise(v), EffectState::DeepFilterNet(s)) => s.process(samples, v, start, sr)?,
                _ => return Err("audio modifier processor state mismatch".to_string()),
            }
            upstream_latency = upstream_latency.saturating_add(state_latency);
        }
        apply_stereo_gains(samples, &item.gain.decibels, (-60.0, 36.0), local_start, sr, |db| {
            let g = db_gain(db);
            (g, g)
        });
        Ok(())
    }
}

fn effect_label(effect: &Eff) -> &'static str {
    match effect {
        Eff::Cache(_) => "Audio effect / Cache",
        Eff::Gain(_) => "Audio effect / Gain",
        Eff::Pan(_) => "Audio effect / Pan",
        Eff::Pitch(_) => "Audio effect / Pitch",
        Eff::Denoise(v) => match v.engine {
            DenoiseEngine::Rnnoise => "Audio effect / RNNoise",
            DenoiseEngine::DeepFilterNet => "Audio effect / DeepFilterNet",
        },
        Eff::Equalizer(_) => "Audio effect / Equalizer",
        Eff::Filter(_) => "Audio effect / Filter",
        Eff::NoiseGate(_) => "Audio effect / Noise gate",
        Eff::StereoWidth(_) => "Audio effect / Stereo width",
        Eff::Tremolo(_) => "Audio effect / Tremolo",
        Eff::Bitcrusher(_) => "Audio effect / Bitcrusher",
        Eff::Chorus(_) => "Audio effect / Chorus",
        Eff::Compressor(_) => "Audio effect / Compressor",
        Eff::Limiter(_) => "Audio effect / Limiter",
        Eff::Reverb(_) => "Audio effect / Reverb",
        Eff::CloseUp(_) => "Audio effect / Close up",
        Eff::VoiceColor(_) => "Audio effect / Phone mic",
        Eff::Echo(_) => "Audio effect / Echo",
        Eff::Distortion(_) => "Audio effect / Distortion",
        Eff::VoiceChange(_) => "Audio effect / Pneuma voice change",
    }
}

fn latency_frames(state: &EffectState) -> usize {
    match state {
        EffectState::Limiter(u, _) => u.latency_frames(),
        EffectState::Rnnoise(_) => nnnoiseless::DenoiseState::FRAME_SIZE - 1,
        EffectState::DeepFilterNet(s) => s.latency_frames(),
        EffectState::Pitch(s) => s.shifter.start_delay() + PITCH_BLOCK_SIZE - 1,
        _ => 0,
    }
}

impl ReverbState {
    fn new(sr: u32, room_size: f32, pre_delay_ms: f32, mode: ReverbMode) -> Self {
        let line = |base: f32| DelayLine::for_seconds(base * REVERB_ROOM_SCALE_MAX, sr);
        let room_scale = lerp(REVERB_ROOM_SCALE_MIN, REVERB_ROOM_SCALE_MAX, room_size.clamp(0.0, 1.0));
        let refl_s = REVERB_COMB_DELAYS.iter().flatten().copied().fold(0.0_f32, f32::max)
            + REVERB_ALLPASS_DELAYS[0].iter().sum::<f32>();
        let warmup_s = match mode {
            ReverbMode::Classic => pre_delay_ms.clamp(0.0, 500.0) / 1_000.0 + refl_s * room_scale,
            ReverbMode::RoomCapture => 0.1,
        };
        Self {
            pre_delay: std::array::from_fn(|_| DelayLine::for_seconds(0.5, sr)),
            combs: REVERB_COMB_DELAYS.map(|ch| ch.map(line)),
            allpasses: REVERB_ALLPASS_DELAYS.map(|ch| ch.map(line)),
            pre_delay_frames: pre_delay_ms.clamp(0.0, 500.0) * sr as f32 / 1_000.0,
            classic_key: (f32::NAN, f32::NAN),
            damping: Cached(f32::NAN, 0.0),
            capture_input: std::array::from_fn(|_| DelayLine::for_seconds(0.1, sr)),
            capture_filtered: [[0.0; panko_media::AUDIO_ROOM_REFLECTIONS]; CHANNELS],
            capture_delay_frames: [0.0; panko_media::AUDIO_ROOM_REFLECTIONS],
            capture_gains: [0.0; panko_media::AUDIO_ROOM_REFLECTIONS],
            capture_filter_coeff: 0.0,
            capture_late_gain: 0.0,
            capture_norm: 1.0,
            capture_key: (f32::NAN, f32::NAN, f32::NAN),
            warmup_frames: (warmup_s * sr as f32) as usize,
        }
    }

    fn update_network(&mut self, sr: u32, room_size: f32, decay_s: f32, damping: f32) {
        if (room_size, decay_s) != self.classic_key {
            let scale = lerp(REVERB_ROOM_SCALE_MIN, REVERB_ROOM_SCALE_MAX, room_size);
            let sr_f = sr as f32;
            for c in 0..CHANNELS {
                for (line, &base) in self.combs[c].iter_mut().zip(&REVERB_COMB_DELAYS[c]) {
                    line.delay = base * scale * sr_f;
                    line.feedback = crate::math::audio_decay_feedback(line.delay / sr_f, decay_s);
                }
                for (line, &base) in self.allpasses[c].iter_mut().zip(&REVERB_ALLPASS_DELAYS[c]) {
                    line.delay = base * scale * sr_f;
                }
            }
            self.classic_key = (room_size, decay_s);
        }
        self.damping.get(damping, |d| lowpass_coeff(20_000.0, 800.0, d, sr));
    }

    fn process_late(&mut self, c: usize, input: f32) -> f32 {
        let damp = self.damping.1;
        let mut wet = self.combs[c].iter_mut().map(|l| l.comb(input, damp)).sum::<f32>()
            / self.combs[c].len() as f32;
        for line in &mut self.allpasses[c] {
            wet = line.allpass(wet);
        }
        wet
    }

    fn process(
        &mut self,
        samples: &mut [f32],
        v: &shrimply_audio_modifiers::ReverbModifier,
        start: Time,
        sr: u32,
    ) {
        match v.mode {
            ReverbMode::Classic => {
                let delay_smooth = smooth_coeff(DELAY_SMOOTH_SECONDS, sr);
                for_each_frame(samples, start, sr, |clock, ch| {
                    self.update_network(
                        sr,
                        clock.eval(&v.room_size, 0.0, 1.0),
                        clock.eval(&v.decay_seconds, 0.1, 20.0),
                        clock.eval(&v.damping, 0.0, 1.0),
                    );
                    let pre_ms = clock.eval(&v.pre_delay_ms, 0.0, 500.0);
                    let mix = clock.eval(&v.mix, 0.0, 1.0);
                    smooth(&mut self.pre_delay_frames, pre_ms * sr as f32 / 1_000.0, delay_smooth);
                    let dry = *ch;
                    for c in 0..CHANNELS {
                        self.pre_delay[c].write(dry[c]);
                        let delayed = self.pre_delay[c].read(self.pre_delay_frames);
                        self.pre_delay[c].advance();
                        let wet = self.process_late(c, delayed);
                        ch[c] = lerp(dry[c], wet, mix);
                    }
                });
            }
            ReverbMode::RoomCapture => {
                for_each_frame(samples, start, sr, |clock, ch| {
                    self.update_capture_network(
                        sr,
                        clock.eval(&v.room_size, 0.0, 1.0),
                        clock.eval(&v.distance_m, 0.2, 5.0),
                        clock.eval(&v.damping, 0.0, 1.0),
                    );
                    let dry = *ch;
                    for c in 0..CHANNELS {
                        self.capture_input[c].write(dry[c]);
                        let mut early = 0.0;
                        for r in 0..panko_media::AUDIO_ROOM_REFLECTIONS {
                            let delayed = self.capture_input[c].read(self.capture_delay_frames[r]);
                            smooth(&mut self.capture_filtered[c][r], delayed, self.capture_filter_coeff);
                            early += self.capture_filtered[c][r] * self.capture_gains[r];
                        }
                        self.capture_input[c].advance();
                        let late = self.process_late(c, dry[c] + early * 0.5);
                        ch[c] = (dry[c] + early + late * self.capture_late_gain) * self.capture_norm;
                    }
                });
            }
        }
    }

    fn update_capture_network(&mut self, sr: u32, room_size: f32, distance_m: f32, absorption: f32) {
        if (room_size, distance_m, absorption) == self.capture_key {
            return;
        }
        let refl_coeff = (1.0 - absorption).sqrt();
        for (i, r) in crate::math::audio_room_reflections(distance_m, room_size)
            .into_iter()
            .enumerate()
        {
            self.capture_delay_frames[i] = r.delay_seconds * sr as f32;
            self.capture_gains[i] = r.relative_gain * refl_coeff * 0.45;
        }
        self.capture_filter_coeff = lowpass_coeff(18_000.0, 4_000.0, absorption, sr);
        self.capture_late_gain = lerp(0.08, 0.32, (distance_m - 0.2) / 4.8) * refl_coeff;
        let energy = self.capture_gains.iter().map(|g| g * g).sum::<f32>()
            + self.capture_late_gain * self.capture_late_gain;
        self.capture_norm = (1.0 + energy).sqrt().recip();
        self.update_network(sr, room_size, crate::math::audio_room_decay_seconds(room_size, absorption), absorption);
        self.capture_key = (room_size, distance_m, absorption);
    }
}

impl PitchState {
    fn new(sr: u32, v: &shrimply_audio_modifiers::PitchModifier) -> Self {
        let window = match v.quality {
            PitchQuality::LowLatency => Window::Short,
            PitchQuality::Balanced => Window::Medium,
        };
        Self {
            shifter: LiveShifter::new(sr, window, v.link_channels),
            input: [[0.0; CHANNELS]; PITCH_BLOCK_SIZE],
            output: [[0.0; CHANNELS]; PITCH_BLOCK_SIZE],
            input_len: 0,
            pending: Shift { pitch_scale: 1.0, formant_scale: 0.0, preserve_formants: v.preserve_formants },
        }
    }

    fn process(&mut self, samples: &mut [f32], v: &shrimply_audio_modifiers::PitchModifier, start: Time, sr: u32) {
        self.pending.preserve_formants = v.preserve_formants;
        for_each_frame(samples, start, sr, |clock, ch| {
            if self.input_len == 0 {
                let semi = clock.eval(&v.semitones, -24.0, 24.0);
                self.pending.pitch_scale = f64::from(2.0_f32.powf(semi / 12.0));
                self.pending.formant_scale = if v.preserve_formants {
                    0.0
                } else {
                    f64::from(2.0_f32.powf(clock.eval(&v.formant_semitones, -12.0, 12.0) / 12.0))
                };
            }
            self.input[self.input_len] = *ch;
            self.input_len += 1;
            if self.input_len == PITCH_BLOCK_SIZE {
                self.shifter.shift(&self.input, &mut self.output, self.pending);
                self.input_len = 0;
            }
            *ch = self.output[self.input_len];
        });
    }
}

pub(crate) fn db_gain(decibels: f32) -> f32 {
    if decibels <= -60.0 { 0.0 } else { 10.0_f32.powf(decibels / 20.0) }
}
