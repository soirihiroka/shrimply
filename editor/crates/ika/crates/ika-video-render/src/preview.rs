//! Draw the preview canvas with Ika WebGPU and prepare its display texture.
use crate::{Buffer, ExternalImage, Renderer, Submission, Texture};
pub use ika_wgpu::scene::ImageSampling;
use ika_wgpu::{canvas::Canvas, scene::GpuRenderer};
use panko::Color;
use shrimply_gpu_vulkan::ExternalImage as WebGpuImage;
use std::collections::VecDeque;

#[path = "waveform.rs"]
mod waveform;
use waveform::Waveform;
pub use waveform::{WaveformInput, WaveformMode};

const RGBA: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

mod mip_shader {
    include!(concat!(env!("OUT_DIR"), "/video_mips_bindings.rs"));
}

struct SharedImage {
    // Transfer commands reference the imports and must retire before those fields.
    transfers: VecDeque<Submission>,
    size: [u32; 2],
    webgpu: WebGpuImage,
    native: ExternalImage,
    available: Option<u64>,
}

impl SharedImage {
    fn new(device: &wgpu::Device, size: [u32; 2]) -> Result<Self, String> {
        let webgpu = WebGpuImage::new(device, size)?;
        let native = ExternalImage::new(webgpu.export(device)?)?;
        Ok(Self {
            transfers: VecDeque::new(),
            size,
            webgpu,
            native,
            available: None,
        })
    }

    fn new_input(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: [u32; 2],
    ) -> Result<Self, String> {
        let image = Self::new(device, size)?;
        let mut command = device.create_command_encoder(&Default::default());
        command.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &image.webgpu.output.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        queue
            .submit([command.finish()])
            .ok_or("Initialize Ika video bridge")?;
        Ok(image)
    }

    fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        renderer: &Renderer,
        buffer: &Buffer,
    ) -> Result<(), String> {
        let (ready, done) = self.release(device, queue)?;
        self.transfers.push_back(renderer.copy_to_external_async(
            &self.native,
            buffer,
            ready,
            done,
        )?);
        self.acquire(device, queue)
    }

    fn release(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<(u64, u64), String> {
        let (ready, done) = self.webgpu.release_for_transfer(device, queue)?;
        self.available = Some(done);
        Ok((ready, done))
    }

    fn acquire(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<(), String> {
        while let Some(transfer) = self.transfers.front() {
            if !transfer.completed()? {
                break;
            }
            self.transfers.pop_front();
        }
        self.webgpu
            .acquire_after_transfer(device, queue, self.available.take())
    }
}

struct VideoImage {
    bridge: SharedImage,
    passes: Vec<MipPass>,
    view: wgpu::TextureView,
    previous: Option<Buffer>,
    mipmaps_ready: bool,
}

pub struct DisplayFrame(pub(super) Texture);

/// Independent image lifetime for a second stream on the same composition device.
#[derive(Default)]
pub struct VideoStream(Option<VideoImage>);

pub struct Composition {
    native: Renderer,
    device: wgpu::Device,
    queue: wgpu::Queue,
    canvas: Option<GpuRenderer>,
    mipmaps: Option<Mipmaps>,
    video: Option<VideoImage>,
    output: Option<SharedImage>,
    waveform: Option<Waveform>,
    scope_output: Option<SharedImage>,
}

impl Composition {
    pub fn gpu(&self) -> (&wgpu::Device, &wgpu::Queue) {
        (&self.device, &self.queue)
    }

    pub fn device_uuid(&self) -> [u8; 16] {
        self.native.device_uuid()
    }

    pub fn new() -> Result<Self, String> {
        let native = Renderer::new()?;
        let (device, queue) = shrimply_gpu_vulkan::device_for_uuid(native.device_uuid())?;
        ika_wgpu::scene::set_shared_device(device.clone(), queue.clone());
        Ok(Self {
            native,
            device,
            queue,
            canvas: None,
            mipmaps: None,
            video: None,
            output: None,
            waveform: None,
            scope_output: None,
        })
    }

    pub fn compose(
        &mut self,
        size: [u32; 2],
        video: Option<(&Buffer, [u32; 2])>,
        needs_mipmaps: bool,
        draw: impl FnOnce(&Canvas, Option<&wgpu::TextureView>),
    ) -> Result<DisplayFrame, String> {
        let recording = Canvas::new(size);
        draw(&recording, self.video_view(video, needs_mipmaps)?);
        self.render_canvas(&recording, Color::TRANSPARENT)
    }

    /// Sample the compositor's GPU buffer from another Ika render target on
    /// this composition's device, such as a window swapchain.
    pub fn video_view(
        &mut self,
        video: Option<(&Buffer, [u32; 2])>,
        needs_mipmaps: bool,
    ) -> Result<Option<&wgpu::TextureView>, String> {
        let Some((buffer, size)) = video else {
            return Ok(None);
        };
        self.update_video(None, buffer, size, needs_mipmaps)
            .map(Some)
    }

    pub fn stream_view<'a>(
        &'a mut self,
        stream: &'a mut VideoStream,
        buffer: &Buffer,
        size: [u32; 2],
        needs_mipmaps: bool,
    ) -> Result<&'a wgpu::TextureView, String> {
        self.update_video(Some(stream), buffer, size, needs_mipmaps)
    }

    pub fn render_canvas(&mut self, canvas: &Canvas, clear: Color) -> Result<DisplayFrame, String> {
        self.present_canvas(canvas, clear, false)
    }

    pub fn render_scope_canvas(
        &mut self,
        canvas: &Canvas,
        clear: Color,
    ) -> Result<DisplayFrame, String> {
        self.present_canvas(canvas, clear, true)
    }

    pub fn waveform(
        &mut self,
        size: [u32; 2],
        input: WaveformInput<'_>,
        mode: WaveformMode,
    ) -> Result<DisplayFrame, String> {
        let recording = self.waveform_canvas(size, input, mode)?;
        self.present_canvas(&recording, ika_wgpu::waveform::Waveform::BACKGROUND, true)
    }

    pub fn waveform_canvas(
        &mut self,
        size: [u32; 2],
        input: WaveformInput<'_>,
        mode: WaveformMode,
    ) -> Result<Canvas, String> {
        let recording = Canvas::new(size);
        self.waveform_plot(input, mode)?.draw(&recording);
        Ok(recording)
    }

    pub fn waveform_plot(
        &mut self,
        input: WaveformInput<'_>,
        mode: WaveformMode,
    ) -> Result<&ika_wgpu::waveform::Waveform, String> {
        if let WaveformInput::Composite(buffer, size) = input {
            self.update_video(None, buffer, size, false)?;
        }
        let waveform = self
            .waveform
            .get_or_insert_with(|| Waveform::new(&self.device));
        let sample = match input {
            WaveformInput::Composite(buffer, _) => self
                .video
                .as_ref()
                .map(|video| (buffer, video.bridge.webgpu.output.clone())),
            WaveformInput::Clip(buffer, size) => {
                let texture = if let Some(video) = &self.video
                    && video.bridge.size == size
                    && video
                        .previous
                        .as_ref()
                        .is_some_and(|current| current.address() == buffer.address())
                {
                    video.bridge.webgpu.output.clone()
                } else {
                    waveform.clip_texture(&self.device, &self.queue, &self.native, buffer, size)?
                };
                Some((buffer, texture))
            }
            WaveformInput::Empty => None,
        };
        waveform.update(&self.device, &self.queue, sample, mode)
    }

    fn present_canvas(
        &mut self,
        recording: &Canvas,
        clear: Color,
        scope: bool,
    ) -> Result<DisplayFrame, String> {
        let size = recording.size();
        let surface = if scope {
            &mut self.scope_output
        } else {
            &mut self.output
        };
        if surface.as_ref().is_none_or(|image| image.size != size) {
            *surface = Some(SharedImage::new(&self.device, size)?);
        }
        let result = (|| {
            let output = surface.as_mut().expect("initialized preview surface");
            output.acquire(&self.device, &self.queue)?;
            recording.render(
                self.canvas.get_or_insert_with(|| {
                    GpuRenderer::new(self.device.clone(), self.queue.clone(), RGBA)
                }),
                &output.webgpu.output.create_view(&Default::default()),
                clear,
            )?;
            let (ready, done) = output.release(&self.device, &self.queue)?;
            let (texture, transfer) =
                self.native
                    .copy_external_to_display(&output.native, ready, done)?;
            output.transfers.push_back(transfer);
            Ok(DisplayFrame(texture))
        })();
        if result.is_err() {
            *surface = None;
        }
        result
    }

    fn update_video<'a>(
        &'a mut self,
        stream: Option<&'a mut VideoStream>,
        buffer: &Buffer,
        size: [u32; 2],
        needs_mipmaps: bool,
    ) -> Result<&'a wgpu::TextureView, String> {
        let slot = stream.map_or(&mut self.video, |stream| &mut stream.0);
        let [width, height] = size;
        if width == 0
            || height == 0
            || (width as usize)
                .checked_mul(height as usize)
                .and_then(|pixels| pixels.checked_mul(size_of::<u32>()))
                != Some(buffer.len())
        {
            return Err("Ika preview frame dimensions do not match its buffer".into());
        }
        let mipmaps = self
            .mipmaps
            .get_or_insert_with(|| Mipmaps::new(&self.device));
        if slot.as_ref().is_none_or(|image| image.bridge.size != size) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Ika preview video"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: width.max(height).ilog2() + 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: RGBA,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                texture_binding_view_dimension: None,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let bridge = SharedImage::new_input(&self.device, &self.queue, size)?;
            let passes = mipmaps.prepare(&self.device, &bridge.webgpu.output, &texture);
            *slot = Some(VideoImage {
                bridge,
                passes,
                view,
                previous: None,
                mipmaps_ready: false,
            });
        }
        let video = slot.as_mut().expect("initialized preview video");
        let unchanged = video
            .previous
            .as_ref()
            .is_some_and(|previous| previous.address() == buffer.address());
        let result = (|| {
            if unchanged && (!needs_mipmaps || video.mipmaps_ready) {
                return Ok(());
            }
            if !unchanged {
                video
                    .bridge
                    .upload(&self.device, &self.queue, &self.native, buffer)?;
            }
            let mut command = self.device.create_command_encoder(&Default::default());
            if !unchanged {
                let passes = if needs_mipmaps {
                    &video.passes[..]
                } else {
                    &video.passes[..1]
                };
                mipmaps.record(&mut command, passes, 0);
                video.mipmaps_ready = needs_mipmaps;
            } else {
                mipmaps.record(&mut command, &video.passes[1..], 1);
                video.mipmaps_ready = true;
            }
            self.queue
                .submit([command.finish()])
                .ok_or("Prepare Ika preview video textures")?;
            video.previous = Some(buffer.clone());
            Ok(())
        })();
        if let Err(error) = result {
            *slot = None;
            return Err(error);
        }
        Ok(&slot.as_ref().expect("uploaded preview video").view)
    }
}

struct MipPass {
    output: wgpu::TextureView,
    bindings: wgpu::BindGroup,
}

struct Mipmaps {
    base: wgpu::RenderPipeline,
    downsample: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
}

impl Mipmaps {
    fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Ika video mipmaps"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!(concat!(env!("OUT_DIR"), "/video_mips.wgsl"))
                    .trim_end_matches('\0')
                    .into(),
            ),
        });
        let output = [Some(wgpu::ColorTargetState {
            format: RGBA,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let pipeline = |entry| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(mip_shader::VERTEX_ENTRY),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &output,
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        assert_eq!(mip_shader::PIXELS_GROUP, mip_shader::LINEAR_FILTER_GROUP);
        Self {
            base: pipeline(mip_shader::PREMULTIPLY_ENTRY),
            downsample: pipeline(mip_shader::FRAGMENT_ENTRY),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                min_filter: wgpu::FilterMode::Linear,
                mag_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    fn prepare(
        &self,
        device: &wgpu::Device,
        straight: &wgpu::Texture,
        texture: &wgpu::Texture,
    ) -> Vec<MipPass> {
        let base = self.base.get_bind_group_layout(mip_shader::PIXELS_GROUP);
        let downsample = self
            .downsample
            .get_bind_group_layout(mip_shader::PIXELS_GROUP);
        let mut input = straight.create_view(&Default::default());
        let mut passes = Vec::with_capacity(texture.mip_level_count() as usize);
        for level in 0..texture.mip_level_count() {
            let output = texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            });
            let entries = [
                wgpu::BindGroupEntry {
                    binding: mip_shader::PIXELS_BINDING,
                    resource: wgpu::BindingResource::TextureView(&input),
                },
                wgpu::BindGroupEntry {
                    binding: mip_shader::LINEAR_FILTER_BINDING,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ];
            let (layout, entries) = if level == 0 {
                (&base, &entries[..1])
            } else {
                (&downsample, &entries[..])
            };
            let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Ika video mip bindings"),
                layout,
                entries,
            });
            input = output.clone();
            passes.push(MipPass { output, bindings });
        }
        passes
    }

    fn record(&self, encoder: &mut wgpu::CommandEncoder, passes: &[MipPass], first_level: usize) {
        for (offset, mip) in passes.iter().enumerate() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &mip.output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(if first_level + offset == 0 {
                &self.base
            } else {
                &self.downsample
            });
            pass.set_bind_group(mip_shader::PIXELS_GROUP, &mip.bindings, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
