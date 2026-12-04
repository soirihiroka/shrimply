//! Encode the same WebGPU render passes for desktop textures and HTML canvases.
use crate::{
    Recording,
    draw::{Command, Image, Primitive, Region},
};
use bytemuck::{Pod, Zeroable};
use ebi_core::cache::Cache;
use glam::Vec2;
use std::{collections::HashMap, ops::Range, sync::Arc};
use wgpu::util::DeviceExt;

const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const RGBA: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub use wgpu;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Vertex {
    position: [f32; 3],
    local: [f32; 2],
    uv: [f32; 2],
    draw: u32,
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Paint {
    axis_opacity: [f32; 4],
    depth: [f32; 4],
    normal: [f32; 4],
    projection: [[f32; 4]; 4],
    stops: [u32; 2],
    clips: [u32; 2],
    image: [u32; 4],
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Stop {
    color: [f32; 4],
    offset: f32,
    padding: [f32; 3],
}

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Clip {
    bounds: [f32; 4],
    x_axis: [f32; 4],
    y_axis: [f32; 4],
}

struct Draw {
    indices: Range<u32>,
    texture: Arc<wgpu::BindGroup>,
    coverage: Coverage,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Coverage {
    Opaque,
    Translucent,
    Mixed,
}

impl Coverage {
    fn from_primitive(primitive: &Primitive) -> Self {
        if primitive.depth.is_none() {
            return Self::Opaque;
        }
        if primitive.opacity < 1. || primitive.brush.stops.iter().all(|stop| stop[3] < 1.) {
            return Self::Translucent;
        }
        if primitive.brush.stops.iter().any(|stop| stop[3] < 1.)
            || primitive.clips.iter().any(|clip| clip.radius > 0.)
        {
            Self::Mixed
        } else {
            Self::Opaque
        }
    }
}

struct Pass {
    depth: bool,
    size: [u32; 2],
    draws: Vec<Draw>,
    target: wgpu::TextureView,
}

#[derive(Default)]
struct FrameData {
    shader_images: HashMap<usize, Arc<wgpu::BindGroup>>,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    paints: Vec<Paint>,
    stops: Vec<Stop>,
    clips: Vec<Clip>,
    passes: Vec<Pass>,
}

pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    spatial_pipeline: wgpu::RenderPipeline,
    translucent_pipeline: wgpu::RenderPipeline,
    transparency: transparency::Composite,
    scene_layout: wgpu::BindGroupLayout,
    image_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    white: Arc<wgpu::BindGroup>,
    images: Cache<u64, wgpu::BindGroup>,
    shaders: Cache<String, wgpu::ComputePipeline>,
    shader_targets: Cache<shader::TargetKey, shader::Target>,
    multisample: Option<([u32; 2], wgpu::TextureView)>,
}

impl GpuRenderer {
    /// The caller supplies the device and the format of its render attachment.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Ebi scene layout"),
            entries: &[0, 1, 2].map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: if binding == 0 {
                    wgpu::ShaderStages::VERTEX_FRAGMENT
                } else {
                    wgpu::ShaderStages::FRAGMENT
                },
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }),
        });
        let image_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Ebi image layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Ebi WebGPU layout"),
            bind_group_layouts: &[Some(&scene_layout), Some(&image_layout)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("scene.wgsl"));
        let color_target = [Some(wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let scene_pipeline =
            |label, depth, entry_point, targets: &[Option<wgpu::ColorTargetState>]| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x2, 3 => Uint32],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry_point),
                    compilation_options: Default::default(),
                    targets,
                }),
                primitive: Default::default(),
                depth_stencil: depth,
                multisample: wgpu::MultisampleState { count: SAMPLES, ..Default::default() },
                multiview_mask: None,
                cache: None,
            })
            };
        let depth_state = |write| {
            Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(write),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            })
        };
        let pipeline = scene_pipeline("Ebi WebGPU 2D", None, "fragment", &color_target);
        let spatial_pipeline = scene_pipeline(
            "Ebi WebGPU 3D",
            depth_state(true),
            "spatial_opaque",
            &color_target,
        );
        let translucent_pipeline = scene_pipeline(
            "Ebi WebGPU 3D translucent",
            depth_state(false),
            "translucent",
            &transparency::targets(),
        );
        let transparency = transparency::Composite::new(&device, format);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor::default());
        let white = image_view(&device, &queue, [1, 1], &[255; 4]);
        let white = Arc::new(bind_image(&device, &image_layout, &sampler, &white));
        Self {
            device,
            queue,
            format,
            pipeline,
            spatial_pipeline,
            translucent_pipeline,
            transparency,
            scene_layout,
            image_layout,
            sampler,
            white,
            images: Cache::new(128 * 1024 * 1024, 256),
            shaders: Cache::new(4 * 1024 * 1024, 32),
            shader_targets: Cache::new(64 * 1024 * 1024, 32),
            multisample: None,
        }
    }

    pub fn render(
        &mut self,
        recording: &Recording,
        target: &wgpu::TextureView,
    ) -> Result<wgpu::SubmissionIndex, String> {
        self.render_clear(recording, target, wgpu::Color::TRANSPARENT)
    }

    fn render_clear(
        &mut self,
        recording: &Recording,
        target: &wgpu::TextureView,
        clear: wgpu::Color,
    ) -> Result<wgpu::SubmissionIndex, String> {
        let size = [recording.width, recording.height];
        let max_texture = self.device.limits().max_texture_dimension_2d;
        if size
            .iter()
            .any(|&length| length == 0 || length > max_texture)
        {
            return Err(format!(
                "WebGPU output dimensions must be between 1 and {max_texture}"
            ));
        }
        // Child render passes resolve before the parent draws their textures.
        let mut frame = FrameData::default();
        let mut root = Vec::new();
        let region = Region {
            origin: [0; 2],
            size,
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Ebi frame"),
            });
        self.collect(
            &recording.commands,
            region,
            &mut frame,
            &mut root,
            &mut encoder,
        )?;
        frame.passes.push(Pass {
            depth: false,
            size,
            draws: root,
            target: target.clone(),
        });
        let vertex = self.buffer("Ebi vertices", &frame.vertices, wgpu::BufferUsages::VERTEX)?;
        let index = self.buffer("Ebi indices", &frame.indices, wgpu::BufferUsages::INDEX)?;
        let paint = self.buffer("Ebi paints", &frame.paints, wgpu::BufferUsages::STORAGE)?;
        let stops = self.buffer(
            "Ebi gradient stops",
            &frame.stops,
            wgpu::BufferUsages::STORAGE,
        )?;
        let clips = self.buffer("Ebi clips", &frame.clips, wgpu::BufferUsages::STORAGE)?;
        let bindings = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Ebi frame buffers"),
            layout: &self.scene_layout,
            entries: [&paint, &stops, &clips]
                .into_iter()
                .enumerate()
                .map(|(binding, buffer)| wgpu::BindGroupEntry {
                    binding: binding as u32,
                    resource: buffer.as_entire_binding(),
                })
                .collect::<Vec<_>>()
                .as_slice(),
        });
        if self
            .multisample
            .as_ref()
            .is_none_or(|(previous, _)| *previous != size)
        {
            let msaa = texture(
                &self.device,
                size,
                self.format,
                SAMPLES,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            );
            self.multisample = Some((size, msaa.create_view(&Default::default())));
        }
        let root_msaa = &self.multisample.as_ref().expect("multisample attachment").1;
        let mut attachments = std::collections::HashMap::new();
        let mut depth_attachments = HashMap::new();
        let buffers = FrameBuffers {
            vertex: &vertex,
            index: &index,
            bindings: &bindings,
        };
        let pass_count = frame.passes.len();
        for (index_pass, pass) in frame.passes.iter().enumerate() {
            let msaa = if pass.size == size {
                root_msaa
            } else {
                attachments.entry(pass.size).or_insert_with(|| {
                    texture(
                        &self.device,
                        pass.size,
                        self.format,
                        SAMPLES,
                        wgpu::TextureUsages::RENDER_ATTACHMENT,
                    )
                    .create_view(&Default::default())
                })
            };
            let clear = if index_pass + 1 == pass_count {
                clear
            } else {
                wgpu::Color::TRANSPARENT
            };
            let depth = pass.depth.then(|| {
                depth_attachments.entry(pass.size).or_insert_with(|| {
                    texture(
                        &self.device,
                        pass.size,
                        DEPTH,
                        SAMPLES,
                        wgpu::TextureUsages::RENDER_ATTACHMENT,
                    )
                    .create_view(&Default::default())
                })
            });
            let translucent = pass.depth
                && pass
                    .draws
                    .iter()
                    .any(|draw| draw.coverage != Coverage::Opaque);
            {
                let mut gpu_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Ebi layer"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: msaa,
                        depth_slice: None,
                        resolve_target: (!translucent).then_some(&pass.target),
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(clear),
                            store: if translucent {
                                wgpu::StoreOp::Store
                            } else {
                                wgpu::StoreOp::Discard
                            },
                        },
                    })],
                    depth_stencil_attachment: depth.as_deref().map(|view| {
                        wgpu::RenderPassDepthStencilAttachment {
                            view,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(1.),
                                store: if translucent {
                                    wgpu::StoreOp::Store
                                } else {
                                    wgpu::StoreOp::Discard
                                },
                            }),
                            stencil_ops: None,
                        }
                    }),
                    ..Default::default()
                });
                let pipeline = if pass.depth {
                    &self.spatial_pipeline
                } else {
                    &self.pipeline
                };
                buffers.draw(
                    &mut gpu_pass,
                    pipeline,
                    pass.draws
                        .iter()
                        .filter(|draw| draw.coverage != Coverage::Translucent || !pass.depth),
                );
            }
            if translucent {
                let layer = transparency::Layer::new(&self.device, pass.size);
                {
                    let mut gpu_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Ebi translucent geometry"),
                        color_attachments: &layer.attachments(),
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: depth.expect("spatial depth attachment"),
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Discard,
                            }),
                            stencil_ops: None,
                        }),
                        ..Default::default()
                    });
                    buffers.draw(
                        &mut gpu_pass,
                        &self.translucent_pipeline,
                        pass.draws
                            .iter()
                            .filter(|draw| draw.coverage != Coverage::Opaque),
                    );
                }
                self.transparency
                    .draw(&self.device, &mut encoder, &layer, msaa, &pass.target);
            }
        }
        Ok(self.queue.submit([encoder.finish()]))
    }

    fn buffer<T: Pod + Zeroable>(
        &self,
        label: &str,
        values: &[T],
        usage: wgpu::BufferUsages,
    ) -> Result<wgpu::Buffer, String> {
        let limits = self.device.limits();
        let limit = if usage.contains(wgpu::BufferUsages::STORAGE) {
            limits
                .max_storage_buffer_binding_size
                .min(limits.max_buffer_size)
        } else {
            limits.max_buffer_size
        };
        let empty = [T::zeroed()];
        let values = if values.is_empty() { &empty } else { values };
        if std::mem::size_of_val(values) as u64 > limit {
            return Err(format!(
                "{label} exceeds WebGPU buffer limit of {limit} bytes"
            ));
        }
        Ok(self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytemuck::cast_slice(values),
                usage,
            }))
    }

    fn collect(
        &mut self,
        commands: &[Command],
        region: Region,
        frame: &mut FrameData,
        draws: &mut Vec<Draw>,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(), String> {
        for command in commands {
            match command {
                Command::Replay(recording) => {
                    self.collect(&recording.commands, region, frame, draws, encoder)?
                }
                Command::Draw(primitive) => {
                    let (image, mode) = match &primitive.image {
                        None => (self.white.clone(), 0),
                        Some(Image::Bitmap(image)) => (self.image(image)?, 1),
                        Some(Image::Shader(image)) => {
                            let identity = Arc::as_ptr(image) as usize;
                            let slot = frame.shader_images.len();
                            let group = match frame.shader_images.entry(identity) {
                                std::collections::hash_map::Entry::Occupied(entry) => {
                                    entry.get().clone()
                                }
                                std::collections::hash_map::Entry::Vacant(entry) => entry
                                    .insert(self.render_shader(encoder, image, slot)?)
                                    .clone(),
                            };
                            (group, 1)
                        }
                    };
                    let indices = frame.push(primitive, region, mode)?;
                    append_draw(draws, indices, image, Coverage::from_primitive(primitive));
                }
                Command::Layer {
                    depth,
                    commands,
                    opacity,
                    region: child_region,
                } => {
                    let mut child = Vec::new();
                    self.collect(commands, *child_region, frame, &mut child, encoder)?;
                    let view = texture(
                        &self.device,
                        child_region.size,
                        self.format,
                        1,
                        wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                    )
                    .create_view(&Default::default());
                    let image = Arc::new(bind_image(
                        &self.device,
                        &self.image_layout,
                        &self.sampler,
                        &view,
                    ));
                    frame.passes.push(Pass {
                        depth: *depth,
                        size: child_region.size,
                        draws: child,
                        target: view,
                    });
                    append_draw(
                        draws,
                        frame.composite(*opacity, region, *child_region)?,
                        image,
                        Coverage::Opaque,
                    );
                }
            }
        }
        Ok(())
    }

    fn image(
        &mut self,
        image: &ebi_core::math::texture::Texture,
    ) -> Result<Arc<wgpu::BindGroup>, String> {
        let key = image.revision();
        if let Some(binding) = self.images.get(&key) {
            return Ok(binding);
        }
        let size = [image.width(), image.height()];
        if size.into_iter().max().unwrap() > self.device.limits().max_texture_dimension_2d {
            return Err("image exceeds WebGPU texture dimensions".into());
        }
        let view = image_view(&self.device, &self.queue, size, image.pixels());
        let binding = Arc::new(bind_image(
            &self.device,
            &self.image_layout,
            &self.sampler,
            &view,
        ));
        self.images
            .insert(key, binding.clone(), image.pixels().len());
        Ok(binding)
    }
}

struct FrameBuffers<'a> {
    vertex: &'a wgpu::Buffer,
    index: &'a wgpu::Buffer,
    bindings: &'a wgpu::BindGroup,
}

impl FrameBuffers<'_> {
    fn draw<'a>(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        draws: impl Iterator<Item = &'a Draw>,
    ) {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, self.bindings, &[]);
        pass.set_vertex_buffer(0, self.vertex.slice(..));
        pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint32);
        for draw in draws {
            pass.set_bind_group(1, &*draw.texture, &[]);
            pass.draw_indexed(draw.indices.clone(), 0, 0..1);
        }
    }
}

fn append_draw(
    draws: &mut Vec<Draw>,
    indices: Range<u32>,
    texture: Arc<wgpu::BindGroup>,
    coverage: Coverage,
) {
    if let Some(last) = draws.last_mut()
        && Arc::ptr_eq(&last.texture, &texture)
        && last.indices.end == indices.start
        && last.coverage == coverage
    {
        last.indices.end = indices.end;
    } else {
        draws.push(Draw {
            indices,
            texture,
            coverage,
        });
    }
}

impl FrameData {
    fn push(
        &mut self,
        primitive: &Primitive,
        region: Region,
        mode: u32,
    ) -> Result<Range<u32>, String> {
        let stops = self.stops.len() as u32;
        self.stops.extend(
            primitive
                .brush
                .stops
                .iter()
                .map(|&[r, g, b, a, offset]| Stop {
                    color: [r, g, b, a],
                    offset,
                    padding: [0.; 3],
                }),
        );
        let origin = Vec2::from_array(region.origin.map(|value| value as f32));
        let viewport = Vec2::from_array(region.size.map(|value| value as f32));
        let clips = self.clips.len() as u32;
        self.clips.extend(primitive.clips.iter().map(|clip| {
            let translation = clip.inverse.transform_point2(origin);
            Clip {
                bounds: [
                    clip.bounds.min.x,
                    clip.bounds.min.y,
                    clip.bounds.max.x,
                    clip.bounds.max.y,
                ],
                x_axis: [
                    clip.inverse.matrix2.x_axis.x,
                    clip.inverse.matrix2.y_axis.x,
                    translation.x,
                    clip.radius,
                ],
                y_axis: [
                    clip.inverse.matrix2.x_axis.y,
                    clip.inverse.matrix2.y_axis.y,
                    translation.y,
                    0.,
                ],
            }
        }));
        let [x, y, offset] = primitive.brush.axis;
        let projection = primitive.face.as_ref().map_or([[0.; 4]; 4], |face| {
            let scale = Vec2::new(2. / viewport.x, -2. / viewport.y);
            let transform = primitive.transform;
            let x = transform.matrix2.x_axis * scale * face.zoom;
            let y = transform.matrix2.y_axis * scale * -face.zoom;
            let offset = (transform.translation - origin) * scale + Vec2::new(-1., 1.);
            [
                [x.x, y.x, offset.x * face.weight_z, offset.x],
                [x.y, y.y, offset.y * face.weight_z, offset.y],
                [0., 0., face.clip_depth[0], face.clip_depth[1]],
                [0., 0., face.weight_z, 1.],
            ]
        });
        let draw = self.paints.len() as u32;
        self.paints.push(Paint {
            axis_opacity: [x, y, offset, primitive.opacity],
            projection,
            normal: primitive.normal.map_or([0.; 4], |[x, y, z]| [x, y, z, 1.]),
            depth: primitive.depth.map_or([0.; 4], |[x, y, z]| [x, y, z, 0.]),
            stops: [stops, self.stops.len() as u32],
            clips: [clips, self.clips.len() as u32],
            image: [mode, 0, 0, 0],
        });
        let bounds = primitive.bounds;
        let vertices = primitive
            .mesh
            .vertices
            .iter()
            .enumerate()
            .map(|(index, &local)| {
                let point = (primitive
                    .transform
                    .transform_point2(Vec2::from_array(local))
                    - origin)
                    / viewport;
                Vertex {
                    position: primitive
                        .face
                        .as_ref()
                        .map_or([point.x * 2. - 1., 1. - point.y * 2., 0.], |face| {
                            face.positions[index]
                        }),
                    local,
                    uv: if mode == 0 {
                        [0.; 2]
                    } else {
                        [
                            (local[0] - bounds.min.x) / bounds.width(),
                            (local[1] - bounds.min.y) / bounds.height(),
                        ]
                    },
                    draw,
                }
            });
        self.mesh(vertices, &primitive.mesh.indices)
    }

    fn composite(
        &mut self,
        opacity: f32,
        parent: Region,
        child: Region,
    ) -> Result<Range<u32>, String> {
        let draw = self.paints.len() as u32;
        self.paints.push(Paint {
            axis_opacity: [0., 0., 0., opacity],
            image: [2, 0, 0, 0],
            ..Paint::zeroed()
        });
        let origin = Vec2::from_array(parent.origin.map(|value| value as f32));
        let parent_size = Vec2::from_array(parent.size.map(|value| value as f32));
        let child_origin = Vec2::from_array(child.origin.map(|value| value as f32));
        let child_size = Vec2::from_array(child.size.map(|value| value as f32));
        let vertices = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(|uv| {
            let point = (child_origin + Vec2::from_array(uv) * child_size - origin) / parent_size;
            Vertex {
                position: [point.x * 2. - 1., 1. - point.y * 2., 0.],
                local: [0.; 2],
                uv,
                draw,
            }
        });
        self.mesh(vertices, &[0, 1, 2, 2, 3, 0])
    }

    fn mesh(
        &mut self,
        vertices: impl IntoIterator<Item = Vertex>,
        indices: &[u32],
    ) -> Result<Range<u32>, String> {
        let base = u32::try_from(self.vertices.len()).map_err(|_| "too many WebGPU vertices")?;
        let start = u32::try_from(self.indices.len()).map_err(|_| "too many WebGPU indices")?;
        let count = u32::try_from(indices.len()).map_err(|_| "too many WebGPU indices")?;
        let end = start.checked_add(count).ok_or("too many WebGPU indices")?;
        self.vertices.extend(vertices);
        if self.vertices.len() > u32::MAX as usize {
            return Err("too many WebGPU vertices".into());
        }
        self.indices
            .extend(indices.iter().map(|&index| index + base));
        Ok(start..end)
    }
}

fn texture(
    device: &wgpu::Device,
    [width, height]: [u32; 2],
    format: wgpu::TextureFormat,
    sample_count: u32,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Ebi texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn image_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    size: [u32; 2],
    pixels: &[u8],
) -> wgpu::TextureView {
    let image = texture(
        device,
        size,
        RGBA,
        1,
        wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
    );
    queue.write_texture(
        image.as_image_copy(),
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size[0] * 4),
            rows_per_image: Some(size[1]),
        },
        image.size(),
    );
    image.create_view(&Default::default())
}

fn bind_image(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Ebi image"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

mod readback;
mod shader;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use readback::read_frame;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use shader::bake_shader;

mod transparency;
