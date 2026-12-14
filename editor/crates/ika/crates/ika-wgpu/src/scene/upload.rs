//! Reuse GPU buffers and only upload the changed aligned range of small streams.
use crate::gpu::UploadBytes;
use wgpu::{Buffer, BufferUsages, Device, Queue};

// A retained CPU copy is useful for topology and paint tables. Huge streams
// still reuse the allocation without keeping an additional copy in memory.
const MAX_DIFF_BYTES: usize = 2 * 1024 * 1024;
const ALIGNMENT: usize = wgpu::COPY_BUFFER_ALIGNMENT as usize;

#[derive(Default)]
pub(super) struct Upload {
    buffer: Option<Buffer>,
    previous: Vec<u8>,
}

impl Upload {
    pub(super) fn write<T: UploadBytes>(
        &mut self,
        device: &Device,
        queue: &Queue,
        label: &str,
        values: &[T],
        usage: BufferUsages,
    ) -> Result<Buffer, String> {
        let empty = [T::fallback()];
        let values = if values.is_empty() { &empty } else { values };
        self.write_bytes(device, queue, label, T::as_bytes(values), usage)
    }

    fn write_bytes(
        &mut self,
        device: &Device,
        queue: &Queue,
        label: &str,
        bytes: &[u8],
        usage: BufferUsages,
    ) -> Result<Buffer, String> {
        let limits = device.limits();
        let limit = if usage.contains(BufferUsages::STORAGE) {
            limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size)
        } else {
            limits.max_buffer_size
        };
        let limit = limit / wgpu::COPY_BUFFER_ALIGNMENT * wgpu::COPY_BUFFER_ALIGNMENT;
        let size = bytes.len() as u64;
        if size > limit {
            return Err(format!(
                "{label} exceeds WebGPU buffer limit of {limit} bytes"
            ));
        }
        if self
            .buffer
            .as_ref()
            .is_none_or(|buffer| buffer.size() < size)
        {
            self.buffer = Some(crate::gpu::buffer(
                device,
                label,
                size.next_power_of_two().min(limit),
                usage | BufferUsages::COPY_DST,
            ));
            self.previous.clear();
        }
        let buffer = self.buffer.as_ref().expect("allocated GPU upload buffer");
        if bytes.len() <= MAX_DIFF_BYTES {
            let (from, to) = changed_span(&self.previous, bytes);
            self.previous.resize(bytes.len(), 0);
            if from < to {
                queue.write_buffer(buffer, from as u64, &bytes[from..to]);
                self.previous[from..to].copy_from_slice(&bytes[from..to]);
            }
        } else {
            queue.write_buffer(buffer, 0, bytes);
            self.previous.clear();
        }
        Ok(buffer.clone())
    }
}

fn changed_span(previous: &[u8], next: &[u8]) -> (usize, usize) {
    const BLOCK: usize = 64;
    let coarse = previous
        .as_chunks::<BLOCK>()
        .0
        .iter()
        .zip(next.as_chunks::<BLOCK>().0)
        .take_while(|(a, b)| a == b)
        .count()
        * BLOCK;
    let fine = previous[coarse..]
        .as_chunks::<ALIGNMENT>()
        .0
        .iter()
        .zip(next[coarse..].as_chunks::<ALIGNMENT>().0)
        .take_while(|(a, b)| a == b)
        .count()
        * ALIGNMENT;
    let common = coarse + fine;
    if previous.len() == next.len() {
        if common == next.len() {
            return (0, 0);
        }
        let prev_tail = &previous[common..];
        let next_tail = &next[common..];
        let coarse_end = prev_tail
            .rchunks_exact(BLOCK)
            .zip(next_tail.rchunks_exact(BLOCK))
            .take_while(|(a, b)| a == b)
            .count()
            * BLOCK;
        let rem_len = next_tail.len() - coarse_end;
        let fine_end = prev_tail[..rem_len]
            .rchunks_exact(ALIGNMENT)
            .zip(next_tail[..rem_len].rchunks_exact(ALIGNMENT))
            .take_while(|(a, b)| a == b)
            .count()
            * ALIGNMENT;
        (common, next.len() - (coarse_end + fine_end))
    } else {
        (common, next.len())
    }
}
