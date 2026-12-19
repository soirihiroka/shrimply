//! GPU short-time FFT and oscilloscope plots for interleaved stereo samples.

use crate::gpu::{self, Stage};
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

#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub id: u64,
    pub samples: &'a [[f32; 2]],
    pub rate: u32,
    pub plot: Plot,
    pub size: [u32; 2],
    pub scale: f32,
}

pub struct AudioScope {
    analyze: Stage<wgpu::ComputePipeline>,
    draw: Stage<wgpu::ComputePipeline>,
    params: wgpu::Buffer,
    powers: wgpu::Buffer,
    output: wgpu::TextureView,
    output_size: [u32; 2],
    input: Option<Input>,
    plotted: Option<(Plot, [u32; 2], u32)>,
    spectrum_ready: bool,
}

struct Input {
    id: u64,
    rate: u32,
    frames: u32,
    samples: wgpu::Buffer,
    analyze_bg: wgpu::BindGroup,
    draw_bg: wgpu::BindGroup,
}

impl AudioScope {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = gpu::wgsl_module(device, "Ika audio FFT and plots", bindings::WGSL);
        let output_size = [1, 1];
        let output = Self::create_output(device, output_size);
        Self {
            analyze: Stage::compute(device, &shader, bindings::ANALYZE_AUDIO_ENTRY, 0),
            draw: Stage::compute(device, &shader, bindings::DRAW_AUDIO_ENTRY, 0),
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
            output,
            output_size,
            input: None,
            plotted: None,
            spectrum_ready: false,
        }
    }

    fn create_output(device: &wgpu::Device, size: [u32; 2]) -> wgpu::TextureView {
        gpu::texture_view_2d(
            device,
            "Audio plot",
            size,
            wgpu::TextureFormat::Rgba8Unorm,
            1,
            TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
        )
        .1
    }

    fn create_draw_bg(&self, device: &wgpu::Device, samples: &wgpu::Buffer) -> wgpu::BindGroup {
        gpu::bind_group(
            device,
            "Audio draw",
            &self.draw.layout,
            &[
                gpu::bg_buf(bindings::SAMPLES_BINDING, samples),
                gpu::bg_buf(bindings::POWERS_BINDING, &self.powers),
                gpu::bg_buf(bindings::PARAMETERS_BINDING, &self.params),
                gpu::bg_tex(bindings::PLOT_BINDING, &self.output),
            ],
        )
    }

    /// The same input ID must identify the same samples and rate on subsequent calls.
    pub fn update(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        request: Request<'_>,
    ) -> Result<&wgpu::TextureView, String> {
        let Request {
            id,
            samples,
            rate,
            plot,
            size,
            scale,
        } = request;
        assert!(
            !samples.is_empty() && rate >= LOW_HZ * 2,
            "invalid audio scope input"
        );
        let limits = device.limits();
        let max_dim = limits
            .max_texture_dimension_2d
            .min(limits.max_compute_workgroups_per_dimension);
        let size = size.map(|side| side.clamp(1, max_dim));
        let scale = scale.max(1.0);
        let resized = self.output_size != size;
        if resized {
            self.output = Self::create_output(device, size);
            self.output_size = size;
            self.plotted = None;
        }
        if self.input.as_ref().is_none_or(|input| input.id != id) {
            let data = bytemuck::cast_slice(samples);
            let old = self
                .input
                .take()
                .filter(|old| old.samples.size() >= data.len() as u64);
            let (samples_buf, analyze_bg, draw_bg) = if let Some(old) = old {
                let draw_bg = if resized {
                    self.create_draw_bg(device, &old.samples)
                } else {
                    old.draw_bg
                };
                (old.samples, old.analyze_bg, draw_bg)
            } else {
                let buf = gpu::buffer(
                    device,
                    "Stereo scope samples",
                    data.len().next_power_of_two() as u64,
                    BufferUsages::STORAGE | BufferUsages::COPY_DST,
                );
                let analyze_bg = gpu::bind_group(
                    device,
                    "Audio analyze",
                    &self.analyze.layout,
                    &[
                        gpu::bg_buf(bindings::SAMPLES_BINDING, &buf),
                        gpu::bg_buf(bindings::POWERS_BINDING, &self.powers),
                        gpu::bg_buf(bindings::PARAMETERS_BINDING, &self.params),
                    ],
                );
                let draw_bg = self.create_draw_bg(device, &buf);
                (buf, analyze_bg, draw_bg)
            };
            queue.write_buffer(&samples_buf, 0, data);
            self.input = Some(Input {
                id,
                rate,
                frames: samples.len().try_into().expect("audio scope sample count"),
                samples: samples_buf,
                analyze_bg,
                draw_bg,
            });
            self.plotted = None;
            self.spectrum_ready = false;
        } else if resized {
            let draw_bg = {
                let input = self.input.as_ref().expect("audio input uploaded");
                self.create_draw_bg(device, &input.samples)
            };
            self.input.as_mut().expect("audio input uploaded").draw_bg = draw_bg;
        }
        let key = (plot, size, scale.to_bits());
        if self.plotted == Some(key) {
            return Ok(&self.output);
        }
        let input = self.input.as_ref().expect("audio input uploaded");
        let params =
            AudioScopeParameters::new(input.frames, input.rate, COLUMNS, plot as u32, scale);
        queue.write_buffer(&self.params, 0, params.as_bytes());
        let mut encoder = device.create_command_encoder(&Default::default());
        let analyze = plot != Plot::Waveform && !self.spectrum_ready;
        if analyze {
            gpu::dispatch_compute(
                &mut encoder,
                None,
                &self.analyze.pipeline,
                &input.analyze_bg,
                [COLUMNS, 1, 1],
            );
        }
        gpu::dispatch_compute(
            &mut encoder,
            None,
            &self.draw.pipeline,
            &input.draw_bg,
            [size[0], 1, 1],
        );
        crate::submit(queue, encoder)?;
        self.spectrum_ready |= analyze;
        self.plotted = Some(key);
        Ok(&self.output)
    }
}
