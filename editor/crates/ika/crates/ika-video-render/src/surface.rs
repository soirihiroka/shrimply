use crate::{
    Texture,
    device::{Device, pod_bytes},
};
use ash::vk;
use panko::Color;
use std::sync::Arc;

const GPU_TIMEOUT_NS: u64 = 5_000_000_000;
#[cfg(target_os = "android")]
const SURFACE_ACQUIRE_TIMEOUT_NS: u64 = 1_000_000_000 / 60;
#[cfg(not(target_os = "android"))]
const SURFACE_ACQUIRE_TIMEOUT_NS: u64 = GPU_TIMEOUT_NS;

const MAX_LAYERS: usize = 8;
const STAGES: vk::ShaderStageFlags = vk::ShaderStageFlags::from_raw(
    vk::ShaderStageFlags::VERTEX.as_raw() | vk::ShaderStageFlags::FRAGMENT.as_raw(),
);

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

/// Constructed, used, and dropped exclusively on the native rendering thread.
pub struct Renderer {
    shared: Arc<Device>,
    surface_api: ash::khr::surface::Instance,
    surface: vk::SurfaceKHR,
    swapchain_api: ash::khr::swapchain::Device,
    swapchain: vk::SwapchainKHR,
    images: Vec<vk::Image>,
    rendered: Vec<vk::Semaphore>,
    acquired: vk::Semaphore,
    fence: vk::Fence,
    graphics: Option<Graphics>,
    extent: vk::Extent2D,
    recreate: bool,
    format: vk::Format,
}

impl Renderer {
    #[cfg(target_os = "android")]
    pub fn try_new(
        window: &ndk::native_window::NativeWindow,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let _measure = shrimply_profiling::measure("GPU / Surface context creation");
        let shared = Device::get()?;
        let surface = unsafe {
            ash::khr::android_surface::Instance::new(&shared.entry, &shared.instance)
                .create_android_surface(
                    &vk::AndroidSurfaceCreateInfoKHR::default()
                        .window(window.ptr().as_ptr().cast()),
                    None,
                )
        }
        .map_err(|e| format!("Create Android Vulkan surface: {e}"))?;
        let surface_api = ash::khr::surface::Instance::new(&shared.entry, &shared.instance);
        let swapchain_api = ash::khr::swapchain::Device::new(&shared.instance, &shared.raw);
        let mut renderer = Self {
            shared,
            surface_api,
            surface,
            swapchain_api,
            swapchain: vk::SwapchainKHR::null(),
            images: Vec::new(),
            rendered: Vec::new(),
            acquired: vk::Semaphore::null(),
            fence: vk::Fence::null(),
            graphics: None,
            extent: vk::Extent2D::default(),
            recreate: true,
            format: vk::Format::UNDEFINED,
        };
        if !unsafe {
            renderer.surface_api.get_physical_device_surface_support(
                renderer.shared.physical,
                renderer.shared.family,
                surface,
            )
        }
        .map_err(|e| format!("Query Vulkan presentation support: {e}"))?
        {
            return Err("The shared Vulkan queue cannot present to this window".into());
        }
        shrimply_profiling::increment("GPU / Surface contexts created");
        let gpu = &renderer.shared.raw;
        renderer.acquired = unsafe { gpu.create_semaphore(&vk::SemaphoreCreateInfo::default(), None) }
            .map_err(|e| format!("Create acquire semaphore: {e}"))?;
        renderer.fence = unsafe {
            gpu.create_fence(
                &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                None,
            )
        }
        .map_err(|e| format!("Create frame fence: {e}"))?;
        renderer.init_swapchain(width, height)?;
        Ok(renderer)
    }

    #[cfg(target_os = "android")]
    pub fn size(&self) -> (u32, u32) {
        (self.extent.width, self.extent.height)
    }

    #[cfg(target_os = "android")]
    fn init_swapchain(&mut self, width: u32, height: u32) -> Result<(), String> {
        let _measure = shrimply_profiling::measure("GPU / Surface swapchain rebuild");
        shrimply_profiling::increment("GPU / Surface swapchains rebuilt");
        let (physical, gpu) = (self.shared.physical, &self.shared.raw);
        unsafe {
            let caps = self
                .surface_api
                .get_physical_device_surface_capabilities(physical, self.surface)
                .map_err(|e| format!("Query surface capabilities: {e}"))?;
            let extent = vk::Extent2D {
                width: width.clamp(caps.min_image_extent.width, caps.max_image_extent.width),
                height: height.clamp(caps.min_image_extent.height, caps.max_image_extent.height),
            };
            if extent.width == 0 || extent.height == 0 {
                return Err("Surface must have a positive extent".into());
            }
            let formats = self
                .surface_api
                .get_physical_device_surface_formats(physical, self.surface)
                .map_err(|e| format!("Query surface formats: {e}"))?;
            let format = formats
                .iter()
                .find(|f| {
                    [vk::Format::R8G8B8A8_UNORM, vk::Format::B8G8R8A8_UNORM].contains(&f.format)
                        && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
                })
                .ok_or("An RGBA/BGRA UNORM surface is required")?;
            let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT;
            if !caps.supported_usage_flags.contains(usage) {
                return Err("Surface must support color attachments".into());
            }
            let max_count = if caps.max_image_count == 0 { u32::MAX } else { caps.max_image_count };
            let count = (caps.min_image_count + 1).min(max_count);
            let alpha = [
                vk::CompositeAlphaFlagsKHR::OPAQUE,
                vk::CompositeAlphaFlagsKHR::INHERIT,
            ]
            .into_iter()
            .find(|flag| caps.supported_composite_alpha.contains(*flag))
            .ok_or("Surface must support opaque or inherited alpha")?;
            if !caps.supported_transforms.contains(vk::SurfaceTransformFlagsKHR::IDENTITY) {
                return Err("An upright presentation surface is required".into());
            }
            let info = vk::SwapchainCreateInfoKHR::default()
                .surface(self.surface)
                .min_image_count(count)
                .image_format(format.format)
                .image_color_space(format.color_space)
                .image_extent(extent)
                .image_array_layers(1)
                .image_usage(usage)
                .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                .pre_transform(vk::SurfaceTransformFlagsKHR::IDENTITY)
                .composite_alpha(alpha)
                .present_mode(vk::PresentModeKHR::FIFO)
                .clipped(true);
            self.swapchain = self
                .swapchain_api
                .create_swapchain(&info, None)
                .map_err(|e| format!("Create Vulkan swapchain: {e}"))?;
            self.images = self
                .swapchain_api
                .get_swapchain_images(self.swapchain)
                .map_err(|e| format!("Get swapchain images: {e}"))?;
            for _ in &self.images {
                self.rendered.push(
                    gpu.create_semaphore(&vk::SemaphoreCreateInfo::default(), None)
                        .map_err(|e| format!("Create presentation semaphore: {e}"))?,
                );
            }
            self.extent = extent;
            self.format = format.format;
            self.recreate = false;
        }
        Ok(())
    }

    /// Draw already-produced textures and present them without a pixel readback.
    pub fn present(
        &mut self,
        clear: Color,
        layers: &[Layer<'_>],
        timestamp_ns: Option<u64>,
    ) -> Result<bool, String> {
        if self.recreate || self.swapchain == vk::SwapchainKHR::null() {
            return Ok(false);
        }
        if self.graphics.is_none() {
            let mut graphics = Graphics::new(Arc::clone(&self.shared))
                .map_err(|e| format!("Initialize native surface rendering ({e})"))?;
            graphics
                .set_targets(&self.images, self.format, self.extent)
                .map_err(|e| format!("Prepare native surface target ({e})"))?;
            self.graphics = Some(graphics);
        }
        #[cfg(target_os = "android")]
        assert!(
            timestamp_ns.is_none() || self.shared.presentation_timing,
            "timestamped surfaces require VK_GOOGLE_display_timing"
        );
        #[cfg(not(target_os = "android"))]
        assert!(timestamp_ns.is_none(), "timestamped surface extension was not enabled");
        assert!(
            timestamp_ns.is_none_or(|t| t > 0 && t <= i64::MAX as u64),
            "surface timestamps must be positive signed nanoseconds"
        );
        let timeout = if timestamp_ns.is_some() { GPU_TIMEOUT_NS } else { SURFACE_ACQUIRE_TIMEOUT_NS };
        let Some((index, suboptimal)) = self.acquire(timeout) else {
            return Ok(false);
        };
        let command = self
            .graphics
            .as_mut()
            .expect("native surface graphics")
            .record(index, self.extent, clear, layers)
            .expect("record native surface frame");
        let gpu = &self.shared.raw;
        let _queue = self.shared.queue_lock();
        unsafe {
            gpu.reset_fences(&[self.fence]).expect("reset native surface fence");
            gpu.queue_submit(
                self.shared.queue,
                &[vk::SubmitInfo::default()
                    .wait_semaphores(&[self.acquired])
                    .wait_dst_stage_mask(&[vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT])
                    .command_buffers(&[command])
                    .signal_semaphores(&[self.rendered[index]])],
                self.fence,
            )
            .expect("submit native surface frame");
            let swaps = [self.swapchain];
            let indices = [index as u32];
            let waits = [self.rendered[index]];
            let mut present = vk::PresentInfoKHR::default()
                .wait_semaphores(&waits)
                .swapchains(&swaps)
                .image_indices(&indices);
            let times = [vk::PresentTimeGOOGLE {
                present_id: 0,
                desired_present_time: timestamp_ns.unwrap_or(0),
            }];
            let mut timing = vk::PresentTimesInfoGOOGLE::default().times(&times);
            if timestamp_ns.is_some() {
                present = present.push_next(&mut timing);
            }
            let _stage = shrimply_profiling::measure("GPU / Surface queue present");
            let valid = match self.swapchain_api.queue_present(self.shared.queue, &present) {
                Ok(changed) => !changed && !suboptimal,
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::ERROR_SURFACE_LOST_KHR) => false,
                Err(error) => panic!("present timeline: {error}"),
            };
            self.recreate |= !valid;
            Ok(valid)
        }
    }

    fn acquire(&mut self, timeout_ns: u64) -> Option<(usize, bool)> {
        {
            let _stage = shrimply_profiling::measure("GPU / Surface fence wait");
            unsafe { self.shared.raw.wait_for_fences(&[self.fence], true, GPU_TIMEOUT_NS) }
                .expect("native surface fence timed out");
        }
        let _stage = shrimply_profiling::measure("GPU / Surface acquire image");
        match unsafe {
            self.swapchain_api.acquire_next_image(
                self.swapchain,
                timeout_ns,
                self.acquired,
                vk::Fence::null(),
            )
        } {
            Ok((index, suboptimal)) => Some((index as usize, suboptimal)),
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::ERROR_SURFACE_LOST_KHR) => {
                self.recreate = true;
                None
            }
            Err(vk::Result::TIMEOUT | vk::Result::NOT_READY) => None,
            Err(error) => panic!("acquire native surface image ({error})"),
        }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        shrimply_profiling::increment("GPU / Surface contexts destroyed");
        let gpu = &self.shared.raw;
        if self.surface != vk::SurfaceKHR::null() {
            if self.swapchain != vk::SwapchainKHR::null()
                && let Err(error) = self.shared.wait_idle()
            {
                tracing::warn!(%error, "Wait for native surface teardown");
            }
            unsafe {
                for semaphore in self.rendered.drain(..) {
                    gpu.destroy_semaphore(semaphore, None);
                }
                if let Some(graphics) = &mut self.graphics {
                    graphics.clear_targets();
                }
                self.swapchain_api.destroy_swapchain(self.swapchain, None);
                self.surface_api.destroy_surface(self.surface, None);
            }
        }
        unsafe {
            gpu.destroy_semaphore(self.acquired, None);
            gpu.destroy_fence(self.fence, None);
        }
    }
}

struct Graphics {
    shared: Arc<Device>,
    pool: vk::CommandPool,
    command: vk::CommandBuffer,
    set_pool: vk::DescriptorPool,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    samplers: [vk::Sampler; 3],
    render_pass: vk::RenderPass,
    pipeline: vk::Pipeline,
    targets: Vec<(vk::ImageView, vk::Framebuffer)>,
    sources: Vec<Texture>,
}

impl Graphics {
    fn new(shared: Arc<Device>) -> Result<Self, vk::Result> {
        let mut g = Self {
            shared,
            pool: vk::CommandPool::null(),
            command: vk::CommandBuffer::null(),
            set_pool: vk::DescriptorPool::null(),
            set_layout: vk::DescriptorSetLayout::null(),
            layout: vk::PipelineLayout::null(),
            samplers: [vk::Sampler::null(); 3],
            render_pass: vk::RenderPass::null(),
            pipeline: vk::Pipeline::null(),
            targets: Vec::new(),
            sources: Vec::new(),
        };
        g.pool = g.shared.create_command_pool(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)?;
        g.command = g.shared.allocate_primary_command(g.pool)?;
        let gpu = &g.shared.raw;
        let types = [vk::DescriptorType::SAMPLED_IMAGE, vk::DescriptorType::SAMPLER];
        let bindings = std::array::from_fn::<_, 2, _>(|i| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(i as u32)
                .descriptor_type(types[i])
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT)
        });
        unsafe {
            g.set_layout = gpu.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            g.set_pool = gpu.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(MAX_LAYERS as u32)
                    .pool_sizes(&types.map(|ty| vk::DescriptorPoolSize {
                        ty,
                        descriptor_count: MAX_LAYERS as u32,
                    })),
                None,
            )?;
            g.layout = g.shared.create_pipeline_layout(&[g.set_layout], STAGES, 32)?;
            for (index, sampler) in g.samplers.iter_mut().enumerate() {
                let filter = if index == 0 { vk::Filter::NEAREST } else { vk::Filter::LINEAR };
                *sampler = g.shared.create_clamp_sampler(
                    filter,
                    vk::SamplerMipmapMode::LINEAR,
                    if index == 2 { vk::LOD_CLAMP_NONE } else { 0. },
                    None,
                )?;
            }
        }
        Ok(g)
    }

    fn set_targets(
        &mut self,
        images: &[vk::Image],
        format: vk::Format,
        extent: vk::Extent2D,
    ) -> Result<(), vk::Result> {
        self.clear_targets();
        let gpu = &self.shared.raw;
        unsafe {
            self.render_pass = gpu.create_render_pass(
                &vk::RenderPassCreateInfo::default()
                    .attachments(&[vk::AttachmentDescription::default()
                        .format(format)
                        .samples(vk::SampleCountFlags::TYPE_1)
                        .load_op(vk::AttachmentLoadOp::CLEAR)
                        .store_op(vk::AttachmentStoreOp::STORE)
                        .initial_layout(vk::ImageLayout::UNDEFINED)
                        .final_layout(vk::ImageLayout::PRESENT_SRC_KHR)])
                    .subpasses(&[vk::SubpassDescription::default()
                        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
                        .color_attachments(&[vk::AttachmentReference {
                            attachment: 0,
                            layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                        }])])
                    .dependencies(&[vk::SubpassDependency::default()
                        .src_subpass(vk::SUBPASS_EXTERNAL)
                        .dst_subpass(0)
                        .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                        .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                        .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)]),
                None,
            )?;
        }
        let code = include_bytes!(concat!(env!("OUT_DIR"), "/present.spv"));
        let module = self.shared.create_shader_module(code).expect("built SPIR-V");
        let stages = [
            (vk::ShaderStageFlags::VERTEX, c"vertex"),
            (vk::ShaderStageFlags::FRAGMENT, c"fragment"),
        ]
        .map(|(stage, name)| {
            vk::PipelineShaderStageCreateInfo::default()
                .stage(stage)
                .name(name)
                .module(module)
        });
        let blend = [vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::ONE)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let pipeline = unsafe {
            gpu.create_graphics_pipelines(
                self.shared.pipeline_cache_handle(),
                &[vk::GraphicsPipelineCreateInfo::default()
                    .stages(&stages)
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
            )
            .map(|pipelines| pipelines[0])
            .map_err(|(pipelines, error)| {
                for p in pipelines {
                    gpu.destroy_pipeline(p, None);
                }
                error
            })
        };
        unsafe { gpu.destroy_shader_module(module, None) };
        self.pipeline = pipeline?;
        for &image in images {
            let view = self.shared.create_image_view_2d(image, format, 1)?;
            self.targets.push((view, vk::Framebuffer::null()));
            let target = self.targets.last_mut().expect("allocated presentation target");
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

    fn clear_targets(&mut self) {
        let gpu = &self.shared.raw;
        for (view, framebuffer) in self.targets.drain(..) {
            unsafe {
                gpu.destroy_framebuffer(framebuffer, None);
                gpu.destroy_image_view(view, None);
            }
        }
    }

    fn record(
        &mut self,
        index: usize,
        extent: vk::Extent2D,
        clear: Color,
        layers: &[Layer<'_>],
    ) -> Result<vk::CommandBuffer, vk::Result> {
        assert!(layers.len() <= MAX_LAYERS, "native surface layer count");
        let gpu = &self.shared.raw;
        let viewport = vk::Viewport {
            width: extent.width as f32,
            height: extent.height as f32,
            max_depth: 1.,
            ..Default::default()
        };
        let area = vk::Rect2D { extent, ..Default::default() };
        unsafe {
            gpu.reset_command_pool(self.pool, vk::CommandPoolResetFlags::empty())?;
            gpu.reset_descriptor_pool(self.set_pool, vk::DescriptorPoolResetFlags::empty())?;
            self.sources.clear();
            let sets = if layers.is_empty() {
                Vec::new()
            } else {
                let layouts = [self.set_layout; MAX_LAYERS];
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
            gpu.cmd_set_viewport(self.command, 0, &[viewport]);
            for (layer, set) in layers.iter().zip(sets) {
                let clip = layer.clip.map_or(area, |bounds| scissor(bounds, extent));
                if clip.extent.width == 0 || clip.extent.height == 0 {
                    continue;
                }
                let view = layer.texture.image_view()?;
                self.sources.push(layer.texture.clone());
                let layout = if layer.texture.kind().exportable() {
                    vk::ImageLayout::GENERAL
                } else {
                    vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
                };
                let sampler = self.samplers[layer.sampling as usize];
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
                let push = [
                    layer.rect[0].to_bits(),
                    layer.rect[1].to_bits(),
                    layer.rect[2].to_bits(),
                    layer.rect[3].to_bits(),
                    (extent.width as f32).to_bits(),
                    (extent.height as f32).to_bits(),
                    layer.turns % 4,
                    u32::from(layer.premultiplied),
                ];
                gpu.cmd_set_scissor(self.command, 0, &[clip]);
                gpu.cmd_bind_descriptor_sets(
                    self.command,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.layout,
                    0,
                    &[set],
                    &[],
                );
                gpu.cmd_push_constants(self.command, self.layout, STAGES, 0, pod_bytes(&push));
                gpu.cmd_draw(self.command, 4, 1, 0, 0);
            }
            gpu.cmd_end_render_pass(self.command);
            gpu.end_command_buffer(self.command)?;
        }
        Ok(self.command)
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        self.clear_targets();
        self.sources.clear();
        let gpu = &self.shared.raw;
        unsafe {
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

fn scissor([left, top, right, bottom]: [f32; 4], extent: vk::Extent2D) -> vk::Rect2D {
    let edge = |value: f32, limit: u32| (value - 0.5).ceil().clamp(0., limit as f32) as u32;
    let x = edge(left, extent.width);
    let y = edge(top, extent.height);
    vk::Rect2D {
        offset: vk::Offset2D { x: x as i32, y: y as i32 },
        extent: vk::Extent2D {
            width: edge(right, extent.width).saturating_sub(x),
            height: edge(bottom, extent.height).saturating_sub(y),
        },
    }
}
