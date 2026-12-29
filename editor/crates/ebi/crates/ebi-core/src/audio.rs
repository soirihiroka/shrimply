//! Scheduled audio leaves and block rendering. All event boundaries stay rational until mixdown.
use crate::{
    Fraction,
    math::{self, audio::*, cycle::Cycle},
    plan,
};
use serde::{Deserialize, Serialize};
use std::{io::Cursor, sync::Arc};

pub const RATE: u32 = 48_000;
pub type Stereo = [f32; 2];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Sine,
    Triangle,
    Saw,
    Pulse,
    Noise,
    Pluck,
    Physical(physical::Instrument),
    Harmonics(Arc<[f32]>),
    Tables {
        cycles: Arc<[Arc<[f32]>]>,
        morph: Option<Arc<[f32]>>,
    },
    Sample {
        rate: u32,
        revision: Arc<str>,
        #[serde(skip)]
        frames: Arc<[Stereo]>,
        looping: bool,
        #[serde(default)]
        grains: Option<Grains>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grains {
    pub stretch: Fraction,
    pub window: Fraction,
}

impl Source {
    pub fn drum_key(&self) -> Option<u8> {
        if let Self::Physical(physical::Instrument {
            driver: physical::Driver::Strike(key),
            ..
        }) = self
        {
            Some(*key)
        } else {
            None
        }
    }
    pub fn wav(bytes: &[u8], revision: Arc<str>, byte_budget: usize) -> Result<Self, String> {
        use hound::{SampleFormat, WavReader};
        let mut wav = WavReader::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let spec = wav.spec();
        if !(1..=2).contains(&spec.channels)
            || !(1..=384_000).contains(&spec.sample_rate)
            || !(1..=32).contains(&spec.bits_per_sample)
            || wav.duration() == 0
        {
            return Err("WavSample needs a nonempty mono or stereo PCM WAV".into());
        }
        if wav.duration() as usize > byte_budget / size_of::<Stereo>() {
            return Err("decoded WAV exceeds the audio byte budget".into());
        }
        let mut frames = Vec::with_capacity(wav.duration() as usize);
        let mut read =
            |samples: &mut dyn Iterator<Item = Result<f32, hound::Error>>| -> Result<(), String> {
                while let Some(left) = samples.next() {
                    let left = left.map_err(|e| e.to_string())?;
                    let right = if spec.channels == 2 {
                        samples
                            .next()
                            .ok_or("truncated WAV frame")?
                            .map_err(|e| e.to_string())?
                    } else {
                        left
                    };
                    if !left.is_finite() || !right.is_finite() {
                        return Err("non-finite WAV sample".into());
                    }
                    frames.push([left, right]);
                }
                Ok(())
            };
        match spec.sample_format {
            SampleFormat::Float => read(&mut wav.samples::<f32>())?,
            SampleFormat::Int => {
                let scale = (1u32 << (spec.bits_per_sample - 1)) as f32;
                read(&mut wav.samples::<i32>().map(|s| s.map(|x| x as f32 / scale)))?;
            }
        }
        Ok(Self::Sample {
            rate: spec.sample_rate,
            revision,
            frames: frames.into(),
            looping: false,
            grains: None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mode {
    pub hz: f32,
    pub decay_frames: u32,
    pub gain: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Effect {
    Filter {
        high: bool,
        cutoff: f32,
        sweep: Option<Arc<[f32]>>,
        q: f32,
    },
    Bank {
        modes: Arc<[Mode]>,
        mix: f32,
    },
    Echo {
        delay: Fraction,
        feedback: f32,
        mix: f32,
    },
    Ring {
        hz: f32,
        mix: f32,
    },
    Fold(f32),
    Convolution {
        revision: Arc<str>,
        #[serde(skip)]
        impulse: Arc<[Stereo]>,
        mix: f32,
    },
    Eq {
        shape: Equalizer,
        hz: f32,
        db: f32,
        q: f32,
    },
    Compressor {
        threshold: f32,
        ratio: f32,
        attack: Fraction,
        release: Fraction,
        makeup: f32,
    },
    Fader {
        gain: f32,
        pan: f32,
        curve: Option<Arc<[f32]>>,
    },
    Chorus {
        rate: f32,
        depth: f32,
        mix: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Equalizer {
    Bell,
    LowShelf,
    HighShelf,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bus {
    pub name: Box<str>,
    pub effects: Box<[Effect]>,
    pub output: Box<str>,
    pub aux: Box<str>,
    pub send: f32,
    pub sidechain: Box<str>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Voice {
    #[serde(default, skip_serializing_if = "<[Bus]>::is_empty")]
    pub route: Box<[Bus]>,
    #[serde(default, skip_serializing_if = "<[Effect]>::is_empty")]
    pub effects: Box<[Effect]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fm_curve: Option<Arc<[f32]>>,
    pub source: Source,
    pub pitch: f32,
    pub bend: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pitch_curve: Option<Arc<[f32]>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain_curve: Option<Arc<[f32]>>,
    pub glide: Option<Fraction>,
    pub vibrato: f32,
    pub rate: f32,
    pub gain: f32,
    pub pan: f32,
    pub attack: Fraction,
    pub decay: Fraction,
    pub sustain: f32,
    pub release: Fraction,
    pub cutoff: f32,
    pub drive: f32,
    pub send: f32,
    pub width: f32,
    pub damping: f32,
    pub fm: f32,
    pub ratio: f32,
    pub seed: u32,
}

impl Voice {
    pub(crate) fn validate_controls(&self) -> Result<(), String> {
        if let Source::Physical(m) = &self.source {
            m.validate()?;
        }
        if self
            .controls()
            .any(|lane| lane.len() != CONTROL_SEGMENTS + 1)
        {
            return Err("invalid audio control table length".into());
        }
        Ok(())
    }
    pub(crate) fn controls(&self) -> impl Iterator<Item = &Arc<[f32]>> {
        let (morph, physical) = match &self.source {
            Source::Tables { morph, .. } => (morph.as_ref(), None),
            Source::Physical(m) => (m.motion.as_ref(), Some(m)),
            _ => (None, None),
        };
        [
            physical.and_then(|m| m.articulation.as_ref()),
            self.pitch_curve.as_ref(),
            self.gain_curve.as_ref(),
            self.fm_curve.as_ref(),
            morph,
        ]
        .into_iter()
        .flatten()
        .chain(
            physical
                .into_iter()
                .flat_map(|m| m.holes.iter().filter_map(|h| h.opening_curve.as_ref())),
        )
        .chain(
            self.effects
                .iter()
                .chain(self.route.iter().flat_map(|b| b.effects.iter()))
                .filter_map(|effect| match effect {
                    Effect::Filter { sweep, .. } | Effect::Fader { curve: sweep, .. } => {
                        sweep.as_ref()
                    }
                    _ => None,
                }),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub voice: Arc<Voice>,
    pub start: Fraction,
    pub duration: Fraction,
    pub clip: Option<(Fraction, Fraction)>,
    pub cycle: Option<Cycle>,
}

impl Event {
    pub fn at(placement: &plan::Placement, voice: Arc<Voice>) -> Result<Self, String> {
        Ok(Self {
            voice,
            start: placement.start,
            duration: placement.duration.ok_or("sound needs a finite duration")?,
            clip: placement.clip,
            cycle: placement.clock.as_deref().copied(),
        })
    }
}

pub struct Mixer {
    graph: Graph,
    limited: bool,
    queue: Vec<Trigger>,
    active: Vec<Note>,
    room: Room,
    cursor: i64,
    frames: i64,
}
impl Mixer {
    pub fn new<'a>(
        events: impl IntoIterator<Item = &'a Event>,
        duration: Fraction,
    ) -> Result<Self, String> {
        let frames = math::frame_count(duration, RATE.into())?;
        if frames == 0 || frames > i64::MAX as u64 {
            return Err("invalid audio frame count".into());
        }
        let mut queue = Vec::new();
        let mut buses = Vec::new();
        for event in events {
            event.voice.validate_controls()?;
            let bus = Graph::register(&mut buses, &event.voice.route)?;
            Trigger::schedule(event, duration, &mut queue, bus)?;
        }
        queue.sort_by_key(|e| std::cmp::Reverse(e.first));
        Ok(Self {
            graph: Graph::new(&buses)?,
            limited: true,
            queue,
            active: Vec::new(),
            room: Room::default(),
            cursor: 0,
            frames: frames as i64,
        })
    }

    pub fn unlimited(mut self) -> Self {
        self.limited = false;
        self
    }
    pub fn stem(mut self, name: &str) -> Result<Self, String> {
        self.graph.select(name)?;
        Ok(self)
    }
    /// Sequential pull. Rendering is independent of the host's buffer size.
    pub fn render(&mut self, output: &mut [Stereo]) -> Result<usize, String> {
        let count = output.len().min((self.frames - self.cursor) as usize);
        for frame in &mut output[..count] {
            while self.queue.last().is_some_and(|e| e.first <= self.cursor) {
                if self.active.len() >= 512 {
                    return Err("audio exceeds 512 simultaneous voices".into());
                }
                let mut note = Note::new(self.queue.pop().unwrap())?;
                note.strike(self.active.iter_mut().map(|n| (n, self.cursor)));
                self.active.push(note);
            }
            self.graph.clear();
            let mut send = [0.; 2];
            self.active.retain_mut(|note| {
                note.mix(self.cursor, &mut self.graph.inputs[note.bus()], &mut send)
            });
            let dry = self.graph.process(self.cursor, self.frames, &mut send)?;
            if dry.into_iter().chain(send).any(|x| !x.is_finite()) {
                return Err("audio processor overflow, reduce resonance or gain".into());
            }
            *frame = self.room.mix(dry, send, self.frames - self.cursor);
            self.cursor += 1;
        }
        if self.limited {
            limit(output[..count].as_flattened_mut());
        }
        Ok(count)
    }
}

/// A prepared note for a live controller. Build the physical model off the output thread.
pub struct LiveNote {
    notes: Vec<Note>,
    cursor: i64,
}
impl LiveNote {
    pub fn new(voices: impl Iterator<Item = Arc<Voice>>) -> Result<Self, String> {
        Ok(Self {
            notes: voices.map(Note::held).collect::<Result<_, _>>()?,
            cursor: 0,
        })
    }
    pub fn release(&mut self) {
        for note in &mut self.notes {
            note.release(self.cursor);
        }
    }
}

/// One room for all keys. Input and output use the same sample clock as the score.
#[derive(Default)]
pub struct Ensemble {
    room: Room,
    active: Vec<(u64, LiveNote)>,
}
impl Ensemble {
    pub fn start(&mut self, key: u64, mut note: LiveNote) {
        self.stop(key);
        for n in &mut note.notes {
            n.strike(self.active.iter_mut().flat_map(|(_, other)| {
                let at = other.cursor;
                other.notes.iter_mut().map(move |old| (old, at))
            }));
        }
        if self.active.len() >= 64 {
            self.active.remove(0);
        }
        self.active.push((key, note));
    }
    pub fn stop(&mut self, key: u64) {
        for (id, note) in &mut self.active {
            if key == *id {
                for n in &mut note.notes {
                    if !n.percussion() {
                        n.release(note.cursor)
                    }
                }
            }
        }
    }
    pub fn release_all(&mut self) {
        for (_, note) in &mut self.active {
            note.release();
        }
    }
    pub fn frame(&mut self) -> Stereo {
        let mut dry = [0.; 2];
        let mut send = [0.; 2];
        self.active.retain_mut(|(_, key)| {
            key.notes
                .retain_mut(|note| note.mix(key.cursor, &mut dry, &mut send));
            key.cursor += 1;
            !key.notes.is_empty()
        });
        let mut output = self.room.mix(dry, send, i64::MAX);
        limit(&mut output);
        output
    }
}
