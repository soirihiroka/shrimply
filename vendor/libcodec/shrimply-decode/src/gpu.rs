#[cfg(not(target_arch = "wasm32"))]
use super::front::Slot;
use futures_channel::oneshot;
use wgpu::{BindGroup, Buffer, BufferUsages as Usage, ComputePipeline, Device, Queue};

#[cfg(not(target_arch = "wasm32"))]
pub enum Upload<'a> {
    Packed(&'a [u8]),
    Av1(&'a super::Front<'a>),
}

#[cfg(target_arch = "wasm32")]
pub mod video;

struct Stage {
    pipeline: ComputePipeline,
    groups: [BindGroup; 2],
    waves: Vec<(BindGroup, u32)>,
}

pub struct Gpu {
    device: Device,
    queue: Queue,
    input: Buffer,
    frames: [Buffer; 2],
    index: usize,
    live: [Option<usize>; 2],
    selected: Option<usize>,
    stages: Vec<Stage>,
    filter: bool,
    staging: Buffer,
    pub checkpoints: Vec<(usize, Buffer)>,
    sparse: bool,
    #[cfg(not(target_arch = "wasm32"))]
    belt: Option<wgpu::util::StagingBelt>,
}

impl Gpu {
    pub async fn new(
        w: u32,
        h: u32,
        mode: u32,
        capacity: usize,
        codec: super::Codec,
        program: super::Program,
    ) -> Self {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await
            .unwrap();
        let info = adapter.get_info();
        assert_ne!(info.device_type, wgpu::DeviceType::Cpu, "software adapter");
        #[cfg(not(target_arch = "wasm32"))]
        eprintln!("{} {:?} {}", info.name, info.backend, info.driver_info);
        let (device, queue) = adapter.request_device(&Default::default()).await.unwrap();
        let buffer = |size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let pixels = u64::from(w) * u64::from(h);
        let input = buffer(capacity as u64, Usage::STORAGE | Usage::COPY_DST);
        let frames = [0, 1].map(|_| {
            buffer(
                pixels * 3 / 2,
                Usage::STORAGE | Usage::COPY_SRC | Usage::COPY_DST,
            )
        });
        let staging = buffer(pixels * 3 / 2, Usage::MAP_READ | Usage::COPY_DST);
        let filter = codec != super::Codec::H264;
        let scratch = program
            .wave_block
            .map(|_| buffer(pixels * 6, Usage::STORAGE));
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(program.shader.into()),
        });
        let stages = program
            .stages
            .iter()
            .map(|&(entry, bindings)| {
                let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(entry),
                    layout: None,
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    cache: None,
                });
                let groups = [0, 1].map(|i| {
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &pipeline.get_bind_group_layout(0),
                        entries: &bindings
                            .iter()
                            .map(|&binding| {
                                let buf = match binding {
                                    0 => &input,
                                    1 => scratch.as_ref().unwrap_or(&frames[1 - i]),
                                    2 => &frames[i],
                                    _ => unreachable!(),
                                };
                                wgpu::BindGroupEntry {
                                    binding,
                                    resource: buf.as_entire_binding(),
                                }
                            })
                            .collect::<Vec<_>>(),
                    })
                });
                let mut waves = Vec::new();
                if entry == "deblock" {
                    let block = program.wave_block.unwrap();
                    let rows = h.div_ceil(block);
                    let cols = w.div_ceil(block);
                    let count = cols + 2 * (rows - 1);
                    let params = buffer(u64::from(count) * 256, Usage::UNIFORM | Usage::COPY_DST);
                    let mut data = vec![0; count as usize * 256];
                    for wave in 0..count {
                        let offset = wave as usize * 256;
                        data[offset..offset + 4].copy_from_slice(&wave.to_le_bytes());
                        // Restrict dispatch to 0 <= wave - 2*y < cols.
                        let first = (wave + 1).saturating_sub(cols).div_ceil(2);
                        let end = rows.min(wave / 2 + 1);
                        if first >= end {
                            continue;
                        }
                        data[offset + 4..offset + 8].copy_from_slice(&first.to_le_bytes());
                        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                            label: None,
                            layout: &pipeline.get_bind_group_layout(1),
                            entries: &[wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer: &params,
                                    offset: offset as u64,
                                    size: wgpu::BufferSize::new(8),
                                }),
                            }],
                        });
                        waves.push((group, end - first));
                    }
                    queue.write_buffer(&params, 0, &data);
                }
                Stage {
                    pipeline,
                    groups,
                    waves,
                }
            })
            .collect();
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            belt: (!filter && mode == 4)
                .then(|| wgpu::util::StagingBelt::new(device.clone(), pixels / 4)),
            device,
            queue,
            input,
            frames,
            index: 0,
            live: [None; 2],
            selected: None,
            stages,
            staging,
            checkpoints: Vec::new(),
            filter,
            sparse: !filter && mode >= 3,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn arenas(&self) -> [Slot; 2] {
        std::array::from_fn(|_| Slot::new(self.input.size() as usize / 4))
    }

    pub fn submit(
        &mut self,
        key: bool,
        readback: bool,
        #[cfg(not(target_arch = "wasm32"))] input: (Upload<'_>, usize),
        #[cfg(target_arch = "wasm32")] input: (&super::Front, usize),
    ) {
        self.selected = None;
        self.index ^= 1;
        let dst = &self.frames[self.index];
        let target = if key { dst } else { &self.input };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        #[cfg(not(target_arch = "wasm32"))]
        let count = match input {
            (Upload::Av1(front), len) => {
                let size = wgpu::BufferSize::new(len as u64).unwrap();
                front.stage_av1(self.queue.write_buffer_with(target, 0, size).unwrap());
                0
            }
            (Upload::Packed(bytes), len) => {
                let words: &[u32] = bytemuck::cast_slice(bytes);
                let (count, spans) = if key {
                    (0, 0)
                } else {
                    (words[2], words[3] as usize)
                };
                let end = if spans == 0 {
                    len
                } else {
                    (4 + 7 * count as usize) * 4
                };
                if let Some(belt) = &mut self.belt {
                    belt.recall();
                    let mut upload = |start: usize, size: usize| {
                        belt.write_buffer(
                            &mut encoder,
                            target,
                            start as u64,
                            wgpu::BufferSize::new(size as u64).unwrap(),
                        )
                        .copy_from_slice(&bytes[start..start + size]);
                    };
                    upload(0, end);
                    for span in words[end / 4..end / 4 + 2 * spans].as_chunks::<2>().0 {
                        upload(span[0] as usize, span[1] as usize);
                    }
                    belt.finish();
                } else {
                    assert_eq!(spans, 0);
                    self.queue.write_buffer(target, 0, &bytes[..len]);
                }
                count
            }
        };
        #[cfg(target_arch = "wasm32")]
        let count = input.0.write_to(&self.queue, target, input.1, key);
        if key {
            self.queue.submit([encoder.finish()]);
            return;
        }
        if self.sparse {
            encoder.copy_buffer_to_buffer(&self.frames[1 - self.index], 0, dst, 0, dst.size());
        }
        self.compute(&mut encoder, count);
        if readback {
            encoder.copy_buffer_to_buffer(dst, 0, &self.staging, 0, dst.size());
        }
        self.queue.submit([encoder.finish()]);
    }

    fn compute(&self, encoder: &mut wgpu::CommandEncoder, count: u32) {
        let dst = &self.frames[self.index];
        if self.filter || count > 0 {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            let groups = if self.filter {
                (dst.size() as u32).div_ceil(4 * 128)
            } else {
                (count * 24).div_ceil(64)
            };
            for stage in &self.stages {
                pass.set_pipeline(&stage.pipeline);
                pass.set_bind_group(0, &stage.groups[self.index], &[]);
                if stage.waves.is_empty() {
                    pass.dispatch_workgroups(groups, 1, 1);
                } else {
                    for (wave, rows) in &stage.waves {
                        pass.set_bind_group(1, wave, &[]);
                        pass.dispatch_workgroups(*rows, 3, 1);
                    }
                }
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn submit_slot(&mut self, slot: &mut Slot) -> usize {
        let (key, bytes, len) = slot.pack();
        self.submit(key, false, (Upload::Packed(bytes), len));
        len
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn pipeline(
        &mut self,
        front: &mut super::Front,
        packets: &[super::Packet],
        arenas: &mut [Slot; 2],
    ) {
        use std::sync::mpsc::sync_channel;
        // Two bounded slots. The CPU never overwrites a packet until wgpu
        // has copied it. Include thread startup and the final drain in timing.
        std::thread::scope(|scope| {
            let slots = arenas.len();
            let (free, available) = sync_channel(slots);
            let (send, ready) = sync_channel::<&mut Slot>(1);
            for slot in arenas {
                free.send(slot).unwrap();
            }
            scope.spawn(move || {
                for (i, slot) in ready.into_iter().enumerate() {
                    self.submit_slot(slot);
                    free.send(slot).unwrap();
                    if (i + 1).is_multiple_of(super::BATCH) || i + 1 == packets.len() {
                        pollster::block_on(self.finish());
                    }
                }
            });
            for (i, &p) in packets.iter().enumerate() {
                let slot = available.recv().unwrap();
                slot.decode(front, p, i == 0);
                send.send(slot).unwrap();
            }
            drop(send);
            // Retain the receiver until both slots have been returned.
            for _ in 0..slots {
                available.recv().unwrap();
            }
        });
    }

    fn copy(&self, src: &Buffer, dst: &Buffer) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(src, 0, dst, 0, src.size());
        self.queue.submit([encoder.finish()]);
    }

    pub fn snapshot(&mut self, i: usize, source: Option<&mut super::Front>) {
        let frame = &self.frames[self.index];
        let saved = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Resident frame"),
            size: frame.size(),
            usage: Usage::COPY_DST | Usage::COPY_SRC,
            mapped_at_creation: false,
        });
        if let Some(front) = source {
            let len = frame.size() as usize;
            front.pack_pixels();
            #[cfg(not(target_arch = "wasm32"))]
            self.queue.write_buffer(&saved, 0, front.bytes(len));
            #[cfg(target_arch = "wasm32")]
            front.write_to(&self.queue, &saved, len, true);
        } else {
            self.copy(frame, &saved);
        }
        self.checkpoints.push((i, saved));
    }

    pub fn invalidate_live(&mut self) {
        self.live = [None; 2];
    }

    pub fn track(&mut self, index: Option<usize>) {
        self.live[self.index] = index;
    }

    pub fn remember(&mut self, target: usize, key: usize) {
        self.live[self.index] = Some(target);
        self.live[self.index ^ 1] = target.checked_sub(1).filter(|i| *i >= key);
    }

    // Prefer either resident surface over copying a checkpoint at the
    // same distance. Swapping the selected reference needs no GPU commands.
    pub fn restore(&mut self, key: usize, target: usize) -> Option<(usize, bool)> {
        self.selected = None;
        let count = self.checkpoints.partition_point(|(i, _)| *i <= target);
        let saved = self.checkpoints[..count].last().filter(|(i, _)| *i >= key);
        let mut best = None;
        for (slot, frame) in self.live.iter().enumerate() {
            if let Some(i) = *frame
                && (key..=target).contains(&i)
                && saved.is_none_or(|(s, _)| i >= *s)
                && best.is_none_or(|old| i > old)
            {
                self.index = slot;
                best = Some(i);
            }
        }
        if let Some(i) = best {
            return Some((i, false));
        }
        let (i, frame) = saved?;
        // Only H.264 needs to bind a saved picture as a reference for
        // subsequent decoding. An exact output hit can use the slot directly.
        if self.filter {
            assert_eq!(*i, target);
            self.selected = Some(count - 1);
            return Some((*i, false));
        }
        self.copy(frame, &self.frames[self.index]);
        self.live[self.index] = Some(*i);
        Some((*i, true))
    }

    #[cfg(target_arch = "wasm32")]
    pub fn fence(&self) -> oneshot::Receiver<()> {
        let (tx, rx) = oneshot::channel();
        self.queue.on_submitted_work_done(move || {
            let _ = tx.send(());
        });
        rx
    }

    pub async fn finish(&self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        #[cfg(target_arch = "wasm32")]
        self.fence().await.unwrap();
    }

    // Feedback is encoded in the compute submission. On WebGPU the map
    // callback itself fences the copy, and the view can go straight to JS.
    pub async fn mapped<T>(&self, consume: impl FnOnce(&wgpu::BufferView) -> T) -> T {
        let (tx, rx) = oneshot::channel();
        let slice = self.staging.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
        #[cfg(not(target_arch = "wasm32"))]
        self.finish().await;
        rx.await.unwrap().unwrap();
        let result = consume(&slice.get_mapped_range().unwrap());
        self.staging.unmap();
        result
    }

    pub async fn read<T>(&self, consume: impl FnOnce(&wgpu::BufferView) -> T) -> T {
        let frame = self
            .selected
            .map_or(&self.frames[self.index], |i| &self.checkpoints[i].1);
        self.copy(frame, &self.staging);
        self.mapped(consume).await
    }
}
