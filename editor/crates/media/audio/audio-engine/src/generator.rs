use crate::project::{AudioGenerator, AudioItem, AudioWaveform, Time};
use shrimply_property_model::timeline_value::TimelineBase;

#[derive(Default)]
pub struct Generator {
    next_source_frame: Option<u64>,
    phase: f32,
}

impl Generator {
    pub fn render<const CHANNELS: usize>(
        &mut self,
        generator: &AudioGenerator,
        item: &AudioItem,
        sample_rate: u32,
        start_frame: u64,
        frame_count: usize,
        output: &mut Vec<f32>,
    ) {
        if self.next_source_frame != Some(start_frame) {
            self.phase = 0.0;
        }
        let item_start = item.start.as_sample_frame(sample_rate);
        let sr = sample_rate.max(1);
        let max_freq = sample_rate as f32 * 0.45;
        let freq_step = |t| generator.frequency_hz.value_at(t).clamp(1.0, max_freq) / sr as f32;
        let seed_at = |t| generator.seed.value_at(t).round().max(0.0) as u32;
        let fixed = [
            &generator.frequency_hz,
            &generator.pulse_width,
            &generator.seed,
        ]
        .into_iter()
        .all(|v| matches!(v.base, TimelineBase::Const(_)) && v.expression.is_none())
        .then(|| {
            (
                freq_step(Time::ZERO),
                generator.pulse_width.value_at(Time::ZERO),
                seed_at(Time::ZERO),
            )
        });
        output.clear();
        output.reserve(frame_count.saturating_mul(CHANNELS));
        macro_rules! fill_wave {
            ($eval:expr) => {
                for frame in 0..frame_count {
                    let timeline_frame = start_frame.saturating_add(frame as u64);
                    let local_frame = (i128::from(timeline_frame) - i128::from(item_start))
                        .clamp(i128::from(i64::MIN), i128::from(i64::MAX))
                        as i64;
                    let (step, pulse_width, seed) = fixed.unwrap_or_else(|| {
                        let t = Time::from_fraction(local_frame, i64::from(sr));
                        (freq_step(t), generator.pulse_width.value_at(t), seed_at(t))
                    });
                    let sample = $eval(self.phase, step, pulse_width, seed, local_frame);
                    self.phase = (self.phase + step).fract();
                    output.extend([sample; CHANNELS]);
                }
            };
        }
        match generator.waveform {
            AudioWaveform::Sine => fill_wave!(|p, _, _, _, _| crate::math::audio_sine_sample(p)),
            AudioWaveform::SquarePulse => {
                fill_wave!(|p, s, pw, _, _| crate::math::audio_square_pulse_sample(p, s, pw));
            }
            AudioWaveform::Triangle => {
                fill_wave!(|p, _, _, _, _| crate::math::audio_triangle_sample(p));
            }
            AudioWaveform::Sawtooth => {
                fill_wave!(|p, s, _, _, _| crate::math::audio_sawtooth_sample(p, s));
            }
            AudioWaveform::WhiteNoise => {
                fill_wave!(|_, _, _, seed, f| crate::math::audio_white_noise_sample(seed, f));
            }
            AudioWaveform::PinkNoise => {
                fill_wave!(|_, _, _, seed, f| crate::math::audio_pink_noise_sample(seed, f));
            }
            AudioWaveform::BrownNoise => {
                fill_wave!(|_, _, _, seed, f| crate::math::audio_brown_noise_sample(seed, f));
            }
        }
        self.next_source_frame = Some(start_frame.saturating_add(frame_count as u64));
    }
}
