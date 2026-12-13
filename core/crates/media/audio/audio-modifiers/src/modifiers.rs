use serde::{Deserialize, Serialize};
use shrimply_property_model::{NumberRange, Param, define_modifier, timeline_value::TimelineValue};

#[cfg(feature = "dsp")]
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_4, TAU};
#[cfg(feature = "dsp")]
use panko_media::math::audio::{
    FilterResponse::{self, Bell, HighPass, HighShelf, LowPass, LowShelf},
    StateVariableFilter, StereoLimiter, decibels_to_amplitude,
};
#[cfg(feature = "dsp")]
use shrimply_property_model::Time;

#[cfg(feature = "dsp")]
use crate::dsp::{
    CHANNELS, Cached, DelayLine, FilterBank, apply_stereo_gains, db_gain, for_each_frame, lerp,
    lowpass_coeff, smooth, smooth_coeff,
};
use crate::default_true;

const fn sp<'a>(
    field: &'static str,
    label: &'static str,
    value: &'a TimelineValue<f32>,
    min: f64,
    max: f64,
    unit: &'static str,
) -> Param<'a> {
    Param::scalar(field, label, value, NumberRange::range(min, max, unit))
}

#[cfg(feature = "dsp")]
const DELAY_SMOOTH_SECONDS: f32 = 0.01;
#[cfg(feature = "dsp")]
const REVERB_ROOM_SCALE_MIN: f32 = 0.7;
#[cfg(feature = "dsp")]
const REVERB_ROOM_SCALE_MAX: f32 = 1.5;
#[cfg(feature = "dsp")]
const REVERB_ALLPASS_FEEDBACK: f32 = 0.5;
#[cfg(feature = "dsp")]
const CHORUS_PHASE_OFFSETS: [[f32; 2]; CHANNELS] = [
    [0.0, std::f32::consts::PI],
    [std::f32::consts::FRAC_PI_2, std::f32::consts::PI * 1.5],
];
#[cfg(feature = "dsp")]
const REVERB_COMB_DELAYS: [[f32; 4]; CHANNELS] = [
    [0.025_306, 0.026_939, 0.028_957, 0.030_748],
    [0.025_828, 0.027_460, 0.029_478, 0.031_270],
];
#[cfg(feature = "dsp")]
const REVERB_ALLPASS_DELAYS: [[f32; 2]; CHANNELS] = [[0.012_608, 0.01], [0.013_129, 0.010_522]];
#[cfg(feature = "dsp")]
const EQ_BANDS: [(FilterResponse, f32, f32); 3] =
    [(LowShelf, 100.0, 1.0), (Bell, 1_000.0, 1.0), (HighShelf, 10_000.0, 1.0)];
#[cfg(feature = "dsp")]
const CLOSE_UP_BANDS: [(FilterResponse, f32, f32, f32); 3] = [
    (LowShelf, 120.0, 1.0, 8.0),
    (Bell, 4_000.0, FRAC_1_SQRT_2, 3.0),
    (HighShelf, 9_000.0, FRAC_1_SQRT_2, 2.0),
];
#[cfg(feature = "dsp")]
const VOICE_COLOR_BANDS: [(FilterResponse, f32, f32, f32); 3] = [
    (LowShelf, 180.0, 1.0, -1.5),
    (Bell, 3_200.0, FRAC_1_SQRT_2, 1.8),
    (Bell, 7_500.0, 1.2, -1.2),
];

fn default_formant_semitones() -> TimelineValue<f32> { TimelineValue::new_const(0.0) }
fn classic_mode() -> ReverbMode { ReverbMode::Classic }
fn default_distance() -> TimelineValue<f32> { TimelineValue::new_const(1.5) }

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DenoiseEngine { #[default] Rnnoise, DeepFilterNet }

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterMode { #[default] LowPass, HighPass }

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PitchQuality { LowLatency, #[default] Balanced }

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReverbMode { #[default] Classic, RoomCapture }

// ============================================================================
// Gain
// ============================================================================
define_modifier! {
    pub struct GainModifier("Gain", ["volume", "level", "amplify"]) {
        number decibels = 0.0,
    }
    params(self) => vec![sp("decibels", "Level", &self.decibels, -60.0, 36.0, "dB")];
}
#[cfg(feature = "dsp")]
impl GainModifier {
    pub(crate) fn process(&self, samples: &mut [f32], start: Time, sr: u32) {
        apply_stereo_gains(samples, &self.decibels, (-60.0, 36.0), start, sr, |db| {
            let g = db_gain(db);
            (g, g)
        });
    }
}

// ============================================================================
// Pan
// ============================================================================
define_modifier! {
    pub struct PanModifier("Pan", ["balance", "left right", "stereo position"]) {
        number position = 0.0,
    }
    params(self) => vec![sp("position", "Position", &self.position, -1.0, 1.0, "")];
}
#[cfg(feature = "dsp")]
impl PanModifier {
    pub(crate) fn process(&self, samples: &mut [f32], start: Time, sr: u32) {
        apply_stereo_gains(samples, &self.position, (-1.0, 1.0), start, sr, |pos| {
            let a = (pos + 1.0) * FRAC_PI_4;
            (a.cos() * 2.0_f32.sqrt(), a.sin() * 2.0_f32.sqrt())
        });
    }
}

// ============================================================================
// StereoWidth
// ============================================================================
define_modifier! {
    pub struct StereoWidthModifier("Stereo width", ["stereo imaging", "widen", "mono"]) {
        number width = 1.0,
    }
    params(self) => vec![sp("width", "Width", &self.width, 0.0, 2.0, "%")];
}
#[cfg(feature = "dsp")]
impl StereoWidthModifier {
    pub(crate) fn process(&self, samples: &mut [f32], start: Time, sr: u32) {
        for_each_frame(samples, start, sr, |clock, ch| {
            let w = clock.eval(&self.width, 0.0, 2.0);
            (ch[0], ch[1]) = panko_media::audio_stereo_width(ch[0], ch[1], w);
        });
    }
}

// ============================================================================
// Tremolo
// ============================================================================
define_modifier! {
    pub struct TremoloModifier("Tremolo", ["amplitude modulation", "pulse"]) {
        number rate_hz = 5.0,
        number depth = 0.5,
    }
    params(self) => vec![
        sp("rate_hz", "Rate", &self.rate_hz, 0.1, 20.0, "Hz"),
        sp("depth", "Depth", &self.depth, 0.0, 1.0, "%"),
    ];
}
#[cfg(feature = "dsp")]
impl TremoloModifier {
    pub(crate) fn process(&self, samples: &mut [f32], start: Time, sr: u32) {
        for_each_frame(samples, start, sr, |clock, ch| {
            let t = clock.time();
            let g = panko_media::audio_tremolo_gain(
                t,
                clock.eval(&self.rate_hz, 0.1, 20.0),
                clock.eval(&self.depth, 0.0, 1.0),
            );
            ch[0] *= g;
            ch[1] *= g;
        });
    }
}

// ============================================================================
// Equalizer
// ============================================================================
define_modifier! {
    pub struct EqualizerModifier("3-band EQ", ["equalizer", "equalization", "tone"]) {
        number low_db = 0.0,
        number mid_db = 0.0,
        number high_db = 0.0,
    }
    params(self) => vec![
        sp("low_db", "Low", &self.low_db, -24.0, 24.0, "dB"),
        sp("mid_db", "Mid", &self.mid_db, -24.0, 24.0, "dB"),
        sp("high_db", "High", &self.high_db, -24.0, 24.0, "dB"),
    ];
}
#[cfg(feature = "dsp")]
impl EqualizerModifier {
    pub(crate) fn init_dsp(&self, sr: u32) -> [FilterBank<3>; CHANNELS] {
        let gains = [
            self.low_db.fallback(),
            self.mid_db.fallback(),
            self.high_db.fallback(),
        ]
        .map(decibels_to_amplitude);
        std::array::from_fn(|_| {
            FilterBank(std::array::from_fn(|i| {
                let (r, f, q) = EQ_BANDS[i];
                StateVariableFilter::new(r, sr, f, q, gains[i])
            }))
        })
    }
    pub(crate) fn process(&self, banks: &mut [FilterBank<3>; CHANNELS], samples: &mut [f32]) {
        for frame in samples.as_chunks_mut::<CHANNELS>().0 {
            for (s, b) in frame.iter_mut().zip(banks.iter_mut()) {
                *s = b.process(*s);
            }
        }
    }
}

// ============================================================================
// Filter
// ============================================================================
define_modifier! {
    pub struct FilterModifier("Filter", ["low pass", "high pass", "band pass", "cutoff", "EQ"]) {
        #[serde(default)]
        plain mode: FilterMode = FilterMode::default(),
        number cutoff_hz = 5_000.0,
        number resonance = std::f32::consts::FRAC_1_SQRT_2,
    }
    params(self) => vec![
        Param::selector(
            "mode",
            "Mode",
            match self.mode { FilterMode::LowPass => "low_pass", FilterMode::HighPass => "high_pass" },
            &[("low_pass", "Low-pass"), ("high_pass", "High-pass")],
            "",
        ),
        sp("cutoff_hz", "Cutoff", &self.cutoff_hz, 20.0, 20_000.0, "Hz"),
        sp("resonance", "Resonance", &self.resonance, 0.5, 10.0, "Q"),
    ];
}
#[cfg(feature = "dsp")]
impl FilterModifier {
    pub(crate) fn init_dsp(&self, sr: u32) -> [StateVariableFilter; CHANNELS] {
        let resp = match self.mode { FilterMode::LowPass => LowPass, FilterMode::HighPass => HighPass };
        std::array::from_fn(|_| StateVariableFilter::new(resp, sr, 5_000.0, FRAC_1_SQRT_2, 1.0))
    }
    pub(crate) fn process(&self, filters: &mut [StateVariableFilter; CHANNELS], samples: &mut [f32], start: Time, sr: u32) {
        let max_cut = (sr as f32 * 0.45).clamp(20.0, 20_000.0);
        let mut last = (f32::NAN, f32::NAN);
        for_each_frame(samples, start, sr, |clock, ch| {
            let pair = (clock.eval(&self.cutoff_hz, 20.0, max_cut), clock.eval(&self.resonance, 0.5, 10.0));
            if pair != last {
                filters.iter_mut().for_each(|f| f.set_cutoff_q(pair.0, pair.1));
                last = pair;
            }
            for (s, f) in ch.iter_mut().zip(filters.iter_mut()) {
                *s = f.process(*s);
            }
        });
    }
}

// ============================================================================
// NoiseGate
// ============================================================================
define_modifier! {
    pub struct NoiseGateModifier("Noise gate", ["gate", "silence", "threshold"]) {
        number threshold_db = -40.0,
        number attack_ms = 5.0,
        number release_ms = 100.0,
    }
    params(self) => vec![
        sp("threshold_db", "Threshold", &self.threshold_db, -80.0, 0.0, "dB"),
        sp("attack_ms", "Attack", &self.attack_ms, 0.1, 500.0, "ms"),
        sp("release_ms", "Release", &self.release_ms, 1.0, 2_000.0, "ms"),
    ];
}
#[cfg(feature = "dsp")]
pub(crate) struct NoiseGateState { env: f32, gain: f32, open: bool }
#[cfg(feature = "dsp")]
impl NoiseGateModifier {
    pub(crate) fn init_dsp(&self) -> NoiseGateState { NoiseGateState { env: 0.0, gain: 0.0, open: false } }
    pub(crate) fn process(&self, state: &mut NoiseGateState, samples: &mut [f32], start: Time, sr: u32) {
        let mut thresh = Cached(f32::NAN, (0.0, 0.0));
        let mut att = Cached(f32::NAN, 0.0);
        let mut rel = Cached(f32::NAN, 0.0);
        for_each_frame(samples, start, sr, |clock, ch| {
            let (open_th, close_th) = thresh.get(clock.eval(&self.threshold_db, -80.0, 0.0), |db| {
                (decibels_to_amplitude(db), decibels_to_amplitude(db - 3.0))
            });
            let att_c = att.get(clock.eval(&self.attack_ms, 0.1, 500.0), |ms| smooth_coeff(ms / 1_000.0, sr));
            let rel_c = rel.get(clock.eval(&self.release_ms, 1.0, 2_000.0), |ms| smooth_coeff(ms / 1_000.0, sr));
            let level = ch[0].abs().max(ch[1].abs());
            if level >= state.env { state.env = level; } else { smooth(&mut state.env, level, rel_c); }
            state.open = state.env >= if state.open { close_th } else { open_th };
            smooth(&mut state.gain, if state.open { 1.0 } else { 0.0 }, if state.open { att_c } else { rel_c });
            ch[0] *= state.gain;
            ch[1] *= state.gain;
        });
    }
}

// ============================================================================
// Bitcrusher
// ============================================================================
define_modifier! {
    pub struct BitcrusherModifier("Bitcrusher", ["lofi", "lo-fi", "8-bit", "degrade"]) {
        number resolution_bits = 8.0,
        number sample_rate_hz = 12_000.0,
        number mix = 1.0,
    }
    params(self) => vec![
        sp("resolution_bits", "Resolution", &self.resolution_bits, 2.0, 24.0, "bit"),
        sp("sample_rate_hz", "Sample rate", &self.sample_rate_hz, 1_000.0, 48_000.0, "Hz"),
        sp("mix", "Mix", &self.mix, 0.0, 1.0, "%"),
    ];
}
#[cfg(feature = "dsp")]
pub(crate) struct BitcrusherState { held: [f32; CHANNELS], phase: f32 }
#[cfg(feature = "dsp")]
impl BitcrusherModifier {
    pub(crate) fn init_dsp(&self) -> BitcrusherState { BitcrusherState { held: [0.0; CHANNELS], phase: 1.0 } }
    pub(crate) fn process(&self, state: &mut BitcrusherState, samples: &mut [f32], start: Time, sr: u32) {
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

// ============================================================================
// Chorus
// ============================================================================
define_modifier! {
    pub struct ChorusModifier("Chorus", ["ensemble", "doubling", "widen"]) {
        number rate_hz = 0.8,
        number depth_ms = 3.0,
        number delay_ms = 15.0,
        number mix = 0.5,
    }
    params(self) => vec![
        sp("rate_hz", "Rate", &self.rate_hz, 0.05, 5.0, "Hz"),
        sp("depth_ms", "Depth", &self.depth_ms, 0.0, 10.0, "ms"),
        sp("delay_ms", "Delay", &self.delay_ms, 5.0, 30.0, "ms"),
        sp("mix", "Mix", &self.mix, 0.0, 1.0, "%"),
    ];
}
#[cfg(feature = "dsp")]
pub(crate) struct ChorusState { delay: [DelayLine; CHANNELS], phase: f32 }
#[cfg(feature = "dsp")]
impl ChorusModifier {
    pub(crate) fn init_dsp(&self, sr: u32) -> ChorusState {
        ChorusState { delay: std::array::from_fn(|_| DelayLine::for_seconds(0.04, sr)), phase: 0.0 }
    }
    pub(crate) fn process(&self, state: &mut ChorusState, samples: &mut [f32], start: Time, sr: u32) {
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
                        let ms = panko_media::audio_chorus_delay_ms(delay_ms, depth, state.phase + off)
                            .clamp(1_000.0 / sr_f, 40.0);
                        state.delay[c].read(ms * sr as f32 / 1_000.0)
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

// ============================================================================
// Compressor
// ============================================================================
define_modifier! {
    pub struct CompressorModifier("Compressor", ["compression", "dynamics", "leveling"]) {
        number threshold_db = -18.0,
        number ratio = 2.0,
        number attack_ms = 20.0,
        number release_ms = 250.0,
        number makeup_db = 0.0,
        number mix = 1.0,
    }
    params(self) => vec![
        sp("threshold_db", "Threshold", &self.threshold_db, -60.0, 0.0, "dB"),
        sp("ratio", "Ratio", &self.ratio, 1.0, 20.0, ":1"),
        sp("attack_ms", "Attack", &self.attack_ms, 0.01, 2_000.0, "ms"),
        sp("release_ms", "Release", &self.release_ms, 0.01, 9_000.0, "ms"),
        sp("makeup_db", "Makeup", &self.makeup_db, 0.0, 36.0, "dB"),
        sp("mix", "Mix", &self.mix, 0.0, 1.0, ""),
    ];
}
#[cfg(feature = "dsp")]
impl CompressorModifier {
    pub(crate) fn process(&self, env: &mut f32, samples: &mut [f32], start: Time, sr: u32) {
        let mut att = Cached(f32::NAN, 0.0);
        let mut rel = Cached(f32::NAN, 0.0);
        for_each_frame(samples, start, sr, |clock, ch| {
            let thresh = clock.eval(&self.threshold_db, -60.0, 0.0);
            let ratio = clock.eval(&self.ratio, 1.0, 20.0);
            let att_c = att.get(clock.eval(&self.attack_ms, 0.01, 2_000.0), |ms| (-1.0 / (ms / 1_000.0 * sr as f32)).exp());
            let rel_c = rel.get(clock.eval(&self.release_ms, 0.01, 9_000.0), |ms| (-1.0 / (ms / 1_000.0 * sr as f32)).exp());
            let level = ch[0].abs().max(ch[1].abs());
            let coeff = if level > *env { att_c } else { rel_c };
            *env = level + coeff * (*env - level);
            let env_db = 20.0 * env.max(1.0e-9).log10();
            let red = if env_db > thresh { thresh + (env_db - thresh) / ratio - env_db } else { 0.0 };
            let gain = db_gain(red + clock.eval(&self.makeup_db, 0.0, 36.0));
            let scaled = lerp(1.0, gain, clock.eval(&self.mix, 0.0, 1.0));
            ch[0] *= scaled;
            ch[1] *= scaled;
        });
    }
}

// ============================================================================
// Limiter
// ============================================================================
define_modifier! {
    pub struct LimiterModifier("Limiter", ["peak", "clipping", "ceiling"]) {
        number ceiling_db = 0.0,
        number release_ms = 50.0,
    }
    params(self) => vec![
        sp("ceiling_db", "Ceiling", &self.ceiling_db, -24.0, 0.0, "dB"),
        sp("release_ms", "Release", &self.release_ms, 1.0, 8_000.0, "ms"),
    ];
}
#[cfg(feature = "dsp")]
impl LimiterModifier {
    pub(crate) fn init_dsp(&self, sr: u32) -> (StereoLimiter, f32) {
        let ms = self.release_ms.fallback().clamp(1.0, 8_000.0);
        (StereoLimiter::new(sr, 0.005, ms / 1_000.0), ms)
    }
    pub(crate) fn process(&self, unit: &mut StereoLimiter, release_ms: &mut f32, samples: &mut [f32], start: Time, sr: u32) {
        let next_ms = self.release_ms.value_at(start).clamp(1.0, 8_000.0);
        if (next_ms - *release_ms).abs() > f32::EPSILON {
            *unit = StereoLimiter::new(sr, 0.005, next_ms / 1_000.0);
            *release_ms = next_ms;
        }
        let mut ceil_cache = Cached(f32::NAN, 1.0);
        for_each_frame(samples, start, sr, |clock, ch| {
            let ceil = ceil_cache.get(clock.eval(&self.ceiling_db, -24.0, 0.0), |db| db_gain(db).max(f32::EPSILON));
            *ch = unit.process(ch.map(|s| s / ceil)).map(|s| s * ceil);
        });
    }
}

// ============================================================================
// CloseUp
// ============================================================================
define_modifier! {
    pub struct CloseUpModifier("Close up", ["close mic", "intimate", "proximity", "warm", "podcast"]) {
        number distance_cm = 15.0,
    }
    params(self) => vec![sp("distance_cm", "Distance", &self.distance_cm, 3.0, 100.0, "cm")];
}
#[cfg(feature = "dsp")]
pub(crate) struct CloseUpState { channels: [FilterBank<3>; CHANNELS], makeup: Cached<f32, f32> }
#[cfg(feature = "dsp")]
impl CloseUpModifier {
    pub(crate) fn init_dsp(&self, sr: u32) -> CloseUpState {
        let d = self.distance_cm.fallback().clamp(3.0, 100.0);
        let amount = panko_media::audio_proximity_amount(d);
        CloseUpState {
            channels: std::array::from_fn(|_| FilterBank::from_scaled(sr, CLOSE_UP_BANDS, amount)),
            makeup: Cached(d, db_gain(4.0 * amount)),
        }
    }
    pub(crate) fn process(&self, state: &mut CloseUpState, samples: &mut [f32], start: Time, sr: u32) {
        let ceiling = db_gain(-1.0);
        for_each_frame(samples, start, sr, |clock, ch| {
            let g = state.makeup.get(clock.eval(&self.distance_cm, 3.0, 100.0), |d| {
                db_gain(4.0 * panko_media::audio_proximity_amount(d))
            });
            for (s, bank) in ch.iter_mut().zip(state.channels.iter_mut()) {
                let colored = bank.process(*s) * g;
                *s = if g > 1.0 { panko_media::audio_soft_ceiling(colored, ceiling) } else { colored };
            }
        });
    }
}

// ============================================================================
// VoiceColor
// ============================================================================
define_modifier! {
    pub struct VoiceColorModifier("Phone mic", ["microphone", "phone", "recording", "preamp", "AGC"]) {
        number amount = 0.35,
        #[serde(default = "default_true")]
        plain auto_level: bool = true,
    }
    params(self) => vec![
        sp("amount", "Effect strength", &self.amount, 0.0, 1.0, "%"),
        Param::boolean("auto_level", "Auto level", self.auto_level, ""),
    ];
}
#[cfg(feature = "dsp")]
pub(crate) struct VoiceColorState {
    channels: [FilterBank<4>; CHANNELS],
    amount: f32,
    env_sq: f32,
    gain: f32,
    pub warmup: usize,
}
#[cfg(feature = "dsp")]
impl VoiceColorModifier {
    pub(crate) fn init_dsp(&self, sr: u32) -> VoiceColorState {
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
            warmup: if self.auto_level { (1.5 * sr as f32) as usize } else { 0 },
        }
    }
    pub(crate) fn process(&self, state: &mut VoiceColorState, samples: &mut [f32], start: Time, sr: u32) {
        let (lvl_att, lvl_rel) = (smooth_coeff(0.02, sr), smooth_coeff(0.3, sr));
        let (g_red, g_rec) = (smooth_coeff(0.05, sr), smooth_coeff(1.5, sr));
        let (target_lvl, g_min, g_max, ceil) = (db_gain(-18.0), db_gain(-6.0), db_gain(6.0), db_gain(-1.0));
        for_each_frame(samples, start, sr, |clock, ch| {
            let a = clock.eval(&self.amount, 0.0, 1.0);
            if a != state.amount {
                let cut = panko_media::audio_geometric_lerp(20.0, 60.0, a);
                state.channels.iter_mut().for_each(|b| b.0[0].set_cutoff_q(cut, FRAC_1_SQRT_2));
                state.amount = a;
            }
            for (s, bank) in ch.iter_mut().zip(state.channels.iter_mut()) {
                *s = panko_media::audio_soft_clip(bank.process(*s), a);
            }
            if self.auto_level {
                let lvl_sq = (ch[0] * ch[0] + ch[1] * ch[1]) * 0.5;
                smooth(&mut state.env_sq, lvl_sq, if lvl_sq > state.env_sq { lvl_att } else { lvl_rel });
                let target = (target_lvl / state.env_sq.max(1.0e-9).sqrt()).clamp(g_min, g_max);
                smooth(&mut state.gain, target, if target < state.gain { g_red } else { g_rec });
                for s in ch.iter_mut() {
                    *s = panko_media::audio_soft_ceiling(*s * state.gain, ceil);
                }
            }
        });
    }
}

// ============================================================================
// Echo
// ============================================================================
define_modifier! {
    pub struct EchoModifier("Echo", ["delay", "repeat", "feedback"]) {
        number delay_ms = 250.0,
        number feedback = 0.35,
        #[serde(default)]
        plain ping_pong: bool = false,
        number mix = 0.25,
    }
    params(self) => vec![
        sp("delay_ms", "Delay", &self.delay_ms, 1.0, 2_000.0, "ms"),
        sp("feedback", "Feedback", &self.feedback, 0.0, 0.95, "%"),
        Param::boolean("ping_pong", "Ping-pong", self.ping_pong, ""),
        sp("mix", "Mix", &self.mix, 0.0, 1.0, "%"),
    ];
}
#[cfg(feature = "dsp")]
pub(crate) struct EchoState { delay: [DelayLine; CHANNELS], delay_frames: f32, pub warmup: usize }
#[cfg(feature = "dsp")]
impl EchoModifier {
    pub(crate) fn init_dsp(&self, sr: u32) -> EchoState {
        let ms = self.delay_ms.fallback().clamp(1.0, 2_000.0);
        EchoState {
            delay: std::array::from_fn(|_| DelayLine::for_seconds(2.0, sr)),
            delay_frames: ms * sr as f32 / 1_000.0,
            warmup: (ms / 1_000.0 * sr as f32) as usize,
        }
    }
    pub(crate) fn process(&self, state: &mut EchoState, samples: &mut [f32], start: Time, sr: u32) {
        let smoothing = smooth_coeff(DELAY_SMOOTH_SECONDS, sr);
        for_each_frame(samples, start, sr, |clock, ch| {
            let ms = clock.eval(&self.delay_ms, 1.0, 2_000.0);
            let fb = clock.eval(&self.feedback, 0.0, 0.95);
            let mix = clock.eval(&self.mix, 0.0, 1.0);
            smooth(&mut state.delay_frames, ms * sr as f32 / 1_000.0, smoothing);
            let dry = *ch;
            let wet: [f32; CHANNELS] = std::array::from_fn(|c| state.delay[c].read(state.delay_frames));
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

// ============================================================================
// Distortion
// ============================================================================
define_modifier! {
    pub struct DistortionModifier("Distortion", ["overdrive", "saturation", "clipping"]) {
        number drive_db = 12.0,
        number tone = 0.5,
        number mix = 1.0,
    }
    params(self) => vec![
        sp("drive_db", "Drive", &self.drive_db, 0.0, 48.0, "dB"),
        sp("tone", "Tone", &self.tone, 0.0, 1.0, "%"),
        sp("mix", "Mix", &self.mix, 0.0, 1.0, "%"),
    ];
}
#[cfg(feature = "dsp")]
pub(crate) struct DistortionState {
    tone: [f32; CHANNELS],
    dry_pow: f32,
    wet_pow: f32,
    comp: f32,
    drive: Cached<f32, f32>,
    tone_coeff: Cached<f32, f32>,
}
#[cfg(feature = "dsp")]
impl DistortionModifier {
    pub(crate) fn init_dsp(&self) -> DistortionState {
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
    pub(crate) fn process(&self, state: &mut DistortionState, samples: &mut [f32], start: Time, sr: u32) {
        let (lvl_c, comp_c) = (smooth_coeff(0.05, sr), smooth_coeff(0.1, sr));
        for_each_frame(samples, start, sr, |clock, ch| {
            let drv = state.drive.get(clock.eval(&self.drive_db, 0.0, 48.0), db_gain);
            let tc = state.tone_coeff.get(clock.eval(&self.tone, 0.0, 1.0), |t| lowpass_coeff(800.0, 20_000.0, t, sr));
            let dry = *ch;
            for (t, d) in state.tone.iter_mut().zip(dry) {
                smooth(t, (d * drv).clamp(-1.0, 1.0), tc);
            }
            let wet = state.tone;
            smooth(&mut state.dry_pow, (dry[0] * dry[0] + dry[1] * dry[1]) * 0.5, lvl_c);
            smooth(&mut state.wet_pow, (wet[0] * wet[0] + wet[1] * wet[1]) * 0.5, lvl_c);
            if state.dry_pow > f32::EPSILON && state.wet_pow > f32::EPSILON {
                let target = (state.dry_pow / state.wet_pow).sqrt().clamp(0.003_981_071_7, 4.0);
                smooth(&mut state.comp, target, comp_c);
            }
            let mix = clock.eval(&self.mix, 0.0, 1.0);
            for c in 0..CHANNELS {
                ch[c] = lerp(dry[c], wet[c] * state.comp, mix).clamp(-1.0, 1.0);
            }
        });
    }
}

// ============================================================================
// Reverb
// ============================================================================
define_modifier! {
    pub struct ReverbModifier("Reverb", ["room", "ambience", "space", "recording", "distance"]) {
        #[serde(default = "classic_mode")]
        plain mode: ReverbMode = ReverbMode::RoomCapture,
        number room_size = 0.5,
        number decay_seconds = 1.5,
        number damping = 0.5,
        number pre_delay_ms = 20.0,
        number mix = 0.25,
        #[serde(default = "default_distance")]
        number distance_m = 1.5,
    }
    params(self) => {
        let mut controls = vec![Param::selector(
            "mode",
            "Mode",
            match self.mode { ReverbMode::RoomCapture => "room_capture", ReverbMode::Classic => "classic" },
            &[("room_capture", "Room capture"), ("classic", "Classic")],
            "",
        )];
        if self.mode == ReverbMode::RoomCapture {
            controls.push(sp("distance_m", "Distance", &self.distance_m, 0.2, 5.0, "m"));
        }
        controls.push(sp("room_size", "Room scale", &self.room_size, 0.0, 1.0, "%"));
        if self.mode == ReverbMode::RoomCapture {
            controls.push(sp("damping", "Absorption", &self.damping, 0.0, 1.0, "%"));
        } else {
            controls.extend([
                sp("decay_seconds", "Decay", &self.decay_seconds, 0.1, 20.0, "s"),
                sp("damping", "Damping", &self.damping, 0.0, 1.0, "%"),
                sp("pre_delay_ms", "Pre-delay", &self.pre_delay_ms, 0.0, 500.0, "ms"),
                sp("mix", "Mix", &self.mix, 0.0, 1.0, "%"),
            ]);
        }
        controls
    };
}
#[cfg(feature = "dsp")]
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
    pub warmup_frames: usize,
}
#[cfg(feature = "dsp")]
impl ReverbModifier {
    pub(crate) fn init_dsp(&self, sr: u32) -> Box<ReverbState> {
        let room_size = self.room_size.fallback();
        let pre_delay_ms = self.pre_delay_ms.fallback();
        let line = |base: f32| DelayLine::for_seconds(base * REVERB_ROOM_SCALE_MAX, sr);
        let room_scale = lerp(REVERB_ROOM_SCALE_MIN, REVERB_ROOM_SCALE_MAX, room_size.clamp(0.0, 1.0));
        let refl_s = REVERB_COMB_DELAYS.iter().flatten().copied().fold(0.0_f32, f32::max)
            + REVERB_ALLPASS_DELAYS[0].iter().sum::<f32>();
        let warmup_s = match self.mode {
            ReverbMode::Classic => pre_delay_ms.clamp(0.0, 500.0) / 1_000.0 + refl_s * room_scale,
            ReverbMode::RoomCapture => 0.1,
        };
        Box::new(ReverbState {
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
        })
    }
    pub(crate) fn process(&self, state: &mut ReverbState, samples: &mut [f32], start: Time, sr: u32) {
        state.process(samples, self, start, sr);
    }
}

#[cfg(feature = "dsp")]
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
        self.damping.get(damping, |d| lowpass_coeff(20_000.0, 800.0, d, sr));
    }

    fn process_late(&mut self, c: usize, input: f32) -> f32 {
        let damp = self.damping.1;
        let mut wet = self.combs[c].iter_mut().map(|l| l.comb(input, damp)).sum::<f32>()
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
        if (room_size, distance_m, absorption) == self.capture_key { return; }
        let refl_coeff = (1.0 - absorption).sqrt();
        for (i, r) in panko_media::audio_room_reflections(distance_m, room_size).into_iter().enumerate() {
            self.capture_delay_frames[i] = r.delay_seconds * sr as f32;
            self.capture_gains[i] = r.relative_gain * refl_coeff * 0.45;
        }
        self.capture_filter_coeff = lowpass_coeff(18_000.0, 4_000.0, absorption, sr);
        self.capture_late_gain = lerp(0.08, 0.32, (distance_m - 0.2) / 4.8) * refl_coeff;
        let energy = self.capture_gains.iter().map(|g| g * g).sum::<f32>()
            + self.capture_late_gain * self.capture_late_gain;
        self.capture_norm = (1.0 + energy).sqrt().recip();
        self.update_network(sr, room_size, panko_media::audio_room_decay_seconds(room_size, absorption), absorption);
        self.capture_key = (room_size, distance_m, absorption);
    }
}

// ============================================================================
// Pitch & Denoise (external C/ML DSP lives in shrimply-audio-engine)
// ============================================================================
define_modifier! {
    pub struct PitchModifier("Pitch", ["transpose", "semitones", "formant", "tune"]) {
        number semitones = 0.0,
        #[serde(default = "default_formant_semitones")]
        number formant_semitones = 0.0,
        #[serde(default = "default_true")]
        plain preserve_formants: bool = true,
        #[serde(default)]
        plain quality: PitchQuality = PitchQuality::default(),
        #[serde(default = "default_true")]
        plain link_channels: bool = true,
    }
    params(self) => {
        let mut controls = vec![
            Param::selector(
                "quality",
                "Quality",
                match self.quality { PitchQuality::Balanced => "balanced", PitchQuality::LowLatency => "low_latency" },
                &[("balanced", "Balanced"), ("low_latency", "Low latency")],
                "",
            ),
            sp("semitones", "Semitones", &self.semitones, -24.0, 24.0, "st"),
            Param::boolean("preserve_formants", "Preserve formants", self.preserve_formants, ""),
        ];
        if !self.preserve_formants {
            controls.push(sp("formant_semitones", "Formant shift", &self.formant_semitones, -12.0, 12.0, "st"));
        }
        controls.push(Param::boolean("link_channels", "Link stereo channels", self.link_channels, ""));
        controls
    };

    pub struct DenoiseModifier("Denoise", ["noise removal", "noise reduction", "cleanup", "RNNoise"]) {
        #[serde(default)]
        plain engine: DenoiseEngine = DenoiseEngine::default(),
        number amount = 1.0,
        number reduction_db = 12.0,
    }
    params(self) => {
        let mut controls = vec![
            Param::selector(
                "engine",
                "Engine",
                match self.engine { DenoiseEngine::Rnnoise => "rnnoise", DenoiseEngine::DeepFilterNet => "deep_filter_net" },
                &[("rnnoise", "RNNoise"), ("deep_filter_net", "DeepFilterNet")],
                "",
            ),
            sp("amount", "Amount", &self.amount, 0.0, 1.0, "%"),
        ];
        if self.engine == DenoiseEngine::DeepFilterNet {
            controls.push(sp("reduction_db", "Reduction", &self.reduction_db, 0.01, 97.0, "dB"));
        }
        controls
    };
}
