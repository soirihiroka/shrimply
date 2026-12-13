//! GPU short-time FFT and oscilloscope plots for interleaved stereo samples.

use wgpu::{BufferUsages, TextureUsages};

mod bindings {
    #![allow(dead_code)]
    include!(concat!(env!("OUT_DIR"), "/audio_scope_bindings.rs"));
}

const COLUMNS: u32 = 512;
const BANDS: u32 = 192;
pub const LOW_HZ: u32 = 48;
pub const FLOOR_DB: i32 = -84;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Plot {
    Spectrogram,
    Spectrum,
    Waveform,
}

pub struct AudioScope {
    analyze: wgpu::ComputePipeline,
    draw: wgpu::ComputePipeline,
    params: wgpu::Buffer,
    powers: wgpu::Buffer,
    output: wgpu::TextureView,
    input: Option<Input>,
    plotted: Option<Plot>,
    spectrum_ready: bool,
}

struct Input {
    id: u64,
    rate: u32,
    frames: u32,
    samples: wgpu::Buffer,
}

impl AudioScope {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = crate::scene::slang_shader(
            device,
            "Ika audio FFT and plots",
            include_str!(concat!(env!("OUT_DIR"), "/audio_scope.wgsl")),
        );
        let pipeline = |entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            analyze: pipeline(bindings::ANALYZE_AUDIO_ENTRY),
            draw: pipeline(bindings::DRAW_AUDIO_ENTRY),
            params: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Audio plot settings"),
                size: (4 * std::mem::size_of::<u32>()) as u64,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            powers: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Audio FFT power"),
                size: u64::from(COLUMNS * BANDS) * std::mem::size_of::<f32>() as u64,
                usage: BufferUsages::STORAGE,
                mapped_at_creation: false,
            }),
            output: crate::texture_2d(
                device,
                "Audio plot",
                [COLUMNS, BANDS],
                wgpu::TextureFormat::Rgba8Unorm,
                1,
                TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
            )
            .create_view(&Default::default()),
            input: None,
            plotted: None,
            spectrum_ready: false,
        }
    }

    /// The same input ID must identify the same samples and rate on subsequent calls.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        id: u64,
        samples: &[[f32; 2]],
        rate: u32,
        plot: Plot,
    ) -> Result<&wgpu::TextureView, String> {
        assert!(
            !samples.is_empty() && rate >= LOW_HZ * 2,
            "invalid audio scope input"
        );
        if self.input.as_ref().is_none_or(|input| input.id != id) {
            let data = bytemuck::cast_slice(samples);
            let buffer = self
                .input
                .take()
                .map(|old| old.samples)
                .filter(|buffer| buffer.size() >= data.len() as u64)
                .unwrap_or_else(|| {
                    device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("Stereo scope samples"),
                        size: data.len().next_power_of_two() as u64,
                        usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    })
                });
            queue.write_buffer(&buffer, 0, data);
            self.input = Some(Input {
                id,
                rate,
                frames: samples.len().try_into().expect("audio scope sample count"),
                samples: buffer,
            });
            self.plotted = None;
            self.spectrum_ready = false;
        }
        if self.plotted == Some(plot) {
            return Ok(&self.output);
        }
        let input = self.input.as_ref().expect("audio input uploaded");
        queue.write_buffer(
            &self.params,
            0,
            bytemuck::cast_slice(&[input.frames, input.rate, COLUMNS, plot as u32]),
        );
        let resources = [
            wgpu::BindGroupEntry {
                binding: bindings::SAMPLES_BINDING,
                resource: input.samples.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: bindings::POWERS_BINDING,
                resource: self.powers.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: bindings::PARAMETERS_BINDING,
                resource: self.params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: bindings::PLOT_BINDING,
                resource: wgpu::BindingResource::TextureView(&self.output),
            },
        ];
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut dispatch = |pipeline: &wgpu::ComputePipeline, entries| {
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Audio plot inputs"),
                layout: &pipeline.get_bind_group_layout(0),
                entries,
            });
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(COLUMNS, 1, 1);
        };
        let analyze = plot != Plot::Waveform && !self.spectrum_ready;
        if analyze {
            dispatch(&self.analyze, &resources[..3]);
        }
        dispatch(&self.draw, &resources);
        crate::submit(queue, encoder)?;
        self.spectrum_ready |= analyze;
        self.plotted = Some(plot);
        Ok(&self.output)
    }
}
