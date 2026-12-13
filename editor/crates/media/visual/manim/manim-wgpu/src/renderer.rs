use std::borrow::Cow;
use std::sync::{Arc, Weak};

use hashbrown::HashMap;
use ika::gpu::{RgbaReadback, texture_2d};
use shrimply_manim_ir::{
    CompareFunction, CompiledAnimation, PipelineResource, StencilFaceState, StencilOperation,
    TextureAddress, TextureFilter, TextureKind, TextureResource,
};

const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
const PIXEL_BYTES: u32 = 4;

pub struct PreparedAnimation {
    animation: Arc<CompiledAnimation>,
}

impl PreparedAnimation {
    pub fn new(animation: Arc<CompiledAnimation>) -> Result<Self, String> {
        for frame in animation.frames() {
            for draw in &frame.draws {
                let pipeline = animation
                    .pipeline(draw.pipeline)
                    .ok_or_else(|| format!("missing Manim pipeline {}", draw.pipeline))?;
                let geometry = animation
                    .geometry_resource(draw.geometry)
                    .ok_or_else(|| format!("missing Manim geometry {}", draw.geometry))?;
                let uniforms = animation
                    .uniform_block(draw.uniforms)
                    .ok_or_else(|| format!("missing Manim uniforms {}", draw.uniforms))?;
                if pipeline.source.is_empty() {
                    return Err(format!("Manim pipeline {} has no WGSL source", pipeline.id));
                }
                if pipeline.texture_names.len() != pipeline.texture_kinds.len()
                    || draw.textures.len() != pipeline.texture_names.len()
                {
                    return Err(format!(
                        "Manim pipeline {} has an invalid texture layout",
                        pipeline.id
                    ));
                }
                if geometry.bytes.is_empty() || uniforms.bytes.is_empty() {
                    return Err(format!(
                        "Manim draw in frame {} has an empty buffer",
                        frame.index
                    ));
                }
                if draw.vertex_count == 0 {
                    return Err(format!(
                        "Manim draw in frame {} has no vertices",
                        frame.index
                    ));
                }
                for (index, binding) in draw.textures.iter().enumerate() {
                    let texture = animation
                        .texture(binding.texture)
                        .ok_or_else(|| format!("missing Manim texture {}", binding.texture))?;
                    if texture.kind != pipeline.texture_kinds[index]
                        || binding.name != pipeline.texture_names[index]
                    {
                        return Err(format!(
                            "Manim texture {} does not match its pipeline",
                            binding.texture
                        ));
                    }
                }
            }
        }
        Ok(Self { animation })
    }

    pub fn scene(&self) -> &shrimply_manim_ir::SceneHeader {
        self.animation.scene()
    }

    pub fn frame_count(&self) -> usize {
        self.animation.frames().len()
    }
}

pub struct RenderedFrame {
    pixels: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExternalFrameDescriptor {
    pub width: u32,
    pub height: u32,
    pub samples: u32,
}

impl RenderedFrame {
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    animations: Vec<CachedAnimation>,
    targets: HashMap<usize, Target>,
}

struct CachedAnimation {
    animation: Weak<CompiledAnimation>,
    frames: Vec<wgpu::RenderBundle>,
}

struct GpuPipeline {
    pipeline: wgpu::RenderPipeline,
    frame_layout: wgpu::BindGroupLayout,
    mobject_layout: wgpu::BindGroupLayout,
    resource_layout: wgpu::BindGroupLayout,
}

struct GpuTexture {
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
}

struct Target {
    width: u32,
    height: u32,
    samples: u32,
    output: wgpu::Texture,
    output_view: wgpu::TextureView,
    _multisample: Option<wgpu::Texture>,
    multisample_view: Option<wgpu::TextureView>,
    _depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
}

impl Renderer {
    pub fn new() -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| format!("request Manim WGPU adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("Shrimply Manim WGPU device"),
            ..Default::default()
        }))
        .map_err(|e| format!("create Manim WGPU device: {e}"))?;
        Ok(Self::from_device(device, queue))
    }
    pub fn from_device(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        Self {
            device,
            queue,
            animations: Vec::new(),
            targets: HashMap::new(),
        }
    }

    pub fn render_texture_view(
        &mut self,
        slot: usize,
        animation: &PreparedAnimation,
        frame_index: usize,
    ) -> Result<wgpu::TextureView, String> {
        let descriptor = Self::external_frame_descriptor(animation);
        let output = texture_2d(
            &self.device,
            "Manim frame output",
            [descriptor.width, descriptor.height],
            COLOR_FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Manim frame"),
            });
        self.encode(slot, animation, frame_index, output, &mut encoder)?;
        self.queue.submit([encoder.finish()]);
        Ok(self
            .targets
            .get(&slot)
            .expect("Manim target was initialized")
            .output_view
            .clone())
    }

    pub fn render_rgba_for_validation(
        &mut self,
        animation: &PreparedAnimation,
        frame_index: usize,
    ) -> Result<RenderedFrame, String> {
        let descriptor = Self::external_frame_descriptor(animation);
        let output = texture_2d(
            &self.device,
            "Manim validation output",
            [descriptor.width, descriptor.height],
            COLOR_FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Manim validation frame"),
            });
        self.encode(0, animation, frame_index, output, &mut encoder)?;
        let output = &self
            .targets
            .get(&0)
            .expect("Manim target was initialized")
            .output;
        let readback = RgbaReadback::copy(&self.device, &mut encoder, output)?;
        let submission = self.queue.submit([encoder.finish()]);
        readback.wait(&self.device, submission)?;
        let pixels = readback.into_pixels()?;
        Ok(RenderedFrame { pixels })
    }

    pub fn external_frame_descriptor(animation: &PreparedAnimation) -> ExternalFrameDescriptor {
        let scene = animation.scene();
        ExternalFrameDescriptor {
            width: scene.width.max(1),
            height: scene.height.max(1),
            samples: scene.samples.max(1),
        }
    }

    pub fn target_descriptor(&self, slot: usize) -> Option<ExternalFrameDescriptor> {
        self.targets.get(&slot).map(Target::descriptor)
    }

    pub fn release_render_surfaces(&mut self) -> bool {
        let released = !self.targets.is_empty();
        self.targets.clear();
        released
    }

    pub fn release_gpu_animation_resources(&mut self) -> bool {
        let released = !self.animations.is_empty();
        self.animations.clear();
        released
    }

    pub fn encode(
        &mut self,
        slot: usize,
        animation: &PreparedAnimation,
        frame_index: usize,
        output: wgpu::Texture,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<ExternalFrameDescriptor, String> {
        self.animations
            .retain(|cached| cached.animation.strong_count() != 0);
        let weak = Arc::downgrade(&animation.animation);
        let cache_index = self
            .animations
            .iter()
            .position(|cached| Weak::ptr_eq(&cached.animation, &weak));
        let started = std::time::Instant::now();
        let (cache_index, first_materialization) = match cache_index {
            Some(index) => (index, false),
            None => {
                let frames = build_frame_bundles(&self.device, &self.queue, animation)?;
                self.animations.push(CachedAnimation {
                    animation: weak,
                    frames,
                });
                (self.animations.len() - 1, true)
            }
        };
        let descriptor = Self::external_frame_descriptor(animation);
        if self.target_descriptor(slot) != Some(descriptor)
            || self
                .targets
                .get(&slot)
                .is_some_and(|target| target.output != output)
        {
            self.targets
                .insert(slot, Target::new(&self.device, descriptor, output)?);
        }
        let frame = self.animations[cache_index]
            .frames
            .get(frame_index)
            .ok_or_else(|| format!("Manim frame {frame_index} is out of range"))?;
        if first_materialization {
            tracing::info!(
                frames = animation.frame_count(),
                frame = frame_index,
                elapsed_ms = started.elapsed().as_millis(),
                "Manim WGPU animation materialized",
            );
        }
        let source = animation
            .animation
            .frames()
            .get(frame_index)
            .expect("validated Manim frame disappeared");
        let target = self
            .targets
            .get(&slot)
            .expect("Manim target was initialized");
        target.render(encoder, frame, source.camera.background_rgba.to_array());
        Ok(descriptor)
    }

    pub fn remove_target(&mut self, slot: usize) -> bool {
        self.targets.remove(&slot).is_some()
    }
}

struct BufferAtlas {
    bytes: Vec<u8>,
    alignment: usize,
    description: &'static str,
}

impl BufferAtlas {
    fn new(alignment: usize, description: &'static str) -> Self {
        Self {
            bytes: Vec::new(),
            alignment,
            description,
        }
    }

    fn append(&mut self, data: &[u8]) -> Result<(u32, u64), String> {
        let aligned = self
            .bytes
            .len()
            .checked_add(self.alignment - 1)
            .map(|length| length / self.alignment * self.alignment)
            .ok_or_else(|| format!("{} offsets overflow", self.description))?;
        self.bytes.resize(aligned, 0);
        let offset = u32::try_from(aligned).map_err(|_| {
            format!(
                "{} offsets exceed the WGPU dynamic-offset range",
                self.description
            )
        })?;
        self.bytes.extend_from_slice(data);
        let size =
            u64::try_from(data.len()).map_err(|_| format!("{} are too large", self.description))?;
        Ok((offset, size))
    }

    fn upload(
        mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        usage: wgpu::BufferUsages,
        label: &'static str,
    ) -> Result<wgpu::Buffer, String> {
        let alignment = wgpu::COPY_BUFFER_ALIGNMENT as usize;
        self.bytes
            .resize(self.bytes.len().div_ceil(alignment) * alignment, 0);
        let required = u64::try_from(self.bytes.len().max(alignment))
            .map_err(|_| format!("{label} size overflow"))?;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: required,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !self.bytes.is_empty() {
            queue.write_buffer(&buffer, 0, &self.bytes);
        }
        Ok(buffer)
    }
}

fn ensure_buffer_group(
    groups: &mut HashMap<(u32, u64), wgpu::BindGroup>,
    key: (u32, u64),
    device: &wgpu::Device,
    label: &'static str,
    layout: &wgpu::BindGroupLayout,
    buffer: &wgpu::Buffer,
) {
    groups.entry(key).or_insert_with(|| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer,
                    offset: 0,
                    size: std::num::NonZeroU64::new(key.1),
                }),
            }],
        })
    });
}

fn build_frame_bundles(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedAnimation,
) -> Result<Vec<wgpu::RenderBundle>, String> {
    let animation = &prepared.animation;
    let limits = device.limits();
    let uniform_alignment = limits.min_uniform_buffer_offset_alignment as usize;
    let storage_alignment = limits.min_storage_buffer_offset_alignment as usize;
    let mut camera_atlas = BufferAtlas::new(uniform_alignment, "Manim camera uniforms");
    let mut uniform_atlas = BufferAtlas::new(uniform_alignment, "Manim uniforms");
    let mut geometry_atlas = BufferAtlas::new(storage_alignment, "Manim geometry");
    let mut index_atlas = BufferAtlas::new(1, "Manim index data");
    let mut camera_offsets = Vec::with_capacity(animation.frames().len());
    let mut uniform_offsets = HashMap::<u32, (u32, u64)>::new();
    let mut geometry_offsets = HashMap::<u32, (u32, u64)>::new();
    let mut index_offsets = HashMap::<Vec<u32>, std::ops::Range<u64>>::new();

    for frame in animation.frames() {
        camera_offsets.push(camera_atlas.append(&frame.camera.uniforms)?);
        for draw in &frame.draws {
            if !uniform_offsets.contains_key(&draw.uniforms) {
                let resource = animation
                    .uniform_block(draw.uniforms)
                    .expect("validated Manim uniforms disappeared");
                uniform_offsets.insert(draw.uniforms, uniform_atlas.append(&resource.bytes)?);
            }
            if !geometry_offsets.contains_key(&draw.geometry) {
                let resource = animation
                    .geometry_resource(draw.geometry)
                    .expect("validated Manim geometry disappeared");
                geometry_offsets.insert(draw.geometry, geometry_atlas.append(&resource.bytes)?);
            }
            if !draw.indices.is_empty() && !index_offsets.contains_key(&draw.indices) {
                let start = u64::try_from(index_atlas.bytes.len())
                    .map_err(|_| "Manim index data is too large".to_string())?;
                for index in &draw.indices {
                    index_atlas.bytes.extend_from_slice(&index.to_ne_bytes());
                }
                let end = u64::try_from(index_atlas.bytes.len())
                    .map_err(|_| "Manim index data is too large".to_string())?;
                index_offsets.insert(draw.indices.clone(), start..end);
            }
        }
    }

    let camera = camera_atlas.upload(
        device,
        queue,
        wgpu::BufferUsages::UNIFORM,
        "Manim camera uniform atlas",
    )?;
    let uniforms = uniform_atlas.upload(
        device,
        queue,
        wgpu::BufferUsages::UNIFORM,
        "Manim uniform atlas",
    )?;
    let geometry = geometry_atlas.upload(
        device,
        queue,
        wgpu::BufferUsages::STORAGE,
        "Manim geometry atlas",
    )?;
    let indices = index_atlas.upload(
        device,
        queue,
        wgpu::BufferUsages::INDEX,
        "Manim index atlas",
    )?;

    let samples = animation.scene().samples.max(1);
    let mut pipelines = HashMap::<u32, GpuPipeline>::new();
    let mut textures = HashMap::<u32, GpuTexture>::new();
    let mut frame_groups = HashMap::<(u32, u64), wgpu::BindGroup>::new();
    let mut mobject_groups = HashMap::<(u32, u64), wgpu::BindGroup>::new();
    let mut resource_groups = HashMap::<(u32, u64, Vec<(u16, u32)>), wgpu::BindGroup>::new();
    let mut bundles = Vec::with_capacity(animation.frames().len());
    let color_formats = [Some(COLOR_FORMAT)];

    for (frame, &(camera_offset, camera_size)) in animation.frames().iter().zip(&camera_offsets) {
        let mut resource_keys = Vec::with_capacity(frame.draws.len());
        for draw in &frame.draws {
            if !pipelines.contains_key(&draw.pipeline) {
                let source = animation
                    .pipeline(draw.pipeline)
                    .expect("validated Manim pipeline disappeared");
                pipelines.insert(draw.pipeline, make_pipeline(device, source, samples)?);
            }
            for binding in &draw.textures {
                if !textures.contains_key(&binding.texture) {
                    let resource = animation
                        .texture(binding.texture)
                        .expect("validated Manim texture disappeared");
                    textures.insert(binding.texture, make_texture(device, queue, resource)?);
                }
            }
            let pipeline = &pipelines[&draw.pipeline];
            let (_, mobject_size) = uniform_offsets[&draw.uniforms];
            let (_, resource_size) = geometry_offsets[&draw.geometry];
            ensure_buffer_group(
                &mut frame_groups,
                (draw.pipeline, camera_size),
                device,
                "Manim frame bind group",
                &pipeline.frame_layout,
                &camera,
            );
            ensure_buffer_group(
                &mut mobject_groups,
                (draw.pipeline, mobject_size),
                device,
                "Manim mobject uniform bind group",
                &pipeline.mobject_layout,
                &uniforms,
            );
            let tex_key: Vec<_> = draw
                .textures
                .iter()
                .map(|b| (b.binding, b.texture))
                .collect();
            let resource_key = (draw.pipeline, resource_size, tex_key);
            if !resource_groups.contains_key(&resource_key) {
                let mut entries = vec![wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &geometry,
                        offset: 0,
                        size: std::num::NonZeroU64::new(resource_size),
                    }),
                }];
                if let Some((_, first_texture)) = resource_key.2.first() {
                    entries.push(wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&textures[first_texture].sampler),
                    });
                    entries.extend(resource_key.2.iter().map(|(binding, texture)| {
                        wgpu::BindGroupEntry {
                            binding: u32::from(*binding),
                            resource: wgpu::BindingResource::TextureView(&textures[texture].view),
                        }
                    }));
                }
                resource_groups.insert(
                    resource_key.clone(),
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("Manim resource bind group"),
                        layout: &pipeline.resource_layout,
                        entries: &entries,
                    }),
                );
            }
            resource_keys.push(resource_key);
        }
        let mut encoder =
            device.create_render_bundle_encoder(&wgpu::RenderBundleEncoderDescriptor {
                label: Some("Manim frame bundle encoder"),
                color_formats: &color_formats,
                depth_stencil: Some(wgpu::RenderBundleDepthStencil {
                    format: DEPTH_FORMAT,
                    depth_read_only: false,
                    stencil_read_only: false,
                }),
                sample_count: samples,
                multiview: None,
            });
        for (draw, resource_key) in frame.draws.iter().zip(&resource_keys) {
            let (mobject_offset, mobject_size) = uniform_offsets[&draw.uniforms];
            let (resource_offset, _) = geometry_offsets[&draw.geometry];
            encoder.set_pipeline(&pipelines[&draw.pipeline].pipeline);
            encoder.set_bind_group(
                0,
                &frame_groups[&(draw.pipeline, camera_size)],
                &[camera_offset],
            );
            encoder.set_bind_group(
                1,
                &mobject_groups[&(draw.pipeline, mobject_size)],
                &[mobject_offset],
            );
            encoder.set_bind_group(2, &resource_groups[resource_key], &[resource_offset]);
            if let Some(range) = index_offsets.get(&draw.indices) {
                encoder.set_index_buffer(indices.slice(range.clone()), wgpu::IndexFormat::Uint32);
                encoder.draw_indexed(0..draw.vertex_count, 0, 0..1);
            } else {
                encoder.draw(0..draw.vertex_count, 0..1);
            }
        }
        bundles.push(encoder.finish(&wgpu::RenderBundleDescriptor {
            label: Some("Manim frame bundle"),
        }));
    }
    Ok(bundles)
}

fn dynamic_buffer_layout(device: &wgpu::Device, label: &'static str) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

fn make_pipeline(
    device: &wgpu::Device,
    resource: &PipelineResource,
    samples: u32,
) -> Result<GpuPipeline, String> {
    let frame_layout = dynamic_buffer_layout(device, "Manim frame layout");
    let mobject_layout = dynamic_buffer_layout(device, "Manim mobject layout");
    let mut resource_layout_entries = vec![wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: true,
            min_binding_size: None,
        },
        count: None,
    }];
    if !resource.texture_names.is_empty() {
        resource_layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        });
        resource_layout_entries.extend(resource.texture_kinds.iter().enumerate().map(
            |(index, kind)| wgpu::BindGroupLayoutEntry {
                binding: u32::try_from(index + 2).expect("Manim texture binding overflow"),
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: match kind {
                        TextureKind::D2 => wgpu::TextureViewDimension::D2,
                        TextureKind::D2Array => wgpu::TextureViewDimension::D2Array,
                    },
                    multisampled: false,
                },
                count: None,
            },
        ));
    }
    let resource_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Manim resource layout"),
        entries: &resource_layout_entries,
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Manim pipeline layout"),
        bind_group_layouts: &[
            Some(&frame_layout),
            Some(&mobject_layout),
            Some(&resource_layout),
        ],
        immediate_size: 0,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Manim WGSL module"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(&resource.source)),
    });
    let color_targets = [Some(wgpu::ColorTargetState {
        format: COLOR_FORMAT,
        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
        write_mask: if resource.state.color_write {
            wgpu::ColorWrites::ALL
        } else {
            wgpu::ColorWrites::empty()
        },
    })];
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Manim render pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(resource.state.depth_write),
            depth_compare: Some(if resource.state.depth_test {
                wgpu::CompareFunction::Less
            } else {
                wgpu::CompareFunction::Always
            }),
            stencil: wgpu::StencilState {
                front: stencil_face(resource.state.stencil_compare, resource.state.stencil_front),
                back: stencil_face(resource.state.stencil_compare, resource.state.stencil_back),
                read_mask: u32::from(u8::MAX),
                write_mask: u32::from(u8::MAX),
            },
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &color_targets,
        }),
        multiview_mask: None,
        cache: None,
    });
    Ok(GpuPipeline {
        pipeline,
        frame_layout,
        mobject_layout,
        resource_layout,
    })
}

fn stencil_face(compare: CompareFunction, face: StencilFaceState) -> wgpu::StencilFaceState {
    wgpu::StencilFaceState {
        compare: compare_function(compare),
        fail_op: stencil_operation(face.0),
        depth_fail_op: stencil_operation(face.1),
        pass_op: stencil_operation(face.2),
    }
}

fn compare_function(value: CompareFunction) -> wgpu::CompareFunction {
    match value {
        CompareFunction::Always => wgpu::CompareFunction::Always,
        CompareFunction::Equal => wgpu::CompareFunction::Equal,
        CompareFunction::NotEqual => wgpu::CompareFunction::NotEqual,
    }
}

fn stencil_operation(value: StencilOperation) -> wgpu::StencilOperation {
    match value {
        StencilOperation::Keep => wgpu::StencilOperation::Keep,
        StencilOperation::Zero => wgpu::StencilOperation::Zero,
        StencilOperation::IncrementWrap => wgpu::StencilOperation::IncrementWrap,
        StencilOperation::DecrementWrap => wgpu::StencilOperation::DecrementWrap,
    }
}

fn make_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    resource: &TextureResource,
) -> Result<GpuTexture, String> {
    let limits = device.limits();
    if resource.width == 0
        || resource.height == 0
        || resource.layers == 0
        || resource.width > limits.max_texture_dimension_2d
        || resource.height > limits.max_texture_dimension_2d
        || resource.layers > limits.max_texture_array_layers
        || (resource.kind == TextureKind::D2 && resource.layers != 1)
    {
        return Err(format!(
            "Manim texture {} dimensions are invalid or exceed device limits",
            resource.id
        ));
    }
    let expected = u64::from(resource.width)
        .checked_mul(u64::from(resource.height))
        .and_then(|pixels| pixels.checked_mul(u64::from(resource.layers)))
        .and_then(|pixels| pixels.checked_mul(u64::from(PIXEL_BYTES)))
        .and_then(|bytes| usize::try_from(bytes).ok())
        .ok_or_else(|| format!("Manim texture {} dimensions overflow", resource.id))?;
    if resource.bytes.len() != expected {
        return Err(format!(
            "Manim texture {} byte length is invalid",
            resource.id
        ));
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Manim image"),
        size: wgpu::Extent3d {
            width: resource.width,
            height: resource.height,
            depth_or_array_layers: resource.layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COLOR_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        texture_binding_view_dimension: None,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &resource.bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(resource.width * PIXEL_BYTES),
            rows_per_image: Some(resource.height),
        },
        wgpu::Extent3d {
            width: resource.width,
            height: resource.height,
            depth_or_array_layers: resource.layers,
        },
    );
    let address_mode = match resource.address {
        TextureAddress::Clamp => wgpu::AddressMode::ClampToEdge,
        TextureAddress::Repeat => wgpu::AddressMode::Repeat,
        TextureAddress::Mirror => wgpu::AddressMode::MirrorRepeat,
    };
    let filter = match resource.filter {
        TextureFilter::Nearest => wgpu::FilterMode::Nearest,
        TextureFilter::Linear => wgpu::FilterMode::Linear,
    };
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("Manim image sampler"),
        address_mode_u: address_mode,
        address_mode_v: address_mode,
        mag_filter: filter,
        min_filter: filter,
        ..Default::default()
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(match resource.kind {
            TextureKind::D2 => wgpu::TextureViewDimension::D2,
            TextureKind::D2Array => wgpu::TextureViewDimension::D2Array,
        }),
        ..Default::default()
    });
    Ok(GpuTexture { view, sampler })
}

impl Target {
    fn new(
        device: &wgpu::Device,
        descriptor: ExternalFrameDescriptor,
        output: wgpu::Texture,
    ) -> Result<Self, String> {
        let ExternalFrameDescriptor {
            width,
            height,
            samples,
        } = descriptor;
        if !matches!(samples, 1 | 2 | 4 | 8 | 16) {
            return Err(format!("unsupported Manim sample count {samples}"));
        }
        let output_view = output.create_view(&Default::default());
        let multisample = (samples > 1).then(|| {
            texture_2d(
                device,
                "Manim multisample color",
                [width, height],
                COLOR_FORMAT,
                samples,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            )
        });
        let multisample_view = multisample
            .as_ref()
            .map(|texture| texture.create_view(&Default::default()));
        let depth = texture_2d(
            device,
            "Manim depth and stencil",
            [width, height],
            DEPTH_FORMAT,
            samples,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let depth_view = depth.create_view(&Default::default());
        Ok(Self {
            width,
            height,
            samples,
            output,
            output_view,
            _multisample: multisample,
            multisample_view,
            _depth: depth,
            depth_view,
        })
    }

    fn descriptor(&self) -> ExternalFrameDescriptor {
        ExternalFrameDescriptor {
            width: self.width,
            height: self.height,
            samples: self.samples,
        }
    }

    fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bundle: &wgpu::RenderBundle,
        background: [f32; 4],
    ) {
        let color_view = self.multisample_view.as_ref().unwrap_or(&self.output_view);
        let color_attachments = [Some(wgpu::RenderPassColorAttachment {
            view: color_view,
            depth_slice: None,
            resolve_target: self.multisample_view.as_ref().map(|_| &self.output_view),
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: f64::from(background[0]),
                    g: f64::from(background[1]),
                    b: f64::from(background[2]),
                    a: f64::from(background[3]),
                }),
                store: if self.multisample_view.is_some() {
                    wgpu::StoreOp::Discard
                } else {
                    wgpu::StoreOp::Store
                },
            },
        })];
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Manim frame"),
            color_attachments: &color_attachments,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0),
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            ..Default::default()
        });
        pass.execute_bundles([bundle]);
    }
}
