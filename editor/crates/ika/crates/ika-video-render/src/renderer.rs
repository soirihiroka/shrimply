#[path = "arguments.rs"]
mod arguments;
#[path = "buffer.rs"]
mod buffer;
#[path = "denoise.rs"]
mod denoise;
#[path = "effects.rs"]
mod effects;
#[path = "gaussian.rs"]
mod gaussian;
#[path = "imported_frame.rs"]
mod imported_frame;
#[path = "obj.rs"]
mod obj;
#[path = "optical_flow.rs"]
mod optical_flow;
#[path = "video_surface.rs"]
mod video_surface;

pub use arguments::Arguments;
pub use buffer::Buffer;
pub use imported_frame::ImportedFrame;
pub use optical_flow::OpticalFlow;
pub use video_surface::decoder_backend;

use crate::device::{Device, checked_rgba_bytes, pod_bytes};
use ika_compositing::Region;
use shrimply_render_core::{LayerKind, Nv12LayerParams};
use std::sync::Arc;
use wgpu::util::DeviceExt;

include!(concat!(env!("OUT_DIR"), "/kernels.rs"));

#[derive(Clone)]
pub struct Submission {
    device: Arc<Device>,
    index: Option<wgpu::SubmissionIndex>,
}

impl Submission {
    pub(crate) fn empty(device: Arc<Device>) -> Self {
        Self {
            device,
            index: None,
        }
    }

    pub(crate) fn from_index(device: Arc<Device>, index: Option<wgpu::SubmissionIndex>) -> Self {
        Self { device, index }
    }

    pub fn completed(&self) -> Result<bool, String> {
        let Some(_) = &self.index else {
            return Ok(true);
        };
        match self.device.device.poll(wgpu::PollType::Poll) {
            Ok(wgpu::PollStatus::QueueEmpty) => Ok(true),
            Ok(wgpu::PollStatus::WaitSucceeded) => Ok(true),
            Ok(wgpu::PollStatus::Poll) => Ok(false),
            Err(error) => Err(format!("wgpu poll failed: {error}")),
        }
    }

    pub fn wait(&self) -> Result<(), String> {
        let Some(index) = self.index.clone() else {
            return Ok(());
        };
        self.device
            .device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: None,
            })
            .map(|_| ())
            .map_err(|error| format!("wgpu wait failed: {error}"))
    }
}

pub struct Frame {
    buffer: Buffer,
    submission: Submission,
}

impl Frame {
    pub fn into_parts(self) -> (Buffer, Submission) {
        (self.buffer, self.submission)
    }

    pub fn completed(&self) -> Result<bool, String> {
        self.submission.completed()
    }
}

pub struct Renderer {
    pub(crate) device: Arc<Device>,
    pub(crate) compositor: ika_compositing::Compositor,
    pub(crate) gaussian: Option<gaussian::State>,
    pub(crate) obj: Option<obj::State>,
    pub(crate) background_pipeline: Option<wgpu::ComputePipeline>,
    pub(crate) mip_pipeline: Option<wgpu::RenderPipeline>,
    pub(crate) linear_sampler: wgpu::Sampler,
}

impl Renderer {
    pub fn new() -> Result<Self, String> {
        let device = Device::get()?;
        let compositor =
            ika_compositing::Compositor::new(&device.device, wgpu::TextureFormat::Rgba8Unorm);
        let linear_sampler = device.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Ika linear sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Ok(Self {
            device,
            compositor,
            gaussian: None,
            obj: None,
            background_pipeline: None,
            mip_pipeline: None,
            linear_sampler,
        })
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.device.queue
    }

    pub fn compositor(&self) -> &ika_compositing::Compositor {
        &self.compositor
    }

    pub fn set_video_context_limit(&mut self, _maximum: usize) {}
    pub fn clear_video_contexts(&mut self) {}
    pub fn retire_native_transfers(&mut self) -> Result<(), String> {
        Ok(())
    }

    pub fn warmup(&mut self) -> Result<(), String> {
        for name in ["clear_canvas", "composite_layer", "nv12_to_rgba"] {
            if let Some(kernel) = KERNELS.iter().find(|k| k.name == name) {
                let _ = self.device.pipeline(kernel.name, kernel.wgsl);
            }
        }
        Ok(())
    }

    pub fn arguments(&self, name: &str) -> Result<Arguments, String> {
        let kernel = KERNELS
            .iter()
            .find(|k| k.name == name)
            .ok_or_else(|| format!("Unknown GPU compute kernel {name}"))?;
        Ok(Arguments::new(kernel))
    }

    pub fn upload(&self, bytes: &[u8]) -> Result<Buffer, String> {
        Buffer::upload(&self.device, bytes)
    }

    pub fn allocate(&self, length: usize) -> Result<Buffer, String> {
        Buffer::allocate(&self.device, length)
    }

    pub fn readback(&self, source: &Buffer) -> Result<Vec<u8>, String> {
        source.readback()
    }

    pub fn pack_texture_view(
        &self,
        source: &wgpu::TextureView,
    ) -> Result<(Buffer, Submission), String> {
        let size = source.texture().size();
        let output = self.allocate(checked_rgba_bytes(
            size.width,
            size.height,
            "Packed texture",
        )?)?;
        let mut encoder =
            self.device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika pack texture"),
                });
        self.compositor
            .pack_rgba(&self.device.device, &mut encoder, source, output.raw());
        let index = self.device.queue.submit(Some(encoder.finish()));
        Ok((output, Submission::from_index(self.device.clone(), index)))
    }

    pub fn unpack_to_texture(
        &mut self,
        buffer: &Buffer,
        size: [u32; 2],
        mipmaps: bool,
    ) -> wgpu::TextureView {
        let mip_level_count = if mipmaps {
            size[0].max(size[1]).max(1).ilog2() + 1
        } else {
            1
        };
        let texture = self.device.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Ika preview texture"),
            size: wgpu::Extent3d {
                width: size[0].max(1),
                height: size[1].max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let level0 = texture.create_view(&wgpu::TextureViewDescriptor {
            base_mip_level: 0,
            mip_level_count: Some(1),
            ..Default::default()
        });
        let mut encoder =
            self.device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika unpack preview"),
                });
        self.compositor.unpack_rgba(
            &self.device.device,
            &mut encoder,
            buffer.raw(),
            size[0],
            &level0,
        );
        if mip_level_count > 1 {
            self.generate_mips(&mut encoder, &texture, mip_level_count);
        }
        self.device.queue.submit(Some(encoder.finish()));
        texture.create_view(&Default::default())
    }

    pub(crate) fn generate_mips(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
        levels: u32,
    ) {
        let format = texture.format();
        let pipeline = if format == wgpu::TextureFormat::Rgba8Unorm {
            self.mip_pipeline
                .get_or_insert_with(|| create_mip_pipeline(&self.device.device, format))
                as &wgpu::RenderPipeline
        } else {
            // Rare HDR environment mipmaps (Rgba16Float)
            let p = create_mip_pipeline(&self.device.device, format);
            let layout = p.get_bind_group_layout(0);
            for level in 1..levels {
                blit_mip_level(
                    &self.device.device,
                    encoder,
                    &p,
                    &layout,
                    &self.linear_sampler,
                    texture,
                    level,
                );
            }
            return;
        };
        let layout = pipeline.get_bind_group_layout(0);
        for level in 1..levels {
            blit_mip_level(
                &self.device.device,
                encoder,
                pipeline,
                &layout,
                &self.linear_sampler,
                texture,
                level,
            );
        }
    }

    pub fn dispatch(&self, arguments: Arguments, extent: [usize; 3]) -> Result<Submission, String> {
        self.dispatch_batch_extents(std::iter::once((&arguments, extent)))
    }

    pub fn dispatch_batch<'a>(
        &self,
        stages: impl IntoIterator<Item = &'a Arguments>,
        extent: [usize; 3],
    ) -> Result<Submission, String> {
        self.dispatch_batch_extents(stages.into_iter().map(|args| (args, extent)))
    }

    pub fn dispatch_batch_extents<'a>(
        &self,
        stages: impl IntoIterator<Item = (&'a Arguments, [usize; 3])>,
    ) -> Result<Submission, String> {
        let mut encoder =
            self.device
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("Ika compute batch"),
                });
        let mut any = false;
        for (args, extent) in stages {
            if extent.contains(&0) {
                continue;
            }
            any = true;
            let compiled = self.device.pipeline(args.kernel.name, args.kernel.wgsl);
            let uniform_buf = args.kernel.uniform_binding.map(|_| {
                let bytes = if args.uniform_bytes.is_empty() {
                    &[0u8; 16][..]
                } else {
                    &args.uniform_bytes
                };
                self.device
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some(args.kernel.name),
                        contents: bytes,
                        usage: wgpu::BufferUsages::UNIFORM,
                    })
            });
            let mut entries = Vec::with_capacity(args.kernel.bindings.len() + 1);
            if let (Some(binding), Some(buf)) = (args.kernel.uniform_binding, uniform_buf.as_ref())
            {
                entries.push(wgpu::BindGroupEntry {
                    binding,
                    resource: buf.as_entire_binding(),
                });
            }
            for (spec, (_, buf)) in args.kernel.bindings.iter().zip(&args.buffers) {
                let raw = buf.as_ref().map_or(&self.device.dummy_storage, Buffer::raw);
                entries.push(wgpu::BindGroupEntry {
                    binding: spec.binding,
                    resource: raw.as_entire_binding(),
                });
            }
            let bind_group = self
                .device
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(args.kernel.name),
                    layout: &compiled.layout,
                    entries: &entries,
                });
            let [gx, gy, gz] = [
                (extent[0] as u32).div_ceil(args.kernel.workgroup[0]),
                (extent[1] as u32).div_ceil(args.kernel.workgroup[1]),
                (extent[2] as u32).div_ceil(args.kernel.workgroup[2]),
            ];
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(args.kernel.name),
                timestamp_writes: None,
            });
            pass.set_pipeline(&compiled.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.dispatch_workgroups(gx, gy, gz);
        }
        if !any {
            return Ok(Submission::empty(self.device.clone()));
        }
        let index = self.device.queue.submit(Some(encoder.finish()));
        Ok(Submission::from_index(self.device.clone(), index))
    }

    pub fn composite_buffers(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        width: u32,
        height: u32,
        background: u32,
    ) -> Result<Frame, String> {
        self.composite_buffers_with_transforms(layers, &[], width, height, background)
    }

    pub fn composite_buffers_with_transforms(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        transforms: &[panko::Mat3],
        width: u32,
        height: u32,
        background: u32,
    ) -> Result<Frame, String> {
        self.composite_region(
            layers,
            transforms,
            Region::full([width, height]),
            background,
        )
    }

    pub fn composite_region(
        &mut self,
        layers: &[(Nv12LayerParams, Buffer)],
        transforms: &[panko::Mat3],
        region: Region,
        background: u32,
    ) -> Result<Frame, String> {
        let [width, height] = region.size;
        let bytes = checked_rgba_bytes(width, height, "Composite output")?;
        let output = self.allocate(bytes)?;
        let count = width as u32 * height as u32;
        if layers.is_empty() {
            let mut args = self.arguments("clear_canvas")?;
            args.set_buffer("output", &output)?
                .set_val("output_count", count)?
                .set_val("background", background)?;
            let submission = self.dispatch(args, [count as usize, 1, 1])?;
            return Ok(Frame {
                buffer: output,
                submission,
            });
        }
        let transforms_buf = if transforms.is_empty() {
            None
        } else {
            let packed: Vec<[[f32; 4]; 3]> = transforms
                .iter()
                .map(|m| {
                    [
                        m.x_axis.extend(0.0).to_array(),
                        m.y_axis.extend(0.0).to_array(),
                        m.z_axis.extend(0.0).to_array(),
                    ]
                })
                .collect();
            Some(self.upload(pod_bytes(&packed))?)
        };
        let transform_count =
            u32::try_from(transforms.len()).map_err(|_| "Motion transform count overflow")?;
        let mut stages = Vec::with_capacity(layers.len());
        for (index, (params, buffer)) in layers.iter().enumerate() {
            let mut args = self.arguments("composite_layer")?;
            if params.kind == LayerKind::Nv12 {
                args.set_buffer("y_plane", buffer)?
                    .set_buffer("uv_plane", buffer)?
                    .set_opt_buffer("rgba", None)?;
            } else {
                args.set_opt_buffer("y_plane", None)?
                    .set_opt_buffer("uv_plane", None)?
                    .set_buffer("rgba", buffer)?;
            }
            args.set_opt_buffer("transforms", transforms_buf.as_ref())?
                .set_buffer("output", &output)?;
            set_layer_params(&mut args, params)?;
            args.set_val("transform_count", transform_count)?
                .set_val("width", width)?
                .set_val("height", height)?
                .set_val("origin_x", region.origin[0])?
                .set_val("origin_y", region.origin[1])?
                .set_val("clear_first", u32::from(index == 0))?
                .set_val("background", background)?;
            stages.push(args);
        }
        let submission = self.dispatch_batch(&stages, [width as usize, height as usize, 1])?;
        Ok(Frame {
            buffer: output,
            submission,
        })
    }
}

fn set_layer_params(args: &mut Arguments, p: &Nv12LayerParams) -> Result<(), String> {
    for (i, v) in p.crop.iter().enumerate() {
        args.set_val(&format!("p.crop[{i}]"), *v)?;
    }
    for (i, v) in p.padding.iter().enumerate() {
        args.set_val(&format!("p.padding[{i}]"), *v)?;
    }
    args.set_val("p.y_pitch", p.y_pitch)?
        .set_val("p.uv_pitch", p.uv_pitch)?
        .set_val("p.rgba_pitch", p.rgba_pitch)?
        .set_val("p.source_width", p.source_width)?
        .set_val("p.source_height", p.source_height)?
        .set_val("p.canvas_width", p.canvas_width)?
        .set_matrix3("p.inverse", p.inverse)?
        .set_val("p.motion_transform_offset", p.motion_transform_offset)?
        .set_val("p.motion_transform_count", p.motion_transform_count)?
        .set_val("p.motion_sample_count", p.motion_sample_count)?
        .set_val("p.opacity", p.opacity)?
        .set_val("p.blend_mode", p.blend_mode as u32)?
        .set_val("p.sample_method", p.sample_method as u32)?
        .set_val("p.address_mode", p.address_mode as u32)?
        .set_val("p.kind", p.kind as u32)?;
    Ok(())
}

fn create_mip_pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Ika video mips"),
        source: wgpu::ShaderSource::Wgsl(video_mips::WGSL.trim_end_matches('\0').into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Ika video mips"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some(video_mips::VERTEX_ENTRY),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(video_mips::FRAGMENT_ENTRY),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn blit_mip_level(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    texture: &wgpu::Texture,
    level: u32,
) {
    let src = texture.create_view(&wgpu::TextureViewDescriptor {
        base_mip_level: level - 1,
        mip_level_count: Some(1),
        ..Default::default()
    });
    let dst = texture.create_view(&wgpu::TextureViewDescriptor {
        base_mip_level: level,
        mip_level_count: Some(1),
        ..Default::default()
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Ika mip blit"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: video_mips::PIXELS_BINDING,
                resource: wgpu::BindingResource::TextureView(&src),
            },
            wgpu::BindGroupEntry {
                binding: video_mips::LINEAR_FILTER_BINDING,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Ika mip blit"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &dst,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, &bind_group, &[]);
    pass.draw(0..3, 0..1);
}
