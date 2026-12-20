//! Run Slang buffer kernels on a resolved layer without mapping frame data.
use crate::{Compositor, wgpu_util::*};
use std::{collections::HashMap, sync::Mutex};
use wgpu::BufferUsages;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Input {
    Source,
    /// A separately rendered RGBA layer consumed by this dispatch.
    Reference,
    Affected,
    Target,
    Scratch,
    Data,
    Lut,
}

#[derive(Debug, PartialEq)]
pub struct Dispatch {
    pub entry: &'static str,
    pub shader: &'static str,
    pub binding: u32,
    pub groups: [u32; 3],
    pub uniforms: Box<[u8]>,
    pub data: Vec<u8>,
    pub inputs: Box<[Input]>,
}

#[derive(Debug, PartialEq)]
pub struct Filter {
    pub size: [u32; 2],
    pub input_size: [u32; 2],
    pub lut: Option<std::sync::Arc<crate::CubeLut>>,
    pub lut_bytes: Vec<u8>,
    pub scratch_words: usize,
    pub passes: Vec<Dispatch>,
}

#[derive(Default)]
struct Cache {
    luts: Vec<(std::sync::Weak<crate::CubeLut>, wgpu::Buffer)>,
    stages: HashMap<&'static str, Stage<wgpu::ComputePipeline>>,
    modules: HashMap<usize, wgpu::ShaderModule>,
    buffers: [Option<wgpu::Buffer>; 5],
}

pub struct Pipeline {
    compositor: Compositor,
    cache: Mutex<Cache>,
}

impl Pipeline {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self {
            compositor: Compositor::new(device, format),
            cache: Mutex::default(),
        }
    }

    pub fn apply(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        filter: &Filter,
        source: &wgpu::TextureView,
        target: &wgpu::TextureView,
        references: &[wgpu::TextureView],
    ) {
        let [width, height] = filter.size;
        let bytes = u64::from(width) * u64::from(height) * 4;
        let Cache {
            luts,
            stages,
            modules,
            buffers,
        } = &mut *self.cache.lock().unwrap();
        // Buffers can be reused immediately because all passes share one ordered encoder.
        for (slot, len) in buffers.iter_mut().zip([
            filter.input_bytes(),
            bytes,
            bytes * filter.scratch_words as u64,
            if filter
                .passes
                .iter()
                .any(|p| p.inputs.contains(&Input::Affected))
            {
                bytes
            } else {
                0
            },
            if references.is_empty() { 0 } else { bytes },
        ]) {
            if len != 0 && slot.as_ref().is_none_or(|b| b.size() < len) {
                *slot = Some(buffer(
                    device,
                    "Ika effect pixels",
                    len,
                    BufferUsages::STORAGE,
                ));
            }
        }
        let [Some(input), Some(output), scratch, affected, reference] = buffers else {
            unreachable!()
        };
        self.compositor.pack_rgba(device, encoder, source, input);
        let lut_buffer = if let Some(lut) = &filter.lut {
            luts.retain(|(key, _)| key.strong_count() > 0);
            let key = std::sync::Arc::downgrade(lut);
            if let Some((_, buffer)) = luts.iter().find(|(k, _)| k.ptr_eq(&key)) {
                Some(buffer.clone())
            } else {
                let buffer = buffer_init_bytes(
                    device,
                    "Ika LUT",
                    &lut.pack_rgba32f_bytes(),
                    BufferUsages::STORAGE,
                );
                luts.push((key, buffer.clone()));
                Some(buffer)
            }
        } else if !filter.lut_bytes.is_empty() {
            Some(buffer_init_bytes(
                device,
                "Ika LUTs",
                &filter.lut_bytes,
                BufferUsages::STORAGE,
            ))
        } else {
            None
        };
        let mut references = references.iter();
        for step in &filter.passes {
            if step.inputs.contains(&Input::Reference) {
                self.compositor.pack_rgba(
                    device,
                    encoder,
                    references.next().expect("missing reference layer"),
                    reference.as_ref().unwrap(),
                );
            }
            let data = (!step.data.is_empty()).then(|| {
                buffer_init_bytes(device, "Ika effect data", &step.data, BufferUsages::STORAGE)
            });
            let stage = stages.entry(step.entry).or_insert_with(|| {
                let shader = modules
                    .entry(step.shader.as_ptr() as usize)
                    .or_insert_with(|| wgsl_module(device, "Ika effects", step.shader));
                Stage::compute(device, shader, step.entry, 0)
            });
            let params =
                buffer_init_bytes(device, step.entry, &step.uniforms, BufferUsages::UNIFORM);
            let mut entries = vec![bg_buf(step.binding, &params)];
            for (i, slot) in step.inputs.iter().enumerate() {
                let buffer = match slot {
                    Input::Source => &*input,
                    Input::Reference => reference.as_ref().unwrap(),
                    Input::Target => &*output,
                    Input::Scratch => scratch.as_ref().expect("missing effect scratch"),
                    Input::Affected => affected.as_ref().expect("missing masked layer"),
                    Input::Data => data.as_ref().expect("missing effect data"),
                    Input::Lut => lut_buffer.as_ref().expect("missing effect lut"),
                };
                entries.push(bg_buf(step.binding + 1 + i as u32, buffer));
            }
            let bindings = bind_group(device, step.entry, &stage.layout, &entries);
            dispatch_compute(
                encoder,
                Some(step.entry),
                &stage.pipeline,
                &bindings,
                step.groups,
            );
        }
        self.compositor
            .unpack_rgba(device, encoder, output, width, target);
    }
}

impl Filter {
    pub fn reference_count(&self) -> usize {
        self.passes
            .iter()
            .filter(|step| step.inputs.contains(&Input::Reference))
            .count()
    }

    fn input_bytes(&self) -> u64 {
        u64::from(self.input_size[0]) * u64::from(self.input_size[1]) * 4
    }

    pub fn validate(&self, device: &wgpu::Device, size: [u32; 2]) -> Result<(), String> {
        if size != self.size {
            return Err("Compute filter needs the complete layer".into());
        }
        let limits = device.limits();
        let len = u64::from(size[0]) * u64::from(size[1]) * 4 * self.scratch_words.max(1) as u64;
        let len = len.max(self.input_bytes());
        if len
            > limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size)
        {
            return Err(format!("WebGPU filter needs a {len} byte storage buffer"));
        }
        for step in &self.passes {
            if step
                .groups
                .iter()
                .any(|&n| n > limits.max_compute_workgroups_per_dimension)
            {
                return Err(format!("{} exceeds the WebGPU dispatch limit", step.entry));
            }
        }
        Ok(())
    }
}
