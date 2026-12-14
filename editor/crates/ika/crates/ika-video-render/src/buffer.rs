use crate::device::{Device, PooledBuffer, write_buffer_padded};
use ika_compositing::wgpu_util;
use std::sync::Arc;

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
        let raw = device.acquire_buffer(length as u64);
        Ok(Self::from_raw(device, raw, length))
    }

    pub(crate) fn upload(device: &Arc<Device>, bytes: &[u8]) -> Result<Self, String> {
        if bytes.is_empty() {
            return Self::allocate(device, 0);
        }
        let raw = device.acquire_buffer(bytes.len() as u64);
        write_buffer_padded(&device.queue, &raw.raw, 0, bytes);
        Ok(Self::from_raw(device, raw, bytes.len()))
    }

    pub fn id(&self) -> u64 {
        self.0.id
    }

    pub(crate) fn raw_id(&self) -> u64 {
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
        if self.0.len == 0 {
            return Ok(Vec::new());
        }
        let size = (self.0.len as u64).next_multiple_of(4);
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
        encoder.copy_buffer_to_buffer(self.raw(), 0, staging, 0, size);
        let submission = self.0.device.queue.submit(Some(encoder.finish()));
        if let Err(error) = wgpu_util::map_buffer_sync(&self.0.device.device, staging, submission) {
            *staging_guard = None;
            return Err(error);
        }
        let result = staging
            .slice(..size)
            .get_mapped_range()
            .map(|mapped| mapped[..self.0.len].to_vec())
            .map_err(|error| format!("GPU readback range failed: {error}"));
        staging.unmap();
        result
    }
}
