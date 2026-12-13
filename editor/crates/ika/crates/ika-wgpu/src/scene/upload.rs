//! Reuse GPU buffers and only upload the changed aligned range of small streams.
use bytemuck::Pod;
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
    pub(super) fn write<T: Pod>(
        &mut self,
        device: &Device,
        queue: &Queue,
        label: &str,
        values: &[T],
        usage: BufferUsages,
    ) -> Result<Buffer, String> {
        let empty = [T::zeroed()];
        let values = if values.is_empty() { &empty } else { values };
        self.write_bytes(device, queue, label, bytemuck::cast_slice(values), usage)
    }

    pub(super) fn write_raw<T: crate::gpu::ReflectedBytes>(
        &mut self,
        device: &Device,
        queue: &Queue,
        label: &str,
        values: &[T],
        usage: BufferUsages,
    ) -> Result<Buffer, String> {
        let empty = [T::default()];
        let values = if values.is_empty() { &empty } else { values };
        self.write_bytes(device, queue, label, crate::gpu::slice_bytes(values), usage)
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
    if previous == next {
        return (0, 0);
    }
    let common = previous
        .as_chunks::<ALIGNMENT>()
        .0
        .iter()
        .zip(next.as_chunks::<ALIGNMENT>().0)
        .take_while(|(a, b)| a == b)
        .count()
        * ALIGNMENT;
    let end = if previous.len() == next.len() {
        let trailing = previous[common..]
            .rchunks_exact(ALIGNMENT)
            .zip(next[common..].rchunks_exact(ALIGNMENT))
            .take_while(|(a, b)| a == b)
            .count()
            * ALIGNMENT;
        next.len() - trailing
    } else {
        next.len()
    };
    (common, end)
}
