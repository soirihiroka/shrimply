//! Ebi and piano-roll sources share one continuous, seekable 48 kHz renderer.
use super::project::{
    AudioItem, AudioSource, ItemAddress, Keyboard, KeyboardNote, KeyboardSound, Project, Time,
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
    let ms = |value: u16| Fraction::new(u64::from(value), 1000u64);
    let seed = note.id.as_u128() as u32;
    let (attack, release) = note.envelope_ms(sound);
    let (driver, gain) = match sound {
        Drums => (Driver::Strike(note.pitch), 0.42),
        Piano => (Driver::Hammer, 0.19),
        Guitar => (Driver::Pick, 0.26),
        Bow => (Driver::Bow, 0.085),
        Flute => (Driver::Jet, 0.54),
        Clarinet => (Driver::Reed, 0.56),
        Horn => (Driver::Lip, 0.20),
        Voice => (Driver::Vocal(Vowel::A, Vowel::A), 0.32),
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

fn duration(k: &Keyboard, note: &KeyboardNote) -> Time {
    if k.sound == KeyboardSound::Drums {
        return Time::from_fraction(i64::from(super::drum::tail(note.pitch)), 1000);
    }
    let (_, release) = note.envelope_ms(k.sound);
    k.time(note.length.max(1))
        .saturating_add(Time::from_fraction(i64::from(release), 1000))
}

/// Before collision resolution, notes are edited in place or appended.
/// Return true if the held notes need a separate track. A release alone
/// can be clipped by the next item without moving the performance.
pub fn extend_keyboard(project: &Project, address: &ItemAddress, item: &mut AudioItem) -> bool {
    let Some(previous) = project.audio_item(address) else {
        return false;
    };
    let (AudioSource::Keyboard(old), AudioSource::Keyboard(k)) = (&previous.source, &item.source)
    else {
        return false;
    };
    let visible_end = item
        .time_offset
        .saturating_add(item.end.saturating_sub(item.start));
    let mut held = Time::ZERO;
    let mut audible = Time::ZERO;
    for (index, n) in k.notes.iter().enumerate() {
        let end = n.start.saturating_add(n.length);
        if let Some(before) = old.notes.get(index)
            && before.id == n.id
            && before.start == n.start
            && before.length == n.length
        {
            // Keep trimmed source material hidden when editing the envelope or tempo.
            if (k.bpm == old.bpm && n.release_ms == before.release_ms)
                || old.time(end) > visible_end
                || old.time(end) <= item.time_offset
            {
                continue;
            }
        }
        held = held.max(k.time(end));
        audible = audible.max(k.time(n.start).saturating_add(duration(k, n)));
    }
    let end = held.max(audible);
    item.source_duration = item.source_duration.max(end);
    let timeline = |t: Time| {
        item.start
            .saturating_add(t.saturating_sub(item.time_offset))
    };
    let required = timeline(end);
    if required <= item.end {
        return false;
    }
    let fps = project.fps;
    item.end = panko_core::time_from_frame(required.as_frame_ceil(fps), fps)
        .expect("keyboard end must fit the project frame grid");
    if let Some(next) = project
        .track(&address.track())
        .and_then(|track| track.items().find(|other| other.times().0 > item.start))
        .map(|other| other.times().0)
    {
        if timeline(held) > next {
            return true;
        }
        item.end = item.end.min(next);
    }
    false
}

fn events(project: &Project, item: &AudioItem) -> Result<Vec<Event>, String> {
    match &item.source {
        AudioSource::Keyboard(k) => {
            let mut events = Vec::new();
            for note in &k.notes {
                let duration = duration(k, note).seconds;
                for voice in voices(k.sound, note) {
                    events.push(Event {
                        start: k.time(note.start).seconds,
                        duration,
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
    pub(super) duration: Time,
    events: Vec<Event>,
    mixer: Mixer,
    block: Box<[Stereo]>,
    next: u64,
}
impl Score {
    pub fn new(project: &Project, item: &AudioItem) -> Result<Self, String> {
        let duration = item.source_duration;
        let events = events(project, item)?;
        Ok(Self {
            mixer: Mixer::new(&events, duration.seconds)?,
            events,
            duration,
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
