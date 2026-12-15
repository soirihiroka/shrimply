use crate::{Buffer, device::pod_bytes, renderer::KernelEntry};

pub struct Arguments {
    pub(super) kernel: &'static KernelEntry,
    pub(super) uniform_bytes: Vec<u8>,
    pub(super) buffers: Vec<(&'static str, Option<Buffer>)>,
}

impl Arguments {
    pub(super) fn new(kernel: &'static KernelEntry) -> Self {
        Self {
            kernel,
            uniform_bytes: vec![0u8; kernel.uniform_size],
            buffers: kernel.bindings.iter().map(|b| (b.name, None)).collect(),
        }
    }

    pub fn set_buffer(&mut self, name: &str, buffer: &Buffer) -> Result<&mut Self, String> {
        self.set_opt_buffer(name, Some(buffer))
    }

    pub fn set_opt_buffer(
        &mut self,
        name: &str,
        buffer: Option<&Buffer>,
    ) -> Result<&mut Self, String> {
        let slot = self
            .buffers
            .iter_mut()
            .find(|(n, _)| *n == name)
            .ok_or_else(|| format!("Unknown {} buffer binding {name}", self.kernel.name))?;
        slot.1 = buffer.cloned();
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
