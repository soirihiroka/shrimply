//! WebCodecs transport. The baseline receives the original chunks.
//! The GPU grain path clears apply_grain and reuses the compressed tiles.
//! Only the GPU leg stages every output. CPU validation copies the final
//! picture after the timer, like the other software decoders.
use super::{Gpu, Usage, oneshot};
use crate::Packet;
use std::{collections::VecDeque, fmt::Write};
use wasm_bindgen::prelude::*;
use web_time::{Duration, Instant};

#[wasm_bindgen(js_namespace = ff)]
extern "C" {
    fn video(width: u32, height: u32, count: usize) -> JsValue;
    fn chunk(handle: &JsValue, offset: u32, bytes: &[u8], key: bool, index: usize);
    fn submit(handle: &JsValue, offset: u32, last: bool, software: bool);
    async fn receive(handle: &JsValue, offset: u32, last: bool);
    async fn discard(handle: &JsValue);
    async fn stage(handle: &JsValue, buffer: &JsValue) -> JsValue;
    async fn pause(ms: u32);
    fn dispose(handle: &JsValue);
}

const LOOKAHEAD: usize = 16;
const UPLOADS: usize = 4;
const FPS: u64 = 60;

struct Upload {
    buffer: wgpu::Buffer,
    ready: Option<oneshot::Receiver<Result<(), wgpu::BufferAsyncError>>>,
}

pub struct Video {
    handle: JsValue,
    uploads: VecDeque<Upload>,
    queued: usize,
    pub software: bool,
}

impl Video {
    pub fn new(
        gpu: &Gpu,
        data: &[u8],
        packets: &[Packet],
        width: u32,
        height: u32,
        split: bool,
    ) -> Self {
        let handle = video(width, height, if split { packets.len() } else { 0 });
        for (index, packet) in packets.iter().enumerate() {
            let start = packet.offset as usize;
            chunk(
                &handle,
                packet.offset,
                &data[start..start + packet.len as usize],
                index == packet.key,
                index,
            );
        }
        let uploads = (0..UPLOADS)
            .map(|_| Upload {
                buffer: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("I420 upload"),
                    size: gpu.input.size(),
                    usage: Usage::MAP_WRITE | Usage::COPY_SRC,
                    mapped_at_creation: true,
                }),
                ready: None,
            })
            .collect();
        Self {
            handle,
            uploads,
            queued: 0,
            software: false,
        }
    }

    // The last packet triggers a flush even on seeks shorter than the
    // browser's frame delay. A B picture may need a future reference.
    pub async fn next(&mut self, packets: &[Packet]) {
        while self.queued < packets.len().min(LOOKAHEAD) {
            let offset = packets[self.queued].offset;
            self.queued += 1;
            submit(
                &self.handle,
                offset,
                self.queued == packets.len(),
                self.software,
            );
        }
        receive(&self.handle, packets[0].offset, packets.len() == 1).await;
        self.queued -= 1;
    }

    pub async fn upload(&mut self, gpu: &mut Gpu) -> usize {
        let slot = self.uploads.front_mut().unwrap();
        if let Some(ready) = slot.ready.take() {
            ready.await.unwrap().unwrap();
        }
        let grain = stage(&self.handle, slot.buffer.as_webgpu().unwrap().as_ref())
            .await
            .is_truthy();
        slot.buffer.unmap();
        gpu.index ^= 1;
        let dst = if grain {
            &gpu.input
        } else {
            &gpu.frames[gpu.index]
        };
        let size = dst.size();
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&slot.buffer, 0, dst, 0, size);
        if grain {
            gpu.compute(&mut encoder, 0);
        }
        gpu.queue.submit([encoder.finish()]);
        let (tx, rx) = oneshot::channel();
        slot.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Write, move |r| {
                let _ = tx.send(r);
            });
        slot.ready = Some(rx);
        self.uploads.rotate_left(1);
        size as usize
    }

    pub async fn range(
        &mut self,
        gpu: &mut Gpu,
        packets: &[Packet],
        target: Option<usize>,
    ) -> usize {
        let count = target.map_or(packets.len(), |i| i + 1);
        for i in 0..count {
            self.next(&packets[i..]).await;
            if !self.software && target.is_none_or(|t| i == t) {
                self.upload(gpu).await;
            }
        }
        let submitted = count + self.queued;
        if self.queued > 0 {
            discard(&self.handle).await;
            self.queued = 0;
        }
        if !self.software {
            gpu.finish().await;
        }
        submitted
    }

    // Separate 60 Hz delivery test. Hold decoded surfaces until their
    // assigned deadline so faster decoding cannot build an unbounded lead.
    pub async fn paced(&mut self, gpu: &mut Gpu, packets: &[Packet], log: &mut String) {
        let depth = (crate::CHECKPOINT_BUDGET / gpu.frames[0].size() as usize)
            .min(16)
            .min(packets.len());
        let ring: Vec<_> = (0..depth)
            .map(|_| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("playback surface"),
                    size: gpu.frames[0].size(),
                    usage: Usage::STORAGE | Usage::COPY_DST | Usage::COPY_SRC,
                    mapped_at_creation: false,
                })
            })
            .collect();
        let mut ready = Vec::with_capacity(packets.len());
        let start = Instant::now();
        let mut epoch = start;
        let deadline =
            |epoch: Instant, i: usize| epoch + Duration::from_nanos(i as u64 * 1_000_000_000 / FPS);
        for i in 0..packets.len() {
            if i >= depth {
                while let Some(delay) =
                    deadline(epoch, i - depth).checked_duration_since(Instant::now())
                {
                    pause(delay.as_micros().div_ceil(1000) as u32).await;
                }
            }
            self.next(&packets[i..]).await;
            self.upload(gpu).await;
            gpu.copy(&gpu.frames[gpu.index], &ring[i % depth]);
            let (tx, rx) = oneshot::channel();
            gpu.queue.on_submitted_work_done(move || {
                let _ = tx.send(Instant::now());
            });
            ready.push(rx);
            if i + 1 == depth {
                gpu.finish().await;
                epoch = Instant::now();
            }
        }
        writeln!(log, "preroll,{depth},0,{},0", (epoch - start).as_micros()).unwrap();
        for (i, rx) in ready.into_iter().enumerate() {
            let done = rx.await.unwrap();
            writeln!(
                log,
                "ready,1,0,{},{}",
                (done - start).as_micros(),
                (deadline(epoch, i) - start).as_micros()
            )
            .unwrap();
        }
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        dispose(&self.handle);
    }
}
