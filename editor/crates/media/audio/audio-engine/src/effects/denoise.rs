use std::cell::RefCell;
use std::collections::VecDeque;

use df::tract::{DfParams, DfTract, RuntimeParams};
use ndarray::Array2;
use shrimply_audio_modifiers::DenoiseModifier;
use shrimply_project_document::project::Time;

use super::{CHANNELS, for_each_frame, lerp};

thread_local! {
    static DEEP_FILTER_TEMPLATE: RefCell<Option<Result<DfTract, String>>> = const { RefCell::new(None) };
}

struct BlockQueue {
    block_size: usize,
    pending: [Vec<f32>; CHANNELS],
    ready: [VecDeque<f32>; CHANNELS],
    dry: [VecDeque<f32>; CHANNELS],
    amounts: VecDeque<f32>,
    skip_ready: usize,
}

impl BlockQueue {
    fn new(block_size: usize, skip_ready: usize) -> Self {
        Self {
            block_size,
            pending: std::array::from_fn(|_| Vec::with_capacity(block_size)),
            ready: std::array::from_fn(|_| VecDeque::with_capacity(block_size * 2)),
            dry: std::array::from_fn(|_| VecDeque::with_capacity(block_size * 2)),
            amounts: VecDeque::with_capacity(block_size * 2),
            skip_ready,
        }
    }

    fn push_input(&mut self, ch: [f32; CHANNELS], amount: f32) -> bool {
        self.amounts.push_back(amount);
        for (c, sample) in ch.into_iter().enumerate() {
            self.dry[c].push_back(sample);
            self.pending[c].push(sample);
        }
        self.pending[0].len() == self.block_size
    }

    fn clear_pending(&mut self) {
        for p in &mut self.pending {
            p.clear();
        }
    }

    fn pop_output(&mut self, ch: &mut [f32; CHANNELS]) {
        if self.ready[0].is_empty() {
            ch.fill(0.0);
            return;
        }
        if self.skip_ready > 0 {
            self.skip_ready -= 1;
            for ready in &mut self.ready {
                ready.pop_front();
            }
            ch.fill(0.0);
            return;
        }
        let amount = self.amounts.pop_front().unwrap_or(0.0);
        for (c, sample) in ch.iter_mut().enumerate() {
            let dry = self.dry[c].pop_front().unwrap_or(0.0);
            let wet = self.ready[c].pop_front().unwrap_or(dry);
            *sample = lerp(dry, wet, amount);
        }
    }
}

pub(super) struct RnnoiseState {
    channels: [Box<nnnoiseless::DenoiseState<'static>>; CHANNELS],
    scaled: [f32; nnnoiseless::DenoiseState::FRAME_SIZE],
    output: [f32; nnnoiseless::DenoiseState::FRAME_SIZE],
    queue: BlockQueue,
}

impl RnnoiseState {
    pub(super) fn new() -> Self {
        Self {
            channels: std::array::from_fn(|_| nnnoiseless::DenoiseState::new()),
            scaled: [0.0; nnnoiseless::DenoiseState::FRAME_SIZE],
            output: [0.0; nnnoiseless::DenoiseState::FRAME_SIZE],
            queue: BlockQueue::new(nnnoiseless::DenoiseState::FRAME_SIZE, 0),
        }
    }

    pub(super) fn process(
        &mut self,
        samples: &mut [f32],
        value: &DenoiseModifier,
        start: Time,
        sr: u32,
    ) {
        let scale = i16::MAX as f32;
        for_each_frame(samples, start, sr, |clock, ch| {
            if self
                .queue
                .push_input(*ch, clock.eval(&value.amount, 0.0, 1.0))
            {
                for c in 0..CHANNELS {
                    for (dst, &src) in self.scaled.iter_mut().zip(&self.queue.pending[c]) {
                        *dst = src * scale;
                    }
                    self.channels[c].process_frame(&mut self.output, &self.scaled);
                    self.queue.ready[c].extend(self.output.iter().map(|&s| s / scale));
                }
                self.queue.clear_pending();
            }
            self.queue.pop_output(ch);
        });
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
        let model = DEEP_FILTER_TEMPLATE.with(|template| {
            template
                .borrow_mut()
                .get_or_insert_with(|| {
                    DfTract::new(
                        DfParams::default(),
                        &RuntimeParams::default_with_ch(CHANNELS),
                    )
                    .map_err(|e| e.to_string())
                })
                .clone()
        })?;
        if model.sr != sample_rate as usize {
            return Err(format!(
                "DeepFilterNet requires {} Hz audio, got {sample_rate} Hz",
                model.sr
            ));
        }
        let hop = model.hop_size;
        let skip = model
            .fft_size
            .saturating_sub(hop)
            .saturating_add(model.lookahead * hop);
        Ok(Self {
            model,
            input: Array2::zeros((CHANNELS, hop)),
            output: Array2::zeros((CHANNELS, hop)),
            queue: BlockQueue::new(hop, skip),
            pending_reduction_db: 0.0,
        })
    }

    pub(super) fn warmup_frames(&self) -> usize {
        self.model.lookahead.saturating_add(1) * self.model.hop_size
    }

    pub(super) fn latency_frames(&self) -> usize {
        self.model
            .fft_size
            .saturating_sub(self.model.hop_size)
            .saturating_add(self.model.lookahead * self.model.hop_size)
            .saturating_add(self.model.hop_size.saturating_sub(1))
    }

    pub(super) fn process(
        &mut self,
        samples: &mut [f32],
        value: &DenoiseModifier,
        start: Time,
        sr: u32,
    ) -> Result<(), String> {
        let hop = self.model.hop_size;
        let mut err = None;
        for_each_frame(samples, start, sr, |clock, ch| {
            if err.is_some() {
                return;
            }
            if self.queue.pending[0].is_empty() {
                self.pending_reduction_db = clock.eval(&value.reduction_db, 0.0, 100.0);
            }
            if self
                .queue
                .push_input(*ch, clock.eval(&value.amount, 0.0, 1.0))
            {
                for c in 0..CHANNELS {
                    for i in 0..hop {
                        self.input[[c, i]] = self.queue.pending[c][i];
                    }
                }
                self.model.set_atten_lim(self.pending_reduction_db);
                if let Err(e) = self
                    .model
                    .process(self.input.view(), self.output.view_mut())
                {
                    err = Some(e.to_string());
                    return;
                }
                for c in 0..CHANNELS {
                    self.queue.ready[c].extend(self.output.row(c).iter().copied());
                }
                self.queue.clear_pending();
            }
            self.queue.pop_output(ch);
        });
        err.map_or(Ok(()), Err)
    }
}
