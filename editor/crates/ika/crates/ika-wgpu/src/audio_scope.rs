//! GPU short-time FFT and oscilloscope plots for interleaved stereo samples.

use crate::gpu;
use crate::shaders::audio_scope::{self as bindings, AudioScopeParameters};
use wgpu::{BufferUsages, TextureUsages};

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
        let shader = gpu::wgsl_module(device, "Ika audio FFT and plots", bindings::WGSL);
        let pipeline = |entry| gpu::compute_pipeline(device, entry, None, &shader, entry);
        Self {
            analyze: pipeline(bindings::ANALYZE_AUDIO_ENTRY),
            draw: pipeline(bindings::DRAW_AUDIO_ENTRY),
            params: gpu::buffer(
                device,
                "Audio plot settings",
                std::mem::size_of::<AudioScopeParameters>() as u64,
                BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            ),
            powers: gpu::buffer(
                device,
                "Audio FFT power",
                u64::from(COLUMNS * BANDS) * std::mem::size_of::<f32>() as u64,
                BufferUsages::STORAGE,
            ),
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
                    gpu::buffer(
                        device,
                        "Stereo scope samples",
                        data.len().next_power_of_two() as u64,
                        BufferUsages::STORAGE | BufferUsages::COPY_DST,
                    )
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
        let params = AudioScopeParameters::new(input.frames, input.rate, COLUMNS, plot as u32);
        queue.write_buffer(&self.params, 0, params.as_bytes());
        let resources = [
            gpu::bg_buf(bindings::SAMPLES_BINDING, &input.samples),
            gpu::bg_buf(bindings::POWERS_BINDING, &self.powers),
            gpu::bg_buf(bindings::PARAMETERS_BINDING, &self.params),
            gpu::bg_tex(bindings::PLOT_BINDING, &self.output),
        ];
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut dispatch = |pipeline: &wgpu::ComputePipeline, entries| {
            let group = gpu::bind_group(
                device,
                "Audio plot inputs",
                &pipeline.get_bind_group_layout(0),
                entries,
            );
            gpu::dispatch_compute(&mut encoder, None, pipeline, &group, [COLUMNS, 1, 1]);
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
