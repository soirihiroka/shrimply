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
        let slot = &mut self.uniform_bytes[field.offset..field.offset + field.size];
        if (field.is_bool || field.is_unsigned)
            && field.size == size_of::<u32>()
            && bytes.len() == 1
        {
            slot.copy_from_slice(&u32::from(bytes[0]).to_ne_bytes());
            return Ok(self);
        }
        if field.is_unsigned && field.size == size_of::<u32>() && bytes.len() == size_of::<u64>() {
            let value = u64::from_ne_bytes(bytes.try_into().expect("64-bit argument"));
            let value = u32::try_from(value).map_err(|_| {
                format!(
                    "{} argument {name} exceeds 32-bit index range",
                    self.kernel.name
                )
            })?;
            slot.copy_from_slice(&value.to_ne_bytes());
            return Ok(self);
        }
        if field.size != bytes.len() {
            return Err(format!(
                "{} argument {name} requires {} bytes, received {}",
                self.kernel.name,
                field.size,
                bytes.len()
            ));
        }
        slot.copy_from_slice(bytes);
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
        for (axis, column) in [
            ("x_axis", matrix.x_axis),
            ("y_axis", matrix.y_axis),
            ("z_axis", matrix.z_axis),
        ] {
            let field = self
                .kernel
                .fields
                .iter()
                .find(|f| {
                    f.name
                        .strip_prefix(name)
                        .and_then(|rest| rest.strip_prefix('.'))
                        == Some(axis)
                })
                .ok_or_else(|| format!("Missing matrix argument {name}.{axis}"))?;
            let bytes = column.extend(0.0).to_array().map(f32::to_ne_bytes);
            let flat = bytes.as_flattened();
            if field.size > flat.len() {
                return Err(format!(
                    "{} argument {name}.{axis} requires {} bytes",
                    self.kernel.name, field.size
                ));
            }
            self.uniform_bytes[field.offset..field.offset + field.size]
                .copy_from_slice(&flat[..field.size]);
        }
        Ok(self)
    }
}
