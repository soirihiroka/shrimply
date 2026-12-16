//! Shared playback and seek engine. All platform-specific data movement
//! is private to front and gpu. Codec crates own indexing and compute kernels.
mod front;
mod gpu;
use bench::digest;
use front::Front;
use gpu::Gpu;
use shrimply_decode_core::{Codec, Packet, Program};
use shrimply_decode_h264::FRAME_NUM_PERIOD;
mod bench;
pub use bench::run;
use web_time::Instant;

const BATCH: usize = 8;
const CHECKPOINT_BUDGET: usize = 128 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq)]
enum Seek {
    Cold,
    Checkpoint,
    Reuse,
}

struct Decoder<'a> {
    parser_key: usize,
    codec: Codec,
    cursor: Option<usize>,
    front: Front<'a>,
    gpu: Option<Gpu>,
    #[cfg(target_arch = "wasm32")]
    overlap: bool,
    #[cfg(target_arch = "wasm32")]
    video: Option<gpu::video::Video>,
    #[cfg(not(target_arch = "wasm32"))]
    arenas: Option<[front::Slot; 2]>,
}

impl Decoder<'_> {
    async fn decode(&mut self, upcoming: &[Packet], reset: bool, feedback: bool) -> usize {
        #[cfg(not(target_arch = "wasm32"))]
        if let (Some(gpu), Some(arenas)) = (&mut self.gpu, &mut self.arenas) {
            arenas[0].decode(&mut self.front, upcoming[0], reset);
            return gpu.submit_slot(&mut arenas[0]);
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(video) = &mut self.video {
            video.next(upcoming).await;
            return video.upload(self.gpu.as_mut().unwrap()).await;
        }
        let size = self.front.decode(upcoming, reset);
        let len = size.unsigned_abs() as usize;
        if let Some(gpu) = &mut self.gpu {
            let feedback = self.codec.needs_feedback() && feedback;
            #[cfg(target_arch = "wasm32")]
            gpu.submit(size < 0, feedback, (&self.front, len));
            #[cfg(not(target_arch = "wasm32"))]
            {
                let input = if self.codec == Codec::Av1 {
                    gpu::Upload::Av1(&self.front)
                } else {
                    gpu::Upload::Packed(self.front.bytes(self.front.capacity))
                };
                gpu.submit(size < 0, feedback, (input, len));
            }
            if feedback {
                gpu.mapped(|bytes| self.front.feedback(bytes)).await;
            }
        }
        len
    }

    async fn output_digest(&mut self, len: usize) -> u64 {
        #[cfg(target_arch = "wasm32")]
        if let Some(video) = &mut self.video
            && video.software
        {
            video.upload(self.gpu.as_mut().unwrap()).await;
        }
        match &self.gpu {
            Some(gpu) => gpu.read(|bytes| digest(bytes)).await,
            None => digest(self.front.pixels(len)),
        }
    }

    async fn range(&mut self, packets: &[Packet], reset: bool, stride: Option<usize>) {
        #[cfg(not(target_arch = "wasm32"))]
        if let (Some(gpu), Some(arenas)) = (&mut self.gpu, &mut self.arenas) {
            gpu.pipeline(&mut self.front, packets, arenas);
            return;
        }
        #[cfg(target_arch = "wasm32")]
        let mut pending = None;
        #[cfg(target_arch = "wasm32")]
        if let Some(video) = &mut self.video {
            video.range(self.gpu.as_mut().unwrap(), packets, None).await;
            return;
        }
        // In cached playback keep dependent pictures on the CPU. The last
        // frame runs the GPU filter without a reference round trip. Upload
        // selected CPU outputs directly into their permanent cache slots.
        let selective = self.codec.needs_feedback() && stride.is_some();
        if selective {
            self.front.configure(true, 0);
        }
        for (batch, group) in packets.chunks(BATCH).enumerate() {
            for (i, &packet) in group.iter().enumerate() {
                let index = batch * BATCH + i;
                let save = stride.is_some_and(|step| {
                    index > packet.key && (index - packet.key).is_multiple_of(step)
                });
                if selective {
                    if index + 1 < packets.len() {
                        self.front.decode(&packets[index..], reset && index == 0);
                        if save {
                            self.gpu
                                .as_mut()
                                .unwrap()
                                .snapshot(index, Some(&mut self.front));
                        }
                        continue;
                    }
                    self.front.configure(false, 0);
                }
                self.decode(
                    &packets[index..],
                    reset && index == 0,
                    index + 1 < packets.len(),
                )
                .await;
                if save {
                    if self.codec == Codec::H264 {
                        self.front.check_checkpoint();
                    }
                    self.gpu.as_mut().unwrap().snapshot(index, None);
                }
            }
            if !self.codec.needs_feedback()
                && let Some(gpu) = &self.gpu
            {
                // Submit one additional batch before waiting for the previous
                // one. The final fence covers every earlier submission.
                #[cfg(target_arch = "wasm32")]
                if self.overlap {
                    if let Some(previous) = pending.replace(gpu.fence()) {
                        previous.await.unwrap();
                    }
                    continue;
                }
                gpu.finish().await;
            }
        }
        if self.codec.needs_feedback()
            && let Some(gpu) = &self.gpu
        {
            gpu.finish().await;
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(last) = pending {
            last.await.unwrap();
        }
    }

    async fn seek(&mut self, packets: &[Packet], target: usize, policy: Seek) -> (usize, u128) {
        let start = Instant::now();
        let key = packets[target].key;
        #[cfg(target_arch = "wasm32")]
        if let Some(video) = &mut self.video {
            let end = if self.codec == Codec::H264 {
                packets.len()
            } else {
                target + 1
            };
            let submitted = video
                .range(
                    self.gpu.as_mut().unwrap(),
                    &packets[key..end],
                    Some(target - key),
                )
                .await;
            return (submitted, start.elapsed().as_micros());
        }
        if self.codec == Codec::H264 && self.gpu.is_none() {
            for i in key..=target {
                self.front.decode(&packets[i..], i == key);
            }
            return (
                target + 1 - key + self.front.queued,
                start.elapsed().as_micros(),
            );
        }
        if self.codec != Codec::H264 && self.gpu.is_some() {
            // Output anchors are exact hits only. For forward playback keep
            // the real FFmpeg reference lists, probabilities and parser live.
            let reuse = policy == Seek::Reuse;
            if policy != Seek::Cold && self.gpu.as_mut().unwrap().restore(target, target).is_some()
            {
                return (0, start.elapsed().as_micros());
            }
            let from = self
                .cursor
                .filter(|i| reuse && (key..target).contains(i))
                .map_or(key, |i| i + 1);
            // Intermediate pictures stay on the CPU. Only the requested
            // picture needs GPU output, and only a live cursor needs feedback.
            // Cold seeks never submit beyond the requested frame. A live
            // cursor keeps the queued pictures for the next forward step.
            let end = if reuse { packets.len() } else { target + 1 };
            let pending = if from == key { 0 } else { self.front.queued };
            if from < target {
                self.front.configure(true, 0);
                for i in from..target {
                    self.front.decode(&packets[i..end], i == key);
                }
                self.front.configure(false, 0);
            }
            self.decode(&packets[target..end], target == key, reuse)
                .await;
            self.cursor = reuse.then_some(target);
            let gpu = self.gpu.as_mut().unwrap();
            if !reuse || !self.codec.needs_feedback() {
                gpu.finish().await;
            }
            gpu.track(self.cursor);
            return (
                1 + target - from + self.front.queued - pending,
                start.elapsed().as_micros(),
            );
        }
        if policy != Seek::Reuse
            && let Some(gpu) = &mut self.gpu
        {
            gpu.invalidate_live();
        }
        if policy != Seek::Cold
            && let Some(gpu) = &mut self.gpu
            && let Some((index, copied)) = gpu.restore(key, target)
        {
            if index == target {
                if copied {
                    gpu.finish().await;
                }
                return (0, start.elapsed().as_micros());
            }
            let prime = policy == Seek::Checkpoint || self.parser_key != key;
            if prime {
                // Load parameter sets when switching GOPs. A copied
                // checkpoint always has frame_num zero.
                self.front.decode(&packets[key..], true);
                self.front.check_checkpoint();
                self.parser_key = key;
            }
            if policy == Seek::Reuse {
                self.front.resume((index - key) % FRAME_NUM_PERIOD);
            }
            self.range(&packets[index + 1..=target], false, None).await;
            self.gpu.as_mut().unwrap().remember(target, key);
            return (
                usize::from(prime) + target - index,
                start.elapsed().as_micros(),
            );
        }
        self.range(&packets[key..=target], true, None).await;
        self.parser_key = key;
        if policy == Seek::Reuse {
            self.gpu.as_mut().unwrap().remember(target, key);
        }
        (1 + target - key, start.elapsed().as_micros())
    }
}
