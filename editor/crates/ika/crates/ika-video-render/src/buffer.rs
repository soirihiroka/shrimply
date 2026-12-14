use crate::device::Device;
use ika_compositing::wgpu_util;
use std::sync::Arc;

#[derive(Clone)]
pub struct Buffer(Arc<Storage>);

struct Storage {
    device: Arc<Device>,
    raw: wgpu::Buffer,
    len: usize,
    id: u64,
}

impl Buffer {
    fn from_raw(device: &Arc<Device>, raw: wgpu::Buffer, len: usize) -> Self {
        Self(Arc::new(Storage {
            device: device.clone(),
            raw,
            len,
            id: Device::next_buffer_id(),
        }))
    }

    pub(crate) fn allocate(device: &Arc<Device>, length: usize) -> Result<Self, String> {
        let size = (length.max(4) as u64).next_multiple_of(4);
        let raw = wgpu_util::buffer(
            &device.device,
            "Ika GPU buffer",
            size,
            wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
        );
        Ok(Self::from_raw(device, raw, length))
    }

    pub(crate) fn upload(device: &Arc<Device>, bytes: &[u8]) -> Result<Self, String> {
        if bytes.is_empty() {
            return Self::allocate(device, 0);
        }
        let raw = wgpu_util::buffer_init_bytes(
            &device.device,
            "Ika GPU buffer",
            bytes,
            wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
        );
        Ok(Self::from_raw(device, raw, bytes.len()))
    }

    pub fn id(&self) -> u64 {
        self.0.id
    }

    pub fn raw(&self) -> &wgpu::Buffer {
        &self.0.raw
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
        let staging = wgpu_util::buffer(
            &self.0.device.device,
            "Ika GPU readback",
            size,
            wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        );
        let mut encoder =
            self.0
                .device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika GPU readback"),
                });
        encoder.copy_buffer_to_buffer(&self.0.raw, 0, &staging, 0, size);
        let submission = self.0.device.queue.submit(Some(encoder.finish()));
        wgpu_util::map_buffer_sync(&self.0.device.device, &staging, submission)?;
        let mapped = staging
            .slice(..)
            .get_mapped_range()
            .map_err(|error| format!("GPU readback range failed: {error}"))?;
        let data = mapped[..self.0.len].to_vec();
        drop(mapped);
        staging.unmap();
        Ok(data)
    }
}
