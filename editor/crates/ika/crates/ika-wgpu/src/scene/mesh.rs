use super::*;
use shrimply_resource_pipeline::fingerprint::digest_bytes;

const ADAPTER: &str = include_str!(concat!(env!("OUT_DIR"), "/mesh_adapter.wgsl"));
const SAMPLER_BINDINGS: [u32; 2] = [2, 3];
const TEXTURE_BINDINGS: [u32; 4] = [4, 5, 6, 7];
const WORDS: &str = "
    @group(1) @binding(0) var<storage, read> ika_vertex_words: array<u32>;
    @group(1) @binding(1) var<storage, read> ika_fragment_words: array<u32>;
";
const DEFAULT_VERTEX: &str = "fn ika_mesh_vertex(position: vec3f, normal: vec3f) -> IkaMeshOutput {
    return IkaMeshOutput(position, vec4f(0.0), vec4f(0.0), vec4u(0u), vec4u(0u));
}";
const DEFAULT_FRAGMENT: &str =
    "fn ika_mesh_fragment(position: vec3f, normal: vec3f, front: bool, base: vec4f,
    smooth0: vec4f, smooth1: vec4f, flat0: vec4u, flat1: vec4u, lit: bool) -> vec4f {
    let light = normalize(vec3f(-0.5, 0.65, 1.0));
    return vec4f(base.rgb * select(1.0, 0.45 + 0.55 * abs(dot(normal, light)), lit), base.a);
}";

struct Pipelines {
    opaque: wgpu::RenderPipeline,
    translucent: Option<wgpu::RenderPipeline>,
}

pub(super) struct Prepared {
    pipelines: Arc<Pipelines>,
    inputs: wgpu::BindGroup,
    pub generated: Option<Arc<Generated>>,
}

impl Prepared {
    pub(super) fn coverage(&self) -> Coverage {
        if self.pipelines.translucent.is_some() {
            Coverage::Mixed
        } else {
            Coverage::Opaque
        }
    }

    pub(super) fn bind(&self, pass: &mut wgpu::RenderPass<'_>, translucent: bool) {
        pass.set_pipeline(if translucent {
            self.pipelines
                .translucent
                .as_ref()
                .expect("translucent mesh pass")
        } else {
            &self.pipelines.opaque
        });
        pass.set_bind_group(1, &self.inputs, &[]);
    }
}

pub(super) struct Renderer {
    layout: Option<Layout>,
    fallback: wgpu::TextureView,
    pipelines: Cache<([String; 2], bool), Pipelines>,
    generators: Cache<String, wgpu::ComputePipeline>,
    generated: Cache<u32, Generated>,
    generation_layout: Option<wgpu::PipelineLayout>,
}

struct Layout {
    inputs: wgpu::BindGroupLayout,
    pipeline: wgpu::PipelineLayout,
    samplers: [wgpu::Sampler; SAMPLER_BINDINGS.len()],
}

impl Renderer {
    pub(super) fn new(fallback: wgpu::TextureView) -> Self {
        Self {
            layout: None,
            fallback,
            pipelines: Cache::new(4 * 1024 * 1024, 32),
            generators: Cache::new(4 * 1024 * 1024, 32),
            generated: Cache::new(16 * 1024 * 1024, 16),
            generation_layout: None,
        }
    }

    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        scene_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        stages: [Option<MeshShader<'_>>; 2],
        images: &[Arc<CachedImage>],
        opaque: bool,
    ) -> Result<Prepared, String> {
        if images.len() > TEXTURE_BINDINGS.len() {
            return Err("too many mesh fragment textures".into());
        }
        let sources = std::array::from_fn(|index| {
            stages[index]
                .as_ref()
                .map_or("", |shader| shader.source)
                .to_owned()
        });
        let key = (sources, opaque);
        let layout = self.layout.get_or_insert_with(|| {
            let mut entries = Vec::new();
            entries.extend([0, 1].map(|binding| wgpu::BindGroupLayoutEntry {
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
            }));
            entries.extend(SAMPLER_BINDINGS.map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            }));
            entries.extend(TEXTURE_BINDINGS.map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }));
            let inputs = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Ika mesh arguments"),
                entries: &entries,
            });
            let pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Ika mesh pipeline layout"),
                bind_group_layouts: &[Some(scene_layout), Some(&inputs)],
                immediate_size: 0,
            });
            let samplers =
                [wgpu::AddressMode::ClampToEdge, wgpu::AddressMode::Repeat].map(|address_mode_u| {
                    device.create_sampler(&wgpu::SamplerDescriptor {
                        label: Some("Ika mesh texture sampler"),
                        address_mode_u,
                        mag_filter: wgpu::FilterMode::Linear,
                        min_filter: wgpu::FilterMode::Linear,
                        ..Default::default()
                    })
                });
            Layout {
                inputs,
                pipeline,
                samplers,
            }
        });
        let pipelines = if let Some(pipelines) = self.pipelines.get(&key) {
            pipelines
        } else {
            let vertex = stages[0]
                .as_ref()
                .map_or(DEFAULT_VERTEX, |shader| shader.source);
            let fragment = stages[1]
                .as_ref()
                .map_or(DEFAULT_FRAGMENT, |shader| shader.source);
            let source = format!("{ADAPTER}\n{WORDS}\n{vertex}\n{fragment}");
            let bytes = source.len();
            validate(&source)?;
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Ika programmable mesh"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let create = |name, opaque, targets: &[Option<wgpu::ColorTargetState>]| {
                geometry_pipeline(
                    device,
                    &layout.pipeline,
                    &shader,
                    ("mesh_vertex", name),
                    Vertex::LAYOUT,
                    Some(depth_state(opaque)),
                    targets,
                )
            };
            let pipelines = Arc::new(Pipelines {
                opaque: create("mesh_opaque", true, &[Some(color_target(format))]),
                translucent: (!opaque)
                    .then(|| create("mesh_translucent", false, &transparency::targets())),
            });
            self.pipelines.insert(key, pipelines.clone(), bytes);
            pipelines
        };
        let buffers = stages.map(|shader| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Ika mesh arguments"),
                contents: bytemuck::cast_slice(shader.as_ref().map_or(&[0], |stage| stage.words)),
                usage: wgpu::BufferUsages::STORAGE,
            })
        });
        let mut entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffers[0].as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: buffers[1].as_entire_binding(),
            },
        ];
        entries.extend(SAMPLER_BINDINGS.into_iter().zip(&layout.samplers).map(
            |(binding, sampler)| wgpu::BindGroupEntry {
                binding,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ));
        entries.extend(
            TEXTURE_BINDINGS
                .into_iter()
                .enumerate()
                .map(|(index, binding)| {
                    let view = images
                        .get(index)
                        .map_or(&self.fallback, |image| &image.view);
                    wgpu::BindGroupEntry {
                        binding,
                        resource: wgpu::BindingResource::TextureView(view),
                    }
                }),
        );
        let inputs = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Ika mesh arguments"),
            layout: &layout.inputs,
            entries: &entries,
        });
        Ok(Prepared {
            pipelines,
            inputs,
            generated: None,
        })
    }
    pub(super) fn generate(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        generator: MeshGenerator<'_>,
        draw: u32,
    ) -> Result<Arc<Generated>, String> {
        let key = GenerationKey {
            counts: generator.counts,
            shaders: [&generator.vertices, &generator.triangles].map(|shader| {
                (
                    digest_bytes(shader.source.as_bytes()),
                    digest_bytes(bytemuck::cast_slice(shader.words)),
                )
            }),
        };
        // Vertices contain the paint index, so keep the latest geometry for each draw slot.
        if let Some(generated) = self.generated.get(&draw)
            && generated.key == key
        {
            return Ok(generated);
        }
        let [vertices, triangles] = generator.counts;
        let index_count = triangles
            .checked_mul(3)
            .ok_or("too many generated mesh triangles")?;
        let output = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            })
        };
        let generated = Generated {
            key,
            vertices: output(
                "Ika generated mesh vertices",
                u64::from(vertices) * Vertex::LAYOUT.array_stride,
                wgpu::BufferUsages::VERTEX,
            ),
            indices: output(
                "Ika generated mesh indices",
                u64::from(index_count) * 4,
                wgpu::BufferUsages::INDEX,
            ),
            indirect: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Ika generated mesh draw"),
                contents: bytemuck::cast_slice(&[index_count, 1, 0, 0, 0]),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT,
            }),
        };
        for (shader, count, output) in [
            (generator.vertices, vertices, &generated.vertices),
            (generator.triangles, triangles, &generated.indices),
        ] {
            let pipeline = self.generator_pipeline(device, shader.source)?;
            let parameters = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Ika mesh generation counts"),
                contents: bytemuck::cast_slice(&[count, vertices, triangles, draw]),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let words = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Ika mesh generation arguments"),
                contents: bytemuck::cast_slice(shader.words),
                usage: wgpu::BufferUsages::STORAGE,
            });
            let entries = [&words, output, &parameters, &generated.indirect]
                .map(wgpu::Buffer::as_entire_binding)
                .into_iter()
                .enumerate()
                .map(|(binding, resource)| wgpu::BindGroupEntry {
                    binding: binding as u32,
                    resource,
                })
                .collect::<Vec<_>>();
            let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Ika mesh generation buffers"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Ika mesh generation"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bindings, &[]);
            pass.dispatch_workgroups(count.div_ceil(64), 1, 1);
        }
        let bytes =
            generated.vertices.size() + generated.indices.size() + generated.indirect.size();
        let generated = Arc::new(generated);
        self.generated.insert(
            draw,
            generated.clone(),
            usize::try_from(bytes).unwrap_or(usize::MAX),
        );
        Ok(generated)
    }

    pub(super) fn discard_generated(&mut self) {
        self.generated.clear();
    }

    fn generator_pipeline(
        &mut self,
        device: &wgpu::Device,
        source: &str,
    ) -> Result<Arc<wgpu::ComputePipeline>, String> {
        let key = source.to_owned();
        if let Some(pipeline) = self.generators.get(&key) {
            return Ok(pipeline);
        }
        let stride = Vertex::LAYOUT.array_stride / 4;
        let position = std::mem::offset_of!(Vertex, position) / 4;
        let draw = std::mem::offset_of!(Vertex, draw) / 4;
        let normal = std::mem::offset_of!(Vertex, normal) / 4;
        let source = format!(
            "const mesh_stride = {stride}u; const mesh_position = {position}u;
const mesh_draw = {draw}u; const mesh_normal = {normal}u;\n{source}"
        );
        validate_module(&source)?;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Ika mesh generator"),
            source: wgpu::ShaderSource::Wgsl(source.as_str().into()),
        });
        let layout = self.generation_layout.get_or_insert_with(|| {
            let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Ika mesh generator buffers"),
                entries: &[0, 1, 2, 3].map(|binding| wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: match binding {
                            2 => wgpu::BufferBindingType::Uniform,
                            _ => wgpu::BufferBindingType::Storage {
                                read_only: binding == 0,
                            },
                        },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }),
            });
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Ika mesh generation pipeline layout"),
                bind_group_layouts: &[Some(&bindings)],
                immediate_size: 0,
            })
        });
        let pipeline = Arc::new(
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("Ika mesh generator"),
                layout: Some(layout),
                module: &module,
                entry_point: Some("generate"),
                compilation_options: Default::default(),
                cache: None,
            }),
        );
        self.generators.insert(key, pipeline.clone(), source.len());
        Ok(pipeline)
    }
}

#[derive(PartialEq, Eq)]
struct GenerationKey {
    counts: [u32; 2],
    shaders: [([u8; 32], [u8; 32]); 2],
}

pub(super) struct Generated {
    key: GenerationKey,
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub indirect: wgpu::Buffer,
}

fn validate_module(source: &str) -> Result<naga::Module, String> {
    let module = naga::front::wgsl::parse_str(source)
        .map_err(|error| format!("invalid mesh shader: {}", error.emit_to_string(source)))?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::LINEAR_INTERPOLATION,
    )
    .validate(&module)
    .map_err(|error| format!("invalid mesh shader: {}", error.emit_to_string(source)))?;
    Ok(module)
}

fn validate(source: &str) -> Result<(), String> {
    let module = validate_module(source)?;
    if module.entry_points.len() != 3
        || module.global_variables.iter().any(|(_, var)| {
            var.binding.as_ref().is_some_and(|binding| {
                binding.group > 1
                    || binding.group == 1
                        && binding.binding > TEXTURE_BINDINGS[TEXTURE_BINDINGS.len() - 1]
            })
        })
    {
        return Err("a mesh shader may only use Ika's inputs and entry points".into());
    }
    Ok(())
}
