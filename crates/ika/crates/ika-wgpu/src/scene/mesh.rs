use super::*;

const ADAPTER: &str = include_str!(concat!(env!("OUT_DIR"), "/mesh_adapter.wgsl"));
const DEFAULT_VERTEX: &str =
    "fn ika_mesh_vertex(position: vec3f, normal: vec3f) -> vec3f { return position; }";
const DEFAULT_FRAGMENT: &str =
    "fn ika_mesh_fragment(position: vec3f, normal: vec3f, front: bool, base: vec4f) -> vec4f {
    let light = normalize(vec3f(-0.5, 0.65, 1.0));
    return vec4f(base.rgb * (0.45 + 0.55 * abs(dot(normal, light))), base.a);
}";

struct Pipelines {
    opaque: wgpu::RenderPipeline,
    translucent: wgpu::RenderPipeline,
}

pub(super) struct Prepared {
    pipelines: Arc<Pipelines>,
    inputs: wgpu::BindGroup,
}

impl Prepared {
    pub(super) fn bind(&self, pass: &mut wgpu::RenderPass<'_>, translucent: bool) {
        pass.set_pipeline(if translucent {
            &self.pipelines.translucent
        } else {
            &self.pipelines.opaque
        });
        pass.set_bind_group(1, &self.inputs, &[]);
    }
}

pub(super) struct Renderer {
    layout: Option<(wgpu::BindGroupLayout, wgpu::PipelineLayout)>,
    pipelines: Cache<[String; 2], Pipelines>,
}

impl Renderer {
    pub(super) fn new() -> Self {
        Self {
            layout: None,
            pipelines: Cache::new(4 * 1024 * 1024, 32),
        }
    }

    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        scene_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        stages: [Option<MeshShader<'_>>; 2],
    ) -> Result<Prepared, String> {
        let key = std::array::from_fn(|index| {
            stages[index]
                .as_ref()
                .map_or("", |shader| shader.source)
                .to_owned()
        });
        let (inputs, layout) = self.layout.get_or_insert_with(|| {
            let inputs = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Ika mesh arguments"),
                entries: [wgpu::ShaderStages::VERTEX, wgpu::ShaderStages::FRAGMENT]
                    .map(|visibility| wgpu::BindGroupLayoutEntry {
                        binding: u32::from(visibility == wgpu::ShaderStages::FRAGMENT),
                        visibility,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: true },
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    })
                    .as_slice(),
            });
            let pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Ika mesh pipeline layout"),
                bind_group_layouts: &[Some(scene_layout), Some(&inputs)],
                immediate_size: 0,
            });
            (inputs, pipeline)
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
            let source = format!("{ADAPTER}\n{vertex}\n{fragment}");
            let bytes = source.len();
            validate(&source)?;
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Ika programmable mesh"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
            let create = |name, opaque, targets: &[Option<wgpu::ColorTargetState>]| {
                geometry_pipeline(
                    device,
                    layout,
                    &shader,
                    ("mesh_vertex", name),
                    Vertex::LAYOUT,
                    Some(depth_state(opaque)),
                    targets,
                )
            };
            let pipelines = Arc::new(Pipelines {
                opaque: create("mesh_opaque", true, &[Some(color_target(format))]),
                translucent: create("mesh_translucent", false, &transparency::targets()),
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
        let inputs = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Ika mesh arguments"),
            layout: inputs,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffers[0].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: buffers[1].as_entire_binding(),
                },
            ],
        });
        Ok(Prepared { pipelines, inputs })
    }
}

fn validate(source: &str) -> Result<(), String> {
    let module = naga::front::wgsl::parse_str(source)
        .map_err(|error| format!("invalid mesh shader: {}", error.emit_to_string(source)))?;
    if module.entry_points.len() != 3
        || module.global_variables.iter().any(|(_, var)| {
            var.binding.as_ref().is_some_and(|binding| {
                binding.group > 1 || binding.group == 1 && binding.binding > 1
            })
        })
    {
        return Err("a mesh shader may only use Ika's inputs and entry points".into());
    }
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::LINEAR_INTERPOLATION,
    )
    .validate(&module)
    .map_err(|error| format!("invalid mesh shader: {}", error.emit_to_string(source)))?;
    Ok(())
}
