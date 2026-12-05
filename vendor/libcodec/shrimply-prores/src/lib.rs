// SPDX-License-Identifier: LGPL-3.0-or-later

//! Decode progressive Apple ProRes packets into WebGPU textures.

mod packet;

use packet::Picture;
use wgpu::util::DeviceExt;

pub struct Decoder {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: Option<[wgpu::ComputePipeline; 3]>,
    scratch: Option<[wgpu::Buffer; 2]>,
}

impl Decoder {
    /// Use the same device and queue as the compositor so decoded pixels stay on the GPU.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        Self {
            device,
            queue,
            pipelines: None,
            scratch: None,
        }
    }

    /// Decode a demuxed frame. Supply the sample depth from the stream's ProRes profile.
    pub fn decode(
        &mut self,
        packet: &[u8],
        depth: u32,
        size: [u32; 2],
    ) -> Result<wgpu::TextureView, &'static str> {
        let limits = self.device.limits();
        let storage_limit = limits
            .max_buffer_size
            .min(limits.max_storage_buffer_binding_size.into());
        if packet.len() as u64 > storage_limit.min(u64::from(u32::MAX / 8))
            || size
                .iter()
                .any(|&axis| axis > limits.max_texture_dimension_2d)
        {
            return Err("ProRes frame exceeds the WebGPU device limits");
        }
        let picture = Picture::parse(packet, depth, size)?;
        let bytes =
            |width: u32| u64::from(width) * u64::from(picture.padded[1]) * size_of::<i32>() as u64;
        let color_size = bytes(picture.padded[0] + 2 * picture.chroma_width);
        let alpha_size = if picture.alpha {
            bytes(picture.padded[0])
        } else {
            4
        };
        let groups = [
            [picture.slices.div_ceil(32), 3 + u32::from(picture.alpha), 1],
            [
                (picture.padded[0] + 2 * picture.chroma_width).div_ceil(32),
                picture.padded[1] / 8,
                1,
            ],
            [picture.size[0].div_ceil(8), picture.size[1].div_ceil(8), 1],
        ];
        if [
            color_size,
            alpha_size,
            size_of_val(picture.parameters.as_slice()) as u64,
        ]
        .into_iter()
        .any(|bytes| bytes > storage_limit)
            || groups
                .iter()
                .flatten()
                .any(|&axis| axis > limits.max_compute_workgroups_per_dimension)
        {
            return Err("ProRes frame exceeds the WebGPU storage or workgroup limits");
        }
        let sizes = [color_size, alpha_size];
        if self.scratch.as_ref().is_none_or(|buffers| {
            buffers
                .iter()
                .zip(sizes)
                .any(|(buffer, bytes)| buffer.size() < bytes)
        }) {
            self.scratch = Some(sizes.map(|size| {
                self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("ProRes reconstruction planes"),
                    size,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            }));
        }
        let [color, alpha] = self.scratch.as_ref().expect("allocated ProRes planes");
        let upload = |contents: &[u8]| {
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("ProRes packet and slice parameters"),
                    contents,
                    usage: wgpu::BufferUsages::STORAGE,
                })
        };
        let parameters = upload(bytemuck::cast_slice(&picture.parameters));
        let packet = upload(packet);
        let view = self
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Decoded ProRes"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                texture_binding_view_dimension: None,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let buffers = [&parameters, &packet, color, alpha];
        let entry = |binding| wgpu::BindGroupEntry {
            binding,
            resource: buffers[binding as usize].as_entire_binding(),
        };
        let bindings = [
            &[entry(0), entry(1), entry(2), entry(3)][..],
            &[entry(0), entry(2)],
            &[
                entry(0),
                entry(2),
                entry(3),
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        ];
        let mut commands = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Decode ProRes"),
            });
        commands.clear_buffer(color, 0, Some(color_size));
        if picture.alpha {
            commands.clear_buffer(alpha, 0, Some(alpha_size));
        }
        let pipelines = self.pipelines.get_or_insert_with(|| {
            let shader = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("ProRes"),
                    source: wgpu::ShaderSource::Wgsl(include_str!("prores.wgsl").into()),
                });
            ["entropy", "inverse", "rgba"].map(|entry| {
                self.device
                    .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                        label: Some(entry),
                        layout: None,
                        module: &shader,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        cache: None,
                    })
            })
        });
        for ((pipeline, entries), [x, y, z]) in pipelines.iter().zip(bindings).zip(groups) {
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries,
            });
            let mut pass = commands.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(x, y, z);
        }
        self.queue.submit([commands.finish()]);
        Ok(view)
    }
}
