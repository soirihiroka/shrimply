use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

use df::tract::{DfParams, DfTract, RuntimeParams};
use ndarray::Array2;
use shrimply_audio_modifiers::{DenoiseModifier, dsp::FrameClock};
use shrimply_project_document::project::Time;

use super::{CHANNELS, for_each_frame, lerp};

// Tract releases per-thread packed matrices when a session is dropped.
// Keep the pristine plan out of thread-local teardown and clone for each clip.
static DEEP_FILTER_TEMPLATE: OnceLock<Result<Mutex<DfTract>, String>> = OnceLock::new();

fn build_model(params: DfParams) -> Result<DfTract, String> {
    DfTract::new(params, &RuntimeParams::default_with_ch(CHANNELS)).map_err(|e| e.to_string())
}

#[cfg(target_arch = "wasm32")]
pub fn needs_model(project: &crate::project::Project) -> bool {
    use shrimply_audio_modifiers::{AudioModifierEffect, DenoiseEngine};
    project.all_audio_tracks().filter(|track| track.enabled)
        .flat_map(|track| &track.items).filter(|item|item.enabled)
        .flat_map(|item| &item.modifiers)
        .any(|m| m.enabled && matches!(&m.effect,AudioModifierEffect::Denoise(v) if matches!(v.engine,DenoiseEngine::DeepFilterNet)))
}

#[cfg(target_arch = "wasm32")]
pub fn load_model(bytes: &[u8]) -> Result<(), String> {
    let model = build_model(DfParams::from_bytes(bytes).map_err(|e| e.to_string())?)?;
    DEEP_FILTER_TEMPLATE.get_or_init(|| Ok(Mutex::new(model)));
    Ok(())
}

struct BlockQueue {
    block_size: usize,
    pending: [Vec<f32>; CHANNELS],
    ready: Vec<[f32; CHANNELS]>,
    ready_pos: usize,
    dry_amount: VecDeque<([f32; CHANNELS], f32)>,
    skip_ready: usize,
}

impl BlockQueue {
    fn new(block_size: usize, skip_ready: usize) -> Self {
        Self {
            block_size,
            pending: std::array::from_fn(|_| Vec::with_capacity(block_size)),
            ready: Vec::with_capacity(block_size),
            ready_pos: 0,
            dry_amount: VecDeque::with_capacity(block_size * 2),
            skip_ready,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn process_blocks<T: Copy>(
        &mut self,
        samples: &mut [f32],
        value: &DenoiseModifier,
        start: Time,
        sr: u32,
        block_param: &mut T,
        mut read_param: impl FnMut(&mut FrameClock) -> T,
        mut process_block: impl FnMut(
            T,
            &[Vec<f32>; CHANNELS],
            &mut Vec<[f32; CHANNELS]>,
        ) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut err = None;
        for_each_frame(samples, start, sr, |clock, ch| {
            if err.is_some() {
                return;
            }
            if self.pending[0].is_empty() {
                *block_param = read_param(clock);
            }
            self.dry_amount
                .push_back((*ch, clock.eval(&value.amount, 0.0, 1.0)));
            for (p, sample) in self.pending.iter_mut().zip(*ch) {
                p.push(sample);
            }
            if self.pending[0].len() == self.block_size {
                self.ready.clear();
                self.ready_pos = 0;
                if let Err(e) = process_block(*block_param, &self.pending, &mut self.ready) {
                    err = Some(e);
                    return;
                }
                self.pending.iter_mut().for_each(Vec::clear);
            }
            let Some(&wet) = self.ready.get(self.ready_pos) else {
                ch.fill(0.0);
                return;
            };
            self.ready_pos += 1;
            if self.skip_ready > 0 {
                self.skip_ready -= 1;
                ch.fill(0.0);
                return;
            }
            let (dry, amount) = self
                .dry_amount
                .pop_front()
                .unwrap_or(([0.0; CHANNELS], 0.0));
            for c in 0..CHANNELS {
                ch[c] = lerp(dry[c], wet[c], amount);
            }
        });
        err.map_or(Ok(()), Err)
    }
}

pub(super) struct RnnoiseState {
    channels: [Box<nnnoiseless::DenoiseState<'static>>; CHANNELS],
    scaled: [f32; nnnoiseless::DenoiseState::FRAME_SIZE],
    output: [[f32; nnnoiseless::DenoiseState::FRAME_SIZE]; CHANNELS],
    queue: BlockQueue,
}

impl RnnoiseState {
    pub(super) fn new() -> Self {
        Self {
            channels: std::array::from_fn(|_| nnnoiseless::DenoiseState::new()),
            scaled: [0.0; nnnoiseless::DenoiseState::FRAME_SIZE],
            output: [[0.0; nnnoiseless::DenoiseState::FRAME_SIZE]; CHANNELS],
            queue: BlockQueue::new(nnnoiseless::DenoiseState::FRAME_SIZE, 0),
        }
    }

    pub(super) fn process(
        &mut self,
        samples: &mut [f32],
        value: &DenoiseModifier,
        start: Time,
        sr: u32,
    ) -> Result<(), String> {
        let scale = i16::MAX as f32;
        let inv_scale = scale.recip();
        self.queue.process_blocks(
            samples,
            value,
            start,
            sr,
            &mut (),
            |_| (),
            |(), pending, ready| {
                for c in 0..CHANNELS {
                    for (dst, &src) in self.scaled.iter_mut().zip(&pending[c]) {
                        *dst = src * scale;
                    }
                    self.channels[c].process_frame(&mut self.output[c], &self.scaled);
                }
                ready.extend(
                    self.output[0]
                        .iter()
                        .zip(&self.output[1])
                        .map(|(&l, &r)| [l * inv_scale, r * inv_scale]),
                );
                Ok(())
            },
        )
    }
}

pub(super) struct DeepFilterNetState {
    model: DfTract,
    input: Array2<f32>,
    output: Array2<f32>,
    queue: BlockQueue,
    pending_reduction_db: f32,
}

impl DeepFilterNetState {
    pub(super) fn new(sample_rate: u32) -> Result<Self, String> {
        #[cfg(not(target_arch = "wasm32"))]
        let template =
            DEEP_FILTER_TEMPLATE.get_or_init(|| build_model(DfParams::default()).map(Mutex::new));
        #[cfg(target_arch = "wasm32")]
        let template = DEEP_FILTER_TEMPLATE
            .get()
            .ok_or("DeepFilterNet weights are still loading")?;
        let model = template
            .as_ref()
            .map_err(Clone::clone)?
            .lock()
            .unwrap()
            .clone();
        if model.sr != sample_rate as usize {
            return Err(format!(
                "DeepFilterNet requires {} Hz audio, got {sample_rate} Hz",
                model.sr
            ));
        }
        let hop = model.hop_size;
        let skip = Self::skip_frames(&model);
        Ok(Self {
            model,
            input: Array2::zeros((CHANNELS, hop)),
            output: Array2::zeros((CHANNELS, hop)),
            queue: BlockQueue::new(hop, skip),
            pending_reduction_db: 0.0,
        })
    }

    fn skip_frames(model: &DfTract) -> usize {
        model
            .fft_size
            .saturating_sub(model.hop_size)
            .saturating_add(model.lookahead * model.hop_size)
    }

    pub(super) fn warmup_frames(&self) -> usize {
        self.model.lookahead.saturating_add(1) * self.model.hop_size
    }

    pub(super) fn latency_frames(&self) -> usize {
        Self::skip_frames(&self.model).saturating_add(self.model.hop_size.saturating_sub(1))
    }

    pub(super) fn process(
        &mut self,
        samples: &mut [f32],
        value: &DenoiseModifier,
        start: Time,
        sr: u32,
    ) -> Result<(), String> {
        self.queue.process_blocks(
            samples,
            value,
            start,
            sr,
            &mut self.pending_reduction_db,
            |clock| clock.eval(&value.reduction_db, 0.0, 100.0),
            |reduction_db, pending, ready| {
                for (c, src) in pending.iter().enumerate() {
                    self.input
                        .row_mut(c)
                        .as_slice_mut()
                        .expect("contiguous DeepFilterNet input row")
                        .copy_from_slice(src);
                }
                self.model.set_atten_lim(reduction_db);
                self.model
                    .process(self.input.view(), self.output.view_mut())
                    .map_err(|e| e.to_string())?;
                ready.extend(
                    self.output
                        .row(0)
                        .iter()
                        .copied()
                        .zip(self.output.row(1).iter().copied())
                        .map(|(l, r)| [l, r]),
                );
                Ok(())
            },
        )
    }
}
