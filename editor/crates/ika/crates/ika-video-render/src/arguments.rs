use crate::{Buffer, device::pod_bytes, renderer::KernelEntry};

pub(super) enum BindingValue {
    Unset,
    Buffer(Buffer),
    #[cfg(any(target_os = "linux", windows))]
    BufferSlice {
        buffer: wgpu::Buffer,
        offset: u64,
        size: u64,
    },
    Texture(wgpu::TextureView),
    Sampler(wgpu::Sampler),
}

pub struct Arguments {
    pub(super) kernel: &'static KernelEntry,
    pub(crate) uniform_bytes: Vec<u8>,
    pub(super) bindings: Vec<(&'static str, BindingValue)>,
}

impl Arguments {
    pub(super) fn new(kernel: &'static KernelEntry) -> Self {
        Self {
            kernel,
            uniform_bytes: vec![0u8; kernel.uniform_size],
            bindings: kernel
                .bindings
                .iter()
                .map(|b| (b.name, BindingValue::Unset))
                .collect(),
        }
    }

    fn slot(&mut self, name: &str) -> Result<&mut BindingValue, String> {
        self.bindings
            .iter_mut()
            .find(|(n, _)| *n == name)
            .map(|(_, value)| value)
            .ok_or_else(|| format!("Unknown {} binding {name}", self.kernel.name))
    }

    pub fn set_buffer(&mut self, name: &str, buffer: &Buffer) -> Result<&mut Self, String> {
        self.set_opt_buffer(name, Some(buffer))
    }

    #[cfg(any(target_os = "linux", windows))]
    pub(crate) fn set_raw_buffer_slice(
        &mut self,
        name: &str,
        buffer: &wgpu::Buffer,
        offset: u64,
        size: u64,
    ) -> Result<&mut Self, String> {
        *self.slot(name)? = BindingValue::BufferSlice {
            buffer: buffer.clone(),
            offset,
            size,
        };
        Ok(self)
    }

    pub fn set_opt_buffer(
        &mut self,
        name: &str,
        buffer: Option<&Buffer>,
    ) -> Result<&mut Self, String> {
        *self.slot(name)? = match buffer {
            Some(buf) => BindingValue::Buffer(buf.clone()),
            None => BindingValue::Unset,
        };
        Ok(self)
    }

    pub fn set_texture(
        &mut self,
        name: &str,
        view: &wgpu::TextureView,
    ) -> Result<&mut Self, String> {
        *self.slot(name)? = BindingValue::Texture(view.clone());
        Ok(self)
    }

    pub fn set_sampler(
        &mut self,
        name: &str,
        sampler: &wgpu::Sampler,
    ) -> Result<&mut Self, String> {
        *self.slot(name)? = BindingValue::Sampler(sampler.clone());
        Ok(self)
    }

    pub fn set(&mut self, name: &str, bytes: &[u8]) -> Result<&mut Self, String> {
        let field = self
            .kernel
            .fields
            .iter()
            .find(|f| f.name == name)
            .ok_or_else(|| format!("Unknown {} argument {name}", self.kernel.name))?;
        field.write(self.kernel.name, &mut self.uniform_bytes, bytes)?;
        Ok(self)
    }

    pub fn set_val<T: Copy>(&mut self, name: &str, value: T) -> Result<&mut Self, String> {
        self.set(name, pod_bytes(std::slice::from_ref(&value)))
    }

    pub fn set_matrix3(
        &mut self,
        name: &str,
        matrix: shrimply_render_core::math::Mat3,
    ) -> Result<&mut Self, String> {
        self.set(
            name,
            matrix.to_cols_array().map(f32::to_ne_bytes).as_flattened(),
        )
    }
}
