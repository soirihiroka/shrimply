use crate::device::{Device, PooledBuffer, checked_rgba_bytes, write_buffer_padded};
use ika_compositing::wgpu_util;
use std::{ops::Range, sync::Arc};

#[derive(Clone)]
pub struct Buffer(Arc<Storage>);

struct Storage {
    device: Arc<Device>,
    raw: Option<PooledBuffer>,
    len: usize,
    id: u64,
}

impl Drop for Storage {
    fn drop(&mut self) {
        if let Some(raw) = self.raw.take() {
            self.device.recycle_buffer(raw);
        }
    }
}

impl Buffer {
    fn from_raw(device: &Arc<Device>, raw: PooledBuffer, len: usize) -> Self {
        Self(Arc::new(Storage {
            device: device.clone(),
            raw: Some(raw),
            len,
            id: Device::next_buffer_id(),
        }))
    }

    pub(crate) fn allocate(device: &Arc<Device>, length: usize) -> Result<Self, String> {
        let raw = device.acquire_buffer(length as u64)?;
        Ok(Self::from_raw(device, raw, length))
    }

    pub(crate) fn upload(device: &Arc<Device>, bytes: &[u8]) -> Result<Self, String> {
        if bytes.is_empty() {
            return Self::allocate(device, 0);
        }
        let raw = device.acquire_buffer(bytes.len() as u64)?;
        write_buffer_padded(&device.queue, &raw.raw, 0, bytes);
        Ok(Self::from_raw(device, raw, bytes.len()))
    }

    pub fn id(&self) -> u64 {
        self.0.id
    }

    pub fn raw_id(&self) -> u64 {
        self.0
            .raw
            .as_ref()
            .expect("live buffer owns GPU storage")
            .raw_id
    }

    pub fn raw(&self) -> &wgpu::Buffer {
        &self
            .0
            .raw
            .as_ref()
            .expect("live buffer owns GPU storage")
            .raw
    }

    pub fn len(&self) -> usize {
        self.0.len
    }

    pub fn is_empty(&self) -> bool {
        self.0.len == 0
    }

    pub fn readback(&self) -> Result<Vec<u8>, String> {
        self.readback_rows(std::iter::once(0), self.len())
    }

    /// Read a tightly packed rectangle of RGBA8 pixels with one GPU submission.
    pub fn readback_rgba_region(
        &self,
        [width, height]: [u32; 2],
        x: Range<u32>,
        y: Range<u32>,
    ) -> Result<Vec<u8>, String> {
        if x.is_empty()
            || y.is_empty()
            || x.end > width
            || y.end > height
            || checked_rgba_bytes(width, height, "RGBA readback")? > self.len()
        {
            return Err("RGBA readback region exceeds the frame".into());
        }
        let offsets = y.map(|row| (u64::from(row) * u64::from(width) + u64::from(x.start)) * 4);
        self.readback_rows(offsets, x.len() * 4)
    }

    fn readback_rows(
        &self,
        offsets: impl ExactSizeIterator<Item = u64>,
        row_bytes: usize,
    ) -> Result<Vec<u8>, String> {
        let len = offsets.len() * row_bytes;
        if len == 0 {
            return Ok(Vec::new());
        }
        // Only a whole-buffer read can have an unaligned final byte.
        let row_size = (row_bytes as u64).next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT);
        let size = row_size * offsets.len() as u64;
        let mut staging_guard = self
            .0
            .device
            .readback_staging
            .lock()
            .expect("Ika readback staging lock poisoned");
        let needs_alloc = staging_guard
            .as_ref()
            .is_none_or(|(_, capacity)| *capacity < size);
        if needs_alloc {
            let buffer = wgpu_util::buffer(
                &self.0.device.device,
                "Ika GPU readback",
                size,
                wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            );
            *staging_guard = Some((buffer, size));
        }
        let staging = &staging_guard
            .as_ref()
            .expect("allocated readback staging")
            .0;
        let mut encoder =
            self.0
                .device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika GPU readback"),
                });
        for (row, offset) in offsets.enumerate() {
            encoder.copy_buffer_to_buffer(
                self.raw(),
                offset,
                staging,
                row as u64 * row_size,
                row_size,
            );
        }
        let submission = self.0.device.queue.submit(Some(encoder.finish()));
        if let Err(error) = ika::gpu::map_buffer_sync(&self.0.device.device, staging, submission) {
            *staging_guard = None;
            return Err(error);
        }
        let result = staging
            .slice(..size)
            .get_mapped_range()
            .map(|mapped| mapped[..len].to_vec())
            .map_err(|error| format!("GPU readback range failed: {error}"));
        staging.unmap();
        result
    }
}
