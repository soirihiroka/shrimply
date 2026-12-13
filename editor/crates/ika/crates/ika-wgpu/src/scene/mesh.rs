use super::*;
use crate::gpu;
use shrimply_resource_pipeline::fingerprint::digest_bytes;
use wgpu::{BufferBindingType, BufferUsages, ShaderStages};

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
    pipelines: Cache<([[u8; 32]; 2], bool), Pipelines>,
    generators: Cache<[u8; 32], wgpu::ComputePipeline>,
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
        let hashes = std::array::from_fn(|i| {
            digest_bytes(stages[i].as_ref().map_or(b"".as_slice(), |s| s.source.as_bytes()))
        });
        let key = (hashes, opaque);
        let layout = self.layout.get_or_insert_with(|| {
            let entries = [
                gpu::bgl_buffer(0, ShaderStages::VERTEX_FRAGMENT, BufferBindingType::Storage { read_only: true }, false, None),
                gpu::bgl_buffer(1, ShaderStages::FRAGMENT, BufferBindingType::Storage { read_only: true }, false, None),
                gpu::bgl_sampler(SAMPLER_BINDINGS[0], ShaderStages::FRAGMENT),
                gpu::bgl_sampler(SAMPLER_BINDINGS[1], ShaderStages::FRAGMENT),
                gpu::bgl_texture(TEXTURE_BINDINGS[0], ShaderStages::FRAGMENT, true, false),
                gpu::bgl_texture(TEXTURE_BINDINGS[1], ShaderStages::FRAGMENT, true, false),
                gpu::bgl_texture(TEXTURE_BINDINGS[2], ShaderStages::FRAGMENT, true, false),
                gpu::bgl_texture(TEXTURE_BINDINGS[3], ShaderStages::FRAGMENT, true, false),
            ];
            let inputs = gpu::bind_group_layout(device, "Ika mesh arguments", &entries);
            let pipeline = gpu::pipeline_layout(
                device,
                "Ika mesh pipeline layout",
                &[Some(scene_layout), Some(&inputs)],
            );
            let samplers = [wgpu::AddressMode::ClampToEdge, wgpu::AddressMode::Repeat].map(|u| {
                gpu::sampler(
                    device,
                    "Ika mesh texture sampler",
                    true,
                    false,
                    [u, wgpu::AddressMode::ClampToEdge],
                )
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
            let vertex = stages[0].as_ref().map_or(DEFAULT_VERTEX, |s| s.source);
            let fragment = stages[1].as_ref().map_or(DEFAULT_FRAGMENT, |s| s.source);
            let source = format!("{ADAPTER}\n{WORDS}\n{vertex}\n{fragment}");
            let bytes = source.len();
            validate(&source)?;
            let shader = gpu::wgsl_module(device, "Ika programmable mesh", source);
            let create = |name, write_depth, targets: &[Option<wgpu::ColorTargetState>]| {
                geometry_pipeline(
                    device,
                    &layout.pipeline,
                    &shader,
                    ("mesh_vertex", name),
                    Vertex::LAYOUT,
                    Some(depth_state(write_depth)),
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
            gpu::buffer_init(
                device,
                "Ika mesh arguments",
                shader.as_ref().map_or(&[0u32][..], |stage| stage.words),
                BufferUsages::STORAGE,
            )
        });
        let tex = |i: usize| images.get(i).map_or(&self.fallback, |img| &img.view);
        let entries = [
            wgpu::BindGroupEntry { binding: 0, resource: buffers[0].as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: buffers[1].as_entire_binding() },
            wgpu::BindGroupEntry { binding: SAMPLER_BINDINGS[0], resource: wgpu::BindingResource::Sampler(&layout.samplers[0]) },
            wgpu::BindGroupEntry { binding: SAMPLER_BINDINGS[1], resource: wgpu::BindingResource::Sampler(&layout.samplers[1]) },
            wgpu::BindGroupEntry { binding: TEXTURE_BINDINGS[0], resource: wgpu::BindingResource::TextureView(tex(0)) },
            wgpu::BindGroupEntry { binding: TEXTURE_BINDINGS[1], resource: wgpu::BindingResource::TextureView(tex(1)) },
            wgpu::BindGroupEntry { binding: TEXTURE_BINDINGS[2], resource: wgpu::BindingResource::TextureView(tex(2)) },
            wgpu::BindGroupEntry { binding: TEXTURE_BINDINGS[3], resource: wgpu::BindingResource::TextureView(tex(3)) },
        ];
        let inputs = gpu::bind_group(device, "Ika mesh arguments", &layout.inputs, &entries);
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
        let generated = Generated {
            key,
            vertices: gpu::buffer(
                device,
                "Ika generated mesh vertices",
                u64::from(vertices) * Vertex::LAYOUT.array_stride,
                BufferUsages::VERTEX | BufferUsages::STORAGE,
            ),
            indices: gpu::buffer(
                device,
                "Ika generated mesh indices",
                u64::from(index_count) * 4,
                BufferUsages::INDEX | BufferUsages::STORAGE,
            ),
            indirect: gpu::buffer_init(
                device,
                "Ika generated mesh draw",
                &[index_count, 1u32, 0, 0, 0],
                BufferUsages::STORAGE | BufferUsages::INDIRECT,
            ),
        };
        for (shader, count, output) in [
            (generator.vertices, vertices, &generated.vertices),
            (generator.triangles, triangles, &generated.indices),
        ] {
            let pipeline = self.generator_pipeline(device, shader.source)?;
            let parameters = gpu::buffer_init(
                device,
                "Ika mesh generation counts",
                &[count, vertices, triangles, draw],
                BufferUsages::UNIFORM,
            );
            let words = gpu::buffer_init(
                device,
                "Ika mesh generation arguments",
                shader.words,
                BufferUsages::STORAGE,
            );
            let bufs = [&words, output, &parameters, &generated.indirect];
            let entries = std::array::from_fn::<_, 4, _>(|i| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: bufs[i].as_entire_binding(),
            });
            let bindings = gpu::bind_group(
                device,
                "Ika mesh generation buffers",
                &pipeline.get_bind_group_layout(0),
                &entries,
            );
            gpu::dispatch_compute(
                encoder,
                Some("Ika mesh generation"),
                &pipeline,
                &bindings,
                [count.div_ceil(64), 1, 1],
            );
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
        let key = digest_bytes(source.as_bytes());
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
        gpu::validate_wgsl(&source, "mesh")?;
        let module = gpu::wgsl_module(device, "Ika mesh generator", source.as_str());
        let layout = self.generation_layout.get_or_insert_with(|| {
            let entries = [0, 1, 2, 3].map(|binding| {
                let ty = match binding {
                    2 => BufferBindingType::Uniform,
                    _ => BufferBindingType::Storage {
                        read_only: binding == 0,
                    },
                };
                gpu::bgl_buffer(binding, ShaderStages::COMPUTE, ty, false, None)
            });
            let bindings = gpu::bind_group_layout(device, "Ika mesh generator buffers", &entries);
            gpu::pipeline_layout(
                device,
                "Ika mesh generation pipeline layout",
                &[Some(&bindings)],
            )
        });
        let pipeline = Arc::new(gpu::compute_pipeline(
            device,
            "Ika mesh generator",
            Some(layout),
            &module,
            "generate",
        ));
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

fn validate(source: &str) -> Result<(), String> {
    let module = gpu::validate_wgsl(source, "mesh")?;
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
