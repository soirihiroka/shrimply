//! Ordered, per-voice effects. The exciter envelope precedes the resonators, so
//! a short pulse can drive a long decay. All state is local to one note.
use super::{SR, TAU, control, frame};
use crate::audio::{Effect, Equalizer, Mode, RATE, Stereo};
use panko_media::audio::{FilterResponse, StateVariableFilter, decibels_to_amplitude as amplitude};
use wide::f32x8;

pub(super) enum Processor {
    Filter {
        filters: [StateVariableFilter; 2],
        cutoff: Option<std::sync::Arc<[f32]>>,
        q: f32,
    },
    Bank {
        groups: Box<[Modes]>,
        mix: f32,
    },
    Echo {
        delay: Box<[Stereo]>,
        cursor: usize,
        feedback: f32,
        mix: f32,
    },
    Ring {
        step: f32,
        phase: f32,
        mix: f32,
    },
    Fold(f32),
    Convolution(Box<super::convolution::Reverb>, f32),
    Compressor {
        threshold: f32,
        slope: f32,
        attack: f32,
        release: f32,
        makeup: f32,
        level: f32,
    },
    Fader {
        scale: Stereo,
        curve: Option<std::sync::Arc<[f32]>>,
    },
    Chorus {
        line: Box<[Stereo]>,
        cursor: usize,
        phase: f32,
        rate: f32,
        depth: f32,
        mix: f32,
    },
}

impl Processor {
    pub(super) fn new(effect: &Effect) -> Result<Self, String> {
        Ok(match effect {
            Effect::Convolution { impulse, mix, .. } => {
                Self::Convolution(Box::new(super::convolution::Reverb::new(impulse)?), *mix)
            }
            Effect::Eq { shape, hz, db, q } => {
                let mode = match shape {
                    Equalizer::Bell => FilterResponse::Bell,
                    Equalizer::HighShelf => FilterResponse::HighShelf,
                    Equalizer::LowShelf => FilterResponse::LowShelf,
                };
                Self::Filter {
                    filters: std::array::from_fn(|_| {
                        StateVariableFilter::new(mode, RATE, *hz, *q, amplitude(*db))
                    }),
                    cutoff: None,
                    q: *q,
                }
            }
            Effect::Compressor {
                threshold,
                ratio,
                attack,
                release,
                makeup,
            } => {
                let coefficient = |d| frame(d).map(|n| 1. - (-1. / n.max(1) as f32).exp());
                Self::Compressor {
                    threshold: amplitude(*threshold),
                    slope: ratio.recip() - 1.,
                    attack: coefficient(*attack)?,
                    release: coefficient(*release)?,
                    makeup: amplitude(*makeup),
                    level: 0.,
                }
            }
            Effect::Fader { gain, pan, curve } => Self::Fader {
                scale: [
                    (1. - pan.max(0.)).sqrt() * gain,
                    (1. + pan.min(0.)).sqrt() * gain,
                ],
                curve: curve.clone(),
            },
            Effect::Chorus { rate, depth, mix } => Self::Chorus {
                line: vec![[0.; 2]; (RATE / 20) as usize].into(),
                cursor: 0,
                phase: 0.,
                rate: *rate / SR,
                depth: *depth * SR / 1000.,
                mix: *mix,
            },
            Effect::Filter {
                high,
                cutoff,
                sweep,
                q,
            } => {
                let mode = if *high {
                    FilterResponse::HighPass
                } else {
                    FilterResponse::LowPass
                };
                Self::Filter {
                    filters: std::array::from_fn(|_| {
                        StateVariableFilter::new(mode, RATE, *cutoff, *q, 1.)
                    }),
                    cutoff: sweep.clone(),
                    q: *q,
                }
            }
            Effect::Bank { modes, mix } => Self::Bank {
                groups: modes.chunks(4).map(Modes::new).collect(),
                mix: *mix,
            },
            Effect::Echo {
                delay,
                feedback,
                mix,
            } => {
                let frames = frame(*delay)?;
                if !(1..=i64::from(RATE)).contains(&frames) {
                    return Err("echo delay must be positive and at most 1s".into());
                }
                Self::Echo {
                    delay: vec![[0.; 2]; frames as usize].into_boxed_slice(),
                    cursor: 0,
                    feedback: *feedback,
                    mix: *mix,
                }
            }
            Effect::Ring { hz, mix } => Self::Ring {
                step: *hz / SR,
                phase: 0.,
                mix: *mix,
            },
            Effect::Fold(drive) => Self::Fold(*drive),
        })
    }
    pub(super) fn process(
        &mut self,
        x: Stereo,
        index: i64,
        span: i64,
        key: Option<Stereo>,
    ) -> Stereo {
        let blend = |y: Stereo, mix: f32| std::array::from_fn(|i| x[i] + mix * (y[i] - x[i]));
        match self {
            Self::Convolution(ir, mix) => blend(ir.tick(x), *mix),
            Self::Compressor {
                threshold,
                slope,
                attack,
                release,
                makeup,
                level,
            } => {
                let [l, r] = key.unwrap_or(x);
                let peak = l.abs().max(r.abs());
                *level += (peak - *level) * if peak > *level { *attack } else { *release };
                let gain = if *level > *threshold {
                    (*level / *threshold).powf(*slope)
                } else {
                    1.
                };
                x.map(|s| s * gain * *makeup)
            }
            Self::Fader { scale, curve } => {
                let gain = curve.as_ref().map_or(1., |c| control(c, index, span));
                std::array::from_fn(|i| x[i] * scale[i] * gain)
            }
            Self::Chorus {
                line,
                cursor,
                phase,
                rate,
                depth,
                mix,
            } => {
                line[*cursor] = x;
                let (l, r) = (*phase * TAU).sin_cos();
                let delayed = std::array::from_fn(|i| {
                    let pos = (*cursor + line.len()) as f32 - (0.012 * SR + *depth * [l, r][i]);
                    let j = pos as usize % line.len();
                    let a = line[j][i];
                    a + (line[(j + 1) % line.len()][i] - a) * pos.fract()
                });
                *cursor = (*cursor + 1) % line.len();
                *phase = (*phase + *rate).fract();
                blend(delayed, *mix)
            }
            Self::Filter { filters, cutoff, q } => {
                if let Some(table) = cutoff
                    && index % 8 == 0
                {
                    let hz = control(table, index, span);
                    for filter in filters.iter_mut() {
                        filter.set_cutoff_q(hz, *q);
                    }
                }
                std::array::from_fn(|i| filters[i].process(x[i]))
            }
            Self::Bank { groups, mix } => {
                let input = f32x8::from_array([x[0], x[1], x[0], x[1], x[0], x[1], x[0], x[1]]);
                let mut sum = f32x8::ZERO;
                for group in groups {
                    sum += group.tick(input);
                }
                let y = sum.to_array();
                blend([y[0] + y[2] + y[4] + y[6], y[1] + y[3] + y[5] + y[7]], *mix)
            }
            Self::Echo {
                delay,
                cursor,
                feedback,
                mix,
            } => {
                let y = delay[*cursor];
                delay[*cursor] = [x[0] + *feedback * y[1], x[1] + *feedback * y[0]];
                *cursor = (*cursor + 1) % delay.len();
                blend(y, *mix)
            }
            Self::Ring { step, phase, mix } => {
                let carrier = (*phase * TAU).cos();
                *phase = (*phase + *step).fract();
                blend(x.map(|s| s * carrier), *mix)
            }
            Self::Fold(drive) => x.map(|s| 1. - ((s * *drive + 1.).rem_euclid(4.) - 2.).abs()),
        }
    }
}

// Four stereo damped oscillators. Complex rotation keeps the tuning stable at
// low frequencies, where two very close poles can lose precision in direct form.
pub(super) struct Modes {
    real: f32x8,
    imag: f32x8,
    cos: f32x8,
    sin: f32x8,
    level: f32x8,
}
impl Modes {
    fn new(modes: &[Mode]) -> Self {
        let mut cos = [0.; 8];
        let mut sin = [0.; 8];
        let mut level = [0.; 8];
        for (i, m) in modes.iter().enumerate() {
            let (s, c) = (TAU * m.hz / SR).sin_cos();
            let radius = 0.001f32.powf(1. / m.decay_frames as f32);
            for j in [i * 2, i * 2 + 1] {
                cos[j] = radius * c;
                sin[j] = radius * s;
                level[j] = m.gain;
            }
        }
        Self {
            real: f32x8::ZERO,
            imag: f32x8::ZERO,
            cos: cos.into(),
            sin: sin.into(),
            level: level.into(),
        }
    }
    fn tick(&mut self, x: f32x8) -> f32x8 {
        let r = self.real + x;
        (self.real, self.imag) = (
            self.cos * r - self.sin * self.imag,
            self.sin * r + self.cos * self.imag,
        );
        self.imag * self.level
    }
}
