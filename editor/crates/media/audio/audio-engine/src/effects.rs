use panko_core::time_from_sample_frame;
pub(crate) use shrimply_audio_modifiers::dsp::db_gain;
use shrimply_audio_modifiers::{
    AudioModifierEffect as Eff, BuiltinDspState, DenoiseEngine, PitchModifier, PitchQuality,
    dsp::{apply_stereo_gains, for_each_frame, lerp},
};
use shrimply_project_document::project::{AudioItem, Time};
use shrimply_property_model::timeline_value::TimelineBase;
use shrimply_rubberband::{BLOCK_SIZE as PITCH_BLOCK_SIZE, LiveShifter, Shift, Window};

use super::CHANNELS;

pub(crate) mod denoise;
use denoise::{DeepFilterNetState, RnnoiseState};

pub(super) struct Processor {
    states: Vec<EffectState>,
    sample_rate: u32,
}

enum EffectState {
    Disabled,
    Builtin(Box<BuiltinDspState>),
    Rnnoise(Box<RnnoiseState>),
    DeepFilterNet(Box<DeepFilterNetState>),
    Pitch(Box<PitchState>),
}

impl EffectState {
    fn latency_frames(&self) -> usize {
        match self {
            Self::Disabled => 0,
            Self::Builtin(s) => s.latency_frames(),
            Self::Rnnoise(_) => nnnoiseless::DenoiseState::FRAME_SIZE - 1,
            Self::DeepFilterNet(s) => s.latency_frames(),
            Self::Pitch(s) => s.shifter.start_delay() + PITCH_BLOCK_SIZE - 1,
        }
    }

    fn warmup_frames(&self, sample_rate: u32) -> usize {
        match self {
            Self::Disabled => 0,
            Self::Builtin(s) => s.warmup_frames(sample_rate),
            Self::Rnnoise(_) => nnnoiseless::DenoiseState::FRAME_SIZE,
            Self::DeepFilterNet(s) => s.warmup_frames(),
            Self::Pitch(_) => self.latency_frames(),
        }
    }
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
                states.push(EffectState::Disabled);
                continue;
            }
            states.push(match &modifier.effect {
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
                #[cfg(target_arch = "wasm32")]
                Eff::VoiceChange(_) => {
                    return Err("Voice change requires the Pneuma compute service".into());
                }
                effect => EffectState::Builtin(Box::new(BuiltinDspState::new(effect, sr))),
            });
        }
        Ok(Self {
            states,
            sample_rate: sr,
        })
    }

    pub(super) fn warmup_frames(&self) -> usize {
        self.states
            .iter()
            .map(|state| state.warmup_frames(self.sample_rate))
            .max()
            .unwrap_or(0)
    }

    pub(super) fn latency_frames(&self) -> usize {
        self.states.iter().map(EffectState::latency_frames).sum()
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
        let mut upstream_latency: usize = 0;
        for (modifier, state) in item.modifiers.iter().zip(&mut self.states) {
            if !modifier.enabled {
                continue;
            }
            let state_latency = state.latency_frames();
            let start = local_start.saturating_sub(time_from_sample_frame(
                upstream_latency.min(i64::MAX as usize) as u64,
                sr,
            ));
            let _measurement = shrimply_profiling::measure(modifier.effect.profiling_label());
            match (&modifier.effect, state) {
                (effect, EffectState::Builtin(s)) => s.process(effect, samples, start, sr)?,
                (Eff::Pitch(v), EffectState::Pitch(s)) => s.process(samples, v, start, sr),
                (Eff::Denoise(v), EffectState::Rnnoise(s)) => s.process(samples, v, start, sr)?,
                (Eff::Denoise(v), EffectState::DeepFilterNet(s)) => {
                    s.process(samples, v, start, sr)?
                }
                _ => return Err("audio modifier processor state mismatch".to_string()),
            }
            upstream_latency = upstream_latency.saturating_add(state_latency);
        }
        if item.gain.decibels.expression.is_none()
            && let TimelineBase::Const(db) = item.gain.decibels.base
        {
            let db = db.clamp(-60.0, 36.0);
            if db != 0.0 {
                let g = db_gain(db);
                samples.iter_mut().for_each(|s| *s *= g);
            }
        } else {
            apply_stereo_gains(
                samples,
                &item.gain.decibels,
                (-60.0, 36.0),
                local_start,
                sr,
                |db| {
                    let g = db_gain(db);
                    (g, g)
                },
            );
        }
        Ok(())
    }
}

impl PitchState {
    fn new(sr: u32, v: &PitchModifier) -> Self {
        let window = match v.quality {
            PitchQuality::LowLatency => Window::Short,
            PitchQuality::Balanced => Window::Medium,
        };
        Self {
            shifter: LiveShifter::new(sr, window, v.link_channels),
            input: [[0.0; CHANNELS]; PITCH_BLOCK_SIZE],
            output: [[0.0; CHANNELS]; PITCH_BLOCK_SIZE],
            input_len: 0,
            pending: Shift {
                pitch_scale: 1.0,
                formant_scale: 0.0,
                preserve_formants: v.preserve_formants,
            },
        }
    }

    fn process(&mut self, samples: &mut [f32], v: &PitchModifier, start: Time, sr: u32) {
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
                self.shifter
                    .shift(&self.input, &mut self.output, self.pending);
                self.input_len = 0;
            }
            *ch = self.output[self.input_len];
        });
    }
}
