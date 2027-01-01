//! Live keys. Open device ports only while the piano roll owns the audition session.
use super::{
    project::{KeyboardNote, KeyboardSound},
    score::voices,
};
use cpal::{
    FromSample, SizedSample,
    traits::{DeviceTrait, StreamTrait},
};
use ebi_core::audio::{Ensemble, LiveNote, RATE};
use std::sync::{
    Arc, Mutex,
    mpsc::{self, Receiver, Sender},
};

enum Message {
    Record,
    Finish(Sender<Vec<Recorded>>),
    Key {
        at: std::time::Instant,
        port: u32,
        status: u8,
        key: u8,
        value: u8,
        preview: Option<KeyboardNote>,
    },
    Sound(KeyboardSound),
    Disconnect(u32),
    Silence,
    Quit,
}
enum Gate {
    Start(u64, LiveNote),
    Stop(u64),
    Silence,
}

// Capture MIDI and typing keys on the controller worker, never in CPAL.
#[derive(Default)]
struct Take {
    down: hashbrown::HashMap<u64, usize>,
    notes: Vec<Recorded>,
}
pub struct Recorded {
    pub note: KeyboardNote,
    pub start: std::time::Instant,
    pub end: Option<std::time::Instant>,
}
impl Take {
    fn stop(&mut self, id: u64, now: std::time::Instant) {
        if let Some(i) = self.down.remove(&id) {
            self.notes[i].end = Some(now)
        }
    }
    fn close(&mut self, now: std::time::Instant) {
        for (_, i) in self.down.drain() {
            self.notes[i].end = Some(now)
        }
    }
}
pub struct Audition {
    input: Sender<Message>,
    held: Arc<Mutex<[u64; 2]>>,
    _stream: cpal::Stream,
}
impl Drop for Audition {
    fn drop(&mut self) {
        let _ = self.input.send(Message::Quit);
    }
}
impl Audition {
    pub fn open(
        sound: KeyboardSound,
        wake: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Result<Self, String> {
        let (_, device, output) = super::device::default_output()?;
        let (tx, rx) = mpsc::channel();
        let config = output.config();
        let stream = match output.sample_format() {
            cpal::SampleFormat::F32 => build::<f32>(&device, config, rx),
            cpal::SampleFormat::I16 => build::<i16>(&device, config, rx),
            cpal::SampleFormat::I32 => build::<i32>(&device, config, rx),
            cpal::SampleFormat::U16 => build::<u16>(&device, config, rx),
            format => Err(format!("Unsupported output format {format:?}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        let (input, commands) = mpsc::channel();
        let held = Arc::new(Mutex::new([0; 2]));
        let levels = held.clone();

        let controller = input.clone();
        std::thread::Builder::new()
            .name("keyboard".into())
            .spawn(move || {
                let _controller = controller;
                #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
                let mut ports = midi::Ports::default();
                let mut sound = sound;
                let mut recording = None::<Take>;
                let mut keys = hashbrown::HashMap::<u64, bool>::new();
                let mut pedal = hashbrown::HashSet::new();
                loop {
                    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
                    ports.refresh(&_controller);
                    let message = match commands.recv_timeout(std::time::Duration::from_secs(1)) {
                        Ok(m) => m,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(_) => continue,
                    };
                    let now = match &message {
                        Message::Key { at, .. } => *at,
                        _ => std::time::Instant::now(),
                    };
                    let take = &mut recording;
                    let mut stop = |id| {
                        if let Some(t) = take {
                            t.stop(id, now)
                        }
                        let _ = tx.send(Gate::Stop(id));
                    };
                    match message {
                        Message::Quit => break,
                        Message::Record => {
                            recording = Some(Take::default());
                            continue;
                        }
                        Message::Finish(sender) => {
                            let _ =
                                sender.send(recording.take().map_or_else(Vec::new, |t| t.notes));
                            continue;
                        }
                        Message::Sound(s) => {
                            sound = s;
                            continue;
                        }
                        Message::Silence => {
                            if let Some(t) = take {
                                t.close(now)
                            }
                            keys.clear();
                            pedal.clear();
                            let _ = tx.send(Gate::Silence);
                        }
                        Message::Disconnect(port) => {
                            pedal.retain(|channel| *channel >> 4 != u64::from(port));
                            keys.retain(|&id, _| {
                                if id >> 12 != u64::from(port) {
                                    return true;
                                }
                                stop(id);
                                false
                            });
                        }
                        Message::Key {
                            at: _,
                            port,
                            status,
                            key,
                            value,
                            preview,
                        } => {
                            let channel = (u64::from(port) << 4) | u64::from(status & 15);
                            let id = (channel << 8) | u64::from(key);
                            match status & 0xf0 {
                                0x90 if value != 0 => {
                                    let note =
                                        preview.unwrap_or_else(|| KeyboardNote::new(key, value));
                                    if let Some(t) = take {
                                        t.stop(id, now);
                                        t.down.insert(id, t.notes.len());
                                        t.notes.push(Recorded {
                                            note: note.clone(),
                                            start: now,
                                            end: None,
                                        });
                                    }
                                    if let Ok(note) = LiveNote::new(voices(sound, &note)) {
                                        keys.insert(id, true);
                                        let _ = tx.send(Gate::Start(id, note));
                                    }
                                }
                                0x80 | 0x90 => {
                                    if pedal.contains(&channel) {
                                        if let Some(down) = keys.get_mut(&id) {
                                            *down = false;
                                        }
                                    } else {
                                        keys.remove(&id);
                                        stop(id);
                                    }
                                }
                                0xb0 if key == 64 && value >= 64 => {
                                    pedal.insert(channel);
                                }
                                0xb0 if matches!(key, 64 | 120 | 121 | 123) => {
                                    pedal.remove(&channel);
                                    keys.retain(|&id, down| {
                                        if id >> 8 != channel || *down && matches!(key, 64 | 121) {
                                            return true;
                                        }
                                        stop(id);
                                        false
                                    });
                                }
                                _ => continue,
                            }
                        }
                    }

                    let mut active = [0; 2];
                    for id in keys.keys() {
                        let i = (id & 127) as usize;
                        active[i / 64] |= 1 << (i % 64);
                    }
                    *levels.lock().unwrap() = active;
                    if let Some(wake) = &wake {
                        wake();
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            input,
            held,
            _stream: stream,
        })
    }
    pub fn record(&self) {
        let _ = self.input.send(Message::Record);
    }
    pub fn finish(&self) -> Vec<Recorded> {
        let (tx, rx) = mpsc::channel();
        let _ = self.input.send(Message::Finish(tx));
        rx.recv().unwrap_or_default()
    }
    pub fn held(&self) -> [u64; 2] {
        *self.held.lock().unwrap()
    }
    pub fn sound(&self, sound: KeyboardSound) {
        let _ = self.input.send(Message::Sound(sound));
    }
    pub fn silence(&self) {
        let _ = self.input.send(Message::Silence);
    }
    pub fn key(&self, key: u8, velocity: u8, pointer: bool, preview: Option<&KeyboardNote>) {
        let _ = self.input.send(Message::Key {
            at: std::time::Instant::now(),
            port: 0,
            status: 0x90 | u8::from(pointer),
            key,
            value: velocity,
            preview: preview.map(|note| KeyboardNote {
                pitch: key,
                ..note.clone()
            }),
        });
    }
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    rx: Receiver<Gate>,
) -> Result<cpal::Stream, String> {
    let mut synth = Ensemble::default();
    let mut previous = [0.; 2];
    let mut next = [0.; 2];
    let mut phase = 0;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                for message in rx.try_iter() {
                    match message {
                        Gate::Start(k, n) => synth.start(k, n),
                        Gate::Stop(k) => synth.stop(k),
                        Gate::Silence => synth.release_all(),
                    }
                }
                for frame in data.chunks_exact_mut(config.channels as usize) {
                    while phase >= config.sample_rate {
                        previous = next;
                        next = synth.frame();
                        phase -= config.sample_rate;
                    }
                    let t = phase as f32 / config.sample_rate as f32;
                    for (i, dst) in frame.iter_mut().enumerate() {
                        let c = i % 2;
                        *dst = T::from_sample(previous[c] + (next[c] - previous[c]) * t);
                    }
                    phase += RATE;
                }
            },
            |e| tracing::warn!("Keyboard audio: {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
mod midi {
    use super::*;
    use midir::{MidiInput, MidiInputConnection};
    use std::time::{Duration, Instant};
    #[derive(Default)]
    pub(super) struct Ports {
        connections: hashbrown::HashMap<String, (u32, MidiInputConnection<()>)>,
        checked: Option<Instant>,
        last: u32,
    }
    impl Ports {
        pub(super) fn refresh(&mut self, sender: &Sender<Message>) {
            if self
                .checked
                .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
            {
                return;
            }
            self.checked = Some(Instant::now());
            let Ok(input) = MidiInput::new("Shrimply") else {
                return;
            };
            let ports = input.ports();
            self.connections.retain(|id, (port, _)| {
                if ports.iter().any(|p| p.id() == *id) {
                    return true;
                }
                let _ = sender.send(Message::Disconnect(*port));
                false
            });
            for p in ports {
                if self.connections.contains_key(&p.id()) {
                    continue;
                }
                let Ok(reader) = MidiInput::new("Shrimply") else {
                    continue;
                };
                self.last += 1;
                let port = self.last;
                let sender = sender.clone();
                match reader.connect(
                    &p,
                    "Piano roll",
                    move |_, bytes, _| {
                        if let &[status, key, value] = bytes
                            && matches!(status & 0xf0, 0x80 | 0x90 | 0xb0)
                            && key < 128
                            && value < 128
                        {
                            let _ = sender.send(Message::Key {
                                at: std::time::Instant::now(),
                                port,
                                status,
                                key,
                                value,
                                preview: None,
                            });
                        }
                    },
                    (),
                ) {
                    Ok(connection) => {
                        self.connections.insert(p.id(), (port, connection));
                    }
                    Err(e) => tracing::warn!("MIDI input: {e}"),
                }
            }
        }
    }
}
