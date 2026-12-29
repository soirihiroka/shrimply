//! Resolve named audio and sidechain edges once. Channel zero is the master.
use super::rack::Processor;
use crate::audio::{Bus, Effect, Stereo};

struct Channel {
    name: Box<str>,
    id: usize,
    effects: Box<[Processor]>,
    output: usize,
    aux: usize,
    send: f32,
    key: Option<usize>,
}
pub(crate) struct Graph {
    pub inputs: Vec<Stereo>,
    channels: Vec<Channel>,
    stem: Option<usize>,
}
impl Graph {
    pub fn register<'a>(buses: &mut Vec<&'a Bus>, route: &'a [Bus]) -> Result<usize, String> {
        let mut input = 0;
        for b in route {
            let id = if let Some(i) = buses.iter().position(|other| other.name == b.name) {
                let old = buses[i];
                if !std::ptr::eq(old, b)
                    && (old.output != b.output
                        || old.aux != b.aux
                        || old.sidechain != b.sidechain
                        || old.send != b.send
                        || old.effects.len() != b.effects.len()
                        || !old
                            .effects
                            .iter()
                            .zip(&b.effects)
                            .all(|(x, y)| match (x, y) {
                                (
                                    Effect::Convolution {
                                        revision: a,
                                        impulse: l,
                                        mix: m,
                                    },
                                    Effect::Convolution {
                                        revision: b,
                                        impulse: r,
                                        mix: n,
                                    },
                                ) => a == b && m == n && (std::sync::Arc::ptr_eq(l, r) || l == r),
                                _ => x == y,
                            }))
                {
                    return Err(format!("conflicting definitions for bus {}", b.name));
                }
                i + 1
            } else {
                if buses.len() >= 64 {
                    return Err("at most 64 audio buses".into());
                }
                buses.push(b);
                buses.len()
            };
            if input == 0 {
                input = id
            }
        }
        Ok(input)
    }
    pub fn new(buses: &[&Bus]) -> Result<Self, String> {
        let resolve = |s: &str| {
            if s.is_empty() {
                Ok(0)
            } else {
                buses
                    .iter()
                    .position(|b| b.name.as_ref() == s)
                    .map(|i| i + 1)
                    .ok_or_else(|| format!("unknown audio bus {s}"))
            }
        };
        let total = buses
            .iter()
            .flat_map(|b| b.effects.iter())
            .map(|fx| match fx {
                Effect::Convolution { impulse, .. } => impulse.len(),
                _ => 0,
            })
            .sum::<usize>();
        if total > crate::audio::RATE as usize * 12 {
            return Err("bus impulses exceed 12 seconds in total".into());
        }
        let mut pending = Vec::new();
        for (i, b) in buses.iter().enumerate() {
            let key = (!b.sidechain.is_empty())
                .then(|| resolve(&b.sidechain))
                .transpose()?;
            if key.is_some()
                && !b
                    .effects
                    .iter()
                    .any(|e| matches!(e, Effect::Compressor { .. }))
            {
                return Err("a sidechain needs a compressor".into());
            }
            pending.push(Channel {
                name: b.name.clone(),
                id: i + 1,
                effects: b
                    .effects
                    .iter()
                    .map(Processor::new)
                    .collect::<Result<_, _>>()?,
                output: resolve(&b.output)?,
                aux: resolve(&b.aux)?,
                send: b.send,
                key,
            });
        }
        let mut channels = Vec::new();
        while !pending.is_empty() {
            let ready = pending
                .iter()
                .position(|b| {
                    !pending
                        .iter()
                        .any(|p| p.output == b.id || p.aux == b.id || b.key == Some(p.id))
                })
                .ok_or("audio bus feedback cycle")?;
            channels.push(pending.remove(ready));
        }
        Ok(Self {
            inputs: vec![[0.; 2]; buses.len() + 1],
            channels,
            stem: None,
        })
    }
    pub fn select(&mut self, name: &str) -> Result<(), String> {
        self.stem = Some(
            self.channels
                .iter()
                .find(|b| b.name.as_ref() == name)
                .ok_or_else(|| format!("unknown stem {name}"))?
                .id,
        );
        Ok(())
    }
    pub fn clear(&mut self) {
        self.inputs.fill([0.; 2])
    }
    pub fn process(
        &mut self,
        index: i64,
        frames: i64,
        room: &mut Stereo,
    ) -> Result<Stereo, String> {
        for b in &mut self.channels {
            let mut y = self.inputs[b.id];
            let key = b.key.map(|k| self.inputs[k]);
            for p in &mut b.effects {
                y = p.process(y, index, (frames - 1).max(1), key);
            }
            if y.iter().any(|x| !x.is_finite()) {
                return Err(format!("audio overflow in bus {}", b.name));
            }
            self.inputs[b.id] = y;
            for (i, x) in y.into_iter().enumerate() {
                self.inputs[b.output][i] += x;
                if b.aux != 0 {
                    self.inputs[b.aux][i] += x * b.send;
                }
            }
        }
        if self.stem.is_some() {
            *room = [0.; 2]
        }
        Ok(self.inputs[self.stem.unwrap_or(0)])
    }
}
