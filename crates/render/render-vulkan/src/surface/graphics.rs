use crate::{Buffer, Texture, device::Device};
use ash::vk;
use panko::Color;
use std::{io::Cursor, sync::Arc};

/// How a sampled source is placed on a native presentation surface.
#[derive(Clone, Copy, Default)]
pub enum Sampling {
    Nearest,
    #[default]
    Linear,
    Mipmapped,
}

#[derive(Clone, Copy)]
pub struct Layer<'a> {
    pub texture: &'a Texture,
    /// Physical x, y, width and height in the destination.
    pub rect: [f32; 4],
    /// Physical left, top, right and bottom.
    pub clip: Option<[f32; 4]>,
    /// Clockwise quarter turns.
    pub turns: u32,
    pub premultiplied: bool,
    pub sampling: Sampling,
}

impl<'a> Layer<'a> {
    pub fn full(texture: &'a Texture, extent: (u32, u32)) -> Self {
        Self {
            texture,
            rect: [0., 0., extent.0 as f32, extent.1 as f32],
            clip: None,
            turns: 0,
            premultiplied: false,
            sampling: Sampling::Linear,
        }
    }
}

const MAX_LAYERS: usize = 8;
const STAGES: vk::ShaderStageFlags = vk::ShaderStageFlags::from_raw(
    vk::ShaderStageFlags::VERTEX.as_raw() | vk::ShaderStageFlags::FRAGMENT.as_raw(),
);

pub(super) struct Graphics {
    shared: Arc<Device>,
    pool: vk::CommandPool,
    command: vk::CommandBuffer,
    set_pool: vk::DescriptorPool,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    samplers: [vk::Sampler; 3],
    format: vk::Format,
    final_layout: vk::ImageLayout,
    render_pass: vk::RenderPass,
    pipeline: vk::Pipeline,
    targets: Vec<(vk::ImageView, vk::Framebuffer)>,
    sources: Vec<(vk::ImageView, Texture)>,
}

impl Graphics {
    pub(super) fn new(
        shared: Arc<Device>,
        final_layout: vk::ImageLayout,
    ) -> Result<Self, vk::Result> {
        let mut graphics = Self {
            shared,
            pool: vk::CommandPool::null(),
            command: vk::CommandBuffer::null(),
            set_pool: vk::DescriptorPool::null(),
            set_layout: vk::DescriptorSetLayout::null(),
            layout: vk::PipelineLayout::null(),
            samplers: [vk::Sampler::null(); 3],
            format: vk::Format::UNDEFINED,
            final_layout,
            render_pass: vk::RenderPass::null(),
            pipeline: vk::Pipeline::null(),
            targets: Vec::new(),
            sources: Vec::new(),
        };
        let gpu = &graphics.shared.raw;
        unsafe {
            graphics.pool = gpu.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(graphics.shared.family)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )?;
            graphics.command = gpu.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(graphics.pool)
                    .command_buffer_count(1),
            )?[0];
            let types = [
                vk::DescriptorType::SAMPLED_IMAGE,
                vk::DescriptorType::SAMPLER,
            ];
            let bindings = std::array::from_fn::<_, 2, _>(|binding| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(binding as u32)
                    .descriptor_type(types[binding])
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::FRAGMENT)
            });
            graphics.set_layout = gpu.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            graphics.set_pool = gpu.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(MAX_LAYERS as u32)
                    .pool_sizes(&types.map(|ty| vk::DescriptorPoolSize {
                        ty,
                        descriptor_count: MAX_LAYERS as u32,
                    })),
                None,
            )?;
            graphics.layout = gpu.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&[graphics.set_layout])
                    .push_constant_ranges(&[vk::PushConstantRange::default()
                        .stage_flags(STAGES)
                        .size(32)]),
                None,
            )?;
            for (index, sampler) in graphics.samplers.iter_mut().enumerate() {
                let filter = if index == 0 {
                    vk::Filter::NEAREST
                } else {
                    vk::Filter::LINEAR
                };
                *sampler = gpu.create_sampler(
                    &vk::SamplerCreateInfo::default()
                        .min_filter(filter)
                        .mag_filter(filter)
                        .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                        .max_lod(if index == 2 { vk::LOD_CLAMP_NONE } else { 0. })
                        .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                        .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                    None,
                )?;
            }
        }
        Ok(graphics)
    }

    /// Call after the host queue has retired all older swapchain uses.
    pub(super) fn set_targets(
        &mut self,
        images: &[vk::Image],
        format: vk::Format,
        extent: vk::Extent2D,
    ) -> Result<(), vk::Result> {
        self.clear_targets();
        if self.format != format {
            self.rebuild_pipeline(format)?;
        }
        let gpu = &self.shared.raw;
        for &image in images {
            let view = image_view(gpu, image, format, 1)?;
            self.targets.push((view, vk::Framebuffer::null()));
            let target = self
                .targets
                .last_mut()
                .expect("allocated presentation target");
            target.1 = unsafe {
                gpu.create_framebuffer(
                    &vk::FramebufferCreateInfo::default()
                        .render_pass(self.render_pass)
                        .attachments(&[view])
                        .width(extent.width)
                        .height(extent.height)
                        .layers(1),
                    None,
                )
            }?;
        }
        Ok(())
    }

    pub(super) fn clear_targets(&mut self) {
        let gpu = &self.shared.raw;
        for (view, framebuffer) in self.targets.drain(..) {
            unsafe {
                gpu.destroy_framebuffer(framebuffer, None);
                gpu.destroy_image_view(view, None);
            }
        }
    }

    fn rebuild_pipeline(&mut self, format: vk::Format) -> Result<(), vk::Result> {
        let gpu = &self.shared.raw;
        unsafe {
            gpu.destroy_pipeline(std::mem::take(&mut self.pipeline), None);
            gpu.destroy_render_pass(std::mem::take(&mut self.render_pass), None);
            let dependencies = [
                vk::SubpassDependency::default()
                    .src_subpass(vk::SUBPASS_EXTERNAL)
                    .dst_subpass(0)
                    .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                    .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                    .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE),
                vk::SubpassDependency::default()
                    .src_subpass(0)
                    .dst_subpass(vk::SUBPASS_EXTERNAL)
                    .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                    .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                    .dst_stage_mask(vk::PipelineStageFlags::TRANSFER)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_READ),
            ];
            let count = 1 + usize::from(self.final_layout == vk::ImageLayout::TRANSFER_SRC_OPTIMAL);
            self.render_pass = gpu.create_render_pass(
                &vk::RenderPassCreateInfo::default()
                    .attachments(&[vk::AttachmentDescription::default()
                        .format(format)
                        .samples(vk::SampleCountFlags::TYPE_1)
                        .load_op(vk::AttachmentLoadOp::CLEAR)
                        .store_op(vk::AttachmentStoreOp::STORE)
                        .initial_layout(vk::ImageLayout::UNDEFINED)
                        .final_layout(self.final_layout)])
                    .subpasses(&[vk::SubpassDescription::default()
                        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
                        .color_attachments(&[vk::AttachmentReference {
                            attachment: 0,
                            layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                        }])])
                    .dependencies(&dependencies[..count]),
                None,
            )?;
        }
        self.pipeline = self.make_pipeline()?;
        self.format = format;
        Ok(())
    }

    fn make_pipeline(&self) -> Result<vk::Pipeline, vk::Result> {
        let gpu = &self.shared.raw;
        let shaders = [
            (
                vk::ShaderStageFlags::VERTEX,
                c"vertex",
                include_bytes!(concat!(env!("OUT_DIR"), "/present_vertex.spv")).as_slice(),
            ),
            (
                vk::ShaderStageFlags::FRAGMENT,
                c"fragment",
                include_bytes!(concat!(env!("OUT_DIR"), "/present_fragment.spv")).as_slice(),
            ),
        ];
        let mut modules = Vec::with_capacity(shaders.len());
        let result = (|| unsafe {
            for &(stage, entry, code) in &shaders {
                let words = ash::util::read_spv(&mut Cursor::new(code)).expect("built SPIR-V");
                let module = gpu.create_shader_module(
                    &vk::ShaderModuleCreateInfo::default().code(&words),
                    None,
                )?;
                modules.push(
                    vk::PipelineShaderStageCreateInfo::default()
                        .stage(stage)
                        .name(entry)
                        .module(module),
                );
            }
            let blend = [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(true)
                .src_color_blend_factor(vk::BlendFactor::ONE)
                .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .src_alpha_blend_factor(vk::BlendFactor::ONE)
                .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
                .color_write_mask(vk::ColorComponentFlags::RGBA)];
            let result = gpu.create_graphics_pipelines(
                vk::PipelineCache::null(),
                &[vk::GraphicsPipelineCreateInfo::default()
                    .stages(&modules)
                    .vertex_input_state(&vk::PipelineVertexInputStateCreateInfo::default())
                    .input_assembly_state(
                        &vk::PipelineInputAssemblyStateCreateInfo::default()
                            .topology(vk::PrimitiveTopology::TRIANGLE_STRIP),
                    )
                    .viewport_state(
                        &vk::PipelineViewportStateCreateInfo::default()
                            .viewport_count(1)
                            .scissor_count(1),
                    )
                    .rasterization_state(
                        &vk::PipelineRasterizationStateCreateInfo::default().line_width(1.),
                    )
                    .multisample_state(
                        &vk::PipelineMultisampleStateCreateInfo::default()
                            .rasterization_samples(vk::SampleCountFlags::TYPE_1),
                    )
                    .color_blend_state(
                        &vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend),
                    )
                    .dynamic_state(
                        &vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&[
                            vk::DynamicState::VIEWPORT,
                            vk::DynamicState::SCISSOR,
                        ]),
                    )
                    .layout(self.layout)
                    .render_pass(self.render_pass)],
                None,
            );
            match result {
                Ok(pipelines) => Ok(pipelines[0]),
                Err((pipelines, error)) => {
                    for pipeline in pipelines {
                        gpu.destroy_pipeline(pipeline, None);
                    }
                    Err(error)
                }
            }
        })();
        for module in modules {
            unsafe { gpu.destroy_shader_module(module.module, None) };
        }
        result
    }

    /// The host has waited for the previous submission's fence.
    pub(super) fn record(
        &mut self,
        index: usize,
        extent: vk::Extent2D,
        clear: Color,
        layers: &[Layer<'_>],
        copy: Option<(&Texture, &Buffer)>,
    ) -> Result<vk::CommandBuffer, vk::Result> {
        assert!(layers.len() <= MAX_LAYERS, "native surface layer count");
        let gpu = &self.shared.raw;
        let barrier_viewport = vk::Viewport {
            width: extent.width as f32,
            height: extent.height as f32,
            max_depth: 1.,
            ..Default::default()
        };
        unsafe {
            gpu.reset_command_pool(self.pool, vk::CommandPoolResetFlags::empty())?;
            gpu.reset_descriptor_pool(self.set_pool, vk::DescriptorPoolResetFlags::empty())?;
            for (view, _) in self.sources.drain(..) {
                gpu.destroy_image_view(view, None);
            }
            let layouts = [self.set_layout; MAX_LAYERS];
            let sets = if layers.is_empty() {
                Vec::new()
            } else {
                gpu.allocate_descriptor_sets(
                    &vk::DescriptorSetAllocateInfo::default()
                        .descriptor_pool(self.set_pool)
                        .set_layouts(&layouts[..layers.len()]),
                )?
            };
            gpu.begin_command_buffer(
                self.command,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            let area = vk::Rect2D {
                extent,
                ..Default::default()
            };
            gpu.cmd_begin_render_pass(
                self.command,
                &vk::RenderPassBeginInfo::default()
                    .render_pass(self.render_pass)
                    .framebuffer(self.targets[index].1)
                    .render_area(area)
                    .clear_values(&[vk::ClearValue {
                        color: vk::ClearColorValue {
                            float32: clear.premultiply().to_array(),
                        },
                    }]),
                vk::SubpassContents::INLINE,
            );
            gpu.cmd_bind_pipeline(self.command, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            gpu.cmd_set_viewport(self.command, 0, &[barrier_viewport]);
            for (layer, set) in layers.iter().zip(sets) {
                let clip = layer.clip.map_or(area, |bounds| scissor(bounds, extent));
                if clip.extent.width == 0 || clip.extent.height == 0 {
                    continue;
                }
                let texture = layer.texture;
                let view = image_view(
                    gpu,
                    texture.image(),
                    vk::Format::R8G8B8A8_UNORM,
                    texture.levels(),
                )?;
                self.sources.push((view, texture.clone()));
                let layout = if texture.mipmapped() {
                    vk::ImageLayout::GENERAL
                } else {
                    vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
                };
                let sampler = match layer.sampling {
                    Sampling::Nearest => self.samplers[0],
                    Sampling::Linear => self.samplers[1],
                    Sampling::Mipmapped => self.samplers[2],
                };
                gpu.update_descriptor_sets(
                    &[
                        vk::WriteDescriptorSet::default()
                            .dst_set(set)
                            .dst_binding(0)
                            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                            .image_info(&[vk::DescriptorImageInfo::default()
                                .image_view(view)
                                .image_layout(layout)]),
                        vk::WriteDescriptorSet::default()
                            .dst_set(set)
                            .dst_binding(1)
                            .descriptor_type(vk::DescriptorType::SAMPLER)
                            .image_info(&[vk::DescriptorImageInfo::default().sampler(sampler)]),
                    ],
                    &[],
                );
                let mut push = [0; 32];
                for (slot, value) in push.as_chunks_mut::<4>().0.iter_mut().zip(
                    layer.rect.into_iter().map(f32::to_bits).chain([
                        (extent.width as f32).to_bits(),
                        (extent.height as f32).to_bits(),
                        layer.turns % 4,
                        u32::from(layer.premultiplied),
                    ]),
                ) {
                    slot.copy_from_slice(&value.to_ne_bytes());
                }
                gpu.cmd_set_scissor(self.command, 0, &[clip]);
                gpu.cmd_bind_descriptor_sets(
                    self.command,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.layout,
                    0,
                    &[set],
                    &[],
                );
                gpu.cmd_push_constants(self.command, self.layout, STAGES, 0, &push);
                gpu.cmd_draw(self.command, 4, 1, 0, 0);
            }
            gpu.cmd_end_render_pass(self.command);
            if let Some((texture, buffer)) = copy {
                gpu.cmd_copy_image_to_buffer(
                    self.command,
                    texture.image(),
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    buffer.raw(),
                    &[vk::BufferImageCopy::default()
                        .image_subresource(
                            vk::ImageSubresourceLayers::default()
                                .aspect_mask(vk::ImageAspectFlags::COLOR)
                                .layer_count(1),
                        )
                        .image_extent(vk::Extent3D {
                            width: extent.width,
                            height: extent.height,
                            depth: 1,
                        })],
                );
                gpu.cmd_pipeline_barrier(
                    self.command,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::HOST,
                    vk::DependencyFlags::empty(),
                    &[vk::MemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                        .dst_access_mask(vk::AccessFlags::HOST_READ)],
                    &[],
                    &[],
                );
            }
            gpu.end_command_buffer(self.command)?;
        }
        Ok(self.command)
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        self.clear_targets();
        let gpu = &self.shared.raw;
        unsafe {
            for (view, _) in self.sources.drain(..) {
                gpu.destroy_image_view(view, None);
            }
            for sampler in self.samplers {
                gpu.destroy_sampler(sampler, None);
            }
            gpu.destroy_pipeline(self.pipeline, None);
            gpu.destroy_render_pass(self.render_pass, None);
            gpu.destroy_pipeline_layout(self.layout, None);
            gpu.destroy_descriptor_pool(self.set_pool, None);
            gpu.destroy_descriptor_set_layout(self.set_layout, None);
            gpu.destroy_command_pool(self.pool, None);
        }
    }
}

pub(super) struct Capture {
    graphics: Graphics,
    texture: Texture,
    output: Buffer,
    extent: vk::Extent2D,
}

impl Capture {
    pub(super) fn new(shared: Arc<Device>, extent: vk::Extent2D) -> Result<Self, String> {
        let mut graphics =
            Graphics::new(Arc::clone(&shared), vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .map_err(|error| format!("Initialize native preview capture ({error})"))?;
        let texture = Texture::new(Arc::clone(&shared), extent.width, extent.height, false)?;
        graphics
            .set_targets(&[texture.image()], vk::Format::R8G8B8A8_UNORM, extent)
            .map_err(|error| format!("Prepare native preview capture ({error})"))?;
        let length = (extent.width as usize)
            .checked_mul(extent.height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or("Native preview capture dimensions overflow")?;
        let output = Buffer::new(shared, length, true, false)?;
        Ok(Self {
            graphics,
            texture,
            output,
            extent,
        })
    }

    pub(super) fn size(&self) -> vk::Extent2D {
        self.extent
    }

    pub(super) fn read(&mut self, clear: Color, layers: &[Layer<'_>]) -> Result<Vec<u8>, String> {
        let command = self
            .graphics
            .record(
                0,
                self.extent,
                clear,
                layers,
                Some((&self.texture, &self.output)),
            )
            .map_err(|error| format!("Record native preview capture ({error})"))?;
        let gpu = &self.graphics.shared.raw;
        let fence = unsafe { gpu.create_fence(&vk::FenceCreateInfo::default(), None) }
            .map_err(|error| format!("Allocate native preview capture fence ({error})"))?;
        let submission = {
            let shared = &self.graphics.shared;
            let _queue = shared.queue_lock();
            unsafe {
                gpu.queue_submit(
                    shared.queue,
                    &[vk::SubmitInfo::default().command_buffers(&[command])],
                    fence,
                )
            }
        };
        let result =
            submission.and_then(|()| unsafe { gpu.wait_for_fences(&[fence], true, u64::MAX) });
        unsafe { gpu.destroy_fence(fence, None) };
        result.map_err(|error| format!("Read native preview capture ({error})"))?;
        self.output.copy_bytes()
    }
}

fn image_view(
    gpu: &ash::Device,
    image: vk::Image,
    format: vk::Format,
    levels: u32,
) -> Result<vk::ImageView, vk::Result> {
    unsafe {
        gpu.create_image_view(
            &vk::ImageViewCreateInfo::default()
                .image(image)
                .format(format)
                .view_type(vk::ImageViewType::TYPE_2D)
                .subresource_range(
                    vk::ImageSubresourceRange::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .level_count(levels)
                        .layer_count(1),
                ),
            None,
        )
    }
}

fn scissor([left, top, right, bottom]: [f32; 4], extent: vk::Extent2D) -> vk::Rect2D {
    let edge = |value: f32, limit: u32| (value - 0.5).ceil().clamp(0., limit as f32) as u32;
    let x = edge(left, extent.width);
    let y = edge(top, extent.height);
    vk::Rect2D {
        offset: vk::Offset2D {
            x: x as i32,
            y: y as i32,
        },
        extent: vk::Extent2D {
            width: edge(right, extent.width).saturating_sub(x),
            height: edge(bottom, extent.height).saturating_sub(y),
        },
    }
}
