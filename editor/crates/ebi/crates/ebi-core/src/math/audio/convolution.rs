//! Direct first partition and frequency-domain overlap-add tail.
//! The direct head covers exactly the time needed to collect one FFT block.
use crate::audio::{RATE, Stereo};
use rustfft::{Fft, FftPlanner, num_complex::Complex32};
use std::sync::Arc;

const PART: usize = 256;
const SIZE: usize = PART * 2;
type Block = Box<[Complex32]>;

struct Partition {
    ir: [Block; 2],
    input: [Block; 2],
}
pub(super) struct Reverb {
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    taps: Box<[Stereo]>,
    history: [Stereo; PART],
    partitions: Box<[Partition]>,
    output: [Stereo; SIZE],
    slot: usize,
    pos: usize,
    buffer: Block,
    scratch: Block,
}
impl Reverb {
    pub fn new(impulse: &[Stereo]) -> Result<Self, String> {
        if impulse.is_empty() || impulse.len() > RATE as usize * 6 {
            return Err("invalid impulse response".into());
        }
        let mut planner = FftPlanner::new();
        let forward = planner.plan_fft_forward(SIZE);
        let inverse = planner.plan_fft_inverse(SIZE);
        let block = |n| vec![Complex32::default(); n].into_boxed_slice();
        let mut scratch = block(
            forward
                .get_inplace_scratch_len()
                .max(inverse.get_inplace_scratch_len()),
        );
        let mut chunks = impulse.chunks(PART);
        let taps = chunks.next().unwrap().into();
        let partitions = chunks
            .map(|frames| {
                let ir = std::array::from_fn(|c| {
                    let mut bins = block(SIZE);
                    for (x, frame) in bins.iter_mut().zip(frames) {
                        x.re = frame[c] / SIZE as f32
                    }
                    forward.process_with_scratch(&mut bins, &mut scratch);
                    bins
                });
                Partition {
                    ir,
                    input: std::array::from_fn(|_| block(SIZE)),
                }
            })
            .collect();
        Ok(Self {
            forward,
            inverse,
            taps,
            history: [[0.; 2]; PART],
            partitions,
            output: [[0.; 2]; SIZE],
            slot: 0,
            pos: 0,
            buffer: block(SIZE),
            scratch,
        })
    }
    fn advance(&mut self) {
        let n = self.partitions.len();
        if n == 0 {
            return;
        }
        self.output.copy_within(PART.., 0);
        self.output[PART..].fill([0.; 2]);
        for c in 0..2 {
            let buf = &mut self.partitions[self.slot].input[c];
            buf.fill(Complex32::default());
            for (sample, x) in self.history.iter().zip(buf.iter_mut()) {
                x.re = sample[c]
            }
            self.forward.process_with_scratch(buf, &mut self.scratch);
            self.buffer.fill(Complex32::default());
            for (i, p) in self.partitions.iter().enumerate() {
                let freq = &self.partitions[(self.slot + n - i) % n].input[c];
                for ((out, &x), &h) in self.buffer.iter_mut().zip(freq).zip(&p.ir[c]) {
                    *out += x * h;
                }
            }
            self.inverse
                .process_with_scratch(&mut self.buffer, &mut self.scratch);
            for (out, bin) in self.output.iter_mut().zip(&self.buffer) {
                out[c] += bin.re
            }
        }
        self.slot = (self.slot + 1) % n;
    }
    pub fn tick(&mut self, x: Stereo) -> Stereo {
        self.history[self.pos] = x;
        let mut y = self.output[self.pos];
        for (i, h) in self.taps.iter().enumerate() {
            let v = self.history[(self.pos + PART - i) % PART];
            y[0] += h[0] * v[0];
            y[1] += h[1] * v[1];
        }
        self.pos += 1;
        if self.pos == PART {
            self.pos = 0;
            self.advance()
        }
        y
    }
}
