//! Ebi and piano-roll sources share one continuous, seekable 48 kHz renderer.
use super::project::{
    AudioItem, AudioSource, KeyboardNote, KeyboardSound, Project, ProjectSources, Time,
};
use ebi_core::{
    Fraction,
    audio::{Event, Mixer, RATE, Source, Stereo, Voice},
    math::audio::physical::{Driver, Instrument, Vowel, bore_length, frequency},
};
use std::sync::Arc;

pub(super) fn voices(
    sound: KeyboardSound,
    note: &KeyboardNote,
) -> impl Iterator<Item = Arc<Voice>> {
    use KeyboardSound::*;
    let level = f32::from(note.velocity.min(127)) / 127.;
    let velocity = f64::from(level);
    let pitch = f32::from(note.pitch.min(127));
    let ms = |value: u64| Fraction::new(value, 1000u64);
    let seed = note.id.as_u128() as u32;

    let (driver, gain, attack, release) = match sound {
        Drums => (Driver::Strike(note.pitch), 0.42, 0, 8),
        Piano => (Driver::Hammer, 0.19, 3, 185),
        Guitar => (Driver::Pick, 0.26, 1, 140),
        Bow => (Driver::Bow, 0.085, 36, 130),
        Flute => (Driver::Jet, 0.54, 29, 85),
        Clarinet => (Driver::Reed, 0.56, 21, 70),
        Horn => (Driver::Lip, 0.20, 32, 100),
        Voice => (Driver::Vocal(Vowel::A, Vowel::A), 0.32, 38, 110),
    };
    // One wound bass string, two in the tenor and three in the treble.
    let offsets: &[f32] = match sound {
        Piano if pitch >= 48. => &[0., -0.029, 0.034],
        Piano if pitch >= 32. => &[-0.016, 0.016],
        _ => &[0.],
    };
    offsets.iter().enumerate().map(move |(index, &offset)| {
        let source = {
            let reference_hz = frequency(f64::from(pitch));
            let mut params: Box<[_]> = driver.parameters().iter().map(|p| p.default).collect();
            match sound {
                Drums => params[0] = velocity,
                Piano => params[..6].copy_from_slice(&[
                    0.16,
                    0.275,
                    0.00016,
                    1.15 + reference_hz * 0.001,
                    0.36,
                    0.19 + 0.41 * velocity,
                ]),
                Guitar => params[..6].copy_from_slice(&[
                    0.16,
                    0.31,
                    0.00009,
                    1.78,
                    0.26,
                    0.38 + 0.5 * velocity,
                ]),
                Flute | Clarinet | Horn => {
                    params[6] = bore_length(driver, reference_hz);
                    params[0] = 0.65 + 0.23 * velocity;
                }
                _ => {}
            }
            if matches!(sound, Piano | Guitar | Bow) {
                params[6] = if sound == Piano { 0.19 } else { 0.062 };
                params[8] = if sound == Piano {
                    0.55 - 0.41 * velocity
                } else {
                    0.05
                };
            }
            Source::Physical(Instrument {
                driver,
                studio: false,
                params,
                reference_hz,
                holes: Arc::from([]),
                articulation: None,
                motion: None,
            })
        };
        Arc::new(ebi_core::audio::Voice {
            route: Box::default(),
            source,
            pitch: if sound == Drums { 69. } else { pitch + offset },
            pan: (note.pan + offset * 8.).clamp(-1., 1.),
            gain: if sound == Drums {
                gain
            } else {
                gain * level.sqrt() * level / (offsets.len() as f32).sqrt()
            },
            attack: ms(attack),
            decay: ms(90),
            sustain: 0.94,
            release: ms(release),
            cutoff: 6500. + level * 10500.,
            send: 0.19,
            seed: seed.wrapping_add(index as u32),
            vibrato: if matches!(sound, Bow | Voice) {
                0.065
            } else {
                0.
            },
            rate: 5.2,
            effects: Box::default(),
            fm_curve: None,
            bend: 0.,
            pitch_curve: None,
            gain_curve: None,
            glide: None,
            drive: 0.,
            width: 0.5,
            damping: 0.,
            fm: 0.,
            ratio: 1.,
        })
    })
}

fn events(project: &Project, item: &AudioItem) -> Result<Vec<Event>, String> {
    match &item.source {
        AudioSource::Keyboard(k) => {
            let mut events = Vec::new();
            for note in &k.notes {
                for voice in voices(k.sound, note) {
                    events.push(Event {
                        start: k.time(note.start).seconds,
                        duration: if let Some(key) = voice.source.drum_key() {
                            Fraction::new(u64::from(super::drum::tail(key)), 1000u64)
                        } else {
                            k.time(note.length.max(1)).seconds + voice.release
                        },
                        voice,
                        clip: None,
                        cycle: None,
                    });
                }
            }
            Ok(events)
        }
        AudioSource::Ebi(settings) => {
            if let Some(prepared) = settings.prepared_export::<ebi_lang::Prepared>()? {
                return Ok(prepared.animation.audio.iter().cloned().collect());
            }
            let mut engine = ebi_lang::Engine::default();
            engine.viewport.width = project.canvas_size.width;
            engine.viewport.height = project.canvas_size.height;
            engine.viewport.rate = project.fps;
            engine.available_duration = Some(item.source_duration.seconds);
            let mut prepare = |path: &str, sources: &dyn ebi_lang::Sources| {
                engine
                    .prepare_json(path, sources, &settings.parameters)
                    .map(|p| p.animation.audio.iter().cloned().collect())
                    .map_err(|e| e.to_string())
            };
            if let Some(path) = &settings.project_file {
                let (_, sources) = shrimply_media_import::project_ebi_source(project, path)?;
                return prepare(path, &sources);
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let path = item.file.path();
                let sources =
                    ebi_lang::FileSources::new(path.parent().ok_or("missing Ebi folder")?)?;
                prepare(
                    path.file_name()
                        .and_then(|p| p.to_str())
                        .ok_or("missing Ebi entry")?,
                    &sources,
                )
            }
            #[cfg(target_arch = "wasm32")]
            Err("Ebi audio needs a project file".into())
        }
        _ => unreachable!(),
    }
}

const BLOCK: usize = 2048;
pub(super) struct Score {
    source: AudioSource,
    project: Option<(
        ProjectSources,
        super::project::CanvasSize,
        Fraction,
        std::path::PathBuf,
    )>,
    duration: Time,
    events: Vec<Event>,
    mixer: Mixer,
    block: Box<[Stereo]>,
    next: u64,
}
impl Score {
    pub fn matches(&self, project: &Project, item: &AudioItem) -> bool {
        self.duration == item.source_duration
            && match (&self.source, &item.source) {
                (AudioSource::Keyboard(a), AudioSource::Keyboard(b)) => {
                    a.sound == b.sound && a.bpm == b.bpm && a.notes == b.notes
                }
                (AudioSource::Ebi(a), AudioSource::Ebi(b)) => {
                    a.project_file == b.project_file
                        && a.parameters == b.parameters
                        && self.project.as_ref().is_some_and(|(s, size, fps, path)| {
                            *size == project.canvas_size
                                && *fps == project.fps
                                && path == item.file.path()
                                && *s == project.project_sources()
                        })
                }
                _ => false,
            }
    }
    pub fn new(project: &Project, item: &AudioItem) -> Result<Self, String> {
        let duration = item.source_duration;
        let events = events(project, item)?;
        Ok(Self {
            mixer: Mixer::new(&events, duration.seconds)?,
            events,
            duration,
            project: matches!(item.source, AudioSource::Ebi(_)).then(|| {
                (
                    project.project_sources(),
                    project.canvas_size,
                    project.fps,
                    item.file.path().into(),
                )
            }),
            source: item.source.clone(),
            block: vec![[0.; 2]; BLOCK + 1].into_boxed_slice(),
            next: 0,
        })
    }
    fn sample(&mut self, index: u64) -> Result<Stereo, String> {
        // Keep one frame of overlap so interpolation across callbacks never forces a seek.
        if index + BLOCK as u64 + 1 < self.next {
            self.mixer = Mixer::new(&self.events, self.duration.seconds)?;
            self.next = 0;
        }
        while index >= self.next {
            self.block[0] = self.block[BLOCK];
            let used = self.mixer.render(&mut self.block[1..])?;
            self.block[used + 1..].fill([0.; 2]);
            self.next += BLOCK as u64;
        }
        Ok(self.block[(index + BLOCK as u64 + 1 - self.next) as usize])
    }
    pub fn read(&mut self, start: u64, samples: &mut [f32], rate: u32) -> Result<(), String> {
        let rate = u64::from(rate);
        for (i, dst) in samples.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let scaled = (start + i as u64) * u64::from(RATE);
            let index = scaled / rate;
            *dst = self.sample(index)?;
            if !scaled.is_multiple_of(rate) {
                let next = self.sample(index + 1)?;
                let t = (scaled % rate) as f32 / rate as f32;
                for c in 0..2 {
                    dst[c] += (next[c] - dst[c]) * t;
                }
            }
        }
        Ok(())
    }
}
