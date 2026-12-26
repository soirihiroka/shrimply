use super::*;
use crate::gpu;
use shrimply_resource_pipeline::fingerprint::digest_bytes;
use wgpu::{BufferBindingType, BufferUsages, ShaderStages};

const ADAPTER: &str = include_str!(concat!(env!("OUT_DIR"), "/mesh_adapter.wgsl"));
const SAMPLER_BINDINGS: [u32; 4] = [2, 3, 4, 5];
pub(super) const TEXTURE_BINDINGS: [u32; 4] = [6, 7, 8, 9];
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

pub(super) struct Pipelines {
    opaque: wgpu::RenderPipeline,
    translucent: Option<wgpu::RenderPipeline>,
}

pub(super) struct Prepared {
    pipelines: Arc<Pipelines>,
    inputs: Arc<wgpu::BindGroup>,
    pub generated: Option<Arc<Generated>>,
}

#[derive(Default)]
struct DrawSlot {
    uploads: [upload::Upload; 2],
    cached: Option<(
        [wgpu::Buffer; 2],
        [wgpu::TextureView; TEXTURE_BINDINGS.len()],
        Arc<wgpu::BindGroup>,
    )>,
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
        pass.set_bind_group(1, self.inputs.as_ref(), &[]);
    }
}

pub(super) struct Renderer {
    layout: Option<Layout>,
    mipgen: Option<Mipgen>,
    linear_sampler: wgpu::Sampler,
    fallback: wgpu::TextureView,
    pub(super) pipelines: Cache<([[u8; 32]; 2], bool), Pipelines>,
    pub(super) generators: Cache<[u8; 32], wgpu::ComputePipeline>,
    pub(super) generated: Cache<u32, Generated>,
    generation_layout: Option<wgpu::PipelineLayout>,
    draw_slot: usize,
    slots: Vec<DrawSlot>,
    source_hashes: HashMap<String, [u8; 32]>,
}

pub(super) struct Layout {
    empty_words: wgpu::Buffer,
    inputs: wgpu::BindGroupLayout,
    pub(super) pipeline: wgpu::PipelineLayout,
    samplers: [wgpu::Sampler; SAMPLER_BINDINGS.len()],
}

struct Mipgen {
    layout: wgpu::BindGroupLayout,
    linear_sampler: wgpu::Sampler,
    #[cfg(not(target_arch = "wasm32"))]
    atlas: std::cell::OnceCell<[wgpu::RenderPipeline; 2]>,
    resolve_scene: wgpu::RenderPipeline,
    downsample_premul_f16: wgpu::RenderPipeline,
    downsample_straight_f16: wgpu::RenderPipeline,
    downsample_straight_srgb: wgpu::RenderPipeline,
}

pub(super) fn mip_count(size: [u32; 2]) -> u32 {
    32 - size[0].max(size[1]).max(1).leading_zeros()
}

fn anisotropic_sampler(
    device: &wgpu::Device,
    label: &str,
    address: [wgpu::AddressMode; 2],
) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: address[0],
        address_mode_v: address[1],
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: 16,
        ..Default::default()
    })
}

impl Mipgen {
    fn new(device: &wgpu::Device, linear_sampler: wgpu::Sampler) -> Self {
        use crate::shaders::mipgen as bindings;
        let entries = [
            gpu::bgl_texture(
                bindings::SOURCE_BINDING,
                ShaderStages::FRAGMENT,
                true,
                false,
            ),
            gpu::bgl_sampler(bindings::SOURCE_SAMPLER_BINDING, ShaderStages::FRAGMENT),
        ];
        let layout = gpu::bind_group_layout(device, "Ika mipgen layout", &entries);
        let pipeline_layout =
            gpu::pipeline_layout(device, "Ika mipgen pipeline layout", &[Some(&layout)]);
        let shader = gpu::wgsl_module(device, "Ika mipgen", bindings::WGSL);
        let build = |label, fragment_entry, format| {
            gpu::render_pipeline(
                device,
                label,
                Some(&pipeline_layout),
                &shader,
                (bindings::VERTEX_ENTRY, fragment_entry),
                None,
                None,
                &[Some(gpu::color_target(format, None))],
                1,
            )
        };
        Self {
            layout,
            linear_sampler,
            #[cfg(not(target_arch = "wasm32"))]
            atlas: Default::default(),
            resolve_scene: build(
                "Ika mipgen resolve scene",
                bindings::RESOLVE_SCENE_ENTRY,
                wgpu::TextureFormat::Rgba16Float,
            ),
            downsample_premul_f16: build(
                "Ika mipgen downsample premul f16",
                bindings::DOWNSAMPLE_PREMUL_ENTRY,
                wgpu::TextureFormat::Rgba16Float,
            ),
            downsample_straight_f16: build(
                "Ika mipgen downsample straight f16",
                bindings::DOWNSAMPLE_STRAIGHT_ENTRY,
                wgpu::TextureFormat::Rgba16Float,
            ),
            downsample_straight_srgb: build(
                "Ika mipgen downsample straight srgb",
                bindings::DOWNSAMPLE_STRAIGHT_ENTRY,
                wgpu::TextureFormat::Rgba8UnormSrgb,
            ),
        }
    }

    fn blit(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        src: &wgpu::TextureView,
        dst: &wgpu::TextureView,
    ) {
        use crate::shaders::mipgen as bindings;
        let group = gpu::bind_group(
            device,
            "Ika mipgen bindings",
            &self.layout,
            &[
                gpu::bg_tex(bindings::SOURCE_BINDING, src),
                gpu::bg_sampler(bindings::SOURCE_SAMPLER_BINDING, &self.linear_sampler),
            ],
        );
        let color = [Some(gpu::color_attachment(
            dst,
            None,
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            wgpu::StoreOp::Store,
        ))];
        let mut pass = gpu::render_pass(encoder, "Ika mipgen", &color, None);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn generate_mips(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
        premul: bool,
    ) {
        let levels = texture.mip_level_count();
        if levels <= 1 {
            return;
        }
        let pipeline = match (texture.format(), premul) {
            (wgpu::TextureFormat::Rgba16Float, true) => &self.downsample_premul_f16,
            (wgpu::TextureFormat::Rgba16Float, false) => &self.downsample_straight_f16,
            (wgpu::TextureFormat::Rgba8UnormSrgb, _) => &self.downsample_straight_srgb,
            _ => return,
        };
        let mut prev = texture.create_view(&wgpu::TextureViewDescriptor {
            base_mip_level: 0,
            mip_level_count: Some(1),
            ..Default::default()
        });
        for level in 1..levels {
            let next = texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            });
            self.blit(device, encoder, pipeline, &prev, &next);
            prev = next;
        }
    }

    fn resolve_and_mipgen(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        src_view: &wgpu::TextureView,
        dst_texture: &wgpu::Texture,
    ) {
        let mip0 = dst_texture.create_view(&wgpu::TextureViewDescriptor {
            base_mip_level: 0,
            mip_level_count: Some(1),
            ..Default::default()
        });
        self.blit(device, encoder, &self.resolve_scene, src_view, &mip0);
        self.generate_mips(device, encoder, dst_texture, true);
    }
}

impl Renderer {
    pub(super) fn new(linear_sampler: wgpu::Sampler, fallback: wgpu::TextureView) -> Self {
        Self {
            layout: None,
            mipgen: None,
            linear_sampler,
            fallback,
            pipelines: Cache::new(4 * 1024 * 1024, 32),
            generators: Cache::new(4 * 1024 * 1024, 32),
            generated: Cache::new(16 * 1024 * 1024, 16),
            generation_layout: None,
            draw_slot: 0,
            slots: Vec::new(),
            source_hashes: HashMap::new(),
        }
    }

    pub(super) fn ensure_mipgen(&mut self, device: &wgpu::Device) {
        let sampler = self.linear_sampler.clone();
        self.mipgen
            .get_or_insert_with(|| Mipgen::new(device, sampler));
    }

    pub(super) fn generate_mips(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
        premul: bool,
    ) {
        self.ensure_mipgen(device);
        self.mipgen
            .as_ref()
            .expect("mipgen initialized")
            .generate_mips(device, encoder, texture, premul);
    }

    pub(super) fn resolve_and_mipgen(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        src_view: &wgpu::TextureView,
        dst_texture: &wgpu::Texture,
    ) {
        self.mipgen
            .as_ref()
            .expect("mipgen initialized")
            .resolve_and_mipgen(device, encoder, src_view, dst_texture);
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn atlas(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        job: &RaytraceJob,
    ) -> (wgpu::TextureView, bool) {
        use crate::shaders::mipgen as bindings;
        // A single texture already has filtered mip levels.
        match job.images.as_slice() {
            [] => return (self.fallback.clone(), false),
            [(image, premul)] => return (image.view.clone(), *premul),
            _ => {}
        }
        let m = self.mipgen.as_ref().expect("initialized mipgen");
        let size = job.layout.size;
        // sample_surface stops at two texels on the shorter tile axis.
        let levels = job
            .layout
            .tiles
            .iter()
            .map(|&[_, _, w, h]| mip_count([w.min(h) / 2, 1]))
            .max()
            .unwrap_or(1);
        let target = crate::texture_2d_with_mips(
            device,
            "Ika RT atlas",
            size,
            levels,
            1,
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let pipelines = m.atlas.get_or_init(|| {
            let layout = gpu::pipeline_layout(device, "Ika RT atlas layout", &[Some(&m.layout)]);
            let shader = gpu::wgsl_module(device, "Ika mipgen", bindings::WGSL);
            [bindings::ATLAS_STRAIGHT_ENTRY, bindings::ATLAS_PREMUL_ENTRY].map(|entry| {
                gpu::render_pipeline(
                    device,
                    "Ika RT atlas",
                    Some(&layout),
                    &shader,
                    (bindings::VERTEX_ENTRY, entry),
                    None,
                    None,
                    &[Some(gpu::color_target(
                        wgpu::TextureFormat::Rgba16Float,
                        None,
                    ))],
                    1,
                )
            })
        });
        let groups = job
            .images
            .iter()
            .map(|(texture, premul)| {
                let group = gpu::bind_group(
                    device,
                    "Ika RT tile",
                    &m.layout,
                    &[
                        gpu::bg_tex(bindings::SOURCE_BINDING, &texture.view),
                        gpu::bg_sampler(bindings::SOURCE_SAMPLER_BINDING, &m.linear_sampler),
                    ],
                );
                (group, &pipelines[usize::from(*premul)])
            })
            .collect::<Vec<_>>();
        // Read each tile's own mip chain so downsampling never mixes neighbors.
        for level in 0..levels {
            let view = target.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            });
            let color = [Some(gpu::color_attachment(
                &view,
                None,
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                wgpu::StoreOp::Store,
            ))];
            let mut pass = gpu::render_pass(encoder, "Ika RT atlas", &color, None);
            // Match the integer rounding in sample_surface, even at half texels.
            let edge = |v: u32, n: u32| ((v * (n >> level).max(1) + n / 2) / n) as f32;
            for ((group, pipeline), &[x, y, w, h]) in groups.iter().zip(&job.layout.tiles) {
                let [left, right] = [x, x + w].map(|v| edge(v, size[0]));
                let [top, bottom] = [y, y + h].map(|v| edge(v, size[1]));
                if right <= left || bottom <= top {
                    continue;
                }
                pass.set_viewport(left, top, right - left, bottom - top, 0., 1.);
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        (target.create_view(&Default::default()), true)
    }

    pub(super) fn begin_frame(&mut self) {
        self.draw_slot = 0;
    }

    pub(super) fn end_frame(&mut self) {
        // Drop cached BindGroups on unused slots so evicted TextureViews are released
        // promptly, while keeping up to 4 storage upload buffers warm across frames.
        for slot in self.slots.iter_mut().skip(self.draw_slot) {
            slot.cached = None;
        }
        let keep = self.draw_slot.max(4);
        if self.slots.len() > keep {
            self.slots.truncate(keep);
        }
    }

    pub(super) fn hash_source(&mut self, source: &str) -> [u8; 32] {
        if let Some(&digest) = self.source_hashes.get(source) {
            return digest;
        }
        let digest = digest_bytes(source.as_bytes());
        if self.source_hashes.len() >= 64 {
            self.source_hashes.clear();
        }
        self.source_hashes.insert(source.to_owned(), digest);
        digest
    }

    pub(super) fn ensure_layout(
        &mut self,
        device: &wgpu::Device,
        scene_layout: &wgpu::BindGroupLayout,
    ) -> &Layout {
        self.layout.get_or_insert_with(|| {
            let f = ShaderStages::FRAGMENT;
            let ro = BufferBindingType::Storage { read_only: true };
            let entries = [
                gpu::bgl_buffer(0, ShaderStages::VERTEX_FRAGMENT, ro, false, None),
                gpu::bgl_buffer(1, f, ro, false, None),
                gpu::bgl_sampler(SAMPLER_BINDINGS[0], f),
                gpu::bgl_sampler(SAMPLER_BINDINGS[1], f),
                gpu::bgl_sampler(SAMPLER_BINDINGS[2], f),
                gpu::bgl_sampler(SAMPLER_BINDINGS[3], f),
                gpu::bgl_texture(TEXTURE_BINDINGS[0], f, true, false),
                gpu::bgl_texture(TEXTURE_BINDINGS[1], f, true, false),
                gpu::bgl_texture(TEXTURE_BINDINGS[2], f, true, false),
                gpu::bgl_texture(TEXTURE_BINDINGS[3], f, true, false),
            ];
            let inputs = gpu::bind_group_layout(device, "Ika mesh arguments", &entries);
            let pipeline = gpu::pipeline_layout(
                device,
                "Ika mesh pipeline layout",
                &[Some(scene_layout), Some(&inputs)],
            );
            let clamp = wgpu::AddressMode::ClampToEdge;
            let repeat = wgpu::AddressMode::Repeat;
            let samplers = [
                anisotropic_sampler(device, "Ika mesh clamp sampler", [clamp, clamp]),
                anisotropic_sampler(device, "Ika mesh repeat-x sampler", [repeat, clamp]),
                anisotropic_sampler(device, "Ika mesh repeat-y sampler", [clamp, repeat]),
                anisotropic_sampler(device, "Ika mesh repeat-xy sampler", [repeat, repeat]),
            ];
            Layout {
                empty_words: gpu::buffer_init(
                    device,
                    "Ika empty mesh arguments",
                    &[0u32],
                    BufferUsages::STORAGE,
                ),
                inputs,
                pipeline,
                samplers,
            }
        })
    }

    pub(super) fn ensure_generation_layout(
        &mut self,
        device: &wgpu::Device,
    ) -> &wgpu::PipelineLayout {
        self.generation_layout.get_or_insert_with(|| {
            let entries = [0, 1, 2, 3].map(|binding| {
                let ty = if binding == 2 {
                    BufferBindingType::Uniform
                } else {
                    BufferBindingType::Storage {
                        read_only: binding == 0,
                    }
                };
                gpu::bgl_buffer(binding, ShaderStages::COMPUTE, ty, false, None)
            });
            let bindings = gpu::bind_group_layout(device, "Ika mesh generator buffers", &entries);
            gpu::pipeline_layout(
                device,
                "Ika mesh generation pipeline layout",
                &[Some(&bindings)],
            )
        })
    }

    pub(super) fn prepare(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        scene_layout: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        stages: [Option<MeshShader<'_>>; 2],
        images: &[Option<Arc<CachedImage>>; TEXTURE_BINDINGS.len()],
        opaque: bool,
    ) -> Result<Prepared, String> {
        let hashes = [
            self.hash_source(stages[0].as_ref().map_or("", |s| s.source)),
            self.hash_source(stages[1].as_ref().map_or("", |s| s.source)),
        ];
        let key = (hashes, opaque);
        let pipeline_layout = self.ensure_layout(device, scene_layout).pipeline.clone();
        let pipelines =
            gpu::cache_try_get_or_insert(&mut self.pipelines, key, || -> Result<_, String> {
                compile_mesh_pipelines(
                    device,
                    &pipeline_layout,
                    format,
                    stages[0].as_ref().map(|s| s.source),
                    stages[1].as_ref().map(|s| s.source),
                    opaque,
                )
            })?;
        let layout = self.layout.as_ref().expect("mesh layout");
        let slot_index = self.draw_slot;
        self.draw_slot += 1;
        if slot_index >= self.slots.len() {
            self.slots.resize_with(slot_index + 1, DrawSlot::default);
        }
        let slot = &mut self.slots[slot_index];
        let mut buffers = [layout.empty_words.clone(), layout.empty_words.clone()];
        for (i, shader) in stages.iter().enumerate() {
            if let Some(stage) = shader {
                buffers[i] = slot.uploads[i].write(
                    device,
                    queue,
                    "Ika mesh arguments",
                    stage.words,
                    BufferUsages::STORAGE,
                )?;
            }
        }
        let views = std::array::from_fn::<_, { TEXTURE_BINDINGS.len() }, _>(|i| {
            images[i]
                .as_ref()
                .map_or_else(|| self.fallback.clone(), |img| img.view.clone())
        });
        let inputs = if let Some((prev_bufs, prev_views, group)) = &slot.cached
            && *prev_bufs == buffers
            && *prev_views == views
        {
            group.clone()
        } else {
            let entries = [
                gpu::bg_buf(0, &buffers[0]),
                gpu::bg_buf(1, &buffers[1]),
                gpu::bg_sampler(SAMPLER_BINDINGS[0], &layout.samplers[0]),
                gpu::bg_sampler(SAMPLER_BINDINGS[1], &layout.samplers[1]),
                gpu::bg_sampler(SAMPLER_BINDINGS[2], &layout.samplers[2]),
                gpu::bg_sampler(SAMPLER_BINDINGS[3], &layout.samplers[3]),
                gpu::bg_tex(TEXTURE_BINDINGS[0], &views[0]),
                gpu::bg_tex(TEXTURE_BINDINGS[1], &views[1]),
                gpu::bg_tex(TEXTURE_BINDINGS[2], &views[2]),
                gpu::bg_tex(TEXTURE_BINDINGS[3], &views[3]),
            ];
            let group = Arc::new(gpu::bind_group(
                device,
                "Ika mesh arguments",
                &layout.inputs,
                &entries,
            ));
            slot.cached = Some((buffers, views, group.clone()));
            group
        };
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
            shaders: [
                (
                    self.hash_source(generator.vertices.source),
                    digest_bytes(bytemuck::cast_slice(generator.vertices.words)),
                ),
                (
                    self.hash_source(generator.triangles.source),
                    digest_bytes(bytemuck::cast_slice(generator.triangles.words)),
                ),
            ],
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
            let entries = std::array::from_fn::<_, 4, _>(|i| gpu::bg_buf(i as u32, bufs[i]));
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
        self.slots.clear();
    }

    fn generator_pipeline(
        &mut self,
        device: &wgpu::Device,
        source: &str,
    ) -> Result<Arc<wgpu::ComputePipeline>, String> {
        let key = self.hash_source(source);
        let layout = self.ensure_generation_layout(device).clone();
        gpu::cache_try_get_or_insert(&mut self.generators, key, || {
            compile_generator_pipeline(device, &layout, source)
        })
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

pub(super) fn compile_mesh_pipelines(
    device: &wgpu::Device,
    pipeline_layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    vertex: Option<&str>,
    fragment: Option<&str>,
    opaque: bool,
) -> Result<(Pipelines, usize), String> {
    let vertex = vertex.unwrap_or(DEFAULT_VERTEX);
    let fragment = fragment.unwrap_or(DEFAULT_FRAGMENT);
    let source = format!("{ADAPTER}\n{WORDS}\n{vertex}\n{fragment}");
    let bytes = source.len();
    validate(&source)?;
    let shader = gpu::wgsl_module(device, "Ika programmable mesh", source);
    let create = |name, write_depth, targets: &[Option<wgpu::ColorTargetState>]| {
        geometry_pipeline(
            device,
            pipeline_layout,
            &shader,
            ("mesh_vertex", name),
            Vertex::LAYOUT,
            Some(depth_state(write_depth)),
            targets,
        )
    };
    Ok((
        Pipelines {
            opaque: create("mesh_opaque", true, &[Some(color_target(format))]),
            translucent: (!opaque)
                .then(|| create("mesh_translucent", false, &transparency::targets())),
        },
        bytes,
    ))
}

pub(super) fn compile_generator_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    source: &str,
) -> Result<(wgpu::ComputePipeline, usize), String> {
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
    Ok((
        gpu::compute_pipeline(
            device,
            "Ika mesh generator",
            Some(layout),
            &module,
            "generate",
        ),
        source.len(),
    ))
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
