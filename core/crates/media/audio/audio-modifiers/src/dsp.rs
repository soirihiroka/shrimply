use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, FRAC_PI_4, PI, SQRT_2, TAU};

use panko_media::math::audio::{
    FilterResponse::{self, Bell, HighPass, HighShelf, LowPass, LowShelf},
    StateVariableFilter, StereoLimiter, decibels_to_amplitude,
};
use shrimply_property_model::{
    Time,
    timeline_value::{TimelineBase, TimelineValue},
};

use crate::{
    BitcrusherModifier, CacheModifier, ChorusModifier, CloseUpModifier, CompressorModifier,
    DenoiseModifier, DistortionModifier, EchoModifier, EqualizerModifier, FilterMode,
    FilterModifier, GainModifier, LimiterModifier, LoudnessNormalizeModifier, NoiseGateModifier,
    PanModifier, ParametricEqModifier, PitchModifier, ReverbMode, ReverbModifier,
    StereoWidthModifier, TremoloModifier, VoiceChangeModifier, VoiceColorModifier,
};

pub const CHANNELS: usize = 2;

const DELAY_SMOOTH_SECONDS: f32 = 0.01;
const REVERB_ROOM_SCALE_MIN: f32 = 0.7;
const REVERB_ROOM_SCALE_MAX: f32 = 1.5;
const REVERB_ALLPASS_FEEDBACK: f32 = 0.5;
const CHORUS_PHASE_OFFSETS: [[f32; 2]; CHANNELS] = [[0.0, PI], [FRAC_PI_2, PI * 1.5]];
const REVERB_COMB_DELAYS: [[f32; 4]; CHANNELS] = [
    [0.025_306, 0.026_939, 0.028_957, 0.030_748],
    [0.025_828, 0.027_460, 0.029_478, 0.031_270],
];
const REVERB_ALLPASS_DELAYS: [[f32; 2]; CHANNELS] = [[0.012_608, 0.01], [0.013_129, 0.010_522]];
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

pub(crate) trait AudioDsp {
    type State: Send;
    fn init_dsp(&self, sr: u32) -> Self::State;
    fn warmup_frames(_state: &Self::State, _sr: u32) -> usize {
        0
    }
    fn latency_frames(_state: &Self::State) -> usize {
        0
    }
    fn process_dsp(&self, state: &mut Self::State, samples: &mut [f32], start: Time, sr: u32);
}

impl<T: AudioDsp> AudioDsp for Box<T> {
    type State = T::State;
    fn init_dsp(&self, sr: u32) -> Self::State {
        (**self).init_dsp(sr)
    }
    fn warmup_frames(state: &Self::State, sr: u32) -> usize {
        T::warmup_frames(state, sr)
    }
    fn latency_frames(state: &Self::State) -> usize {
        T::latency_frames(state)
    }
    fn process_dsp(&self, state: &mut Self::State, samples: &mut [f32], start: Time, sr: u32) {
        (**self).process_dsp(state, samples, start, sr)
    }
}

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

pub(crate) struct FilterBank<const N: usize>([StateVariableFilter; N]);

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
    fn for_seconds(max_seconds: f32, sr: u32) -> Self {
        let frames = (max_seconds * sr as f32).ceil() as usize + 2;
        Self {
            samples: vec![0.0; frames.max(2)],
            write: 0,
            filtered: 0.0,
            delay: 0.0,
            feedback: 0.0,
        }
    }

    fn read(&self, delay_frames: f32) -> f32 {
        let mut pos = self.write as f32 - delay_frames;
        if pos < 0.0 {
            pos += self.samples.len() as f32;
        }
        debug_assert!(pos >= 0.0 && pos < self.samples.len() as f32);
        let before = pos as usize;
        let after = if before + 1 == self.samples.len() {
            0
        } else {
            before + 1
        };
        lerp(
            self.samples[before],
            self.samples[after],
            pos - before as f32,
        )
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

    fn push_read(&mut self, sample: f32, delay_frames: f32) -> f32 {
        self.write(sample);
        let out = self.read(delay_frames);
        self.advance();
        out
    }

    fn comb(&mut self, input: f32, damping: f32) -> f32 {
        let delayed = self.read(self.delay);
        smooth(&mut self.filtered, delayed, damping);
        self.write(input + self.filtered * self.feedback);
        self.advance();
        delayed
    }

    fn allpass(&mut self, input: f32, feedback: f32) -> f32 {
        let delayed = self.read(self.delay);
        self.write(input + delayed * feedback);
        self.advance();
        delayed - input
    }
}

fn stereo_delay(max_seconds: f32, sr: u32) -> [DelayLine; CHANNELS] {
    std::array::from_fn(|_| DelayLine::for_seconds(max_seconds, sr))
}

pub struct FrameClock {
    start: Time,
    sample_rate: u32,
    frame: usize,
    cached: Option<Time>,
}

impl FrameClock {
    pub fn time(&mut self) -> Time {
        *self.cached.get_or_insert_with(|| {
            self.start.saturating_add(Time::from_fraction(
                self.frame.min(i64::MAX as usize) as i64,
                i64::from(self.sample_rate.max(1)),
            ))
        })
    }

    pub fn eval(&mut self, value: &TimelineValue<f32>, min: f32, max: f32) -> f32 {
        match &value.base {
            TimelineBase::Const(v) => v.clamp(min, max),
            TimelineBase::Keyframes(_) => value.value_at(self.time()).clamp(min, max),
        }
    }
}

pub fn for_each_frame(
    samples: &mut [f32],
    start: Time,
    sample_rate: u32,
    mut f: impl FnMut(&mut FrameClock, &mut [f32; CHANNELS]),
) {
    for (frame, ch) in samples.as_chunks_mut::<CHANNELS>().0.iter_mut().enumerate() {
        let mut clock = FrameClock {
            start,
            sample_rate,
            frame,
            cached: None,
        };
        f(&mut clock, ch);
    }
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn smooth(state: &mut f32, target: f32, coeff: f32) {
    *state += coeff * (target - *state);
}

#[inline]
fn smooth_ar(state: &mut f32, target: f32, up: f32, down: f32) {
    smooth(state, target, if target > *state { up } else { down });
}

#[inline]
fn smooth_coeff(seconds: f32, sr: u32) -> f32 {
    panko_media::audio_smoothing_coefficient(seconds, sr)
}

#[inline]
fn smooth_ms(cache: &mut Cached<f32, f32>, ms: f32, sr: u32) -> f32 {
    cache.get(ms, |ms| smooth_coeff(ms / 1_000.0, sr))
}

#[inline]
fn ms_to_frames(ms: f32, sr: u32) -> f32 {
    ms * sr as f32 / 1_000.0
}

#[inline]
fn stereo_power(ch: [f32; CHANNELS]) -> f32 {
    (ch[0] * ch[0] + ch[1] * ch[1]) * 0.5
}

#[inline]
fn scale_stereo(ch: &mut [f32; CHANNELS], gain: f32) {
    ch[0] *= gain;
    ch[1] *= gain;
}

#[inline]
fn lowpass_coeff(a_hz: f32, b_hz: f32, amount: f32, sr: u32) -> f32 {
    let cutoff = panko_media::audio_geometric_lerp(a_hz, b_hz, amount).min(sr as f32 * 0.45);
    panko_media::audio_lowpass_coefficient(cutoff, sr)
}

pub fn db_gain(decibels: f32) -> f32 {
    if decibels <= -60.0 {
        0.0
    } else {
        10.0_f32.powf(decibels / 20.0)
    }
}

pub fn apply_stereo_gains(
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

macro_rules! stateless_dsp {
    ($($ty:ty),+ $(,)?) => {
        $(impl AudioDsp for $ty {
            type State = ();
            fn init_dsp(&self, _sr: u32) {}
            fn process_dsp(&self, (): &mut (), _samples: &mut [f32], _start: Time, _sr: u32) {}
        })+
    };
    ($ty:ty => |$this:ident, $samples:ident, $start:ident, $sr:ident| $body:expr) => {
        impl AudioDsp for $ty {
            type State = ();
            fn init_dsp(&self, _sr: u32) {}
            fn process_dsp(
                &$this,
                (): &mut (),
                $samples: &mut [f32],
                $start: Time,
                $sr: u32,
            ) {
                $body
            }
        }
    };
}

stateless_dsp!(
    CacheModifier,
    PitchModifier,
    DenoiseModifier,
    VoiceChangeModifier
);

stateless_dsp!(GainModifier => |self, samples, start, sr| {
    apply_stereo_gains(samples, &self.decibels, (-60.0, 36.0), start, sr, |db| {
        let g = db_gain(db);
        (g, g)
    });
});

stateless_dsp!(PanModifier => |self, samples, start, sr| {
    apply_stereo_gains(samples, &self.position, (-1.0, 1.0), start, sr, |pos| {
        let a = (pos + 1.0) * FRAC_PI_4;
        (a.cos() * SQRT_2, a.sin() * SQRT_2)
    });
});

stateless_dsp!(StereoWidthModifier => |self, samples, start, sr| {
    for_each_frame(samples, start, sr, |clock, ch| {
        let w = clock.eval(&self.width, 0.0, 2.0);
        (ch[0], ch[1]) = panko_media::audio_stereo_width(ch[0], ch[1], w);
    });
});

stateless_dsp!(TremoloModifier => |self, samples, start, sr| {
    for_each_frame(samples, start, sr, |clock, ch| {
        let t = clock.time();
        let g = panko_media::audio_tremolo_gain(
            t,
            clock.eval(&self.rate_hz, 0.1, 20.0),
            clock.eval(&self.depth, 0.0, 1.0),
        );
        scale_stereo(ch, g);
    });
});

impl AudioDsp for EqualizerModifier {
    type State = [FilterBank<3>; CHANNELS];
    fn init_dsp(&self, sr: u32) -> Self::State {
        let specs = [
            (LowShelf, 100.0, 1.0, self.low_db.fallback()),
            (Bell, 1_000.0, 1.0, self.mid_db.fallback()),
            (HighShelf, 10_000.0, 1.0, self.high_db.fallback()),
        ];
        std::array::from_fn(|_| FilterBank::from_scaled(sr, specs, 1.0))
    }
    fn process_dsp(&self, banks: &mut Self::State, samples: &mut [f32], _start: Time, _sr: u32) {
        for frame in samples.as_chunks_mut::<CHANNELS>().0 {
            for (s, b) in frame.iter_mut().zip(banks.iter_mut()) {
                *s = b.process(*s);
            }
        }
    }
}

impl AudioDsp for FilterModifier {
    type State = [StateVariableFilter; CHANNELS];
    fn init_dsp(&self, sr: u32) -> Self::State {
        let resp = match self.mode {
            FilterMode::LowPass => LowPass,
            FilterMode::HighPass => HighPass,
        };
        std::array::from_fn(|_| StateVariableFilter::new(resp, sr, 5_000.0, FRAC_1_SQRT_2, 1.0))
    }
    fn process_dsp(&self, filters: &mut Self::State, samples: &mut [f32], start: Time, sr: u32) {
        let max_cut = (sr as f32 * 0.45).clamp(20.0, 20_000.0);
        let mut last = (f32::NAN, f32::NAN);
        for_each_frame(samples, start, sr, |clock, ch| {
            let pair = (
                clock.eval(&self.cutoff_hz, 20.0, max_cut),
                clock.eval(&self.resonance, 0.5, 10.0),
            );
            if pair != last {
                filters
                    .iter_mut()
                    .for_each(|f| f.set_cutoff_q(pair.0, pair.1));
                last = pair;
            }
            for (s, f) in ch.iter_mut().zip(filters.iter_mut()) {
                *s = f.process(*s);
            }
        });
    }
}

#[derive(Default)]
pub(crate) struct NoiseGateState {
    env: f32,
    gain: f32,
    open: bool,
}

impl AudioDsp for NoiseGateModifier {
    type State = NoiseGateState;
    fn init_dsp(&self, _sr: u32) -> NoiseGateState {
        NoiseGateState::default()
    }
    fn process_dsp(&self, state: &mut NoiseGateState, samples: &mut [f32], start: Time, sr: u32) {
        let mut thresh = Cached(f32::NAN, (0.0, 0.0));
        let mut att = Cached(f32::NAN, 0.0);
        let mut rel = Cached(f32::NAN, 0.0);
        for_each_frame(samples, start, sr, |clock, ch| {
            let (open_th, close_th) = thresh
                .get(clock.eval(&self.threshold_db, -80.0, 0.0), |db| {
                    (decibels_to_amplitude(db), decibels_to_amplitude(db - 3.0))
                });
            let att_c = smooth_ms(&mut att, clock.eval(&self.attack_ms, 0.1, 500.0), sr);
            let rel_c = smooth_ms(&mut rel, clock.eval(&self.release_ms, 1.0, 2_000.0), sr);
            let level = ch[0].abs().max(ch[1].abs());
            smooth_ar(&mut state.env, level, 1.0, rel_c);
            state.open = state.env >= if state.open { close_th } else { open_th };
            smooth_ar(
                &mut state.gain,
                if state.open { 1.0 } else { 0.0 },
                att_c,
                rel_c,
            );
            scale_stereo(ch, state.gain);
        });
    }
}

pub(crate) struct BitcrusherState {
    held: [f32; CHANNELS],
    phase: f32,
}

impl AudioDsp for BitcrusherModifier {
    type State = BitcrusherState;
    fn init_dsp(&self, _sr: u32) -> BitcrusherState {
        BitcrusherState {
            held: [0.0; CHANNELS],
            phase: 1.0,
        }
    }
    fn process_dsp(&self, state: &mut BitcrusherState, samples: &mut [f32], start: Time, sr: u32) {
        let sr_f = sr.max(1) as f32;
        for_each_frame(samples, start, sr, |clock, ch| {
            let bits = clock.eval(&self.resolution_bits, 2.0, 24.0);
            let rate = clock.eval(&self.sample_rate_hz, 1_000.0, sr as f32);
            let mix = clock.eval(&self.mix, 0.0, 1.0);
            let dry = *ch;
            if state.phase >= 1.0 {
                state.phase -= state.phase.floor();
                for (h, d) in state.held.iter_mut().zip(dry) {
                    *h = panko_media::audio_quantize_sample(d, bits);
                }
            }
            state.phase += rate / sr_f;
            for ((s, d), h) in ch.iter_mut().zip(dry).zip(state.held) {
                *s = lerp(d, h, mix);
            }
        });
    }
}

pub(crate) struct ChorusState {
    delay: [DelayLine; CHANNELS],
    phase: f32,
}

impl AudioDsp for ChorusModifier {
    type State = ChorusState;
    fn init_dsp(&self, sr: u32) -> ChorusState {
        ChorusState {
            delay: stereo_delay(0.04, sr),
            phase: 0.0,
        }
    }
    fn warmup_frames(_state: &ChorusState, sr: u32) -> usize {
        (0.04 * sr as f32).ceil() as usize
    }
    fn process_dsp(&self, state: &mut ChorusState, samples: &mut [f32], start: Time, sr: u32) {
        let sr_f = sr.max(1) as f32;
        for_each_frame(samples, start, sr, |clock, ch| {
            let rate = clock.eval(&self.rate_hz, 0.05, 5.0);
            let depth = clock.eval(&self.depth_ms, 0.0, 10.0);
            let delay_ms = clock.eval(&self.delay_ms, 5.0, 30.0);
            let mix = clock.eval(&self.mix, 0.0, 1.0);
            let dry = *ch;
            for c in 0..CHANNELS {
                state.delay[c].write(dry[c]);
                let wet = CHORUS_PHASE_OFFSETS[c]
                    .iter()
                    .map(|&off| {
                        let ms =
                            panko_media::audio_chorus_delay_ms(delay_ms, depth, state.phase + off)
                                .clamp(1_000.0 / sr_f, 40.0);
                        state.delay[c].read(ms_to_frames(ms, sr))
                    })
                    .sum::<f32>()
                    / CHORUS_PHASE_OFFSETS[c].len() as f32;
                state.delay[c].advance();
                ch[c] = lerp(dry[c], wet, mix);
            }
            state.phase = (state.phase + TAU * rate / sr_f).rem_euclid(TAU);
        });
    }
}

impl AudioDsp for CompressorModifier {
    type State = f32;
    fn init_dsp(&self, _sr: u32) -> f32 {
        0.0
    }
    fn process_dsp(&self, env: &mut f32, samples: &mut [f32], start: Time, sr: u32) {
        let mut att = Cached(f32::NAN, 0.0);
        let mut rel = Cached(f32::NAN, 0.0);
        for_each_frame(samples, start, sr, |clock, ch| {
            let thresh = clock.eval(&self.threshold_db, -60.0, 0.0);
            let ratio = clock.eval(&self.ratio, 1.0, 20.0);
            let att_c = smooth_ms(&mut att, clock.eval(&self.attack_ms, 0.01, 2_000.0), sr);
            let rel_c = smooth_ms(&mut rel, clock.eval(&self.release_ms, 0.01, 9_000.0), sr);
            smooth_ar(env, ch[0].abs().max(ch[1].abs()), att_c, rel_c);
            let env_db = 20.0 * env.max(1.0e-9).log10();
            let red = if env_db > thresh {
                thresh + (env_db - thresh) / ratio - env_db
            } else {
                0.0
            };
            let gain = db_gain(red + clock.eval(&self.makeup_db, 0.0, 36.0));
            scale_stereo(ch, lerp(1.0, gain, clock.eval(&self.mix, 0.0, 1.0)));
        });
    }
}

impl AudioDsp for LimiterModifier {
    type State = (StereoLimiter, f32);
    fn init_dsp(&self, sr: u32) -> Self::State {
        let ms = self.release_ms.fallback().clamp(1.0, 8_000.0);
        (StereoLimiter::new(sr, 0.005, ms / 1_000.0), ms)
    }
    fn warmup_frames(_state: &Self::State, sr: u32) -> usize {
        sr as usize / 200
    }
    fn latency_frames((unit, _): &Self::State) -> usize {
        unit.latency_frames()
    }
    fn process_dsp(
        &self,
        (unit, release_ms): &mut Self::State,
        samples: &mut [f32],
        start: Time,
        sr: u32,
    ) {
        let next_ms = self.release_ms.value_at(start).clamp(1.0, 8_000.0);
        if (next_ms - *release_ms).abs() > f32::EPSILON {
            *unit = StereoLimiter::new(sr, 0.005, next_ms / 1_000.0);
            *release_ms = next_ms;
        }
        let mut ceil_cache = Cached(f32::NAN, 1.0);
        for_each_frame(samples, start, sr, |clock, ch| {
            let ceil = ceil_cache.get(clock.eval(&self.ceiling_db, -24.0, 0.0), |db| {
                db_gain(db).max(f32::EPSILON)
            });
            *ch = unit.process(ch.map(|s| s / ceil)).map(|s| s * ceil);
        });
    }
}

pub(crate) struct CloseUpState {
    channels: [FilterBank<3>; CHANNELS],
    makeup: Cached<f32, f32>,
}

impl AudioDsp for CloseUpModifier {
    type State = CloseUpState;
    fn init_dsp(&self, sr: u32) -> CloseUpState {
        let d = self.distance_cm.fallback().clamp(3.0, 100.0);
        let amount = panko_media::audio_proximity_amount(d);
        CloseUpState {
            channels: std::array::from_fn(|_| FilterBank::from_scaled(sr, CLOSE_UP_BANDS, amount)),
            makeup: Cached(d, db_gain(4.0 * amount)),
        }
    }
    fn process_dsp(&self, state: &mut CloseUpState, samples: &mut [f32], start: Time, sr: u32) {
        let ceiling = db_gain(-1.0);
        for_each_frame(samples, start, sr, |clock, ch| {
            let g = state
                .makeup
                .get(clock.eval(&self.distance_cm, 3.0, 100.0), |d| {
                    db_gain(4.0 * panko_media::audio_proximity_amount(d))
                });
            for (s, bank) in ch.iter_mut().zip(state.channels.iter_mut()) {
                let colored = bank.process(*s) * g;
                *s = if g > 1.0 {
                    panko_media::audio_soft_ceiling(colored, ceiling)
                } else {
                    colored
                };
            }
        });
    }
}

pub(crate) struct VoiceColorState {
    channels: [FilterBank<4>; CHANNELS],
    amount: f32,
    env_sq: f32,
    gain: f32,
    warmup: usize,
}

impl AudioDsp for VoiceColorModifier {
    type State = VoiceColorState;
    fn init_dsp(&self, sr: u32) -> VoiceColorState {
        let amount = self.amount.fallback().clamp(0.0, 1.0);
        let cutoff = panko_media::audio_geometric_lerp(20.0, 60.0, amount);
        VoiceColorState {
            channels: std::array::from_fn(|_| {
                let [body, pres, encl] = FilterBank::from_scaled(sr, VOICE_COLOR_BANDS, amount).0;
                let rumble = StateVariableFilter::new(HighPass, sr, cutoff, FRAC_1_SQRT_2, 1.0);
                FilterBank([rumble, body, pres, encl])
            }),
            amount,
            env_sq: 0.0,
            gain: 1.0,
            warmup: if self.auto_level {
                (1.5 * sr as f32) as usize
            } else {
                0
            },
        }
    }
    fn warmup_frames(state: &VoiceColorState, _sr: u32) -> usize {
        state.warmup
    }
    fn process_dsp(&self, state: &mut VoiceColorState, samples: &mut [f32], start: Time, sr: u32) {
        let (lvl_att, lvl_rel) = (smooth_coeff(0.02, sr), smooth_coeff(0.3, sr));
        let (g_red, g_rec) = (smooth_coeff(0.05, sr), smooth_coeff(1.5, sr));
        let (target_lvl, g_min, g_max, ceil) =
            (db_gain(-18.0), db_gain(-6.0), db_gain(6.0), db_gain(-1.0));
        for_each_frame(samples, start, sr, |clock, ch| {
            let a = clock.eval(&self.amount, 0.0, 1.0);
            if a != state.amount {
                let cut = panko_media::audio_geometric_lerp(20.0, 60.0, a);
                state
                    .channels
                    .iter_mut()
                    .for_each(|b| b.0[0].set_cutoff_q(cut, FRAC_1_SQRT_2));
                state.amount = a;
            }
            for (s, bank) in ch.iter_mut().zip(state.channels.iter_mut()) {
                *s = panko_media::audio_soft_clip(bank.process(*s), a);
            }
            if self.auto_level {
                smooth_ar(&mut state.env_sq, stereo_power(*ch), lvl_att, lvl_rel);
                let target = (target_lvl / state.env_sq.max(1.0e-9).sqrt()).clamp(g_min, g_max);
                smooth_ar(&mut state.gain, target, g_rec, g_red);
                for s in ch.iter_mut() {
                    *s = panko_media::audio_soft_ceiling(*s * state.gain, ceil);
                }
            }
        });
    }
}

pub(crate) struct EchoState {
    delay: [DelayLine; CHANNELS],
    delay_frames: f32,
    warmup: usize,
}

impl AudioDsp for EchoModifier {
    type State = EchoState;
    fn init_dsp(&self, sr: u32) -> EchoState {
        let ms = self.delay_ms.fallback().clamp(1.0, 2_000.0);
        let frames = ms_to_frames(ms, sr);
        EchoState {
            delay: stereo_delay(2.0, sr),
            delay_frames: frames,
            warmup: frames as usize,
        }
    }
    fn warmup_frames(state: &EchoState, _sr: u32) -> usize {
        state.warmup
    }
    fn process_dsp(&self, state: &mut EchoState, samples: &mut [f32], start: Time, sr: u32) {
        let smoothing = smooth_coeff(DELAY_SMOOTH_SECONDS, sr);
        for_each_frame(samples, start, sr, |clock, ch| {
            let ms = clock.eval(&self.delay_ms, 1.0, 2_000.0);
            let fb = clock.eval(&self.feedback, 0.0, 0.95);
            let mix = clock.eval(&self.mix, 0.0, 1.0);
            smooth(&mut state.delay_frames, ms_to_frames(ms, sr), smoothing);
            let dry = *ch;
            let wet: [f32; CHANNELS] =
                std::array::from_fn(|c| state.delay[c].read(state.delay_frames));
            if self.ping_pong {
                state.delay[0].write((dry[0] + dry[1]) * 0.5 + wet[1] * fb);
                state.delay[1].write(wet[0] * fb);
            } else {
                for c in 0..CHANNELS {
                    state.delay[c].write(dry[c] + wet[c] * fb);
                }
            }
            for c in 0..CHANNELS {
                state.delay[c].advance();
                ch[c] = dry[c] + wet[c] * mix;
            }
        });
    }
}

pub(crate) struct DistortionState {
    tone: [f32; CHANNELS],
    dry_pow: f32,
    wet_pow: f32,
    comp: f32,
    drive: Cached<f32, f32>,
    tone_coeff: Cached<f32, f32>,
}

impl AudioDsp for DistortionModifier {
    type State = DistortionState;
    fn init_dsp(&self, _sr: u32) -> DistortionState {
        let db = self.drive_db.fallback().clamp(0.0, 48.0);
        DistortionState {
            tone: [0.0; CHANNELS],
            dry_pow: 0.0,
            wet_pow: 0.0,
            comp: db_gain(-db),
            drive: Cached(db, db_gain(db)),
            tone_coeff: Cached(f32::NAN, 0.0),
        }
    }
    fn process_dsp(&self, state: &mut DistortionState, samples: &mut [f32], start: Time, sr: u32) {
        let (lvl_c, comp_c) = (smooth_coeff(0.05, sr), smooth_coeff(0.1, sr));
        for_each_frame(samples, start, sr, |clock, ch| {
            let drv = state
                .drive
                .get(clock.eval(&self.drive_db, 0.0, 48.0), db_gain);
            let tc = state.tone_coeff.get(clock.eval(&self.tone, 0.0, 1.0), |t| {
                lowpass_coeff(800.0, 20_000.0, t, sr)
            });
            let dry = *ch;
            for (t, d) in state.tone.iter_mut().zip(dry) {
                smooth(t, (d * drv).clamp(-1.0, 1.0), tc);
            }
            let wet = state.tone;
            smooth(&mut state.dry_pow, stereo_power(dry), lvl_c);
            smooth(&mut state.wet_pow, stereo_power(wet), lvl_c);
            if state.dry_pow > f32::EPSILON && state.wet_pow > f32::EPSILON {
                let target = (state.dry_pow / state.wet_pow)
                    .sqrt()
                    .clamp(0.003_981_071_7, 4.0);
                smooth(&mut state.comp, target, comp_c);
            }
            let mix = clock.eval(&self.mix, 0.0, 1.0);
            for c in 0..CHANNELS {
                ch[c] = lerp(dry[c], wet[c] * state.comp, mix).clamp(-1.0, 1.0);
            }
        });
    }
}

pub(crate) struct ReverbState {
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

impl AudioDsp for ReverbModifier {
    type State = Box<ReverbState>;
    fn init_dsp(&self, sr: u32) -> Self::State {
        let room_size = self.room_size.fallback();
        let pre_delay_ms = self.pre_delay_ms.fallback().clamp(0.0, 500.0);
        let line = |base: f32| DelayLine::for_seconds(base * REVERB_ROOM_SCALE_MAX, sr);
        let room_scale = lerp(
            REVERB_ROOM_SCALE_MIN,
            REVERB_ROOM_SCALE_MAX,
            room_size.clamp(0.0, 1.0),
        );
        let refl_s = REVERB_COMB_DELAYS
            .iter()
            .flatten()
            .copied()
            .fold(0.0_f32, f32::max)
            + REVERB_ALLPASS_DELAYS[0].iter().sum::<f32>();
        let warmup_s = match self.mode {
            ReverbMode::Classic => pre_delay_ms / 1_000.0 + refl_s * room_scale,
            ReverbMode::RoomCapture => 0.1,
        };
        Box::new(ReverbState {
            pre_delay: stereo_delay(0.5, sr),
            combs: REVERB_COMB_DELAYS.map(|ch| ch.map(line)),
            allpasses: REVERB_ALLPASS_DELAYS.map(|ch| ch.map(line)),
            pre_delay_frames: ms_to_frames(pre_delay_ms, sr),
            classic_key: (f32::NAN, f32::NAN),
            damping: Cached(f32::NAN, 0.0),
            capture_input: stereo_delay(0.1, sr),
            capture_filtered: [[0.0; panko_media::AUDIO_ROOM_REFLECTIONS]; CHANNELS],
            capture_delay_frames: [0.0; panko_media::AUDIO_ROOM_REFLECTIONS],
            capture_gains: [0.0; panko_media::AUDIO_ROOM_REFLECTIONS],
            capture_filter_coeff: 0.0,
            capture_late_gain: 0.0,
            capture_norm: 1.0,
            capture_key: (f32::NAN, f32::NAN, f32::NAN),
            warmup_frames: (warmup_s * sr as f32) as usize,
        })
    }
    fn warmup_frames(state: &Self::State, _sr: u32) -> usize {
        state.warmup_frames
    }
    fn process_dsp(&self, state: &mut Self::State, samples: &mut [f32], start: Time, sr: u32) {
        state.process(samples, self, start, sr);
    }
}

impl ReverbState {
    fn update_network(&mut self, sr: u32, room_size: f32, decay_s: f32, damping: f32) {
        if (room_size, decay_s) != self.classic_key {
            let scale = lerp(REVERB_ROOM_SCALE_MIN, REVERB_ROOM_SCALE_MAX, room_size);
            let sr_f = sr as f32;
            for c in 0..CHANNELS {
                for (line, &base) in self.combs[c].iter_mut().zip(&REVERB_COMB_DELAYS[c]) {
                    line.delay = base * scale * sr_f;
                    line.feedback = panko_media::audio_decay_feedback(line.delay / sr_f, decay_s);
                }
                for (line, &base) in self.allpasses[c].iter_mut().zip(&REVERB_ALLPASS_DELAYS[c]) {
                    line.delay = base * scale * sr_f;
                }
            }
            self.classic_key = (room_size, decay_s);
        }
        self.damping
            .get(damping, |d| lowpass_coeff(20_000.0, 800.0, d, sr));
    }

    fn process_late(&mut self, c: usize, input: f32) -> f32 {
        let damp = self.damping.1;
        let mut wet = self.combs[c]
            .iter_mut()
            .map(|l| l.comb(input, damp))
            .sum::<f32>()
            / self.combs[c].len() as f32;
        for line in &mut self.allpasses[c] {
            wet = line.allpass(wet, REVERB_ALLPASS_FEEDBACK);
        }
        wet
    }

    fn process(&mut self, samples: &mut [f32], v: &ReverbModifier, start: Time, sr: u32) {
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
                    smooth(
                        &mut self.pre_delay_frames,
                        ms_to_frames(pre_ms, sr),
                        delay_smooth,
                    );
                    let dry = *ch;
                    for c in 0..CHANNELS {
                        let delayed = self.pre_delay[c].push_read(dry[c], self.pre_delay_frames);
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
                            smooth(
                                &mut self.capture_filtered[c][r],
                                delayed,
                                self.capture_filter_coeff,
                            );
                            early += self.capture_filtered[c][r] * self.capture_gains[r];
                        }
                        self.capture_input[c].advance();
                        let late = self.process_late(c, dry[c] + early * 0.5);
                        ch[c] =
                            (dry[c] + early + late * self.capture_late_gain) * self.capture_norm;
                    }
                });
            }
        }
    }

    fn update_capture_network(
        &mut self,
        sr: u32,
        room_size: f32,
        distance_m: f32,
        absorption: f32,
    ) {
        if (room_size, distance_m, absorption) == self.capture_key {
            return;
        }
        let refl_coeff = (1.0 - absorption).sqrt();
        for (i, r) in panko_media::audio_room_reflections(distance_m, room_size)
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
        self.update_network(
            sr,
            room_size,
            panko_media::audio_room_decay_seconds(room_size, absorption),
            absorption,
        );
        self.capture_key = (room_size, distance_m, absorption);
    }
}

impl AudioDsp for ParametricEqModifier {
    type State = [[StateVariableFilter; 5]; CHANNELS];
    fn init_dsp(&self, sr: u32) -> Self::State {
        std::array::from_fn(|_| {
            [
                StateVariableFilter::new(HighPass, sr, 20.0, 0.707, 1.0),
                StateVariableFilter::new(LowShelf, sr, 100.0, 0.707, 1.0),
                StateVariableFilter::new(Bell, sr, 500.0, 1.0, 1.0),
                StateVariableFilter::new(Bell, sr, 2_500.0, 1.0, 1.0),
                StateVariableFilter::new(HighShelf, sr, 10_000.0, 0.707, 1.0),
            ]
        })
    }
    fn process_dsp(&self, banks: &mut Self::State, samples: &mut [f32], start: Time, sr: u32) {
        let max_cut = (sr as f32 * 0.45).clamp(20.0, 20_000.0);
        for_each_frame(samples, start, sr, |clock, frame| {
            let hp_f = clock.eval(&self.hp_freq_hz, 20.0, max_cut.min(2_000.0));
            let hp_q = clock.eval(&self.hp_q, 0.5, 4.0);
            let lo_f = clock.eval(&self.low_freq_hz, 30.0, max_cut.min(500.0));
            let lo_g = db_gain(clock.eval(&self.low_gain_db, -24.0, 24.0));
            let lo_q = clock.eval(&self.low_q, 0.3, 4.0);
            let lm_f = clock.eval(&self.low_mid_freq_hz, 100.0, max_cut.min(3_000.0));
            let lm_g = db_gain(clock.eval(&self.low_mid_gain_db, -24.0, 24.0));
            let lm_q = clock.eval(&self.low_mid_q, 0.3, 10.0);
            let hm_f = clock.eval(&self.high_mid_freq_hz, 500.0, max_cut.min(10_000.0));
            let hm_g = db_gain(clock.eval(&self.high_mid_gain_db, -24.0, 24.0));
            let hm_q = clock.eval(&self.high_mid_q, 0.3, 10.0);
            let hi_f = clock.eval(&self.high_freq_hz, 2_000.0, max_cut);
            let hi_g = db_gain(clock.eval(&self.high_gain_db, -24.0, 24.0));
            let hi_q = clock.eval(&self.high_q, 0.3, 4.0);
            let hp_active = hp_f > 20.5;
            for (s, bank) in frame.iter_mut().zip(banks.iter_mut()) {
                let mut v = *s;
                if hp_active {
                    bank[0].set_params(hp_f, hp_q, 1.0);
                    v = bank[0].process(v);
                } else {
                    bank[0].reset();
                }
                bank[1].set_params(lo_f, lo_q, lo_g);
                v = bank[1].process(v);
                bank[2].set_params(lm_f, lm_q, lm_g);
                v = bank[2].process(v);
                bank[3].set_params(hm_f, hm_q, hm_g);
                v = bank[3].process(v);
                bank[4].set_params(hi_f, hi_q, hi_g);
                *s = bank[4].process(v);
            }
        });
    }
}

impl AudioDsp for LoudnessNormalizeModifier {
    type State = StereoLimiter;
    fn init_dsp(&self, sr: u32) -> Self::State {
        StereoLimiter::new(sr, 0.005, 0.05)
    }
    fn warmup_frames(_state: &Self::State, sr: u32) -> usize {
        sr as usize / 200
    }
    fn latency_frames(state: &Self::State) -> usize {
        state.latency_frames()
    }
    fn process_dsp(&self, limiter: &mut Self::State, samples: &mut [f32], start: Time, sr: u32) {
        for_each_frame(samples, start, sr, |clock, frame| {
            let target = clock.eval(&self.target_lufs, -36.0, 0.0);
            let measured = clock.eval(&self.measured_lufs, -70.0, 0.0);
            let ceiling = db_gain(clock.eval(&self.ceiling_db, -12.0, 0.0));
            let makeup = db_gain((target - measured).clamp(-48.0, 48.0));
            let scaled = [frame[0] * makeup, frame[1] * makeup];
            let limited = limiter.process([scaled[0] / ceiling, scaled[1] / ceiling]);
            frame[0] = limited[0] * ceiling;
            frame[1] = limited[1] * ceiling;
        });
    }
}
