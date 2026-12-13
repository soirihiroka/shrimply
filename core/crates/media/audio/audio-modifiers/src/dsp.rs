use panko_media::math::audio::{FilterResponse, StateVariableFilter, decibels_to_amplitude};
use shrimply_property_model::{
    Time,
    timeline_value::{TimelineBase, TimelineValue},
};

pub const CHANNELS: usize = 2;

pub(crate) struct Cached<K: PartialEq + Copy, V: Copy>(pub K, pub V);

impl<K: PartialEq + Copy, V: Copy> Cached<K, V> {
    pub fn get(&mut self, key: K, compute: impl FnOnce(K) -> V) -> V {
        if key != self.0 {
            self.0 = key;
            self.1 = compute(key);
        }
        self.1
    }
}

pub(crate) struct FilterBank<const N: usize>(pub [StateVariableFilter; N]);

impl<const N: usize> FilterBank<N> {
    pub fn from_scaled(sr: u32, specs: [(FilterResponse, f32, f32, f32); N], amount: f32) -> Self {
        Self(specs.map(|(resp, freq, q, gain_db)| {
            StateVariableFilter::new(resp, sr, freq, q, decibels_to_amplitude(gain_db * amount))
        }))
    }

    pub fn process(&mut self, mut sample: f32) -> f32 {
        for filter in &mut self.0 {
            sample = filter.process(sample);
        }
        sample
    }
}

pub(crate) struct DelayLine {
    samples: Vec<f32>,
    write: usize,
    filtered: f32,
    pub delay: f32,
    pub feedback: f32,
}

impl DelayLine {
    pub fn new(frames: usize) -> Self {
        Self {
            samples: vec![0.0; frames.max(2)],
            write: 0,
            filtered: 0.0,
            delay: 0.0,
            feedback: 0.0,
        }
    }

    pub fn for_seconds(max_seconds: f32, sr: u32) -> Self {
        Self::new((max_seconds * sr as f32).ceil() as usize + 2)
    }

    pub fn read(&self, delay_frames: f32) -> f32 {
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
        lerp(self.samples[before], self.samples[after], pos - before as f32)
    }

    pub fn write(&mut self, sample: f32) {
        self.samples[self.write] = sample;
    }

    pub fn advance(&mut self) {
        self.write += 1;
        if self.write == self.samples.len() {
            self.write = 0;
        }
    }

    pub fn comb(&mut self, input: f32, damping: f32) -> f32 {
        let delayed = self.read(self.delay);
        smooth(&mut self.filtered, delayed, damping);
        self.write(input + self.filtered * self.feedback);
        self.advance();
        delayed
    }

    pub fn allpass(&mut self, input: f32, feedback: f32) -> f32 {
        let delayed = self.read(self.delay);
        self.write(input + delayed * feedback);
        self.advance();
        delayed - input
    }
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
pub(crate) fn smooth(state: &mut f32, target: f32, coeff: f32) {
    *state += coeff * (target - *state);
}

#[inline]
pub(crate) fn smooth_coeff(seconds: f32, sr: u32) -> f32 {
    panko_media::audio_smoothing_coefficient(seconds, sr)
}

#[inline]
pub(crate) fn lowpass_coeff(a_hz: f32, b_hz: f32, amount: f32, sr: u32) -> f32 {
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
