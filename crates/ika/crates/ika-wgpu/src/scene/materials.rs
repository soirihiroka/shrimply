//! Composable WGSL surfaces for 2D geometry.
//!
//! Implement `fn material(input: SurfaceInput) -> vec4f` and return straight
//! RGBA. `input.uv` is normalized to the shape bounds, `input.local` and
//! `input.bounds` use its logical coordinates, and `input.pixel` uses the
//! current compositing layer's top-left pixel origin. `param(index)` reads
//! four input vectors. `backdrop(pixel)` samples the already-composited layer
//! as premultiplied RGBA, or returns transparent if backdrop sampling is off.

use super::*;
use shrimply_resource_pipeline::fingerprint::digest;
use wgpu::util::DeviceExt as _;

mod glass;
mod ripple;
pub use glass::Glass;
pub use ripple::Ripple;

const SHADER_LIMIT: usize = 64 * 1024;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Uniforms {
    inputs: [[f32; 4]; 4],
    bounds: [f32; 4],
    viewport: [f32; 4],
}

pub(super) struct Prepared {
    pipeline: Arc<wgpu::RenderPipeline>,
    uniforms: wgpu::Buffer,
    pub(super) backdrop: bool,
}

pub(super) struct Renderer {
    bindings: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    fallback: wgpu::TextureView,
    pipelines: Cache<(String, bool), wgpu::RenderPipeline>,
}

impl Renderer {
    pub(super) fn new(
        device: &wgpu::Device,
        scene: &wgpu::BindGroupLayout,
        fallback: wgpu::TextureView,
    ) -> Self {
        let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Ika material bindings"),
            entries: &[
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<Uniforms>() as u64),
                },
            ]
            .into_iter()
            .enumerate()
            .map(|(binding, ty)| wgpu::BindGroupLayoutEntry {
                binding: binding as u32,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty,
                count: None,
            })
            .collect::<Vec<_>>(),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Ika material pipeline layout"),
            bind_group_layouts: &[Some(scene), Some(&bindings)],
            immediate_size: 0,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Ika backdrop sampler"),
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            bindings,
            pipeline_layout,
            sampler,
            fallback,
            pipelines: Cache::new(1024 * 1024, 32),
        }
    }

    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        material: Material<'_>,
        bounds: ika_2d::Rect,
        size: [u32; 2],
    ) -> Result<Prepared, String> {
        if material.wgsl.len() > SHADER_LIMIT
            || material.inputs.iter().flatten().any(|v| !v.is_finite())
        {
            return Err("surface shader source or inputs exceed their limits".into());
        }
        let key = (digest(material.wgsl.as_bytes()), material.backdrop);
        let pipeline = match self.pipelines.get(&key) {
            Some(pipeline) => pipeline,
            None => {
                let source = format!(
                    "{}\n{}\n{}",
                    include_str!("../scene.wgsl"),
                    include_str!("materials/surface.wgsl"),
                    material.wgsl
                );
                validate(&source)?;
                let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("Ika surface shader"),
                    source: wgpu::ShaderSource::Wgsl(source.into()),
                });
                let targets = [Some(wgpu::ColorTargetState {
                    format,
                    blend: (!material.backdrop)
                        .then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })];
                let entry = if material.backdrop {
                    "surface_backdrop"
                } else {
                    "surface_overlay"
                };
                let pipeline = Arc::new(geometry_pipeline(
                    device,
                    &self.pipeline_layout,
                    &module,
                    entry,
                    None,
                    &targets,
                ));
                self.pipelines
                    .insert(key, pipeline.clone(), material.wgsl.len());
                pipeline
            }
        };
        let [width, height] = size.map(|value| value as f32);
        let uniforms = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Ika surface inputs"),
            usage: wgpu::BufferUsages::UNIFORM,
            contents: bytemuck::bytes_of(&Uniforms {
                inputs: material.inputs,
                bounds: [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y],
                viewport: [
                    width.recip(),
                    height.recip(),
                    f32::from(u8::from(material.backdrop)),
                    0.,
                ],
            }),
        });
        Ok(Prepared {
            pipeline,
            uniforms,
            backdrop: material.backdrop,
        })
    }

    fn bind(
        &self,
        device: &wgpu::Device,
        backdrop: Option<&wgpu::TextureView>,
        material: &Prepared,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Ika surface bind group"),
            layout: &self.bindings,
            entries: &[
                wgpu::BindingResource::TextureView(backdrop.unwrap_or(&self.fallback)),
                wgpu::BindingResource::Sampler(&self.sampler),
                material.uniforms.as_entire_binding(),
            ]
            .into_iter()
            .enumerate()
            .map(|(binding, resource)| wgpu::BindGroupEntry {
                binding: binding as u32,
                resource,
            })
            .collect::<Vec<_>>(),
        })
    }
}

fn validate(source: &str) -> Result<(), String> {
    let module = naga::front::wgsl::parse_str(source)
        .map_err(|error| format!("invalid surface shader: {}", error.emit_to_string(source)))?;
    let resources = module
        .global_variables
        .iter()
        .filter(|(_, variable)| variable.binding.is_some())
        .count();
    if resources != 6 || module.entry_points.len() != 6 {
        return Err("a surface shader may only use Ika's inputs and entry points".into());
    }
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .map_err(|error| format!("invalid surface shader: {}", error.emit_to_string(source)))?;
    Ok(())
}

pub(super) struct FlatFrame<'a> {
    renderer: &'a GpuRenderer,
    buffers: &'a FrameBuffers<'a>,
    passes: &'a [Pass],
    backdrops: HashMap<(usize, [u32; 2]), wgpu::TextureView>,
    multisamples: HashMap<(usize, [u32; 2]), wgpu::TextureView>,
}

impl<'a> FlatFrame<'a> {
    pub(super) fn new(
        renderer: &'a GpuRenderer,
        buffers: &'a FrameBuffers<'a>,
        passes: &'a [Pass],
    ) -> Self {
        Self {
            renderer,
            buffers,
            passes,
            backdrops: HashMap::new(),
            multisamples: HashMap::new(),
        }
    }

    pub(super) fn render(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        index_pass: usize,
        msaa: &wgpu::TextureView,
        clear: wgpu::Color,
        mut seed: Option<Draw>,
        level: usize,
    ) {
        let pass = &self.passes[index_pass];
        let gpu = self.renderer;
        let mut load = wgpu::LoadOp::Clear(clear);
        let mut start = 0;
        for (index, draw) in pass.draws.iter().enumerate() {
            if !draw.reads_backdrop() {
                continue;
            }
            let backdrop = self
                .backdrops
                .entry((level, pass.size))
                .or_insert_with(|| {
                    texture_2d(
                        &gpu.device,
                        "Ika backdrop snapshot",
                        pass.size,
                        gpu.format,
                        1,
                        wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                    )
                    .create_view(&Default::default())
                })
                .clone();
            {
                let mut before = begin(encoder, msaa, Some(&backdrop), load, wgpu::StoreOp::Store);
                self.draw_segment(&mut before, seed.take().as_ref(), &pass.draws[start..index]);
            }
            // A dependent layer reads a resolved snapshot, then blends its
            // complete result back into the preserved parent's samples.
            load = wgpu::LoadOp::Load;
            match &draw.kind {
                DrawKind::Material(material) => {
                    let mut effect = begin(encoder, msaa, None, load, wgpu::StoreOp::Store);
                    self.draw_material(&mut effect, draw, material, Some(&backdrop));
                }
                DrawKind::BackdropLayer {
                    pass,
                    seed,
                    texture,
                    opacity,
                } => {
                    let size = self.passes[*pass].size;
                    let multisample = self
                        .multisamples
                        .entry((level + 1, size))
                        .or_insert_with(|| {
                            texture_2d(
                                &gpu.device,
                                "Ika inherited layer multisample",
                                size,
                                gpu.format,
                                SAMPLES,
                                wgpu::TextureUsages::RENDER_ATTACHMENT,
                            )
                            .create_view(&Default::default())
                        })
                        .clone();
                    let image = bind_image(&gpu.device, &gpu.image_layout, &gpu.sampler, &backdrop);
                    let seed = Draw {
                        indices: seed.clone(),
                        kind: DrawKind::Geometry {
                            texture: Arc::new(image),
                            coverage: Coverage::Opaque,
                        },
                    };
                    self.render(
                        encoder,
                        *pass,
                        &multisample,
                        wgpu::Color::TRANSPARENT,
                        Some(seed),
                        level + 1,
                    );
                    let mut composite = begin(encoder, msaa, None, load, wgpu::StoreOp::Store);
                    let opacity = f64::from(*opacity);
                    self.buffers.bind(&mut composite, &gpu.backdrop_composite);
                    composite.set_blend_constant(wgpu::Color {
                        r: opacity,
                        g: opacity,
                        b: opacity,
                        a: opacity,
                    });
                    composite.set_bind_group(1, &**texture, &[]);
                    composite.draw_indexed(draw.indices.clone(), 0, 0..1);
                }
                DrawKind::Geometry { .. } => {
                    unreachable!("only backdrop readers split the render pass")
                }
            }
            start = index + 1;
        }
        let mut last = begin(
            encoder,
            msaa,
            Some(&pass.target),
            load,
            wgpu::StoreOp::Discard,
        );
        self.draw_segment(&mut last, seed.as_ref(), &pass.draws[start..]);
    }

    fn draw_segment(&self, pass: &mut wgpu::RenderPass<'_>, seed: Option<&Draw>, draws: &[Draw]) {
        let mut start = 0;
        let mut seed = seed;
        for (index, draw) in draws.iter().enumerate() {
            if let Some(material) = draw.material() {
                if start < index || seed.is_some() {
                    self.buffers.draw(
                        pass,
                        &self.renderer.pipeline,
                        seed.take().into_iter().chain(&draws[start..index]),
                    );
                }
                self.draw_material(pass, draw, material, None);
                start = index + 1;
            }
        }
        if start < draws.len() || seed.is_some() {
            self.buffers.draw(
                pass,
                &self.renderer.pipeline,
                seed.into_iter().chain(&draws[start..]),
            );
        }
    }

    fn draw_material(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        draw: &Draw,
        material: &Prepared,
        backdrop: Option<&wgpu::TextureView>,
    ) {
        let gpu = self.renderer;
        let bindings = gpu.materials.bind(&gpu.device, backdrop, material);
        self.buffers.bind(pass, &material.pipeline);
        pass.set_bind_group(1, &bindings, &[]);
        pass.draw_indexed(draw.indices.clone(), 0, 0..1);
    }
}

fn begin<'encoder>(
    encoder: &'encoder mut wgpu::CommandEncoder,
    msaa: &wgpu::TextureView,
    resolve_target: Option<&wgpu::TextureView>,
    load: wgpu::LoadOp<wgpu::Color>,
    store: wgpu::StoreOp,
) -> wgpu::RenderPass<'encoder> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("Ika 2D layer"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: msaa,
            depth_slice: None,
            resolve_target,
            ops: wgpu::Operations { load, store },
        })],
        ..Default::default()
    })
}
