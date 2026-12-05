//! Compose the complete preview in Vulkan before handing it to the display API.
use crate::{Buffer, ExternalImage, Renderer, Texture};
use ika_wgpu::{canvas::Canvas, scene::GpuRenderer};
use panko::Color;
use shrimply_gpu_vulkan::ExternalImage as WebGpuImage;

const RGBA: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

struct SharedImage {
    size: [u32; 2],
    webgpu: WebGpuImage,
    native: ExternalImage,
}

impl SharedImage {
    fn new(device: &wgpu::Device, size: [u32; 2]) -> Result<Self, String> {
        let webgpu = WebGpuImage::new(device, size)?;
        let native = ExternalImage::new(webgpu.export(device)?)?;
        Ok(Self {
            size,
            webgpu,
            native,
        })
    }

    fn acquire(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<(), String> {
        let mut command = device.create_command_encoder(&Default::default());
        self.webgpu.acquire_external(&mut command)?;
        queue
            .submit([command.finish()])
            .ok_or("Acquire Ika surface image")?;
        Ok(())
    }

    fn release(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<u64, String> {
        let mut layout = device.create_command_encoder(&Default::default());
        self.webgpu.prepare_external_layout(&mut layout);
        let mut release = device.create_command_encoder(&Default::default());
        self.webgpu.release_external(&mut release)?;
        self.webgpu
            .submit(queue, [layout.finish(), release.finish()], true)
    }
}

struct VideoImage {
    bridge: SharedImage,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    previous: Option<Buffer>,
}

pub(super) struct Composition {
    native: Renderer,
    device: wgpu::Device,
    queue: wgpu::Queue,
    canvas: GpuRenderer,
    mipmaps: Mipmaps,
    video: Option<VideoImage>,
    output: Option<SharedImage>,
}

impl Composition {
    pub(super) fn new() -> Result<Self, String> {
        let native = Renderer::new()?;
        let (device, queue) = shrimply_gpu_vulkan::device_for_uuid(native.device_uuid())?;
        let canvas = GpuRenderer::new(device.clone(), queue.clone(), RGBA);
        let mipmaps = Mipmaps::new(&device);
        Ok(Self {
            native,
            device,
            queue,
            canvas,
            mipmaps,
            video: None,
            output: None,
        })
    }

    pub(super) fn compose(
        &mut self,
        size: [u32; 2],
        video: Option<(&Buffer, [u32; 2])>,
        draw: impl FnOnce(&Canvas, Option<&wgpu::TextureView>),
    ) -> Result<Texture, String> {
        if let Some((frame, size)) = video {
            self.update_video(frame, size)?;
        }
        if self.output.as_ref().is_none_or(|image| image.size != size) {
            self.output = Some(SharedImage::new(&self.device, size)?);
        }
        let output = self.output.as_ref().expect("initialized preview surface");
        output.acquire(&self.device, &self.queue)?;
        let recording = Canvas::new(size);
        draw(
            &recording,
            video.and(self.video.as_ref()).map(|image| &image.view),
        );
        recording.render(
            &mut self.canvas,
            &output.webgpu.output.create_view(&Default::default()),
            Color::TRANSPARENT,
        )?;
        let ready = output.release(&self.device, &self.queue)?;
        let pixels = self.native.copy_external(&output.native, ready)?;
        let (texture, submission) = self.native.export_display_texture(&pixels, size)?;
        submission.wait()?;
        Ok(texture)
    }

    fn update_video(&mut self, buffer: &Buffer, size: [u32; 2]) -> Result<(), String> {
        let [width, height] = size;
        if self
            .video
            .as_ref()
            .is_none_or(|image| image.bridge.size != size)
        {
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
                usage: wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                texture_binding_view_dimension: None,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let bridge = SharedImage::new(&self.device, size)?;
            let mut command = self.device.create_command_encoder(&Default::default());
            {
                command.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &bridge.webgpu.output.create_view(&Default::default()),
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
            }
            self.queue
                .submit([command.finish()])
                .ok_or("Initialize Ika video bridge")?;
            self.video = Some(VideoImage {
                bridge,
                texture,
                view,
                previous: None,
            });
        }
        let video = self.video.as_mut().expect("initialized preview video");
        if video
            .previous
            .as_ref()
            .is_some_and(|previous| previous.address() == buffer.address())
        {
            return Ok(());
        }
        let ready = video.bridge.release(&self.device, &self.queue)?;
        self.native
            .copy_to_external(&video.bridge.native, buffer, ready)?;
        video.bridge.acquire(&self.device, &self.queue)?;
        let mut command = self.device.create_command_encoder(&Default::default());
        command.copy_texture_to_texture(
            video.bridge.webgpu.output.as_image_copy(),
            video.texture.as_image_copy(),
            video.texture.size(),
        );
        self.mipmaps
            .record(&self.device, &mut command, &video.texture);
        self.queue
            .submit([command.finish()])
            .ok_or("Copy Ika preview video")?;
        video.previous = Some(buffer.clone());
        Ok(())
    }
}

struct Mipmaps {
    pipeline: wgpu::RenderPipeline,
    bindings: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl Mipmaps {
    fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Ika video mipmaps"),
            source: wgpu::ShaderSource::Wgsl(include_str!("video_mips.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Ika video mipmaps"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: RGBA,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let bindings = pipeline.get_bind_group_layout(0);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline,
            bindings,
            sampler,
        }
    }

    fn record(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
    ) {
        let view = |base_mip_level| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        for level in 1..texture.mip_level_count() {
            let input = view(level - 1);
            let output = view(level);
            let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Ika video mip bindings"),
                layout: &self.bindings,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&input),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bindings, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
