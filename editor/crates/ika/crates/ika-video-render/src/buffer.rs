use crate::device::Device;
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
    pub(crate) fn allocate(device: &Arc<Device>, length: usize) -> Result<Self, String> {
        let size = (length.max(4) as u64).next_multiple_of(4);
        let raw = device.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Ika GPU buffer"),
            size,
            usage: wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self(Arc::new(Storage {
            device: device.clone(),
            raw,
            len: length,
            id: Device::next_buffer_id(),
        })))
    }

    pub(crate) fn upload(device: &Arc<Device>, bytes: &[u8]) -> Result<Self, String> {
        let buffer = Self::allocate(device, bytes.len())?;
        if !bytes.is_empty() {
            let aligned = bytes.len().next_multiple_of(4);
            if aligned == bytes.len() {
                device.queue.write_buffer(&buffer.0.raw, 0, bytes);
            } else {
                let mut padded = vec![0u8; aligned];
                padded[..bytes.len()].copy_from_slice(bytes);
                device.queue.write_buffer(&buffer.0.raw, 0, &padded);
            }
        }
        Ok(buffer)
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
        let staging = self.0.device.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Ika GPU readback"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder =
            self.0
                .device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika GPU readback"),
                });
        encoder.copy_buffer_to_buffer(&self.0.raw, 0, &staging, 0, size);
        let submission = self.0.device.queue.submit(Some(encoder.finish()));
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        let _ = self.0.device.device.poll(wgpu::PollType::Wait {
            submission_index: submission,
            timeout: None,
        });
        rx.recv()
            .map_err(|_| "GPU readback channel closed".to_string())?
            .map_err(|error| format!("GPU readback map failed: {error}"))?;
        let mapped = slice
            .get_mapped_range()
            .map_err(|error| format!("GPU readback range failed: {error}"))?;
        let data = mapped[..self.0.len].to_vec();
        drop(mapped);
        staging.unmap();
        Ok(data)
    }
}
