//! WebGPU scene rendering for native textures and browser canvases.
use crate::{RgbaReadback, gpu};
use bytemuck::{Pod, Zeroable};
use panko::{Affine2, Vec2};
use shrimply_resource_pipeline::cache::Cache;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};
use wgpu::{AddressMode, BufferBindingType, BufferUsages, LoadOp, ShaderStages, StoreOp};

const FLAT_SAMPLES: u32 = 1;
const SPATIAL_SAMPLES: u32 = 4;
const IMAGE_CACHE_ENTRIES: usize = 256;
const _: () = assert!(FLAT_SAMPLES == 1 || FLAT_SAMPLES == SPATIAL_SAMPLES);
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const RGBA: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

mod area;
mod commands;
pub use commands::*;
#[cfg(not(target_arch = "wasm32"))]
mod compiler;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod headless;
pub mod materials;
mod mesh;
mod surface;
#[cfg(ika_webgl)]
mod webgl;
#[cfg(not(target_arch = "wasm32"))]
pub use headless::{bake_shader, copy_headless_frame, headless_memory_usage, set_shared_device};
pub use surface::SurfacePresenter;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Vertex {
    position: [f32; 3],
    local: [f32; 2],
    uv: [f32; 2],
    draw: u32,
    normal: [i16; 4],
}

impl Vertex {
    const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Self>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![
            geometry_bindings::VERTEX_INPUT_POSITION => Float32x3,
            geometry_bindings::VERTEX_INPUT_LOCAL => Float32x2,
            geometry_bindings::VERTEX_INPUT_UV => Float32x2,
            geometry_bindings::VERTEX_INPUT_DRAW => Uint32,
            geometry_bindings::VERTEX_INPUT_NORMAL => Snorm16x4,
        ],
    };
}

const STROKE_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<[[f32; 3]; 2]>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &wgpu::vertex_attr_array![
        stroke_bindings::STROKE_VERTEX_INPUT_START => Float32x3,
        stroke_bindings::STROKE_VERTEX_INPUT_END => Float32x3,
    ],
};

struct CachedStroke {
    _points: std::sync::Weak<Vec<[f64; 3]>>,
    segments: wgpu::Buffer,
}

use crate::shaders::{
    geometry::{self as geometry_bindings, Clip as PackedClip, Paint, Stop},
    stroke as stroke_bindings,
};

struct Draw {
    indices: Range<u32>,
    kind: DrawKind,
    screen_bounds: [u32; 4],
    opaque_bounds: [u32; 4],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GeometryPipeline {
    Standard,
    Flat,
    PlusDarker,
}

enum DrawKind {
    #[cfg(target_arch = "wasm32")]
    External {
        image: wgpu::BindGroup,
        pipeline: wgpu::RenderPipeline,
    },
    Geometry {
        texture: Arc<wgpu::BindGroup>,
        coverage: Coverage,
        pipeline: GeometryPipeline,
    },
    Stroke {
        path: Arc<CachedStroke>,
        points: u32,
    },
    Material(Box<materials::Prepared>),
    Mesh(mesh::Prepared),
    BackdropLayer {
        pass: usize,
        seed: Range<u32>,
        texture: Arc<wgpu::BindGroup>,
        opacity: f32,
        copy_bounds: [u32; 4],
    },
}

impl Draw {
    fn coverage(&self) -> Coverage {
        match &self.kind {
            #[cfg(target_arch = "wasm32")]
            DrawKind::External { .. } => Coverage::Opaque,
            DrawKind::Geometry { coverage, .. } => *coverage,
            DrawKind::Stroke { .. } => Coverage::Opaque,
            DrawKind::Mesh(mesh) => mesh.coverage(),
            DrawKind::Material(_) | DrawKind::BackdropLayer { .. } => {
                unreachable!("materials render in flat layers")
            }
        }
    }

    fn material(&self) -> Option<&materials::Prepared> {
        match &self.kind {
            DrawKind::Material(material) => Some(material),
            _ => None,
        }
    }

    fn reads_backdrop(&self) -> bool {
        match &self.kind {
            #[cfg(target_arch = "wasm32")]
            DrawKind::External { .. } => false,
            DrawKind::Geometry { .. } | DrawKind::Stroke { .. } | DrawKind::Mesh(_) => false,
            DrawKind::Material(material) => material.backdrop,
            DrawKind::BackdropLayer { .. } => true,
        }
    }

    fn backdrop_bounds(&self) -> Option<[u32; 4]> {
        match &self.kind {
            DrawKind::Material(material) => material.bounds,
            DrawKind::BackdropLayer { .. } => Some(self.screen_bounds),
            _ => None,
        }
    }

    fn backdrop_copy_bounds(&self) -> [u32; 4] {
        match &self.kind {
            DrawKind::Material(material) => material.copy_bounds,
            DrawKind::BackdropLayer { copy_bounds, .. } => *copy_bounds,
            _ => [0, 0, 0, 0],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Coverage {
    Opaque,
    Translucent,
    Mixed,
}

impl Coverage {
    fn from_primitive(primitive: &Geometry) -> Self {
        if primitive.depth.is_none() {
            return Self::Opaque;
        }
        if primitive.opacity < 1. || primitive.brush.stops.iter().all(|stop| stop[3] < 1.) {
            return Self::Translucent;
        }
        if primitive.brush.stops.iter().any(|stop| stop[3] < 1.) || has_rounded_clip(primitive) {
            Self::Mixed
        } else {
            Self::Opaque
        }
    }
}

fn has_rounded_clip(primitive: &Geometry) -> bool {
    primitive
        .clips
        .iter()
        .any(|clip| clip.corners.fitted_radius(clip.bounds) > 0.)
}

struct Pass {
    depth: Option<[u32; 2]>,
    inherited: bool,
    size: [u32; 2],
    draws: Vec<Draw>,
    target: wgpu::TextureView,
    clear: Option<wgpu::Color>,
    filter: Option<(LayerEffect, wgpu::TextureView, Vec<wgpu::TextureView>)>,
    post_mipgen: Option<wgpu::Texture>,
}

const SCENE_BINDINGS: [u32; 4] = [
    geometry_bindings::DRAWS_BINDING,
    geometry_bindings::STOPS_BINDING,
    geometry_bindings::CLIPS_BINDING,
    geometry_bindings::EDGES_BINDING,
];
const _: () = assert!(
    geometry_bindings::DRAWS_GROUP == 0
        && geometry_bindings::STOPS_GROUP == 0
        && geometry_bindings::CLIPS_GROUP == 0
        && geometry_bindings::EDGES_GROUP == 0
        && geometry_bindings::IMAGE_GROUP == 1
        && geometry_bindings::IMAGE_SAMPLER_GROUP == 1
);

#[derive(Default)]
struct LayerOptions {
    inherited: bool,
    depth: Option<[u32; 2]>,
    retain: bool,
    reuse: Option<wgpu::TextureView>,
}

struct RetainedLayer {
    view: wgpu::TextureView,
    image: Arc<wgpu::BindGroup>,
}

type TextureBindings = Vec<((wgpu::TextureView, ImageSampling), Arc<wgpu::BindGroup>)>;

#[derive(Default)]
struct FrameData {
    #[cfg(target_arch = "wasm32")]
    video_images: HashMap<u32, std::rc::Rc<CachedImage>>,
    used_images: HashSet<ImageKey>,
    batch_shader_slots: Option<usize>,
    shader_images: HashMap<usize, Arc<wgpu::BindGroup>>,
    texture_bindings: TextureBindings,
    tiles: HashMap<TileKey, Arc<wgpu::BindGroup>>,
    layer_slots: HashMap<(scratch::Kind, [u32; 2]), usize>,
    tile_pixels: usize,
    retained_pixels: usize,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    paints: Vec<Paint>,
    stops: Vec<Stop>,
    clips: Vec<PackedClip>,
    edges: Vec<[f32; 4]>,
    area: area::AreaScratch,
    last_clips: Option<(usize, [u32; 2], [u32; 2])>,
    clip_ranges: HashMap<(usize, [u32; 2]), [u32; 2]>,
    skip_clip_cache: bool,
    #[cfg(not(target_arch = "wasm32"))]
    raytraces: Vec<RaytraceJob>,
    passes: Vec<Pass>,
}

type TileKey = (u64, TileSampling);

impl FrameData {
    fn clear(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.video_images.clear();
        if let Some(slots) = &mut self.batch_shader_slots {
            *slots += self.shader_images.len();
        } else {
            self.used_images.clear();
        }
        self.shader_images.clear();
        self.texture_bindings.clear();
        self.tiles.clear();
        self.layer_slots.clear();
        self.tile_pixels = 0;
        self.retained_pixels = 0;
        self.vertices.clear();
        self.indices.clear();
        self.paints.clear();
        self.stops.clear();
        self.clips.clear();
        self.edges.clear();
        self.last_clips = None;
        self.clip_ranges.clear();
        self.skip_clip_cache = false;
        #[cfg(not(target_arch = "wasm32"))]
        self.raytraces.clear();
        self.passes.clear();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ImageKind {
    Bitmap,
    Glyph,
    MeshBitmap,
    MeshTexture,
    MeshScene,
    #[cfg(not(target_arch = "wasm32"))]
    Raytrace,
}

// Glyph, 2D bitmap, and mipmapped 3D mesh texture revisions are independent.
type ImageKey = (u64, wgpu::TextureFormat, ImageKind);

#[cfg(not(target_arch = "wasm32"))]
struct RaytraceJob {
    before_pass: usize,
    plan: Arc<crate::raytrace::Plan>,
    images: Vec<(Arc<CachedImage>, bool)>,
    layout: panko::math::atlas::Atlas,
    target: wgpu::Texture,
}

struct CachedImage {
    view: wgpu::TextureView,
    bindings: [std::sync::OnceLock<Arc<wgpu::BindGroup>>; 4],
}

impl ImageSampling {
    fn mode(self) -> u32 {
        match self {
            Self::Nearest | Self::Linear => 1,
            Self::Trilinear => 4,
            Self::Bicubic => 5,
        }
    }
}

impl Image<'_> {
    fn has_normalized_color(&self) -> bool {
        match self {
            Self::Bitmap { .. } => true,
            #[cfg(target_arch = "wasm32")]
            Self::WebVideo { .. } | Self::ExternalVideo(..) => true,
            Self::Texture { view, .. } => {
                matches!(
                    view.texture().format(),
                    RGBA | wgpu::TextureFormat::Bgra8Unorm
                )
            }
            _ => false,
        }
    }
}

#[derive(Default)]
struct FrameCache {
    uploads: [upload::Upload; 6],
    textures: TextureBindings,
}

#[derive(Clone, Copy)]
pub struct MeshPipelineSpec<'a> {
    pub vertex: Option<&'a str>,
    pub fragment: Option<&'a str>,
    pub opaque: bool,
}

pub struct GpuRenderer {
    cache: FrameCache,
    frame: FrameData,
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    geometry_shader: wgpu::ShaderModule,
    pipeline: wgpu::RenderPipeline,
    flat_pipeline: wgpu::RenderPipeline,
    darker_pipeline: std::cell::OnceCell<wgpu::RenderPipeline>,
    backdrop_composite: Arc<std::sync::OnceLock<wgpu::RenderPipeline>>,
    spatial_pipeline: std::cell::OnceCell<wgpu::RenderPipeline>,
    stroke_pipeline: Option<wgpu::RenderPipeline>,
    transparency: std::cell::OnceCell<(wgpu::RenderPipeline, transparency::Composite)>,
    materials: materials::Renderer,
    #[cfg(not(target_arch = "wasm32"))]
    raytrace: std::cell::OnceCell<crate::raytrace::RaytracePipelines>,
    meshes: mesh::Renderer,
    compute_pipeline: std::cell::OnceCell<ika_compositing::compute::Pipeline>,
    pixel_pipeline: std::cell::OnceCell<ika_compositing::PixelPipeline>,
    #[cfg(ika_webgl)]
    webgl: Option<webgl::Tables>,
    scene_layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    scene_bindings: Vec<([wgpu::Buffer; 4], wgpu::BindGroup)>,
    image_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    linear_sampler: wgpu::Sampler,
    mip_sampler: wgpu::Sampler,
    repeat_sampler: wgpu::Sampler,
    white: Arc<wgpu::BindGroup>,
    images: Cache<ImageKey, CachedImage>,
    sampled_tiles: Cache<TileKey, wgpu::BindGroup>,
    retained_layers: Cache<TileKey, RetainedLayer>,
    input_textures: HashMap<u64, (wgpu::TextureView, bool)>,
    shader_digests: HashMap<String, [u8; 32]>,
    #[cfg(target_arch = "wasm32")]
    external_pipeline: std::cell::OnceCell<(wgpu::BindGroupLayout, wgpu::RenderPipeline)>,
    #[cfg(target_arch = "wasm32")]
    video_uploads: Cache<u32, CachedImage, std::rc::Rc<CachedImage>>,
    strokes: Cache<usize, CachedStroke>,
    shaders: Cache<[u8; 32], wgpu::ComputePipeline>,
    shader_targets: Cache<shader::TargetKey, shader::Target>,
    scratch: scratch::Scratch,
    budget_gen: u64,
    #[cfg(not(target_arch = "wasm32"))]
    compiler: Option<compiler::PipelineCompiler>,
    #[cfg(not(target_arch = "wasm32"))]
    pipeline_cache_dirty: bool,
}

impl GpuRenderer {
    /// Snapshot cache charges alongside the device allocator without forcing a submission.
    pub fn memory_usage(&self) -> crate::memory::MemoryUsage {
        let mut usage = crate::memory::MemoryUsage::capture(Some(&self.device));
        let vram = usage.vram.as_mut().expect("device supplied");
        vram.caches.extend([
            ("images", self.images.usage().into()),
            ("sampled_tiles", self.sampled_tiles.usage().into()),
            ("retained_layers", self.retained_layers.usage().into()),
            ("strokes", self.strokes.usage().into()),
            ("shader_targets", self.shader_targets.usage().into()),
            ("scratch", self.scratch.usage().into()),
            ("material_values", self.materials.values.usage().into()),
            ("generated_meshes", self.meshes.generated.usage().into()),
            #[cfg(target_arch = "wasm32")]
            ("video_uploads", self.video_uploads.usage().into()),
        ]);
        usage
    }

    /// The caller supplies the device and the format of its render attachment.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let scene_entries = SCENE_BINDINGS.map(|binding| {
            let stages = if binding == geometry_bindings::DRAWS_BINDING
                || binding == geometry_bindings::STOPS_BINDING
            {
                ShaderStages::VERTEX_FRAGMENT
            } else {
                ShaderStages::FRAGMENT
            };
            #[cfg(ika_webgl)]
            if device.as_webgpu().is_none() {
                return gpu::bgl_entry(
                    binding,
                    stages,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                );
            }
            gpu::bgl_buffer(
                binding,
                stages,
                BufferBindingType::Storage { read_only: true },
                false,
                None,
            )
        });
        let scene_layout = gpu::bind_group_layout(&device, "Ika scene layout", &scene_entries);
        let source = geometry_bindings::WGSL;
        #[cfg(ika_webgl)]
        let source = if device.as_webgpu().is_none() {
            webgl::SHADER
        } else {
            source
        };
        let geometry_shader = gpu::wgsl_module(&device, "Ika geometry", source);
        let (image_layout, layout, pipeline) = image_pipeline(
            &device,
            &scene_layout,
            &geometry_shader,
            format,
            gpu::texture_binding(true, false),
        );
        let flat_pipeline = gpu::render_pipeline(
            &device,
            "Ika flat geometry",
            Some(&layout),
            &geometry_shader,
            ("flat_vertex", "flat_fragment"),
            Some(Vertex::LAYOUT),
            None,
            &[Some(color_target(format))],
            FLAT_SAMPLES,
        );
        let clamp = [AddressMode::ClampToEdge; 2];
        let sampler = gpu::sampler(&device, "Ika nearest image", false, false, clamp);
        let linear_sampler = gpu::sampler(&device, "Ika linear image", true, false, clamp);
        let mip_sampler = gpu::sampler(&device, "Ika trilinear image", true, true, clamp);
        let repeat_sampler = gpu::sampler(
            &device,
            "Ika repeating image",
            true,
            false,
            [AddressMode::Repeat; 2],
        );
        let white = image_view(&device, &queue, [1, 1], &[255; 4], RGBA);
        let materials =
            materials::Renderer::new(&device, &scene_layout, mip_sampler.clone(), white.clone());
        #[cfg(target_os = "android")]
        materials.prepare_stretch(&device, format);
        let meshes = mesh::Renderer::new(linear_sampler.clone(), white.clone());
        let white = Arc::new(bind_resource(
            &device,
            &image_layout,
            &sampler,
            wgpu::BindingResource::TextureView(&white),
        ));
        Self {
            cache: FrameCache::default(),
            frame: FrameData::default(),
            #[cfg(ika_webgl)]
            webgl: device.as_webgpu().is_none().then(webgl::Tables::default),
            device,
            queue,
            format,
            geometry_shader,
            pipeline,
            flat_pipeline,
            darker_pipeline: std::cell::OnceCell::new(),
            backdrop_composite: Default::default(),
            spatial_pipeline: Default::default(),
            stroke_pipeline: None,
            transparency: Default::default(),
            materials,
            compute_pipeline: std::cell::OnceCell::new(),
            pixel_pipeline: std::cell::OnceCell::new(),
            scene_layout,
            pipeline_layout: layout,
            scene_bindings: Vec::new(),
            image_layout,
            sampler,
            linear_sampler,
            mip_sampler,
            repeat_sampler,
            white,
            images: {
                let b = crate::memory::gpu_cache_budget();
                Cache::new(
                    b.image_cache_bytes,
                    b.image_cache_entries.max(IMAGE_CACHE_ENTRIES),
                )
            },
            sampled_tiles: Cache::new(16 * 1024 * 1024, 256),
            // Independent of glyph/icon eviction. Bounded even when a scrolling
            // view generates a new display list on every frame.
            retained_layers: Cache::new(
                crate::memory::gpu_cache_budget().retained_layers_bytes,
                512,
            ),
            input_textures: HashMap::new(),
            shader_digests: HashMap::new(),
            #[cfg(target_arch = "wasm32")]
            external_pipeline: Default::default(),
            #[cfg(target_arch = "wasm32")]
            video_uploads: Cache::new(128 * 1024 * 1024, 16),
            strokes: Cache::new(32 * 1024 * 1024, 128),
            shaders: Cache::new(4 * 1024 * 1024, 32),
            shader_targets: Cache::new(crate::memory::gpu_cache_budget().shader_targets_bytes, 256),
            scratch: scratch::Scratch::default(),
            budget_gen: crate::memory::gpu_cache_budget_generation(),
            #[cfg(not(target_arch = "wasm32"))]
            raytrace: Default::default(),
            meshes,
            #[cfg(not(target_arch = "wasm32"))]
            compiler: None,
            #[cfg(not(target_arch = "wasm32"))]
            pipeline_cache_dirty: false,
        }
    }

    fn scene_pipeline(
        &self,
        entry: &str,
        depth: Option<wgpu::DepthStencilState>,
        targets: &[Option<wgpu::ColorTargetState>],
    ) -> wgpu::RenderPipeline {
        geometry_pipeline(
            &self.device,
            &self.pipeline_layout,
            &self.geometry_shader,
            (geometry_bindings::VERTEX_ENTRY, entry),
            Vertex::LAYOUT,
            depth,
            targets,
        )
    }

    fn darker_pipeline(&self) -> &wgpu::RenderPipeline {
        self.darker_pipeline.get_or_init(|| {
            let blend = wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::ReverseSubtract,
                },
                alpha: wgpu::BlendComponent::OVER,
            };
            self.scene_pipeline(
                geometry_bindings::FRAGMENT_ENTRY,
                None,
                &[Some(gpu::color_target(self.format, Some(blend)))],
            )
        })
    }

    fn backdrop_composite_pipeline(&self) -> &wgpu::RenderPipeline {
        self.backdrop_composite.get_or_init(|| {
            compile_backdrop_composite(
                &self.device,
                &self.pipeline_layout,
                &self.geometry_shader,
                self.format,
            )
        })
    }

    fn scratch_target(
        &self,
        kind: scratch::Kind,
        size: [u32; 2],
        slot: usize,
    ) -> Arc<scratch::Target> {
        self.scratch
            .target(&self.device, self.format, kind, size, slot)
    }

    pub(super) fn bind_image(
        &self,
        sampler: &wgpu::Sampler,
        view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        bind_resource(
            &self.device,
            &self.image_layout,
            sampler,
            wgpu::BindingResource::TextureView(view),
        )
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    fn sync_cache_budget(&mut self) {
        let generation = crate::memory::gpu_cache_budget_generation();
        if self.budget_gen != generation {
            let b = crate::memory::gpu_cache_budget();
            self.images.configure(
                b.image_cache_bytes,
                b.image_cache_entries.max(IMAGE_CACHE_ENTRIES),
            );
            self.retained_layers.configure(b.retained_layers_bytes, 512);
            self.shader_targets.configure(b.shader_targets_bytes, 256);
            self.budget_gen = generation;
        }
    }

    pub fn trim_critical(&mut self) {
        self.sync_cache_budget();
        let scratch = std::mem::take(&mut self.scratch);
        let shader_targets = self.shader_targets.take_values();
        let sampled_tiles = self.sampled_tiles.take_values();
        let retained_layers = self.retained_layers.take_values();
        let textures = std::mem::take(&mut self.cache.textures);
        crate::wgpu_util::defer_drop((
            scratch,
            shader_targets,
            sampled_tiles,
            retained_layers,
            textures,
        ));
        self.materials.discard_bindings();
        self.meshes.discard_generated();
    }

    /// Encode and submit a scene to the caller’s render attachment.
    pub fn render(
        &mut self,
        size: [u32; 2],
        commands: &[impl DrawCommand],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        self.render_region(Region::full(size), commands, target, clear)
    }

    pub(crate) fn render_with_copy(
        &mut self,
        size: [u32; 2],
        commands: &[impl DrawCommand],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
        copy: Option<(
            wgpu::TexelCopyTextureInfo<'_>,
            wgpu::TexelCopyTextureInfo<'_>,
            wgpu::Extent3d,
        )>,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        let mut encoder = self.encode(Region::full(size), commands, target, clear)?;
        if let Some((source, destination, extent)) = copy {
            encoder.copy_texture_to_texture(source, destination, extent);
        }
        self.submit(encoder)
    }

    pub(crate) fn render_region(
        &mut self,
        region: Region,
        commands: &[impl DrawCommand],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        let encoder = self.encode(region, commands, target, clear)?;
        self.submit(encoder)
    }

    pub fn render_with_inputs(
        &mut self,
        size: [u32; 2],
        commands: &[impl DrawCommand],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
        textures: impl IntoIterator<Item = (u64, wgpu::TextureView)>,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Ika frame"),
            });
        self.encode_with_inputs_into(&mut encoder, size, commands, target, clear, textures)?;
        self.submit(encoder)
    }

    pub fn encode_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        size: [u32; 2],
        commands: &[impl DrawCommand],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
    ) -> Result<(), String> {
        self.encode_region_into(encoder, Region::full(size), commands, target, clear)
    }

    pub fn encode_with_inputs_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        size: [u32; 2],
        commands: &[impl DrawCommand],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
        textures: impl IntoIterator<Item = (u64, wgpu::TextureView)>,
    ) -> Result<(), String> {
        for (id, view) in textures {
            let normalized = matches!(
                view.texture().format(),
                RGBA | wgpu::TextureFormat::Bgra8Unorm
            );
            self.input_textures.insert(id, (view, normalized));
        }
        let result = self.encode_into(encoder, size, commands, target, clear);
        self.input_textures.clear();
        result
    }

    fn submit(
        &mut self,
        encoder: wgpu::CommandEncoder,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        let result = crate::submit(&self.queue, encoder);
        if result.is_err() {
            self.discard_encoded_resources();
        } else {
            #[cfg(target_arch = "wasm32")]
            self.scratch.release_retired();
        }
        result
    }

    fn discard_encoded_resources(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.scratch.release_retired();
        self.shader_targets.clear();
        // A failed encoder may contain unsubmitted scene textures or ray traces.
        self.images.clear();
        self.sampled_tiles.clear();
        self.retained_layers.clear();
        self.cache.textures.clear();
        self.materials.discard_bindings();
        self.meshes.discard_generated();
    }

    fn encode(
        &mut self,
        region: Region,
        commands: &[impl DrawCommand],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
    ) -> Result<wgpu::CommandEncoder, String> {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Ika frame"),
            });
        self.encode_region_into(&mut encoder, region, commands, target, clear)?;
        Ok(encoder)
    }

    /// Call before each batch of up to MAX_BATCH_ENCODINGS frames on one encoder.
    /// Queue writes run before all encoded work, so keep earlier images and
    /// shader input slots reserved until the batch is submitted.
    pub fn begin_batch(&mut self) {
        self.frame.used_images.clear();
        self.frame.batch_shader_slots = Some(0);
    }

    pub fn encode_region_into(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        region: Region,
        commands: &[impl DrawCommand],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
    ) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        self.drain_compiled_pipelines();
        self.sync_cache_budget();
        let mut frame = std::mem::take(&mut self.frame);
        let result = self.encode_frame(encoder, region, commands, target, clear, &mut frame);
        // Keep only TextureView bind groups referenced in this frame so transient
        // views drop promptly while steady textures reuse their BindGroup.
        self.cache.textures.clear();
        std::mem::swap(&mut self.cache.textures, &mut frame.texture_bindings);
        frame.clear();
        self.frame = frame;
        if result.is_err() {
            // Encoded dispatches never reach the queue on failure.
            self.discard_encoded_resources();
        }
        result
    }

    fn encode_frame(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        region: Region,
        commands: &[impl DrawCommand],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
        frame: &mut FrameData,
    ) -> Result<(), String> {
        let size = region.size;
        crate::check_dimensions(&self.device, size)?;
        self.materials.begin_frame();
        self.meshes.begin_frame();
        // Child render passes resolve before the parent draws their textures.
        let mut root = Vec::with_capacity(commands.len());
        let mut extra_clips = Vec::new();
        let uses_backdrop = commands.iter().any(DrawCommand::reads_backdrop);
        self.collect(
            commands,
            region,
            Affine2::IDENTITY,
            &mut extra_clips,
            uses_backdrop,
            frame,
            &mut root,
            encoder,
        )?;
        check_pass_draws(None, false, &root)?;
        frame.passes.push(Pass {
            depth: None,
            inherited: false,
            size,
            draws: root,
            target: target.clone(),
            clear: None,
            filter: None,
            post_mipgen: None,
        });
        self.meshes.end_frame();
        self.materials.upload_inputs(&self.device, &self.queue)?;
        let [vertices, indices, paints, stops, clips, edges] = &mut self.cache.uploads;
        let vertex = vertices.write(
            &self.device,
            &self.queue,
            "Ika vertices",
            &frame.vertices,
            BufferUsages::VERTEX,
        )?;
        let index = indices.write(
            &self.device,
            &self.queue,
            "Ika indices",
            &frame.indices,
            BufferUsages::INDEX,
        )?;
        #[cfg(ika_webgl)]
        let tables = self
            .webgl
            .as_mut()
            .map(|tables| tables.upload(&self.device, &self.queue, &self.scene_layout, frame))
            .transpose()?;
        #[cfg(not(ika_webgl))]
        let tables: Option<wgpu::BindGroup> = None;
        let bindings = if let Some(tables) = &tables {
            tables
        } else {
            let paint = paints.write(
                &self.device,
                &self.queue,
                "Ika paints",
                &frame.paints,
                BufferUsages::STORAGE,
            )?;
            let stops = stops.write(
                &self.device,
                &self.queue,
                "Ika gradient stops",
                &frame.stops,
                BufferUsages::STORAGE,
            )?;
            let clips = clips.write(
                &self.device,
                &self.queue,
                "Ika clips",
                &frame.clips,
                BufferUsages::STORAGE,
            )?;
            let edges = edges.write(
                &self.device,
                &self.queue,
                "Ika coverage edges",
                &frame.edges,
                BufferUsages::STORAGE,
            )?;
            let storage = [paint, stops, clips, edges];
            let binding_index = if let Some(idx) = self
                .scene_bindings
                .iter()
                .position(|(previous, _)| *previous == storage)
            {
                idx
            } else {
                let entries =
                    std::array::from_fn::<_, 4, _>(|i| gpu::bg_buf(SCENE_BINDINGS[i], &storage[i]));
                let bindings = gpu::bind_group(
                    &self.device,
                    "Ika frame buffers",
                    &self.scene_layout,
                    &entries,
                );
                if self.scene_bindings.len() >= 8 {
                    self.scene_bindings.remove(0);
                }
                self.scene_bindings.push((storage, bindings));
                self.scene_bindings.len() - 1
            };
            &self.scene_bindings[binding_index].1
        };
        let buffers = FrameBuffers {
            vertex: &vertex,
            index: &index,
            bindings,
        };
        for pass in &mut frame.passes {
            if pass.depth.is_none() {
                materials::cull_occluded_draws(&mut pass.draws);
                materials::reorder_backdrop_draws(&mut pass.draws);
            }
        }
        let pass_count = frame.passes.len();
        let mut flat = materials::FlatFrame::new(self, &buffers, &frame.passes);
        #[cfg(not(target_arch = "wasm32"))]
        let mut raytraces = frame.raytraces.iter().peekable();
        for (index_pass, pass) in frame.passes.iter().enumerate() {
            #[cfg(not(target_arch = "wasm32"))]
            while let Some(job) = raytraces.next_if(|job| job.before_pass == index_pass) {
                let atlas = self.meshes.atlas(&self.device, encoder, job);
                let pipelines = self
                    .raytrace
                    .get_or_init(|| crate::raytrace::RaytracePipelines::new(&self.device));
                pipelines.encode(
                    &self.device,
                    encoder,
                    &job.plan,
                    &atlas,
                    &job.layout,
                    &job.target,
                )?;
            }
            if pass.inherited {
                continue;
            }
            let clear = pass.clear.unwrap_or(if index_pass + 1 == pass_count {
                clear
            } else {
                wgpu::Color::TRANSPARENT
            });
            let Some([width, height]) = pass.depth else {
                flat.render(encoder, index_pass, clear, None, 0);
                if let Some(dst) = &pass.post_mipgen {
                    self.meshes
                        .resolve_and_mipgen(&self.device, encoder, &pass.target, dst);
                }
                continue;
            };
            let translucent = pass
                .draws
                .iter()
                .any(|draw| draw.coverage() != Coverage::Opaque);
            #[cfg(ika_webgl)]
            let ordered = self.webgl.as_ref().filter(|_| translucent);
            #[cfg(ika_webgl)]
            let translucent = translucent && ordered.is_none();
            let (msaa_kind, depth_kind, store) = if translucent {
                (
                    scratch::Kind::Multisample,
                    scratch::Kind::Depth,
                    StoreOp::Store,
                )
            } else {
                (
                    scratch::Kind::TransientMultisample,
                    scratch::Kind::TransientDepth,
                    StoreOp::Discard,
                )
            };
            let msaa = self.scratch_target(msaa_kind, pass.size, 0);
            let depth = self.scratch_target(depth_kind, pass.size, 0);
            let spatial_pipeline = self.spatial_pipeline.get_or_init(|| {
                self.scene_pipeline(
                    geometry_bindings::SPATIAL_OPAQUE_ENTRY,
                    Some(depth_state(true)),
                    &[Some(color_target(self.format))],
                )
            });
            {
                let color = [Some(gpu::color_attachment(
                    &msaa.view,
                    (!translucent).then_some(&pass.target),
                    LoadOp::Clear(clear),
                    store,
                ))];
                let mut gpu_pass = gpu::render_pass(
                    encoder,
                    "Ika layer",
                    &color,
                    Some(gpu::depth_attachment(&depth.view, LoadOp::Clear(1.), store)),
                );
                gpu_pass.set_scissor_rect(0, 0, width, height);
                buffers.draw(
                    &mut gpu_pass,
                    spatial_pipeline,
                    pass.draws
                        .iter()
                        .filter(|draw| draw.coverage() != Coverage::Translucent),
                    self.stroke_pipeline
                        .as_ref()
                        .map(|pipeline| (pipeline, self.white.as_ref())),
                    false,
                );
                // WebGL 2 lacks independent blending and sampled MSAA targets.
                // Blend translucent fragments in submission order over opaque depth.
                #[cfg(ika_webgl)]
                if let Some(gl) = ordered {
                    let pipeline = gl.translucent.get_or_init(|| {
                        self.scene_pipeline(
                            geometry_bindings::TRANSLUCENT_ENTRY,
                            Some(depth_state(false)),
                            &[Some(color_target(self.format))],
                        )
                    });
                    buffers.draw(
                        &mut gpu_pass,
                        pipeline,
                        pass.draws
                            .iter()
                            .filter(|draw| draw.coverage() != Coverage::Opaque),
                        None,
                        true,
                    );
                }
            }
            if translucent {
                let (pipeline, composite) = self.transparency.get_or_init(|| {
                    (
                        self.scene_pipeline(
                            geometry_bindings::TRANSLUCENT_ENTRY,
                            Some(depth_state(false)),
                            &transparency::targets(),
                        ),
                        transparency::Composite::new(&self.device, self.format),
                    )
                });
                let layer =
                    transparency::Layer::new(&self.scratch, &self.device, self.format, pass.size);
                {
                    let color = layer.attachments();
                    let mut gpu_pass = gpu::render_pass(
                        encoder,
                        "Ika translucent geometry",
                        &color,
                        Some(gpu::depth_attachment(
                            &depth.view,
                            LoadOp::Load,
                            StoreOp::Discard,
                        )),
                    );
                    gpu_pass.set_scissor_rect(0, 0, width, height);
                    buffers.draw(
                        &mut gpu_pass,
                        pipeline,
                        pass.draws
                            .iter()
                            .filter(|draw| draw.coverage() != Coverage::Opaque),
                        None,
                        true,
                    );
                }
                composite.draw(
                    &self.device,
                    encoder,
                    &layer,
                    &msaa.view,
                    &pass.target,
                    [width, height],
                );
            }
            self.apply_filter(encoder, pass);
        }
        Ok(())
    }

    fn apply_filter(&self, encoder: &mut wgpu::CommandEncoder, pass: &Pass) {
        if let Some((effect, output, references)) = &pass.filter {
            match effect {
                LayerEffect::Pixel(pixel) => self
                    .pixel_pipeline
                    .get_or_init(|| ika_compositing::PixelPipeline::new(&self.device, self.format))
                    .apply(&self.device, encoder, *pixel, &pass.target, output),
                LayerEffect::Compute(filter) => self
                    .compute_pipeline
                    .get_or_init(|| {
                        ika_compositing::compute::Pipeline::new(&self.device, self.format)
                    })
                    .apply(
                        &self.device,
                        encoder,
                        filter,
                        &pass.target,
                        output,
                        references,
                    ),
                _ => unreachable!("expected a resolved layer filter"),
            }
        }
    }

    pub fn copy_frame(
        &mut self,
        size: [u32; 2],
        commands: &[impl DrawCommand],
        clear: wgpu::Color,
    ) -> Result<(RgbaReadback, Option<wgpu::SubmissionIndex>), String> {
        self.copy_frame_region(size, commands, clear, Region::full(size))
    }

    fn copy_frame_region(
        &mut self,
        size: [u32; 2],
        commands: &[impl DrawCommand],
        clear: wgpu::Color,
        region: Region,
    ) -> Result<(RgbaReadback, Option<wgpu::SubmissionIndex>), String> {
        if !region.fits(size) {
            return Err("Readback region must be nonempty and inside the frame".into());
        }
        if self.format != RGBA {
            return Err("RGBA readback requires an RGBA8 WebGPU renderer".into());
        }
        crate::check_dimensions(&self.device, size)?;
        let target = self.scratch_target(scratch::Kind::Readback, size, 0);
        let mut encoder = self.encode(Region::full(size), commands, &target.view, clear)?;
        let readback = match RgbaReadback::copy_rect(
            &self.device,
            &mut encoder,
            &target.texture,
            region.origin,
            region.size,
        ) {
            Ok(readback) => readback,
            Err(error) => {
                self.discard_encoded_resources();
                return Err(error);
            }
        };
        drop(target);
        let submission = self.submit(encoder)?;
        Ok((readback, submission))
    }

    #[allow(clippy::too_many_arguments)]
    fn collect(
        &mut self,
        commands: &[impl DrawCommand],
        region: Region,
        world: Affine2,
        extra_clips: &mut Vec<Clip>,
        uses_backdrop: bool,
        frame: &mut FrameData,
        draws: &mut Vec<Draw>,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(), String> {
        let world_inv = if world == Affine2::IDENTITY {
            Affine2::IDENTITY
        } else {
            let inv = world.inverse();
            if !inv.is_finite() {
                return Ok(());
            }
            inv
        };
        let prev_skip_clip_cache = frame.skip_clip_cache;
        frame.skip_clip_cache = world != Affine2::IDENTITY || !extra_clips.is_empty();
        let result = (|| -> Result<(), String> {
            for command in commands {
                let mut command = command.draw_command();
                #[cfg(not(target_arch = "wasm32"))]
                let target_view;
                #[cfg(not(target_arch = "wasm32"))]
                if let Command::Raytrace {
                    geometry,
                    plan,
                    textures,
                } = command
                {
                    let key = (plan.output_revision(&textures), RGBA, ImageKind::Raytrace);
                    frame.used_images.insert(key);
                    if let Some(cached) = self.images.get(&key) {
                        target_view = cached.view.clone();
                    } else {
                        let size = [plan.params.width, plan.params.height];
                        crate::check_dimensions(&self.device, size)?;
                        let layout = panko::math::atlas::Atlas::pack(
                            textures.iter().map(|t| t.size),
                            0,
                            self.device.limits().max_texture_dimension_2d,
                        )?;
                        let mut images = Vec::with_capacity(textures.len());
                        for texture in textures {
                            let premul = matches!(texture.pixels, MeshPixels::Scene { .. });
                            images.push((self.mesh_texture(texture, frame, encoder)?, premul));
                        }
                        let target = crate::texture_2d_with_mips(
                            &self.device,
                            "Ika RT result",
                            size,
                            1,
                            1,
                            RGBA,
                            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        );
                        target_view = target.create_view(&Default::default());
                        let bytes = (size[0] as usize) * (size[1] as usize) * 4;
                        self.images.insert(
                            key,
                            Arc::new(CachedImage {
                                view: target_view.clone(),
                                bindings: Default::default(),
                            }),
                            bytes,
                        );
                        frame.raytraces.push(RaytraceJob {
                            before_pass: frame.passes.len(),
                            plan: plan.clone(),
                            images,
                            layout,
                            target,
                        });
                    }
                    command = Command::Draw {
                        geometry,
                        projection: None,
                        image: Some(Image::Texture {
                            view: &target_view,
                            sampling: ImageSampling::Linear,
                            premultiplied: false,
                        }),
                    };
                }
                let mut mixer = None;
                if world == Affine2::IDENTITY
                    && extra_clips.is_empty()
                    && let Command::Layer {
                        depth: false,
                        commands: [child],
                        opacity,
                        region: child_region,
                        effect:
                            LayerEffect::Pixel(ika_compositing::PixelEffect::ChannelMixer {
                                red,
                                green,
                                blue,
                            }),
                    } = &command
                    && matches!(self.format, RGBA | wgpu::TextureFormat::Bgra8Unorm)
                    && [red, green, blue]
                        .into_iter()
                        .flatten()
                        .all(|value| value.is_finite())
                {
                    let child = child.draw_command();
                    if let Command::Draw {
                        geometry,
                        projection: None,
                        image: Some(image),
                    } = &child
                        && self.image_has_normalized_color(image)
                        && geometry.depth.is_none()
                        && (0. ..=1.).contains(&geometry.opacity)
                        && quad_fits_layer(geometry, *child_region, region)
                    {
                        // A single textured quad can be cropped and graded as it is drawn.
                        mixer = Some((*red, *green, *blue, *opacity));
                        command = child;
                    }
                }
                #[cfg(ika_webgl)]
                if self.webgl.is_some() {
                    match &command {
                        Command::Mesh { .. } => {
                            return Err("Programmable meshes require WebGPU".into());
                        }
                        Command::Layer { effect, .. } if !effect.is_normal() => {
                            return Err("Layer effects require WebGPU".into());
                        }
                        _ => {}
                    }
                }
                match command {
                    #[cfg(not(target_arch = "wasm32"))]
                    Command::Raytrace { .. } => unreachable!("resolved to a texture above"),
                    Command::Replay(commands) => self.collect(
                        commands,
                        region,
                        world,
                        extra_clips,
                        uses_backdrop,
                        frame,
                        draws,
                        encoder,
                    )?,
                    Command::Transform {
                        transform,
                        clip,
                        commands,
                    } => {
                        let next = world * transform;
                        let pushed = if let Some(clip) = clip {
                            let next_inv = next.inverse();
                            if !next_inv.is_finite() {
                                continue;
                            }
                            extra_clips.push(Clip {
                                inverse: clip.inverse * next_inv,
                                ..clip
                            });
                            true
                        } else {
                            false
                        };
                        let res = self.collect(
                            commands,
                            region,
                            next,
                            extra_clips,
                            uses_backdrop,
                            frame,
                            draws,
                            encoder,
                        );
                        if pushed {
                            extra_clips.pop();
                        }
                        res?;
                    }
                    Command::Canvas(list) => self.collect(
                        list.items(),
                        region,
                        world,
                        extra_clips,
                        uses_backdrop,
                        frame,
                        draws,
                        encoder,
                    )?,
                    Command::Draw {
                        geometry,
                        projection,
                        image,
                    } => {
                        let geometry = transform_geometry(geometry, world, world_inv, extra_clips);
                        let geometry = geometry.as_ref();
                        if let Some(outline) = &geometry.outline {
                            let indices = frame.area_fill(geometry, outline, region)?;
                            let coverage = if geometry.depth.is_none() {
                                Coverage::Opaque
                            } else if geometry.opacity >= 1.
                                && geometry.brush.stops.iter().any(|stop| stop[3] >= 1.)
                            {
                                Coverage::Mixed
                            } else {
                                Coverage::Translucent
                            };
                            append_draw(
                                draws,
                                indices,
                                self.white.clone(),
                                coverage,
                                GeometryPipeline::Standard,
                                materials::geometry_screen_rect(geometry, region),
                                [0; 4],
                            );
                            continue;
                        }
                        let unprojected = projection.is_none();
                        let push = |frame: &mut FrameData, mode, uv| -> Result<_, String> {
                            let indices = frame.push(geometry, projection, region, mode, uv)?;
                            if let Some((red, green, blue, opacity)) = mixer {
                                let paint = frame.paints.last_mut().expect("textured quad paint");
                                paint.image[3] = 1;
                                for axis in 0..3 {
                                    paint.projection[axis] =
                                        [red[axis], green[axis], blue[axis], 0.];
                                }
                                // The fourth row's w remains zero for flat geometry.
                                paint.projection[3][0] = opacity;
                            }
                            Ok(indices)
                        };
                        let (image, mode, uv) = match image {
                            #[cfg(target_arch = "wasm32")]
                            Some(Image::ExternalVideo(video, sampling)) => {
                                let (layout, pipeline) = self.external_pipeline.get_or_init(|| {
                                    let module = gpu::wgsl_module(
                                        &self.device,
                                        "Ika WebGPU video",
                                        include_str!(concat!(
                                            env!("OUT_DIR"),
                                            "/geometry_external.wgsl"
                                        )),
                                    );
                                    let (image_layout, _, pipeline) = image_pipeline(
                                        &self.device,
                                        &self.scene_layout,
                                        &module,
                                        self.format,
                                        wgpu::BindingType::ExternalTexture,
                                    );
                                    (image_layout, pipeline)
                                });
                                let image = bind_resource(
                                    &self.device,
                                    layout,
                                    self.image_sampler(sampling),
                                    wgpu::BindingResource::ExternalTexture(video),
                                );
                                let indices = push(frame, sampling.mode(), None)?;
                                draws.push(Draw {
                                    indices,
                                    kind: DrawKind::External {
                                        image,
                                        pipeline: pipeline.clone(),
                                    },
                                    screen_bounds: materials::geometry_screen_rect(
                                        geometry, region,
                                    ),
                                    opaque_bounds: [0; 4],
                                });
                                continue;
                            }
                            None => (self.white.clone(), 0, None),
                            Some(Image::Bitmap {
                                revision,
                                size,
                                pixels,
                                sampling,
                                premultiplied,
                            }) => (
                                self.image(
                                    revision,
                                    size,
                                    pixels,
                                    false,
                                    sampling,
                                    &mut frame.used_images,
                                )?,
                                image_flags(sampling, premultiplied),
                                None,
                            ),
                            Some(Image::Texture {
                                view,
                                sampling,
                                premultiplied,
                            }) => (
                                self.texture_binding(view, sampling, &mut frame.texture_bindings),
                                image_flags(sampling, premultiplied),
                                None,
                            ),
                            Some(Image::Input(id)) => {
                                let view = self
                                    .input_textures
                                    .get(&id)
                                    .map(|(view, _)| view.clone())
                                    .ok_or("Ika render input was not imported")?;
                                (
                                    self.texture_binding(
                                        &view,
                                        ImageSampling::Linear,
                                        &mut frame.texture_bindings,
                                    ),
                                    image_flags(ImageSampling::Linear, true),
                                    None,
                                )
                            }
                            #[cfg(target_arch = "wasm32")]
                            Some(Image::WebVideo {
                                frame: pixels,
                                id,
                                sampling,
                            }) => (
                                self.web_video(pixels, id, sampling, &mut frame.video_images)?,
                                sampling.mode(),
                                None,
                            ),
                            Some(Image::GlyphMask {
                                blend,
                                revision,
                                size,
                                pixels,
                            }) => {
                                let mask = self.cached_image(
                                    (revision, wgpu::TextureFormat::R8Unorm, ImageKind::Glyph),
                                    size,
                                    pixels,
                                    &mut frame.used_images,
                                )?;
                                (
                                    self.image_binding(&mask, false, ImageSampling::Linear),
                                    match blend {
                                        GlyphBlend::Tinted(Some(rgb))
                                            if geometry.depth.is_none() =>
                                        {
                                            16 | (rgb << 8)
                                        }
                                        GlyphBlend::PlusDarker if geometry.depth.is_none() => 14,
                                        GlyphBlend::Prominent if geometry.depth.is_none() => 15,
                                        _ => 13,
                                    },
                                    None,
                                )
                            }
                            Some(Image::AlphaPattern {
                                revision,
                                size,
                                pixels,
                                uv,
                            }) => (
                                self.image(
                                    revision,
                                    size,
                                    pixels,
                                    true,
                                    ImageSampling::Nearest,
                                    &mut frame.used_images,
                                )?,
                                3,
                                Some(uv),
                            ),
                            Some(Image::Shader { identity, shader }) => {
                                let slot = frame.batch_shader_slots.unwrap_or(0)
                                    + frame.shader_images.len();
                                let group = match frame.shader_images.entry(identity) {
                                    std::collections::hash_map::Entry::Occupied(entry) => {
                                        entry.get().clone()
                                    }
                                    std::collections::hash_map::Entry::Vacant(entry) => entry
                                        .insert(self.render_shader(encoder, shader, slot)?)
                                        .clone(),
                                };
                                (group, 1, None)
                            }
                        };
                        let indices = push(frame, mode, uv)?;
                        let flat = mode == 13
                            || (mode == 0
                                && geometry.brush.stops.len() == 1
                                && geometry.normal.is_none());
                        let coverage = if matches!(mode, 3 | 13) && geometry.depth.is_some() {
                            Coverage::Mixed
                        } else {
                            Coverage::from_primitive(geometry)
                        };
                        let opaque_bounds = if mode == 0
                            && unprojected
                            && geometry.depth.is_none()
                            && geometry.opacity >= 1.
                            && !geometry.brush.stops.is_empty()
                            && geometry.brush.stops.iter().all(|s| s[3] >= 1.)
                        {
                            materials::opaque_interior_rect(geometry, region)
                        } else {
                            [0; 4]
                        };
                        append_draw(
                            draws,
                            indices,
                            image,
                            coverage,
                            if flat {
                                GeometryPipeline::Flat
                            } else if mode == 14 {
                                GeometryPipeline::PlusDarker
                            } else {
                                GeometryPipeline::Standard
                            },
                            materials::geometry_screen_rect(geometry, region),
                            opaque_bounds,
                        );
                    }
                    Command::Discs { geometry, discs } => {
                        let geometry = transform_geometry(geometry, world, world_inv, extra_clips);
                        let geometry = geometry.as_ref();
                        let indices = frame.discs(geometry, discs, region)?;
                        append_draw(
                            draws,
                            indices,
                            self.white.clone(),
                            Coverage::Opaque,
                            GeometryPipeline::Standard,
                            materials::geometry_screen_rect(geometry, region),
                            [0; 4],
                        );
                    }
                    Command::Mesh { geometry, mesh } => {
                        let geometry = transform_geometry(geometry, world, world_inv, extra_clips);
                        let geometry = geometry.as_ref();
                        let draw = frame.push_paint(geometry, Some(&mesh.projection), region, 0);
                        let paint = &mut frame.paints[draw as usize];
                        [paint.radial[0], paint.radial[1], paint.depth] = mesh.camera;
                        if let Some(surface) = mesh.surface {
                            if surface.colors.len() != mesh.projection.positions.len()
                                || (!mesh.textures.is_empty()
                                    && surface.uvs.len() != surface.colors.len())
                            {
                                return Err(
                                    "Mesh surface attributes do not match its vertices".into()
                                );
                            }
                            // Imported surfaces use the gradient and normal slots for atlas metadata.
                            let premul = mesh
                                .textures
                                .first()
                                .is_some_and(|t| matches!(t.pixels, MeshPixels::Scene { .. }));
                            paint.image = [
                                1 | (u32::from(surface.lit) << 1) | (u32::from(premul) << 2),
                                if mesh.textures.is_empty() {
                                    0
                                } else if surface.nearest {
                                    2
                                } else {
                                    1
                                },
                                surface.wrap[0],
                                surface.wrap[1],
                            ];
                            paint.normal = surface.atlas;
                            paint.axis_opacity[0] = surface.alpha_cutoff.unwrap_or(-1.);
                        }
                        let vertices = mesh
                            .projection
                            .positions
                            .iter()
                            .zip(mesh.projection.normals)
                            .enumerate()
                            .map(|(i, (&position, &normal))| {
                                // Two exact u16 values reuse the otherwise unused local coordinates.
                                let color = mesh.surface.map_or(0, |s| s.colors[i]);
                                Vertex {
                                    position,
                                    local: [(color & 0xffff) as f32, (color >> 16) as f32],
                                    uv: mesh
                                        .surface
                                        .and_then(|s| s.uvs.get(i))
                                        .copied()
                                        .unwrap_or_default(),
                                    draw,
                                    normal: pack_normal(normal),
                                }
                            });
                        let indices = frame.mesh(vertices, mesh.indices)?;
                        if mesh.textures.len() > mesh::TEXTURE_BINDINGS.len() {
                            return Err("too many mesh fragment textures".into());
                        }
                        let mut textures: [Option<Arc<CachedImage>>; mesh::TEXTURE_BINDINGS.len()] =
                            Default::default();
                        for (slot, texture) in textures.iter_mut().zip(mesh.textures) {
                            *slot = Some(self.mesh_texture(texture, frame, encoder)?);
                        }
                        let mut program = self.meshes.prepare(
                            (&self.device, &self.queue),
                            &self.scene_layout,
                            self.format,
                            [mesh.vertex, mesh.fragment],
                            &textures,
                            mesh.opaque && geometry.opacity >= 1. && !has_rounded_clip(geometry),
                        )?;
                        if let Some(generator) = mesh.generator {
                            program.generated = Some(self.meshes.generate(
                                &self.device,
                                encoder,
                                generator,
                                draw,
                            )?);
                        }
                        draws.push(Draw {
                            indices,
                            kind: DrawKind::Mesh(program),
                            screen_bounds: materials::geometry_screen_rect(geometry, region),
                            opaque_bounds: [0; 4],
                        });
                    }
                    Command::Stroke { geometry, stroke } => {
                        if stroke.points.len() < 2 {
                            continue;
                        }
                        let geometry = transform_geometry(geometry, world, world_inv, extra_clips);
                        let geometry = geometry.as_ref();
                        if !geometry.supports_retained_stroke() {
                            return Err(
                            "a retained stroke requires a single opaque color and square clips in a depth layer".into()
                        );
                        }
                        let points = u32::try_from(stroke.points.len())
                            .map_err(|_| "too many points in a retained stroke")?;
                        self.prepare_strokes();
                        let path = self.stroke_buffer(stroke.points)?;
                        let paint = frame.stroke(geometry, stroke, region)?;
                        let start = paint * Stroke::VERTICES_PER_POINT;
                        draws.push(Draw {
                            indices: start..start + Stroke::VERTICES_PER_POINT,
                            kind: DrawKind::Stroke { path, points },
                            screen_bounds: materials::geometry_screen_rect(geometry, region),
                            opaque_bounds: [0; 4],
                        });
                    }
                    Command::Tile {
                        geometry,
                        commands,
                        size,
                        identity,
                        replaces,
                        uv,
                        sampling,
                    } => {
                        let geometry = transform_geometry(geometry, world, world_inv, extra_clips);
                        let geometry = geometry.as_ref();
                        let key = (identity, sampling);
                        let retained = sampling.is_retained();
                        let image = if let Some(image) = frame.tiles.get(&key) {
                            image.clone()
                        } else if let Some(image) = if retained {
                            self.retained_layers
                                .get(&key)
                                .map(|layer| layer.image.clone())
                        } else {
                            self.sampled_tiles.get(&key)
                        } {
                            frame.tiles.insert(key, image.clone());
                            image
                        } else {
                            let area = (size[0] as usize).saturating_mul(size[1] as usize);
                            if retained {
                                frame.retained_pixels = frame.retained_pixels.saturating_add(area);
                                // Allow one full-screen layer and one overlapping sheet,
                                // including on high-DPI windows.
                                if frame.retained_pixels > 2 * TileSampling::FRAME_PIXEL_LIMIT {
                                    return Err(
                                        "Ika retained surfaces exceed the frame budget".into()
                                    );
                                }
                            } else {
                                frame.tile_pixels = frame.tile_pixels.saturating_add(area);
                            }
                            if frame.tile_pixels > TileSampling::FRAME_PIXEL_LIMIT {
                                return Err(
                                    "Ika vector tiles exceed the 16-megapixel frame budget".into(),
                                );
                            }
                            let tile = Region {
                                origin: [0; 2],
                                size,
                            };
                            let retain = retained
                                || matches!(
                                    sampling,
                                    TileSampling::CachedMask | TileSampling::CachedMask4x
                                ) && area <= TileSampling::CACHE_PIXEL_LIMIT;
                            // A prior submission is ordered before this one by the queue.
                            // Within one submission all child passes precede their parent:
                            // never repaint a texture already referenced by a sibling.
                            // Removing the old key before descending also lets a nested
                            // replay of that revision resolve to its own texture.
                            let reuse = replaces
                                .filter(|_| retained)
                                .map(|id| (id, sampling))
                                .filter(|old| !frame.tiles.contains_key(old))
                                .and_then(|old| self.retained_layers.remove(&old))
                                .filter(|layer| {
                                    let texture = layer.view.texture();
                                    [texture.width(), texture.height()] == size
                                });
                            let (_, view, _) = self.collect_layer(
                                commands,
                                tile,
                                Affine2::IDENTITY,
                                &[],
                                LayerOptions {
                                    retain,
                                    reuse: reuse.as_ref().map(|layer| layer.view.clone()),
                                    ..Default::default()
                                },
                                frame,
                                encoder,
                            )?;
                            let binding = || {
                                let sampler = match sampling {
                                    TileSampling::Retained | TileSampling::RetainedMask => {
                                        &self.sampler
                                    }
                                    TileSampling::Repeat => &self.repeat_sampler,
                                    _ => &self.linear_sampler,
                                };
                                Arc::new(self.bind_image(sampler, &view))
                            };
                            let bytes =
                                area * self.format.block_copy_size(None).unwrap_or(4) as usize;
                            let image = if retained {
                                tracing::trace!(
                                    width = size[0],
                                    height = size[1],
                                    recycled = reuse.is_some(),
                                    "Ika retained repaint"
                                );
                                let layer = reuse.unwrap_or_else(|| {
                                    Arc::new(RetainedLayer {
                                        image: binding(),
                                        view: view.clone(),
                                    })
                                });
                                let image = layer.image.clone();
                                self.retained_layers.insert(key, layer, bytes);
                                image
                            } else {
                                let image = binding();
                                if retain {
                                    self.sampled_tiles.insert(key, image.clone(), bytes);
                                }
                                image
                            };
                            frame.tiles.insert(key, image.clone());
                            image
                        };
                        let mode = match sampling {
                            TileSampling::Retained => image_flags(ImageSampling::Nearest, true),
                            TileSampling::RetainedLinear => {
                                image_flags(ImageSampling::Linear, true)
                            }
                            TileSampling::CachedMask4x => 7,
                            TileSampling::RetainedMask | TileSampling::CachedMask => 8,
                            TileSampling::Repeat => 2,
                        };
                        let indices = frame.push(geometry, None, region, mode, uv)?;
                        let coverage = if geometry.depth.is_none() {
                            Coverage::Opaque
                        } else {
                            Coverage::Translucent
                        };
                        append_draw(
                            draws,
                            indices,
                            image,
                            coverage,
                            if matches!(
                                sampling,
                                TileSampling::Retained
                                    | TileSampling::RetainedLinear
                                    | TileSampling::CachedMask
                            ) {
                                GeometryPipeline::Flat
                            } else {
                                GeometryPipeline::Standard
                            },
                            materials::geometry_screen_rect(geometry, region),
                            [0; 4],
                        );
                    }
                    Command::Material {
                        geometry,
                        material,
                        values,
                    } => {
                        let geometry = transform_geometry(geometry, world, world_inv, extra_clips);
                        let geometry = geometry.as_ref();
                        let indices = if let Some(outline) = &geometry.outline {
                            frame.area_fill(geometry, outline, region)?
                        } else {
                            frame.push(geometry, None, region, 1, None)?
                        };
                        let prepared = self.materials.prepare(
                            &self.device,
                            self.format,
                            material,
                            values,
                            geometry,
                            region,
                        )?;
                        if !indices.is_empty() {
                            let screen_bounds = prepared.bounds.unwrap_or_else(|| {
                                materials::geometry_screen_rect(geometry, region)
                            });
                            if screen_bounds[2] > 0 && screen_bounds[3] > 0 {
                                draws.push(Draw {
                                    indices,
                                    kind: DrawKind::Material(Box::new(prepared)),
                                    screen_bounds,
                                    opaque_bounds: [0; 4],
                                });
                            }
                        }
                    }
                    Command::Layer {
                        depth,
                        commands,
                        opacity,
                        region: child_region,
                        effect,
                    } => {
                        let child_region = if world == Affine2::IDENTITY {
                            child_region
                        } else {
                            let Some(transformed) = transform_region(child_region, world, region)
                            else {
                                continue;
                            };
                            transformed
                        };
                        let inherited = (effect.is_normal() || effect.is_filter())
                            && uses_backdrop
                            && commands.iter().any(DrawCommand::reads_backdrop);
                        // Preserve the entire parent sampling domain, including
                        // the pixels outside the group's output rectangle.
                        let child_target = if inherited {
                            crate::check_dimensions(&self.device, child_region.size)?;
                            region
                        } else if effect.is_normal() {
                            crate::check_dimensions(&self.device, child_region.size)?;
                            // Animated crops change constantly. Bucket scratch attachments
                            // and sample only the exact crop UVs (scissored when depth is active).
                            Region {
                                size: std::array::from_fn(|axis| {
                                    let side = child_region.size[axis];
                                    let limit = region.size[axis].max(side);
                                    side.next_power_of_two().min(limit)
                                }),
                                ..child_region
                            }
                        } else {
                            child_region
                        };
                        let mut references = Vec::new();
                        let mut commands = commands;
                        let source_region = if let LayerEffect::Compute(filter) = &effect {
                            filter.validate(&self.device, child_target.size)?;
                            crate::check_dimensions(&self.device, filter.input_size)?;
                            // save_sampled_layer reserves one leading child per reference.
                            // Resolve each in isolation, excluding it from the main draw.
                            let (samples, content) = commands
                                .split_at_checked(filter.reference_count())
                                .ok_or("Missing compute reference layers")?;
                            for sample in samples {
                                let Command::Layer {
                                    commands: input,
                                    effect: LayerEffect::Normal,
                                    ..
                                } = sample.draw_command()
                                else {
                                    return Err("Invalid compute reference layer".into());
                                };
                                let (_, view, _) = self.collect_layer(
                                    input,
                                    child_target,
                                    Affine2::IDENTITY,
                                    &[],
                                    LayerOptions::default(),
                                    frame,
                                    encoder,
                                )?;
                                references.push(view);
                            }
                            commands = content;
                            Region::full(filter.input_size)
                        } else {
                            child_target
                        };
                        let (layer_world, layer_clips): (Affine2, &[Clip]) =
                            if matches!(effect, LayerEffect::Compute(_)) {
                                (Affine2::IDENTITY, &[])
                            } else {
                                (world, extra_clips.as_slice())
                            };
                        let (pass, mut view, mut scratch) = self.collect_layer(
                            commands,
                            source_region,
                            layer_world,
                            layer_clips,
                            LayerOptions {
                                inherited,
                                depth: depth.then_some(child_region.size),
                                ..Default::default()
                            },
                            frame,
                            encoder,
                        )?;
                        if effect.is_filter() {
                            if let LayerEffect::Pixel(pixel) = &effect {
                                pixel.validate()?;
                            }
                            let filter_slot = frame
                                .layer_slots
                                .entry((scratch::Kind::FilteredLayer, child_target.size))
                                .and_modify(|s| *s += 1)
                                .or_insert(0);
                            let filtered = self.scratch_target(
                                scratch::Kind::FilteredLayer,
                                child_target.size,
                                *filter_slot,
                            );
                            view = filtered.view.clone();
                            scratch = Some(filtered);
                            frame.passes[pass].filter = Some((effect, view.clone(), references));
                        } else if !effect.is_normal() {
                            let prepared = self.materials.prepare_layer(
                                &self.device,
                                self.format,
                                region,
                                child_region,
                                &effect,
                                opacity,
                                (child_target.origin, view),
                            )?;
                            let screen_bounds =
                                materials::region_rect_in_pass(region, child_region, 2);
                            draws.push(Draw {
                                indices: frame.composite(1., region, child_region, child_target)?,
                                kind: DrawKind::Material(Box::new(prepared)),
                                screen_bounds,
                                opaque_bounds: [0; 4],
                            });
                            continue;
                        }
                        let image = match &scratch {
                            Some(target) => {
                                target.image_bind(|| self.bind_image(&self.sampler, &view))
                            }
                            None => Arc::new(self.bind_image(&self.sampler, &view)),
                        };
                        if inherited {
                            let bounds = materials::region_rect_in_pass(region, child_region, 2);
                            // Keep the parent's coordinate system, but seed only pixels
                            // the group composites or any nested material can sample.
                            let child = &frame.passes[pass];
                            let copy_bounds = if child.filter.is_some() {
                                [0, 0, region.size[0], region.size[1]]
                            } else {
                                child.draws.iter().fold(bounds, |area, draw| {
                                    materials::rect_union(area, draw.backdrop_copy_bounds())
                                })
                            };
                            let [x, y, width, height] = copy_bounds;
                            let seed = Region {
                                origin: [region.origin[0] + x, region.origin[1] + y],
                                size: [width, height],
                            };
                            draws.push(Draw {
                                indices: frame.composite(1., region, child_region, child_target)?,
                                kind: DrawKind::BackdropLayer {
                                    pass,
                                    seed: frame.composite(1., region, seed, region)?,
                                    texture: image,
                                    opacity,
                                    copy_bounds,
                                },
                                screen_bounds: bounds,
                                opaque_bounds: [0; 4],
                            });
                        } else {
                            append_draw(
                                draws,
                                frame.composite(opacity, region, child_region, child_target)?,
                                image,
                                Coverage::Opaque,
                                GeometryPipeline::Standard,
                                materials::region_rect_in_pass(region, child_region, 2),
                                [0; 4],
                            );
                        }
                    }
                }
            }
            Ok(())
        })();
        frame.skip_clip_cache = prev_skip_clip_cache;
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_layer(
        &mut self,
        commands: &[impl DrawCommand],
        target: Region,
        world: Affine2,
        extra_clips: &[Clip],
        LayerOptions {
            inherited,
            depth,
            retain,
            reuse,
        }: LayerOptions,
        frame: &mut FrameData,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(usize, wgpu::TextureView, Option<Arc<scratch::Target>>), String> {
        crate::check_dimensions(&self.device, target.size)?;
        let mut draws = Vec::with_capacity(commands.len());
        let mut layer_clips = extra_clips.to_vec();
        self.collect(
            commands,
            target,
            world,
            &mut layer_clips,
            inherited,
            frame,
            &mut draws,
            encoder,
        )?;
        check_pass_draws(depth, inherited, &draws)?;
        let pass = frame.passes.len();
        let (view, scratch) = if let Some(view) = reuse {
            (view, None)
        } else if retain {
            let (_, view) = gpu::texture_view_2d(
                &self.device,
                "Ika retained display list",
                target.size,
                self.format,
                1,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            );
            (view, None)
        } else {
            let resolved_slot = frame
                .layer_slots
                .entry((scratch::Kind::ResolvedLayer, target.size))
                .and_modify(|s| *s += 1)
                .or_insert(0);
            let target =
                self.scratch_target(scratch::Kind::ResolvedLayer, target.size, *resolved_slot);
            (target.view.clone(), Some(target))
        };
        frame.passes.push(Pass {
            depth,
            inherited,
            size: target.size,
            draws,
            target: view.clone(),
            clear: None,
            filter: None,
            post_mipgen: None,
        });
        Ok((pass, view, scratch))
    }

    fn image_sampler(&self, sampling: ImageSampling) -> &wgpu::Sampler {
        match sampling {
            ImageSampling::Nearest | ImageSampling::Bicubic => &self.sampler,
            ImageSampling::Linear => &self.linear_sampler,
            ImageSampling::Trilinear => &self.mip_sampler,
        }
    }

    /// Sample an already uploaded frame before the next scene submission,
    /// which can recycle its texture for a newer frame.
    #[cfg(target_arch = "wasm32")]
    pub fn video_view(&self, id: u32) -> Option<wgpu::TextureView> {
        self.video_uploads
            .peek(&id)
            .map(|upload| upload.view.clone())
    }

    #[cfg(target_arch = "wasm32")]
    fn web_video(
        &mut self,
        frame: &wgpu::ExternalImageSource,
        id: u32,
        sampling: ImageSampling,
        images: &mut HashMap<u32, std::rc::Rc<CachedImage>>,
    ) -> Result<Arc<wgpu::BindGroup>, String> {
        // All samplers and views of a frame share one texture. Only recycle
        // after submission, when queue ordering protects the earlier reads.
        let image = if let Some(image) = images.get(&id) {
            image
        } else {
            let upload = if let Some(upload) = self.video_uploads.get(&id) {
                upload
            } else {
                let size = [frame.width(), frame.height()];
                let reusable = self
                    .video_uploads
                    .take_oldest_matching(|candidate, upload| {
                        let texture = upload.view.texture();
                        !images.contains_key(candidate)
                            && [texture.width(), texture.height()] == size
                    });
                let upload = if let Some(upload) = reusable {
                    crate::update_external_rgba(&self.queue, upload.view.texture(), frame);
                    upload
                } else {
                    let texture = crate::copy_external_rgba(&self.device, &self.queue, frame)?;
                    std::rc::Rc::new(CachedImage {
                        view: texture.create_view(&Default::default()),
                        bindings: Default::default(),
                    })
                };
                self.video_uploads.insert(
                    id,
                    upload.clone(),
                    size[0] as usize * size[1] as usize * 4,
                );
                upload
            };
            images.entry(id).or_insert(upload)
        };
        Ok(self.image_binding(image, false, sampling))
    }

    fn image_has_normalized_color(&self, image: &Image<'_>) -> bool {
        match image {
            Image::Input(id) => self
                .input_textures
                .get(id)
                .is_some_and(|(_, normalized)| *normalized),
            _ => image.has_normalized_color(),
        }
    }

    pub(super) fn shader_digest(&mut self, wgsl: &str) -> [u8; 32] {
        if let Some(&digest) = self.shader_digests.get(wgsl) {
            return digest;
        }
        let digest = shrimply_resource_pipeline::fingerprint::digest_bytes(wgsl.as_bytes());
        if self.shader_digests.len() >= 64 {
            self.shader_digests.clear();
        }
        self.shader_digests.insert(wgsl.to_owned(), digest);
        digest
    }

    fn texture_binding(
        &mut self,
        view: &wgpu::TextureView,
        sampling: ImageSampling,
        frame_bindings: &mut TextureBindings,
    ) -> Arc<wgpu::BindGroup> {
        if let Some((_, group)) = frame_bindings
            .iter()
            .find(|((v, s), _)| v == view && *s == sampling)
        {
            return group.clone();
        }
        let group = if let Some(pos) = self
            .cache
            .textures
            .iter()
            .position(|((v, s), _)| v == view && *s == sampling)
        {
            self.cache.textures.swap_remove(pos).1
        } else {
            Arc::new(self.bind_image(self.image_sampler(sampling), view))
        };
        frame_bindings.push(((view.clone(), sampling), group.clone()));
        group
    }

    fn image(
        &mut self,
        revision: u64,
        size: [u32; 2],
        pixels: &[u8],
        repeat: bool,
        sampling: ImageSampling,
        used: &mut HashSet<ImageKey>,
    ) -> Result<Arc<wgpu::BindGroup>, String> {
        let format = if repeat {
            wgpu::TextureFormat::R8Unorm
        } else {
            RGBA
        };
        let image = self.cached_image((revision, format, ImageKind::Bitmap), size, pixels, used)?;
        Ok(self.image_binding(&image, repeat, sampling))
    }

    fn image_binding(
        &self,
        image: &CachedImage,
        repeat: bool,
        sampling: ImageSampling,
    ) -> Arc<wgpu::BindGroup> {
        let binding = image.bindings[sampling as usize].get_or_init(|| {
            let sampler = if repeat {
                &self.repeat_sampler
            } else {
                self.image_sampler(sampling)
            };
            Arc::new(self.bind_image(sampler, &image.view))
        });
        binding.clone()
    }

    fn take_reusable_image(
        &mut self,
        format: wgpu::TextureFormat,
        kind: ImageKind,
        size: [u32; 2],
        mips: u32,
        incoming_bytes: usize,
        used: &HashSet<ImageKey>,
    ) -> Option<Arc<CachedImage>> {
        let (used_bytes, used_entries) = self.images.usage();
        let image_budget = crate::memory::gpu_cache_budget().image_cache_bytes;
        (used_bytes.saturating_add(incoming_bytes) > image_budget
            || used_entries >= IMAGE_CACHE_ENTRIES)
            .then(|| {
                self.images.take_oldest_matching(|candidate, image| {
                    let texture = image.view.texture();
                    !used.contains(candidate)
                        && candidate.1 == format
                        && candidate.2 == kind
                        && [texture.width(), texture.height()] == size
                        && texture.mip_level_count() == mips
                })
            })
            .flatten()
    }

    fn cached_image(
        &mut self,
        key: ImageKey,
        size: [u32; 2],
        pixels: &[u8],
        used: &mut HashSet<ImageKey>,
    ) -> Result<Arc<CachedImage>, String> {
        let format = key.1;
        used.insert(key);
        if let Some(image) = self.images.get(&key) {
            return Ok(image);
        }
        crate::check_dimensions(&self.device, size)?;
        let pixel_bytes = (size[0] as usize)
            .checked_mul(size[1] as usize)
            .and_then(|count| count.checked_mul(image_block_size(format) as usize));
        if pixel_bytes != Some(pixels.len()) {
            return Err("image pixels do not match its dimensions".into());
        }
        let image = if let Some(image) =
            self.take_reusable_image(format, key.2, size, 1, pixels.len(), used)
        {
            write_image_pixels(&self.queue, image.view.texture(), size, pixels, format);
            image
        } else {
            Arc::new(CachedImage {
                view: image_view(&self.device, &self.queue, size, pixels, format),
                bindings: Default::default(),
            })
        };
        self.images.insert(key, image.clone(), pixels.len());
        Ok(image)
    }

    fn cached_mesh_image(
        &mut self,
        key: ImageKey,
        size: [u32; 2],
        pixels: &[u8],
        used: &mut HashSet<ImageKey>,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Arc<CachedImage>, String> {
        let format = key.1;
        used.insert(key);
        if let Some(image) = self.images.get(&key) {
            return Ok(image);
        }
        crate::check_dimensions(&self.device, size)?;
        let pixel_bytes = (size[0] as usize)
            .checked_mul(size[1] as usize)
            .and_then(|count| count.checked_mul(image_block_size(format) as usize));
        if pixel_bytes != Some(pixels.len()) {
            return Err("image pixels do not match its dimensions".into());
        }
        let mips = mesh::mip_count(size);
        let mip_bytes = pixels.len().saturating_mul(4) / 3;
        let image = if let Some(image) =
            self.take_reusable_image(format, key.2, size, mips, mip_bytes, used)
        {
            write_image_pixels(&self.queue, image.view.texture(), size, pixels, format);
            image
        } else {
            let texture = crate::texture_2d_with_mips(
                &self.device,
                "Ika mesh bitmap",
                size,
                mips,
                1,
                format,
                wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
            );
            write_image_pixels(&self.queue, &texture, size, pixels, format);
            Arc::new(CachedImage {
                view: texture.create_view(&Default::default()),
                bindings: Default::default(),
            })
        };
        self.meshes
            .generate_mips(&self.device, encoder, image.view.texture(), false);
        self.images.insert(key, image.clone(), mip_bytes);
        Ok(image)
    }

    fn mesh_texture(
        &mut self,
        texture: MeshTexture<'_, impl DrawCommand>,
        frame: &mut FrameData,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Arc<CachedImage>, String> {
        let (format, kind, pixels) = match texture.pixels {
            MeshPixels::Srgb8(pixels) => (
                wgpu::TextureFormat::Rgba8UnormSrgb,
                ImageKind::MeshTexture,
                pixels,
            ),
            MeshPixels::Bitmap(bitmap) => (
                wgpu::TextureFormat::Rgba8UnormSrgb,
                ImageKind::MeshBitmap,
                bitmap.pixels(),
            ),
            MeshPixels::Linear16(pixels) => (
                wgpu::TextureFormat::Rgba16Float,
                ImageKind::MeshTexture,
                pixels,
            ),
            MeshPixels::Scene {
                commands,
                background,
            } => {
                return self.cached_mesh_scene(
                    texture.revision,
                    texture.size,
                    commands,
                    background,
                    frame,
                    encoder,
                );
            }
        };
        self.cached_mesh_image(
            (texture.revision, format, kind),
            texture.size,
            pixels,
            &mut frame.used_images,
            encoder,
        )
    }

    fn cached_mesh_scene(
        &mut self,
        revision: u64,
        size: [u32; 2],
        commands: &[impl DrawCommand],
        background: [f32; 4],
        frame: &mut FrameData,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<Arc<CachedImage>, String> {
        let format = wgpu::TextureFormat::Rgba16Float;
        let key = (revision, format, ImageKind::MeshScene);
        frame.used_images.insert(key);
        if let Some(image) = self.images.get(&key) {
            return Ok(image);
        }
        crate::check_dimensions(&self.device, size)?;
        self.meshes.ensure_mipgen(&self.device);
        let mips = mesh::mip_count(size);
        let base_bytes = (size[0] as usize)
            .checked_mul(size[1] as usize)
            .and_then(|count| count.checked_mul(image_block_size(format) as usize))
            .ok_or("scene texture dimensions overflow")?;
        let mip_bytes = base_bytes.saturating_mul(4) / 3;
        let image = if let Some(image) = self.take_reusable_image(
            format,
            ImageKind::MeshScene,
            size,
            mips,
            mip_bytes,
            &frame.used_images,
        ) {
            image
        } else {
            let texture = crate::texture_2d_with_mips(
                &self.device,
                "Ika mesh scene texture",
                size,
                mips,
                1,
                format,
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            );
            Arc::new(CachedImage {
                view: texture.create_view(&Default::default()),
                bindings: Default::default(),
            })
        };
        let (pass, _, _) = self.collect_layer(
            commands,
            Region::full(size),
            Affine2::IDENTITY,
            &[],
            LayerOptions::default(),
            frame,
            encoder,
        )?;
        let [r, g, b, a] = background;
        frame.passes[pass].clear = Some(wgpu::Color {
            r: f64::from(r * a),
            g: f64::from(g * a),
            b: f64::from(b * a),
            a: f64::from(a),
        });
        frame.passes[pass].post_mipgen = Some(image.view.texture().clone());
        self.images.insert(key, image.clone(), mip_bytes);
        Ok(image)
    }

    fn stroke_buffer(&mut self, points: &Arc<Vec<[f64; 3]>>) -> Result<Arc<CachedStroke>, String> {
        let device = &self.device;
        gpu::cache_try_get_or_insert(&mut self.strokes, Arc::as_ptr(points) as usize, || {
            let bytes = std::mem::size_of::<[[f32; 3]; 2]>() * points.len();
            if bytes as u64 > device.limits().max_buffer_size {
                return Err("retained stroke exceeds the WebGPU buffer size".into());
            }
            let origin = points[0];
            let relative =
                |p: [f64; 3]| -> [f32; 3] { std::array::from_fn(|i| (p[i] - origin[i]) as f32) };
            let segments: Vec<_> = points
                .iter()
                .zip(points.iter().skip(1).chain(points.last()))
                .map(|(&a, &b)| [relative(a), relative(b)])
                .collect();
            Ok((
                CachedStroke {
                    // Keep the allocation identity reserved for the lifetime of this cache entry.
                    _points: Arc::downgrade(points),
                    segments: gpu::buffer_init(
                        device,
                        "Ika retained stroke segments",
                        &segments,
                        BufferUsages::VERTEX,
                    ),
                },
                bytes,
            ))
        })
    }

    /// Submit a small offscreen draw for any material the device has not used.
    pub fn prepare_material_pipelines<'a>(
        &mut self,
        materials: impl IntoIterator<Item = Material<'a>>,
    ) -> Result<bool, String> {
        struct PrepareMaterial<'a> {
            geometry: &'a Geometry,
            material: Material<'a>,
        }
        impl DrawCommand for PrepareMaterial<'_> {
            fn draw_command(&self) -> Command<'_, Self> {
                Command::Material {
                    geometry: self.geometry,
                    material: self.material,
                    values: None,
                }
            }
        }

        let pending: Vec<Material<'a>> = materials
            .into_iter()
            .filter(|&material| self.materials.needs_preparation(material))
            .collect();
        if pending.is_empty() {
            return Ok(false);
        }
        let size = [1, 1];
        let bounds = ika_2d::rect([0., 0., 1., 1.]);
        let geometry = Geometry {
            mesh: Arc::new(ika_2d::Mesh {
                vertices: [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].into(),
                indices: gpu::QUAD_INDICES.into(),
            }),
            outline: None,
            depth: None,
            normal: None,
            transform: Affine2::IDENTITY,
            clips: Arc::new(Vec::new()),
            brush: Brush::solid(panko::Color::WHITE),
            opacity: 1.,
            bounds,
        };
        let commands: Vec<_> = pending
            .into_iter()
            .map(|material| PrepareMaterial {
                geometry: &geometry,
                material,
            })
            .collect();
        let (_, view) = gpu::texture_view_2d(
            &self.device,
            "Ika material preparation",
            size,
            self.format,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        self.render(size, &commands, &view, wgpu::Color::TRANSPARENT)?;
        Ok(true)
    }

    /// Compile any compute pixel-shader pipelines the device has not cached yet.
    pub fn prepare_shader_pipelines<'a>(
        &mut self,
        shaders: impl IntoIterator<Item = &'a str>,
    ) -> Result<bool, String> {
        #[cfg(ika_webgl)]
        if self.webgl.is_some() {
            return Ok(false);
        }
        let mut compiled = false;
        for wgsl in shaders {
            let program = self.shader_digest(wgsl);
            if shader::prepare_shader_pipeline(&self.device, &mut self.shaders, program, wgsl)? {
                compiled = true;
            }
        }
        Ok(compiled)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn drain_compiled_pipelines(&mut self) {
        let Some(compiler) = self.compiler.as_mut() else {
            return;
        };
        if compiler.drain(&mut self.materials, &mut self.shaders, &mut self.meshes) {
            self.pipeline_cache_dirty = true;
        }
    }

    /// Install any pipelines completed by the background compiler thread.
    /// Returns true if at least one new pipeline was installed since the last poll.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll_compiled_pipelines(&mut self) -> bool {
        self.drain_compiled_pipelines();
        std::mem::take(&mut self.pipeline_cache_dirty)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn submit_compile_job(
        &mut self,
        key: compiler::CompileKey,
        wake: &Option<Arc<dyn Fn() + Send + Sync>>,
        make_kind: impl FnOnce(&mut Self) -> compiler::CompileKind,
    ) -> bool {
        if self
            .compiler
            .as_ref()
            .is_some_and(|c| c.is_pending_or_failed(&key))
        {
            return false;
        }
        let kind = make_kind(self);
        let device = self.device.clone();
        let compiler = self
            .compiler
            .get_or_insert_with(compiler::PipelineCompiler::new);
        compiler.submit(compiler::CompileJob {
            key,
            device,
            wake: wake.clone(),
            kind,
        })
    }

    /// Enqueue uncached material, compute pixel-shader, and 3D mesh pipelines for
    /// off-thread background compilation. Returns true if any new job was queued.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn enqueue_pipeline_warmup<'a>(
        &mut self,
        materials_iter: impl IntoIterator<Item = Material<'a>>,
        shaders_iter: impl IntoIterator<Item = &'a str>,
        meshes_iter: impl IntoIterator<Item = MeshPipelineSpec<'a>>,
        generators_iter: impl IntoIterator<Item = &'a str>,
        wake: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> bool {
        use compiler::{CompileKey, CompileKind};

        self.drain_compiled_pipelines();
        let mut queued = false;
        for material in materials_iter {
            let output = materials::Output::for_surface(material);
            if let Some(index) = materials::builtin_index(material.wgsl) {
                if self.materials.builtins[materials::builtin_slot(index, output)]
                    .get()
                    .is_none()
                {
                    queued |= self.submit_compile_job(
                        CompileKey::BuiltinMaterial(index, output),
                        &wake,
                        |this| CompileKind::BuiltinMaterial {
                            index,
                            output,
                            layout: this.materials.pipeline_layout.clone(),
                            format: this.format,
                            builtins: this.materials.builtins.clone(),
                        },
                    );
                }
            } else if material.wgsl.len() <= materials::SHADER_LIMIT {
                let digest = self.materials.source_digest(material.wgsl);
                if self.materials.pipelines.get(&(digest, output)).is_none() {
                    queued |= self.submit_compile_job(
                        CompileKey::CustomMaterial(digest, output),
                        &wake,
                        |this| CompileKind::CustomMaterial {
                            cache_key: (digest, output),
                            source: material.wgsl.to_owned(),
                            layout: this.materials.pipeline_layout.clone(),
                            format: this.format,
                        },
                    );
                }
            }
            if matches!(material.backdrop, Some(Backdrop::Gaussian { sigma, .. }) if sigma > 0.)
                && self.materials.gaussian.get().is_none()
            {
                queued |= self.submit_compile_job(CompileKey::GaussianBlur, &wake, |this| {
                    CompileKind::GaussianBlur {
                        bindings: this.materials.bindings.clone(),
                        format: this.format,
                    }
                });
            }
        }
        for wgsl in shaders_iter {
            let program = self.shader_digest(wgsl);
            if self.shaders.get(&program).is_none() {
                queued |= self.submit_compile_job(CompileKey::PixelShader(program), &wake, |_| {
                    CompileKind::PixelShader {
                        cache_key: program,
                        wgsl: wgsl.to_owned(),
                    }
                });
            }
        }
        for spec in meshes_iter {
            let hashes = [
                self.meshes.hash_source(spec.vertex.unwrap_or("")),
                self.meshes.hash_source(spec.fragment.unwrap_or("")),
            ];
            let cache_key = (hashes, spec.opaque);
            if self.meshes.pipelines.get(&cache_key).is_none() {
                queued |= self.submit_compile_job(CompileKey::Mesh(cache_key), &wake, |this| {
                    let pipeline_layout = this
                        .meshes
                        .ensure_layout(&this.device, &this.scene_layout)
                        .pipeline
                        .clone();
                    CompileKind::Mesh {
                        cache_key,
                        vertex: spec.vertex.map(str::to_owned),
                        fragment: spec.fragment.map(str::to_owned),
                        opaque: spec.opaque,
                        pipeline_layout,
                        format: this.format,
                    }
                });
            }
        }
        for source in generators_iter {
            let hash = self.meshes.hash_source(source);
            if self.meshes.generators.get(&hash).is_none() {
                queued |= self.submit_compile_job(CompileKey::MeshGenerator(hash), &wake, |this| {
                    let pipeline_layout =
                        this.meshes.ensure_generation_layout(&this.device).clone();
                    CompileKind::MeshGenerator {
                        cache_key: hash,
                        source: source.to_owned(),
                        pipeline_layout,
                    }
                });
            }
        }
        queued
    }

    fn prepare_strokes(&mut self) {
        self.stroke_pipeline.get_or_insert_with(|| {
            let source = stroke_bindings::WGSL;
            #[cfg(ika_webgl)]
            let source = if self.webgl.is_some() {
                include_str!(concat!(env!("OUT_DIR"), "/webgl/stroke.wgsl"))
            } else {
                source
            };
            let shader = gpu::wgsl_module(&self.device, "Ika retained strokes", source);
            geometry_pipeline(
                &self.device,
                &self.pipeline_layout,
                &shader,
                (
                    stroke_bindings::STROKE_VERTEX_ENTRY,
                    stroke_bindings::STROKE_FRAGMENT_ENTRY,
                ),
                STROKE_LAYOUT,
                Some(depth_state(true)),
                &[Some(color_target(self.format))],
            )
        });
    }
}

fn color_target(format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
    gpu::color_target(format, Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING))
}

fn depth_state(write: bool) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: DEPTH,
        depth_write_enabled: Some(write),
        depth_compare: Some(wgpu::CompareFunction::LessEqual),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

struct FrameBuffers<'a> {
    vertex: &'a wgpu::Buffer,
    index: &'a wgpu::Buffer,
    bindings: &'a wgpu::BindGroup,
}

pub(super) struct PassState {
    pipeline: Option<usize>,
    group1: Option<usize>,
    stroke_vb: bool,
}

impl PassState {
    pub(super) fn set_pipeline(
        &mut self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
    ) {
        let id = std::ptr::from_ref(pipeline) as usize;
        if self.pipeline != Some(id) {
            pass.set_pipeline(pipeline);
            self.pipeline = Some(id);
        }
    }

    fn set_group1(&mut self, pass: &mut wgpu::RenderPass<'_>, group: &wgpu::BindGroup) {
        let id = std::ptr::from_ref(group) as usize;
        if self.group1 != Some(id) {
            pass.set_bind_group(geometry_bindings::IMAGE_GROUP, group, &[]);
            self.group1 = Some(id);
        }
    }

    pub(super) fn clear_group1(&mut self) {
        self.group1 = None;
    }
}

impl FrameBuffers<'_> {
    pub(super) fn begin(&self, pass: &mut wgpu::RenderPass<'_>) -> PassState {
        pass.set_bind_group(geometry_bindings::DRAWS_GROUP, self.bindings, &[]);
        pass.set_vertex_buffer(0, self.vertex.slice(..));
        pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint32);
        PassState {
            pipeline: None,
            group1: None,
            stroke_vb: false,
        }
    }

    pub(super) fn draw_one(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        state: &mut PassState,
        pipeline: &wgpu::RenderPipeline,
        draw: &Draw,
        stroke: Option<(&wgpu::RenderPipeline, &wgpu::BindGroup)>,
        translucent: bool,
    ) {
        if state.stroke_vb && !matches!(draw.kind, DrawKind::Stroke { .. }) {
            pass.set_vertex_buffer(0, self.vertex.slice(..));
            state.stroke_vb = false;
        }
        match &draw.kind {
            #[cfg(target_arch = "wasm32")]
            DrawKind::External {
                image,
                pipeline: video,
            } => {
                state.set_pipeline(pass, video);
                state.set_group1(pass, image);
                pass.draw_indexed(draw.indices.clone(), 0, 0..1);
            }
            DrawKind::Geometry { texture, .. } => {
                state.set_pipeline(pass, pipeline);
                state.set_group1(pass, texture);
                pass.draw_indexed(draw.indices.clone(), 0, 0..1);
            }
            DrawKind::Stroke { path, points } => {
                let (pipeline, white) = stroke.expect("retained strokes use the opaque depth pass");
                state.set_pipeline(pass, pipeline);
                state.set_group1(pass, white);
                pass.set_vertex_buffer(0, path.segments.slice(..));
                state.stroke_vb = true;
                pass.draw(draw.indices.clone(), 0..*points);
            }
            DrawKind::Mesh(mesh) => {
                mesh.bind(pass, translucent);
                state.pipeline = None;
                state.clear_group1();
                if let Some(generated) = &mesh.generated {
                    pass.set_vertex_buffer(0, generated.vertices.slice(..));
                    pass.set_index_buffer(generated.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed_indirect(&generated.indirect, 0);
                    pass.set_vertex_buffer(0, self.vertex.slice(..));
                    pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint32);
                } else {
                    pass.draw_indexed(draw.indices.clone(), 0, 0..1);
                }
            }
            _ => unreachable!("material must bind its own pipeline"),
        }
    }

    fn draw<'a>(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        draws: impl Iterator<Item = &'a Draw>,
        stroke: Option<(&wgpu::RenderPipeline, &wgpu::BindGroup)>,
        translucent: bool,
    ) {
        let mut state = self.begin(pass);
        for draw in draws {
            self.draw_one(pass, &mut state, pipeline, draw, stroke, translucent);
        }
    }
}

fn append_draw(
    draws: &mut Vec<Draw>,
    indices: Range<u32>,
    texture: Arc<wgpu::BindGroup>,
    coverage: Coverage,
    pipeline: GeometryPipeline,
    screen_bounds: [u32; 4],
    opaque_bounds: [u32; 4],
) {
    if indices.is_empty() {
        return;
    }
    if opaque_bounds[2] == 0
        && let Some(last) = draws.last_mut()
        && last.opaque_bounds[2] == 0
        && let DrawKind::Geometry {
            texture: previous,
            coverage: previous_coverage,
            pipeline: previous_pipeline,
        } = &last.kind
        && Arc::ptr_eq(previous, &texture)
        && last.indices.end == indices.start
        && *previous_coverage == coverage
        && *previous_pipeline == pipeline
    {
        last.indices.end = indices.end;
        last.screen_bounds = materials::rect_union(last.screen_bounds, screen_bounds);
    } else {
        draws.push(Draw {
            indices,
            kind: DrawKind::Geometry {
                texture,
                coverage,
                pipeline,
            },
            screen_bounds,
            opaque_bounds,
        });
    }
}

fn image_pipeline(
    device: &wgpu::Device,
    scene_layout: &wgpu::BindGroupLayout,
    geometry_shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    image_type: wgpu::BindingType,
) -> (
    wgpu::BindGroupLayout,
    wgpu::PipelineLayout,
    wgpu::RenderPipeline,
) {
    let entries = [
        gpu::bgl_entry(
            geometry_bindings::IMAGE_BINDING,
            ShaderStages::FRAGMENT,
            image_type,
        ),
        gpu::bgl_sampler(
            geometry_bindings::IMAGE_SAMPLER_BINDING,
            ShaderStages::FRAGMENT,
        ),
    ];
    let image_layout = gpu::bind_group_layout(device, "Ika image layout", &entries);
    let layout = gpu::pipeline_layout(
        device,
        "Ika WebGPU layout",
        &[Some(scene_layout), Some(&image_layout)],
    );
    let pipeline = geometry_pipeline(
        device,
        &layout,
        geometry_shader,
        (
            geometry_bindings::VERTEX_ENTRY,
            geometry_bindings::FRAGMENT_ENTRY,
        ),
        Vertex::LAYOUT,
        None,
        &[Some(color_target(format))],
    );
    (image_layout, layout, pipeline)
}

fn image_flags(sampling: ImageSampling, premultiplied: bool) -> u32 {
    sampling.mode() | (u32::from(premultiplied) << 8)
}

fn msaa_kind(draws: &[Draw]) -> scratch::Kind {
    if draws.iter().any(Draw::reads_backdrop) {
        scratch::Kind::Multisample
    } else {
        scratch::Kind::TransientMultisample
    }
}

fn check_pass_draws(
    depth: Option<[u32; 2]>,
    inherited: bool,
    draws: &[Draw],
) -> Result<(), String> {
    if depth.is_none() {
        if draws
            .iter()
            .any(|draw| matches!(draw.kind, DrawKind::Stroke { .. } | DrawKind::Mesh(_)))
        {
            return Err("programmable meshes and retained strokes require a depth layer".into());
        }
        return Ok(());
    }
    #[cfg(target_arch = "wasm32")]
    if draws
        .iter()
        .any(|draw| matches!(draw.kind, DrawKind::External { .. }))
    {
        return Err("external video requires a 2D layer".into());
    }
    if inherited || draws.iter().any(|draw| draw.material().is_some()) {
        return Err("surface materials require a 2D layer".into());
    }
    Ok(())
}

fn compile_backdrop_composite(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let blend = gpu::uniform_blend(
        wgpu::BlendFactor::Constant,
        wgpu::BlendFactor::OneMinusConstant,
    );
    geometry_pipeline(
        device,
        layout,
        shader,
        (
            geometry_bindings::VERTEX_ENTRY,
            geometry_bindings::FRAGMENT_ENTRY,
        ),
        Vertex::LAYOUT,
        None,
        &[Some(gpu::color_target(format, Some(blend)))],
    )
}

fn geometry_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    entries: (&str, &str),
    vertex_layout: wgpu::VertexBufferLayout<'_>,
    depth: Option<wgpu::DepthStencilState>,
    targets: &[Option<wgpu::ColorTargetState>],
) -> wgpu::RenderPipeline {
    let samples = if depth.is_some() {
        SPATIAL_SAMPLES
    } else {
        FLAT_SAMPLES
    };
    gpu::render_pipeline(
        device,
        entries.1,
        Some(layout),
        module,
        entries,
        Some(vertex_layout),
        depth,
        targets,
        samples,
    )
}

fn pack_normal([x, y, z]: [f32; 3]) -> [i16; 4] {
    [x, y, z, 0.].map(|n| (n * f32::from(i16::MAX)).round() as i16)
}

impl FrameData {
    fn stroke(
        &mut self,
        primitive: &Geometry,
        stroke: Stroke<'_>,
        region: Region,
    ) -> Result<u32, String> {
        let draw = self.push_paint(primitive, None, region, 0);
        if draw >= u32::MAX / Stroke::VERTICES_PER_POINT
            || !stroke.width.is_finite()
            || stroke.width <= 0.
        {
            return Err("retained stroke exceeds the WebGPU draw limits".into());
        }
        let paint = &mut self.paints[draw as usize];
        let [w, h] = region.size.map(|v| v as f32);
        let origin = gpu::u32_vec2(region.origin);
        let [xx, xy, yx, yy, _, _] = primitive.transform.to_cols_array();
        let offset = primitive.transform.translation - origin;
        paint.projection[..3].copy_from_slice(&stroke.camera);
        paint.radial = [
            [2. * xx / w, 2. * yx / w, 2. * offset.x / w - 1., 0.],
            [-2. * xy / h, -2. * yy / h, 1. - 2. * offset.y / h, 0.],
        ];
        paint.depth[3] = stroke.width * 0.5;
        Ok(draw)
    }

    fn push(
        &mut self,
        primitive: &Geometry,
        face: Option<Projection<'_>>,
        region: Region,
        mode: u32,
        uv_transform: Option<Affine2>,
    ) -> Result<Range<u32>, String> {
        let draw = self.push_paint(primitive, face.as_ref(), region, mode);
        let bounds = primitive.bounds;
        let inv_bounds = if uv_transform.is_none() && mode != 0 {
            Vec2::new(bounds.width().recip(), bounds.height().recip())
        } else {
            Vec2::ZERO
        };
        let calc_uv = |local: [f32; 2]| {
            if let Some(uv) = uv_transform {
                uv.transform_point2(Vec2::from_array(local)).to_array()
            } else if mode == 0 {
                [0.; 2]
            } else {
                [
                    (local[0] - bounds.min.x) * inv_bounds.x,
                    (local[1] - bounds.min.y) * inv_bounds.y,
                ]
            }
        };
        if let Some(face) = face {
            let vertices = primitive
                .mesh
                .vertices
                .iter()
                .enumerate()
                .map(|(index, &local)| Vertex {
                    position: face.positions[index],
                    local,
                    uv: calc_uv(local),
                    draw,
                    normal: face
                        .normals
                        .get(index)
                        .map_or([0; 4], |&normal| pack_normal(normal)),
                });
            self.mesh(vertices, &primitive.mesh.indices)
        } else {
            let origin = gpu::u32_vec2(region.origin);
            let inv_viewport = gpu::u32_vec2(region.size).recip();
            let transform = primitive.transform;
            let vertices = primitive.mesh.vertices.iter().map(|&local| {
                let point =
                    (transform.transform_point2(Vec2::from_array(local)) - origin) * inv_viewport;
                Vertex {
                    position: [point.x * 2. - 1., 1. - point.y * 2., 0.],
                    local,
                    uv: calc_uv(local),
                    draw,
                    normal: [0; 4],
                }
            });
            self.mesh(vertices, &primitive.mesh.indices)
        }
    }

    fn push_paint(
        &mut self,
        primitive: &Geometry,
        face: Option<&Projection<'_>>,
        region: Region,
        mode: u32,
    ) -> u32 {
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
        let origin = gpu::u32_vec2(region.origin);
        let viewport = gpu::u32_vec2(region.size);
        let clips_ptr = Arc::as_ptr(&primitive.clips) as usize;
        let clips_range = if primitive.clips.is_empty() {
            [0, 0]
        } else if !self.skip_clip_cache
            && let Some((ptr, prev_origin, range)) = self.last_clips
            && ptr == clips_ptr
            && prev_origin == region.origin
        {
            range
        } else if !self.skip_clip_cache
            && let Some(&range) = self.clip_ranges.get(&(clips_ptr, region.origin))
        {
            self.last_clips = Some((clips_ptr, region.origin, range));
            range
        } else {
            let start = self.clips.len() as u32;
            self.clips.extend(primitive.clips.iter().map(|clip| {
                let translation = clip.inverse.transform_point2(origin);
                let radius = clip.corners.fitted_radius(clip.bounds);
                let [xx, xy, yx, yy] = clip.inverse.matrix2.to_cols_array();
                let mut pixels_per_local = if radius > 0. {
                    Vec2::new(xx, yx)
                        .length()
                        .max(Vec2::new(xy, yy).length())
                        .recip()
                } else {
                    0.
                };
                // The sign distinguishes continuous corners from circular ones.
                if matches!(clip.corners, ika_2d::Corners::Continuous(_)) {
                    pixels_per_local = -pixels_per_local;
                }
                PackedClip {
                    bounds: [
                        clip.bounds.min.x,
                        clip.bounds.min.y,
                        clip.bounds.max.x,
                        clip.bounds.max.y,
                    ],
                    x_axis: [
                        xx,
                        yx,
                        translation.x,
                        if clip.exclude { -radius } else { radius },
                    ],
                    y_axis: [xy, yy, translation.y, pixels_per_local],
                }
            }));
            let range = [start, self.clips.len() as u32];
            if !self.skip_clip_cache {
                self.last_clips = Some((clips_ptr, region.origin, range));
                self.clip_ranges.insert((clips_ptr, region.origin), range);
            }
            range
        };
        let (axis, radial, radial_mode) = match primitive.brush.gradient {
            Gradient::Linear(axis) => (axis, [[0.; 4]; 2], 0),
            Gradient::Radial { inverse, focus } => {
                let [xx, xy, yx, yy, tx, ty] = inverse.to_cols_array();
                ([0.; 3], [[xx, yx, tx, focus.x], [xy, yy, ty, focus.y]], 1)
            }
        };
        let [x, y, offset] = axis;
        let projection = face.as_ref().map_or([[0.; 4]; 4], |face| {
            let scale = Vec2::new(2. / viewport.x, -2. / viewport.y);
            let transform = primitive.transform;
            let x = transform.matrix2.x_axis * scale * face.zoom;
            let y = transform.matrix2.y_axis * scale * -face.zoom;
            let offset = (transform.translation - origin) * scale + Vec2::new(-1., 1.);
            [
                [
                    x.x,
                    y.x,
                    offset.x * face.weight[0],
                    offset.x * face.weight[1],
                ],
                [
                    x.y,
                    y.y,
                    offset.y * face.weight[0],
                    offset.y * face.weight[1],
                ],
                [0., 0., face.clip_depth[0], face.clip_depth[1]],
                [0., 0., face.weight[0], face.weight[1]],
            ]
        });
        let draw = self.paints.len() as u32;
        self.paints.push(Paint {
            axis_opacity: [x, y, offset, primitive.opacity],
            radial,
            projection,
            normal: primitive.normal.map_or([0.; 4], |[x, y, z]| [x, y, z, 1.]),
            depth: primitive.depth.map_or([0.; 4], |[x, y, z]| [x, y, z, 0.]),
            stops: [stops, self.stops.len() as u32],
            clips: clips_range,
            image: [mode, primitive.brush.spread as u32, radial_mode, 0],
        });
        draw
    }

    fn composite(
        &mut self,
        opacity: f32,
        parent: Region,
        child: Region,
        source: Region,
    ) -> Result<Range<u32>, String> {
        self.image_quad(opacity, |uv| {
            (region_uv(parent, child, uv), region_uv(source, child, uv))
        })
    }

    fn discs(
        &mut self,
        geometry: &Geometry,
        discs: &[ika_2d::Disc],
        region: Region,
    ) -> Result<Range<u32>, String> {
        // One paint and shared storage for the entire run. A quad carries the
        // circle's local offset in uv, radius/alpha in local and RGB in normal.
        const DISC_MODE: u32 = 17;
        let draw = self.push_paint(geometry, None, region, DISC_MODE);
        let origin = gpu::u32_vec2(region.origin);
        let scale = gpu::u32_vec2(region.size).recip();
        let inverse = geometry.transform.inverse().matrix2;
        let pad = inverse.x_axis.abs() + inverse.y_axis.abs();
        let start = u32::try_from(self.indices.len()).map_err(|_| "too many WebGPU indices")?;
        self.vertices.reserve(discs.len() * 4);
        self.indices.reserve(discs.len() * gpu::QUAD_INDICES.len());
        let mut end = start;
        for disc in discs {
            let [r, g, b, a] = disc.color;
            let normal = pack_normal([r, g, b]);
            let center = Vec2::from_array(disc.center);
            let half = Vec2::splat(disc.radius) + pad;
            let vertices = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|corner| {
                let offset = Vec2::from_array(corner) * half;
                let point = (geometry.transform.transform_point2(center + offset) - origin) * scale;
                Vertex {
                    position: [point.x * 2. - 1., 1. - point.y * 2., 0.],
                    local: [disc.radius, a],
                    uv: offset.to_array(),
                    draw,
                    normal,
                }
            });
            end = self.mesh(vertices, &gpu::QUAD_INDICES)?.end;
        }
        Ok(start..end)
    }

    fn image_quad(
        &mut self,
        opacity: f32,
        place: impl Fn(Vec2) -> (Vec2, Vec2),
    ) -> Result<Range<u32>, String> {
        let draw = self.paints.len() as u32;
        self.paints.push(Paint {
            axis_opacity: [0., 0., 0., opacity],
            image: [2, 0, 0, 0],
            ..Paint::default()
        });
        let vertices = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]].map(|uv| {
            let (point, uv) = place(Vec2::from_array(uv));
            Vertex {
                position: [point.x * 2. - 1., 1. - point.y * 2., 0.],
                local: [0.; 2],
                uv: uv.to_array(),
                draw,
                normal: [0; 4],
            }
        });
        self.mesh(vertices, &gpu::QUAD_INDICES)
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
        self.indices.reserve(indices.len());
        self.indices
            .extend(indices.iter().map(|&index| index + base));
        Ok(start..end)
    }
}

fn transform_geometry<'a>(
    geometry: &'a Geometry,
    world: Affine2,
    world_inv: Affine2,
    extra_clips: &[Clip],
) -> std::borrow::Cow<'a, Geometry> {
    if world == Affine2::IDENTITY && extra_clips.is_empty() {
        return std::borrow::Cow::Borrowed(geometry);
    }
    let mut transformed = geometry.clone();
    if world != Affine2::IDENTITY {
        transformed.transform = world * geometry.transform;
    }
    if !geometry.clips.is_empty() || !extra_clips.is_empty() {
        let mut clips = Vec::with_capacity(geometry.clips.len() + extra_clips.len());
        if world == Affine2::IDENTITY {
            clips.extend(geometry.clips.iter().cloned());
        } else {
            clips.extend(geometry.clips.iter().map(|clip| Clip {
                inverse: clip.inverse * world_inv,
                ..clip.clone()
            }));
        }
        clips.extend(extra_clips.iter().cloned());
        transformed.clips = Arc::new(clips);
    }
    std::borrow::Cow::Owned(transformed)
}

fn transform_region(child: Region, world: Affine2, parent: Region) -> Option<Region> {
    let x0 = child.origin[0] as f32;
    let y0 = child.origin[1] as f32;
    let x1 = x0 + child.size[0] as f32;
    let y1 = y0 + child.size[1] as f32;
    let corners = [
        world.transform_point2(Vec2::new(x0, y0)),
        world.transform_point2(Vec2::new(x1, y0)),
        world.transform_point2(Vec2::new(x0, y1)),
        world.transform_point2(Vec2::new(x1, y1)),
    ];
    let min_x = corners.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
    let min_y = corners.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    let max_x = corners
        .iter()
        .map(|p| p.x)
        .fold(f32::NEG_INFINITY, f32::max);
    let max_y = corners
        .iter()
        .map(|p| p.y)
        .fold(f32::NEG_INFINITY, f32::max);
    if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
        return None;
    }
    let p_min_x = parent.origin[0] as i64;
    let p_min_y = parent.origin[1] as i64;
    let p_max_x = p_min_x + parent.size[0] as i64;
    let p_max_y = p_min_y + parent.size[1] as i64;
    let left = (min_x.floor() as i64).clamp(p_min_x, p_max_x);
    let top = (min_y.floor() as i64).clamp(p_min_y, p_max_y);
    let right = (max_x.ceil() as i64).clamp(p_min_x, p_max_x);
    let bottom = (max_y.ceil() as i64).clamp(p_min_y, p_max_y);
    let width = u32::try_from(right - left).ok().filter(|&v| v > 0)?;
    let height = u32::try_from(bottom - top).ok().filter(|&v| v > 0)?;
    Some(Region {
        origin: [left as u32, top as u32],
        size: [width, height],
    })
}

fn quad_fits_layer(geometry: &Geometry, layer: Region, target: Region) -> bool {
    let &[[left, top], [right, y], [x, bottom], [u, v]] = geometry.mesh.vertices.as_slice() else {
        return false;
    };
    if geometry.mesh.indices != gpu::QUAD_INDICES
        || [right, top, left, bottom] != [x, y, u, v]
        || left >= right
        || top >= bottom
        || layer.size.contains(&0)
    {
        return false;
    }
    let layer_min = gpu::u32_vec2(layer.origin);
    let layer_max = layer_min + gpu::u32_vec2(layer.size);
    let target_min = gpu::u32_vec2(target.origin);
    let target_max = target_min + gpu::u32_vec2(target.size);
    geometry.mesh.vertices.iter().all(|&point| {
        let point = geometry
            .transform
            .transform_point2(Vec2::from_array(point))
            .clamp(target_min, target_max);
        point.cmpge(layer_min).all() && point.cmple(layer_max).all()
    })
}

fn region_uv(parent: Region, child: Region, uv: Vec2) -> Vec2 {
    (gpu::u32_vec2(child.origin) + uv * gpu::u32_vec2(child.size) - gpu::u32_vec2(parent.origin))
        / gpu::u32_vec2(parent.size)
}

fn image_block_size(format: wgpu::TextureFormat) -> u32 {
    format
        .block_copy_size(None)
        .expect("uncompressed image texture format")
}

fn write_image_pixels(
    queue: &wgpu::Queue,
    image: &wgpu::Texture,
    size: [u32; 2],
    pixels: &[u8],
    format: wgpu::TextureFormat,
) {
    queue.write_texture(
        image.as_image_copy(),
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size[0] * image_block_size(format)),
            rows_per_image: Some(size[1]),
        },
        image.size(),
    );
}

fn image_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    size: [u32; 2],
    pixels: &[u8],
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    let (image, view) = gpu::texture_view_2d(
        device,
        "Ika bitmap",
        size,
        format,
        1,
        wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
    );
    write_image_pixels(queue, &image, size, pixels, format);
    view
}

fn bind_resource(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    resource: wgpu::BindingResource<'_>,
) -> wgpu::BindGroup {
    gpu::bind_group(
        device,
        "Ika image",
        layout,
        &[
            gpu::bg_entry(geometry_bindings::IMAGE_BINDING, resource),
            gpu::bg_sampler(geometry_bindings::IMAGE_SAMPLER_BINDING, sampler),
        ],
    )
}

mod scratch;
mod shader;
mod transparency;

mod upload;
pub use upload::MAX_BATCH_ENCODINGS;
