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

pub struct AudioScope {
    analyze: Stage<wgpu::ComputePipeline>,
    draw: Stage<wgpu::ComputePipeline>,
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
    analyze_bg: wgpu::BindGroup,
    draw_bg: wgpu::BindGroup,
}

impl AudioScope {
    pub fn new(device: &wgpu::Device) -> Self {
        let shader = gpu::wgsl_module(device, "Ika audio FFT and plots", bindings::WGSL);
        let (_, output) = gpu::texture_view_2d(
            device,
            "Audio plot",
            [COLUMNS, BANDS],
            wgpu::TextureFormat::Rgba8Unorm,
            1,
            TextureUsages::STORAGE_BINDING | TextureUsages::TEXTURE_BINDING,
        );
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
            let old = self
                .input
                .take()
                .filter(|old| old.samples.size() >= data.len() as u64);
            let (samples_buf, analyze_bg, draw_bg) = if let Some(old) = old {
                (old.samples, old.analyze_bg, old.draw_bg)
            } else {
                let buf = gpu::buffer(
                    device,
                    "Stereo scope samples",
                    data.len().next_power_of_two() as u64,
                    BufferUsages::STORAGE | BufferUsages::COPY_DST,
                );
                let resources = [
                    gpu::bg_buf(bindings::SAMPLES_BINDING, &buf),
                    gpu::bg_buf(bindings::POWERS_BINDING, &self.powers),
                    gpu::bg_buf(bindings::PARAMETERS_BINDING, &self.params),
                    gpu::bg_tex(bindings::PLOT_BINDING, &self.output),
                ];
                let analyze_bg = gpu::bind_group(
                    device,
                    "Audio analyze",
                    &self.analyze.layout,
                    &resources[..3],
                );
                let draw_bg = gpu::bind_group(device, "Audio draw", &self.draw.layout, &resources);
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
        }
        if self.plotted == Some(plot) {
            return Ok(&self.output);
        }
        let input = self.input.as_ref().expect("audio input uploaded");
        let params = AudioScopeParameters::new(input.frames, input.rate, COLUMNS, plot as u32);
        queue.write_buffer(&self.params, 0, params.as_bytes());
        let mut encoder = device.create_command_encoder(&Default::default());
        let analyze = plot != Plot::Waveform && !self.spectrum_ready;
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            if analyze {
                pass.set_pipeline(&self.analyze.pipeline);
                pass.set_bind_group(0, &input.analyze_bg, &[]);
                pass.dispatch_workgroups(COLUMNS, 1, 1);
            }
            pass.set_pipeline(&self.draw.pipeline);
            pass.set_bind_group(0, &input.draw_bg, &[]);
            pass.dispatch_workgroups(COLUMNS, 1, 1);
        }
        crate::submit(queue, encoder)?;
        self.spectrum_ready |= analyze;
        self.plotted = Some(plot);
        Ok(&self.output)
    }
}
