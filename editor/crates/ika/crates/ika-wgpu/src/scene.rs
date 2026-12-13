//! WebGPU scene rendering for native textures and browser canvases.
use bytemuck::{Pod, Zeroable};
use panko::{Affine2, Vec2};
use shrimply_resource_pipeline::cache::Cache;
use std::{collections::HashMap, ops::Range, sync::Arc};
use wgpu::util::DeviceExt;

const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const RGBA: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

mod commands;
pub use commands::*;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod headless;
pub mod materials;
mod mesh;
mod surface;
#[cfg(not(target_arch = "wasm32"))]
pub use headless::{bake_shader, copy_headless_frame, set_shared_device};
pub use surface::SurfacePresenter;

use crate::{RgbaReadback, texture_2d};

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

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Paint {
    axis_opacity: [f32; 4],
    radial: [[f32; 4]; 2],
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
struct PackedClip {
    bounds: [f32; 4],
    x_axis: [f32; 4],
    y_axis: [f32; 4],
}

struct Draw {
    indices: Range<u32>,
    kind: DrawKind,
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
    filter: Option<(ika_compositing::PixelEffect, wgpu::TextureView)>,
}

#[allow(dead_code)]
mod geometry_bindings {
    include!(concat!(env!("OUT_DIR"), "/geometry_bindings.rs"));
}
#[allow(dead_code)]
mod stroke_bindings {
    include!(concat!(env!("OUT_DIR"), "/stroke_bindings.rs"));
}

const SCENE_BINDINGS: [u32; 3] = [
    geometry_bindings::DRAWS_BINDING,
    geometry_bindings::STOPS_BINDING,
    geometry_bindings::CLIPS_BINDING,
];
const _: () = {
    use geometry_bindings::*;
    use std::mem::{offset_of, size_of};
    assert!(DRAWS_SIZE == size_of::<Paint>());
    assert!(DRAWS_AXIS_OPACITY_OFFSET == offset_of!(Paint, axis_opacity));
    assert!(DRAWS_RADIAL_OFFSET == offset_of!(Paint, radial));
    assert!(DRAWS_DEPTH_OFFSET == offset_of!(Paint, depth));
    assert!(DRAWS_NORMAL_OFFSET == offset_of!(Paint, normal));
    assert!(DRAWS_PROJECTION_OFFSET == offset_of!(Paint, projection));
    assert!(DRAWS_STOPS_OFFSET == offset_of!(Paint, stops));
    assert!(DRAWS_CLIPS_OFFSET == offset_of!(Paint, clips));
    assert!(DRAWS_IMAGE_OFFSET == offset_of!(Paint, image));
    assert!(STOPS_SIZE == size_of::<Stop>());
    assert!(STOPS_COLOR_OFFSET == offset_of!(Stop, color));
    assert!(STOPS_OFFSET_OFFSET == offset_of!(Stop, offset));
    assert!(CLIPS_SIZE == size_of::<PackedClip>());
    assert!(CLIPS_BOUNDS_OFFSET == offset_of!(PackedClip, bounds));
    assert!(CLIPS_X_AXIS_OFFSET == offset_of!(PackedClip, x_axis));
    assert!(CLIPS_Y_AXIS_OFFSET == offset_of!(PackedClip, y_axis));
    assert!(geometry_bindings::DRAWS_GROUP == 0);
    assert!(geometry_bindings::STOPS_GROUP == geometry_bindings::DRAWS_GROUP);
    assert!(geometry_bindings::CLIPS_GROUP == geometry_bindings::DRAWS_GROUP);
    assert!(geometry_bindings::IMAGE_GROUP == 1);
    assert!(geometry_bindings::IMAGE_SAMPLER_GROUP == geometry_bindings::IMAGE_GROUP);
};

pub(super) fn slang_shader(
    device: &wgpu::Device,
    label: &'static str,
    source: &'static str,
) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.trim_end_matches('\0').into()),
    })
}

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

#[derive(Default)]
struct FrameData {
    #[cfg(target_arch = "wasm32")]
    video_images: HashMap<u32, std::rc::Rc<CachedImage>>,
    shader_images: HashMap<usize, Arc<wgpu::BindGroup>>,
    tiles: HashMap<TileKey, Arc<wgpu::BindGroup>>,
    tile_pixels: usize,
    retained_pixels: usize,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    paints: Vec<Paint>,
    stops: Vec<Stop>,
    clips: Vec<PackedClip>,
    passes: Vec<Pass>,
}

type TileKey = (u64, TileSampling);

impl FrameData {
    fn clear(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.video_images.clear();
        self.shader_images.clear();
        self.tiles.clear();
        self.tile_pixels = 0;
        self.retained_pixels = 0;
        self.vertices.clear();
        self.indices.clear();
        self.paints.clear();
        self.stops.clear();
        self.clips.clear();
        self.passes.clear();
    }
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

pub struct GpuRenderer {
    uploads: [upload::Upload; 5],
    frame: FrameData,
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    geometry_shader: wgpu::ShaderModule,
    pipeline: wgpu::RenderPipeline,
    backdrop_composite: std::cell::OnceCell<wgpu::RenderPipeline>,
    spatial_pipeline: std::cell::OnceCell<wgpu::RenderPipeline>,
    stroke_pipeline: Option<wgpu::RenderPipeline>,
    transparency: std::cell::OnceCell<(wgpu::RenderPipeline, transparency::Composite)>,
    materials: materials::Renderer,
    meshes: mesh::Renderer,
    pixel_pipeline: std::cell::OnceCell<ika_compositing::PixelPipeline>,
    scene_layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    scene_bindings: Option<([wgpu::Buffer; 3], wgpu::BindGroup)>,
    image_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    linear_sampler: wgpu::Sampler,
    mip_sampler: wgpu::Sampler,
    repeat_sampler: wgpu::Sampler,
    white: Arc<wgpu::BindGroup>,
    images: Cache<(u64, wgpu::TextureFormat), CachedImage>,
    sampled_tiles: Cache<TileKey, wgpu::BindGroup>,
    retained_layers: Cache<TileKey, RetainedLayer>,
    input_textures: HashMap<u64, Arc<wgpu::BindGroup>>,
    #[cfg(target_arch = "wasm32")]
    external_pipeline: std::cell::OnceCell<(wgpu::BindGroupLayout, wgpu::RenderPipeline)>,
    #[cfg(target_arch = "wasm32")]
    video_uploads: Cache<u32, CachedImage, std::rc::Rc<CachedImage>>,
    strokes: Cache<usize, CachedStroke>,
    shaders: Cache<String, wgpu::ComputePipeline>,
    shader_targets: Cache<shader::TargetKey, shader::Target>,
    scratch: scratch::Scratch,
}

impl GpuRenderer {
    /// The caller supplies the device and the format of its render attachment.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Ika scene layout"),
            entries: &SCENE_BINDINGS.map(|binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: if binding == geometry_bindings::DRAWS_BINDING {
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
        let geometry_shader = slang_shader(
            &device,
            "Ika geometry",
            include_str!(concat!(env!("OUT_DIR"), "/geometry.wgsl")),
        );
        let (image_layout, layout, pipeline) = image_pipeline(
            &device,
            &scene_layout,
            &geometry_shader,
            format,
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor::default());
        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Ika linear image"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let mip_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Ika trilinear image"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let repeat_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Ika repeating image"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let white = image_view(&device, &queue, [1, 1], &[255; 4], RGBA);
        let materials = materials::Renderer::new(&device, &scene_layout, white.clone());
        let meshes = mesh::Renderer::new(white.clone());
        let white = Arc::new(bind_image(&device, &image_layout, &sampler, &white));
        Self {
            uploads: Default::default(),
            frame: FrameData::default(),
            device,
            queue,
            format,
            geometry_shader,
            pipeline,
            backdrop_composite: Default::default(),
            spatial_pipeline: Default::default(),
            stroke_pipeline: None,
            transparency: Default::default(),
            materials,
            pixel_pipeline: std::cell::OnceCell::new(),
            scene_layout,
            pipeline_layout: layout,
            scene_bindings: None,
            image_layout,
            sampler,
            linear_sampler,
            mip_sampler,
            repeat_sampler,
            white,
            images: Cache::new(128 * 1024 * 1024, 256),
            sampled_tiles: Cache::new(16 * 1024 * 1024, 128),
            // Independent of glyph/icon eviction. Bounded even when a scrolling
            // view generates a new display list on every frame.
            retained_layers: Cache::new(64 * 1024 * 1024, 512),
            input_textures: HashMap::new(),
            #[cfg(target_arch = "wasm32")]
            external_pipeline: Default::default(),
            #[cfg(target_arch = "wasm32")]
            video_uploads: Cache::new(128 * 1024 * 1024, 16),
            strokes: Cache::new(32 * 1024 * 1024, 128),
            shaders: Cache::new(4 * 1024 * 1024, 32),
            shader_targets: Cache::new(64 * 1024 * 1024, 256),
            scratch: scratch::Scratch::default(),
            meshes,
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

    fn backdrop_composite_pipeline(&self) -> &wgpu::RenderPipeline {
        self.backdrop_composite.get_or_init(|| {
            let weighted = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Constant,
                dst_factor: wgpu::BlendFactor::OneMinusConstant,
                operation: wgpu::BlendOperation::Add,
            };
            self.scene_pipeline(
                geometry_bindings::FRAGMENT_ENTRY,
                None,
                &[Some(wgpu::ColorTargetState {
                    format: self.format,
                    blend: Some(wgpu::BlendState {
                        color: weighted,
                        alpha: weighted,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            )
        })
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

    /// Encode and submit multiple command slices in one render pass.
    pub fn render_slices(
        &mut self,
        size: [u32; 2],
        slices: &[&[impl DrawCommand]],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        let encoder = self.encode_slices(Region::full(size), slices, target, clear, None)?;
        self.submit(encoder)
    }

    pub(crate) fn render_region(
        &mut self,
        region: Region,
        commands: &[impl DrawCommand],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
    ) -> Result<Option<wgpu::SubmissionIndex>, String> {
        let encoder = self.encode(region, commands, target, clear, None)?;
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
        self.input_textures
            .extend(textures.into_iter().map(|(id, view)| {
                let group = bind_image(
                    &self.device,
                    &self.image_layout,
                    &self.linear_sampler,
                    &view,
                );
                (id, Arc::new(group))
            }));
        let result = self.render(size, commands, target, clear);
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
        self.sampled_tiles.clear();
        self.retained_layers.clear();
        self.meshes.discard_generated();
    }

    fn encode(
        &mut self,
        region: Region,
        commands: &[impl DrawCommand],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
        background: Option<&wgpu::TextureView>,
    ) -> Result<wgpu::CommandEncoder, String> {
        self.encode_slices(region, &[commands], target, clear, background)
    }

    fn encode_slices(
        &mut self,
        region: Region,
        slices: &[&[impl DrawCommand]],
        target: &wgpu::TextureView,
        clear: wgpu::Color,
        background: Option<&wgpu::TextureView>,
    ) -> Result<wgpu::CommandEncoder, String> {
        let mut frame = std::mem::take(&mut self.frame);
        let result = self.encode_frame(
            region,
            slices,
            FrameTarget {
                view: target,
                clear,
                background,
            },
            &mut frame,
        );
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
        region: Region,
        slices: &[&[impl DrawCommand]],
        target: FrameTarget<'_>,
        frame: &mut FrameData,
    ) -> Result<wgpu::CommandEncoder, String> {
        let FrameTarget {
            view: target,
            clear,
            background,
        } = target;
        let size = region.size;
        self.check_dimensions(size)?;
        self.materials.begin_frame();
        // Child render passes resolve before the parent draws their textures.
        let mut root = Vec::new();
        if let Some(background) = background {
            let image = bind_image(&self.device, &self.image_layout, &self.sampler, background);
            append_draw(
                &mut root,
                frame.composite(1., region, region, region)?,
                Arc::new(image),
                Coverage::Opaque,
            );
        }
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Ika frame"),
            });
        let uses_backdrop = slices
            .iter()
            .flat_map(|commands| commands.iter())
            .any(DrawCommand::reads_backdrop);
        for commands in slices {
            self.collect(
                commands,
                region,
                uses_backdrop,
                frame,
                &mut root,
                &mut encoder,
            )?;
        }
        if root
            .iter()
            .any(|draw| matches!(draw.kind, DrawKind::Stroke { .. } | DrawKind::Mesh(_)))
        {
            return Err("programmable meshes and retained strokes require a depth layer".into());
        }
        frame.passes.push(Pass {
            depth: None,
            inherited: false,
            size,
            draws: root,
            target: target.clone(),
            filter: None,
        });
        self.materials.upload_inputs(&self.device, &self.queue)?;
        let [vertices, indices, paints, stops, clips] = &mut self.uploads;
        let vertex = vertices.write(
            &self.device,
            &self.queue,
            "Ika vertices",
            &frame.vertices,
            wgpu::BufferUsages::VERTEX,
        )?;
        let index = indices.write(
            &self.device,
            &self.queue,
            "Ika indices",
            &frame.indices,
            wgpu::BufferUsages::INDEX,
        )?;
        let paint = paints.write(
            &self.device,
            &self.queue,
            "Ika paints",
            &frame.paints,
            wgpu::BufferUsages::STORAGE,
        )?;
        let stops = stops.write(
            &self.device,
            &self.queue,
            "Ika gradient stops",
            &frame.stops,
            wgpu::BufferUsages::STORAGE,
        )?;
        let clips = clips.write(
            &self.device,
            &self.queue,
            "Ika clips",
            &frame.clips,
            wgpu::BufferUsages::STORAGE,
        )?;
        let storage = [paint, stops, clips];
        if self
            .scene_bindings
            .as_ref()
            .is_none_or(|(previous, _)| *previous != storage)
        {
            let bindings = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Ika frame buffers"),
                layout: &self.scene_layout,
                entries: &std::array::from_fn::<_, 3, _>(|binding| wgpu::BindGroupEntry {
                    binding: SCENE_BINDINGS[binding],
                    resource: storage[binding].as_entire_binding(),
                }),
            });
            self.scene_bindings = Some((storage, bindings));
        }
        let buffers = FrameBuffers {
            vertex: &vertex,
            index: &index,
            bindings: &self
                .scene_bindings
                .as_ref()
                .expect("Ika scene bind group")
                .1,
        };
        let pass_count = frame.passes.len();
        let mut flat = materials::FlatFrame::new(self, &buffers, &frame.passes);
        for (index_pass, pass) in frame.passes.iter().enumerate() {
            if pass.inherited {
                continue;
            }
            let clear = if index_pass + 1 == pass_count {
                clear
            } else {
                wgpu::Color::TRANSPARENT
            };
            let Some([width, height]) = pass.depth else {
                let kind = if pass.draws.iter().any(Draw::reads_backdrop) {
                    scratch::Kind::Multisample
                } else {
                    scratch::Kind::TransientMultisample
                };
                let msaa = self
                    .scratch
                    .target(&self.device, self.format, kind, pass.size, 0);
                flat.render(&mut encoder, index_pass, &msaa.view, clear, None, 0);
                continue;
            };
            let translucent = pass
                .draws
                .iter()
                .any(|draw| draw.coverage() != Coverage::Opaque);
            let (msaa_kind, depth_kind) = if translucent {
                (scratch::Kind::Multisample, scratch::Kind::Depth)
            } else {
                (
                    scratch::Kind::TransientMultisample,
                    scratch::Kind::TransientDepth,
                )
            };
            let msaa = self
                .scratch
                .target(&self.device, self.format, msaa_kind, pass.size, 0);
            let depth = self
                .scratch
                .target(&self.device, self.format, depth_kind, pass.size, 0);
            let spatial_pipeline = self.spatial_pipeline.get_or_init(|| {
                self.scene_pipeline(
                    geometry_bindings::SPATIAL_OPAQUE_ENTRY,
                    Some(depth_state(true)),
                    &[Some(color_target(self.format))],
                )
            });
            {
                let mut gpu_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Ika layer"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &msaa.view,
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
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &depth.view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.),
                            store: if translucent {
                                wgpu::StoreOp::Store
                            } else {
                                wgpu::StoreOp::Discard
                            },
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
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
                    let mut gpu_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Ika translucent geometry"),
                        color_attachments: &layer.attachments(),
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &depth.view,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Discard,
                            }),
                            stencil_ops: None,
                        }),
                        ..Default::default()
                    });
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
                    &mut encoder,
                    &layer,
                    &msaa.view,
                    &pass.target,
                    [width, height],
                );
            }
            self.apply_filter(&mut encoder, pass);
        }
        Ok(encoder)
    }

    fn check_dimensions(&self, size: [u32; 2]) -> Result<(), String> {
        let max_texture = self.device.limits().max_texture_dimension_2d;
        if size.iter().any(|&side| side == 0 || side > max_texture) {
            return Err(format!(
                "WebGPU output dimensions must be between 1 and {max_texture}"
            ));
        }
        Ok(())
    }

    fn apply_filter(&self, encoder: &mut wgpu::CommandEncoder, pass: &Pass) {
        if let Some((effect, output)) = &pass.filter {
            self.pixel_pipeline
                .get_or_init(|| ika_compositing::PixelPipeline::new(&self.device, self.format))
                .apply(&self.device, encoder, *effect, &pass.target, output);
        }
    }

    pub fn copy_frame(
        &mut self,
        size: [u32; 2],
        commands: &[impl DrawCommand],
        clear: wgpu::Color,
    ) -> Result<(RgbaReadback, Option<wgpu::SubmissionIndex>), String> {
        self.copy_frame_with_background(size, commands, clear, None)
    }

    pub(crate) fn copy_frame_with_background(
        &mut self,
        size: [u32; 2],
        commands: &[impl DrawCommand],
        clear: wgpu::Color,
        background: Option<&[u8]>,
    ) -> Result<(RgbaReadback, Option<wgpu::SubmissionIndex>), String> {
        if self.format != RGBA {
            return Err("RGBA readback requires an RGBA8 WebGPU renderer".into());
        }
        self.check_dimensions(size)?;
        let target =
            self.scratch
                .target(&self.device, self.format, scratch::Kind::Readback, size, 0);
        let background = background
            .map(|pixels| {
                if Some(pixels.len())
                    != (size[0] as usize)
                        .checked_mul(size[1] as usize)
                        .and_then(|area| area.checked_mul(4))
                {
                    return Err("Ika backdrop dimensions do not match its RGBA pixels");
                }
                Ok(image_view(&self.device, &self.queue, size, pixels, RGBA))
            })
            .transpose()?;
        let mut encoder = self.encode(
            Region::full(size),
            commands,
            &target.view,
            clear,
            background.as_ref(),
        )?;
        let readback = match RgbaReadback::copy(&self.device, &mut encoder, &target.texture) {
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

    fn collect(
        &mut self,
        commands: &[impl DrawCommand],
        region: Region,
        uses_backdrop: bool,
        frame: &mut FrameData,
        draws: &mut Vec<Draw>,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(), String> {
        for command in commands {
            let mut command = command.draw_command();
            let mut mixer = None;
            if let Command::Layer {
                depth: false,
                commands: [child],
                opacity,
                region: child_region,
                effect: LayerEffect::Pixel(ika_compositing::PixelEffect::ChannelMixer {
                    red,
                    green,
                    blue,
                }),
            } = &command
                && matches!(self.format, RGBA | wgpu::TextureFormat::Bgra8Unorm)
                // These matrices commute with multisample resolve without clamping.
                && [red, green, blue].into_iter().all(|row| {
                    row.iter().all(|&value| value >= 0.)
                        && row.iter().map(|&value| f64::from(value)).sum::<f64>() <= 1.
                })
            {
                let child = child.draw_command();
                if let Command::Draw {
                    geometry,
                    projection: None,
                    image: Some(image),
                } = &child
                    && image.has_normalized_color()
                    && geometry.depth.is_none()
                    && (0. ..=1.).contains(&geometry.opacity)
                    && quad_fits_layer(geometry, *child_region, region)
                {
                    // A single textured quad can be cropped and graded as it is drawn.
                    mixer = Some((*red, *green, *blue, *opacity));
                    command = child;
                }
            }
            match command {
                Command::Replay(commands) => {
                    self.collect(commands, region, uses_backdrop, frame, draws, encoder)?
                }
                Command::Canvas(list) => {
                    self.collect(list.items(), region, uses_backdrop, frame, draws, encoder)?
                }
                Command::Draw {
                    geometry,
                    projection,
                    image,
                } => {
                    let push = |frame: &mut FrameData, mode, uv| -> Result<_, String> {
                        let indices = frame.push(geometry, projection, region, mode, uv)?;
                        if let Some((red, green, blue, opacity)) = mixer {
                            let paint = frame.paints.last_mut().expect("textured quad paint");
                            paint.image[3] = 1;
                            for axis in 0..3 {
                                paint.projection[axis] = [red[axis], green[axis], blue[axis], 0.];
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
                                let module = slang_shader(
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
                            self.image(revision, size, pixels, false, sampling)?,
                            sampling.mode() | (u32::from(premultiplied) << 8),
                            None,
                        ),
                        Some(Image::Texture {
                            view,
                            sampling,
                            premultiplied,
                        }) => (
                            Arc::new(bind_image(
                                &self.device,
                                &self.image_layout,
                                self.image_sampler(sampling),
                                view,
                            )),
                            sampling.mode() | (u32::from(premultiplied) << 8),
                            None,
                        ),
                        Some(Image::Input(id)) => (
                            self.input_textures
                                .get(&id)
                                .cloned()
                                .ok_or("Ika render input was not imported")?,
                            ImageSampling::Linear.mode(),
                            None,
                        ),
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
                        Some(Image::AlphaPattern {
                            revision,
                            size,
                            pixels,
                            uv,
                        }) => (
                            self.image(revision, size, pixels, true, ImageSampling::Nearest)?,
                            3,
                            Some(uv),
                        ),
                        Some(Image::Shader { identity, shader }) => {
                            let slot = frame.shader_images.len();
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
                    let coverage = if mode == 3 && geometry.depth.is_some() {
                        Coverage::Mixed
                    } else {
                        Coverage::from_primitive(geometry)
                    };
                    append_draw(draws, indices, image, coverage);
                }
                Command::Mesh { geometry, mesh } => {
                    let draw = frame.push_paint(geometry, Some(&mesh.projection), region, 0);
                    let paint = &mut frame.paints[draw as usize];
                    [paint.radial[0], paint.radial[1], paint.depth] = mesh.camera;
                    let vertices = mesh
                        .projection
                        .positions
                        .iter()
                        .zip(mesh.projection.normals)
                        .map(|(&position, &normal)| Vertex {
                            position,
                            local: [0.; 2],
                            uv: [0.; 2],
                            draw,
                            normal: pack_normal(normal),
                        });
                    let indices = frame.mesh(vertices, mesh.indices)?;
                    let textures = mesh
                        .textures
                        .into_iter()
                        .map(|texture| {
                            let (pixels, format) = match texture.pixels {
                                MeshPixels::Srgb8(pixels) => {
                                    (pixels, wgpu::TextureFormat::Rgba8UnormSrgb)
                                }
                                MeshPixels::Linear16(pixels) => {
                                    (pixels, wgpu::TextureFormat::Rgba16Float)
                                }
                            };
                            self.cached_image(texture.revision, texture.size, pixels, format)
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    let mut program = self.meshes.prepare(
                        &self.device,
                        &self.scene_layout,
                        self.format,
                        [mesh.vertex, mesh.fragment],
                        &textures,
                        mesh.opaque && geometry.opacity >= 1. && !has_rounded_clip(geometry),
                    )?;
                    if let Some(generator) = mesh.generator {
                        program.generated =
                            Some(
                                self.meshes
                                    .generate(&self.device, encoder, generator, draw)?,
                            );
                    }
                    draws.push(Draw {
                        indices,
                        kind: DrawKind::Mesh(program),
                    });
                }
                Command::Stroke { geometry, stroke } => {
                    if stroke.points.len() < 2 {
                        continue;
                    }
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
                    let key = (identity, sampling);
                    let retained = matches!(
                        sampling,
                        TileSampling::Retained
                            | TileSampling::RetainedMask
                            | TileSampling::RetainedLinear
                    );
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
                                return Err("Ika retained surfaces exceed the frame budget".into());
                            }
                        } else {
                            frame.tile_pixels = frame.tile_pixels.saturating_add(area);
                        }
                        if frame.tile_pixels > TileSampling::FRAME_PIXEL_LIMIT {
                            return Err(
                                "Ika vector tiles exceed the 16-megapixel frame budget".into()
                            );
                        }
                        let tile = Region {
                            origin: [0; 2],
                            size,
                        };
                        let retain = retained
                            || matches!(
                                sampling,
                                TileSampling::CachedResolve4x | TileSampling::CachedMask4x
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
                        let (_, view) = self.collect_layer(
                            commands,
                            tile,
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
                            Arc::new(bind_image(&self.device, &self.image_layout, sampler, &view))
                        };
                        let bytes = area * self.format.block_copy_size(None).unwrap_or(4) as usize;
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
                        TileSampling::Retained => ImageSampling::Nearest.mode() | (1 << 8),
                        TileSampling::RetainedLinear => ImageSampling::Linear.mode() | (1 << 8),
                        TileSampling::CachedMask4x => 7,
                        TileSampling::RetainedMask => 8,
                        TileSampling::Resolve4x | TileSampling::CachedResolve4x => 6,
                        TileSampling::Repeat | TileSampling::Resolve2x => 2,
                    };
                    let indices = frame.push(geometry, None, region, mode, uv)?;
                    append_draw(draws, indices, image, Coverage::Translucent);
                }
                Command::Material { geometry, material } => {
                    let indices = frame.push(geometry, None, region, 1, None)?;
                    let prepared = self.materials.prepare(
                        &self.device,
                        self.format,
                        material,
                        geometry,
                        region,
                    )?;
                    draws.push(Draw {
                        indices,
                        kind: DrawKind::Material(Box::new(prepared)),
                    });
                }
                Command::Layer {
                    depth,
                    commands,
                    opacity,
                    region: child_region,
                    effect,
                } => {
                    let inherited = (effect.is_normal() || matches!(effect, LayerEffect::Pixel(_)))
                        && uses_backdrop
                        && commands.iter().any(DrawCommand::reads_backdrop);
                    // Preserve the entire parent sampling domain, including
                    // the pixels outside the group's output rectangle.
                    let child_target = if inherited {
                        self.check_dimensions(child_region.size)?;
                        region
                    } else if depth && effect.is_normal() {
                        self.check_dimensions(child_region.size)?;
                        // Camera motion changes the tight crop constantly. Bucket the
                        // attachments, then retain the exact crop for scissoring and UVs.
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
                    let (pass, mut view) = self.collect_layer(
                        commands,
                        child_target,
                        LayerOptions {
                            inherited,
                            depth: depth.then_some(child_region.size),
                            ..Default::default()
                        },
                        frame,
                        encoder,
                    )?;
                    if let LayerEffect::Pixel(effect) = effect {
                        effect.validate()?;
                        view = self
                            .scratch
                            .target(
                                &self.device,
                                self.format,
                                scratch::Kind::FilteredLayer,
                                child_target.size,
                                pass,
                            )
                            .view
                            .clone();
                        frame.passes[pass].filter = Some((effect, view.clone()));
                    } else if !effect.is_normal() {
                        let prepared = self.materials.prepare_layer(
                            &self.device,
                            self.format,
                            region.size,
                            &effect,
                            opacity,
                            (child_target.origin, view),
                        )?;
                        draws.push(Draw {
                            indices: frame.composite(1., region, child_region, child_target)?,
                            kind: DrawKind::Material(Box::new(prepared)),
                        });
                        continue;
                    }
                    let image = Arc::new(bind_image(
                        &self.device,
                        &self.image_layout,
                        &self.sampler,
                        &view,
                    ));
                    if inherited {
                        draws.push(Draw {
                            indices: frame.composite(1., region, child_region, child_target)?,
                            kind: DrawKind::BackdropLayer {
                                pass,
                                seed: frame.composite(1., region, region, region)?,
                                texture: image,
                                opacity,
                            },
                        });
                    } else {
                        append_draw(
                            draws,
                            frame.composite(opacity, region, child_region, child_target)?,
                            image,
                            Coverage::Opaque,
                        );
                    }
                }
            }
        }
        Ok(())
    }

    fn collect_layer(
        &mut self,
        commands: &[impl DrawCommand],
        target: Region,
        LayerOptions {
            inherited,
            depth,
            retain,
            reuse,
        }: LayerOptions,
        frame: &mut FrameData,
        encoder: &mut wgpu::CommandEncoder,
    ) -> Result<(usize, wgpu::TextureView), String> {
        self.check_dimensions(target.size)?;
        let mut draws = Vec::new();
        self.collect(commands, target, inherited, frame, &mut draws, encoder)?;
        if depth.is_none()
            && draws
                .iter()
                .any(|draw| matches!(draw.kind, DrawKind::Stroke { .. } | DrawKind::Mesh(_)))
        {
            return Err("programmable meshes and retained strokes require a depth layer".into());
        }
        #[cfg(target_arch = "wasm32")]
        if depth.is_some()
            && draws
                .iter()
                .any(|draw| matches!(draw.kind, DrawKind::External { .. }))
        {
            return Err("external video requires a 2D layer".into());
        }
        if depth.is_some() && (inherited || draws.iter().any(|draw| draw.material().is_some())) {
            return Err("surface materials require a 2D layer".into());
        }
        let pass = frame.passes.len();
        let view = if let Some(view) = reuse {
            view
        } else if retain {
            texture_2d(
                &self.device,
                "Ika retained display list",
                target.size,
                self.format,
                1,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            )
            .create_view(&Default::default())
        } else {
            self.scratch
                .target(
                    &self.device,
                    self.format,
                    scratch::Kind::ResolvedLayer,
                    target.size,
                    pass,
                )
                .view
                .clone()
        };
        frame.passes.push(Pass {
            depth,
            inherited,
            size: target.size,
            draws,
            target: view.clone(),
            filter: None,
        });
        Ok((pass, view))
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

    fn image(
        &mut self,
        revision: u64,
        size: [u32; 2],
        pixels: &[u8],
        repeat: bool,
        sampling: ImageSampling,
    ) -> Result<Arc<wgpu::BindGroup>, String> {
        let format = if repeat {
            wgpu::TextureFormat::R8Unorm
        } else {
            RGBA
        };
        let image = self.cached_image(revision, size, pixels, format)?;
        Ok(self.image_binding(&image, repeat, sampling))
    }

    fn image_binding(
        &self,
        image: &CachedImage,
        repeat: bool,
        sampling: ImageSampling,
    ) -> Arc<wgpu::BindGroup> {
        let binding = image.bindings[sampling as usize].get_or_init(|| {
            Arc::new(bind_image(
                &self.device,
                &self.image_layout,
                if repeat {
                    &self.repeat_sampler
                } else {
                    self.image_sampler(sampling)
                },
                &image.view,
            ))
        });
        binding.clone()
    }

    fn cached_image(
        &mut self,
        revision: u64,
        size: [u32; 2],
        pixels: &[u8],
        format: wgpu::TextureFormat,
    ) -> Result<Arc<CachedImage>, String> {
        let key = (revision, format);
        if let Some(cached) = self.images.get(&key) {
            return Ok(cached);
        }
        self.check_dimensions(size)?;
        let pixel_bytes = (size[0] as usize)
            .checked_mul(size[1] as usize)
            .and_then(|count| count.checked_mul(image_block_size(format) as usize));
        if pixel_bytes != Some(pixels.len()) {
            return Err("image pixels do not match its dimensions".into());
        }
        let image = Arc::new(CachedImage {
            view: image_view(&self.device, &self.queue, size, pixels, format),
            bindings: Default::default(),
        });
        self.images.insert(key, image.clone(), pixels.len());
        Ok(image)
    }

    fn stroke_buffer(&mut self, points: &Arc<Vec<[f64; 3]>>) -> Result<Arc<CachedStroke>, String> {
        let key = Arc::as_ptr(points) as usize;
        if let Some(path) = self.strokes.get(&key) {
            return Ok(path);
        }
        let bytes = std::mem::size_of::<[[f32; 3]; 2]>() * points.len();
        if bytes as u64 > self.device.limits().max_buffer_size {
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
        let path = Arc::new(CachedStroke {
            // Keep the allocation identity reserved for the lifetime of this cache entry.
            _points: Arc::downgrade(points),
            segments: self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Ika retained stroke segments"),
                    contents: bytemuck::cast_slice(&segments),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
        });
        self.strokes.insert(key, path.clone(), bytes);
        Ok(path)
    }

    /// Submit a small offscreen draw for any material the device has not used.
    pub fn prepare_material_pipelines(
        &mut self,
        materials: impl IntoIterator<Item = Material<'static>>,
    ) -> Result<bool, String> {
        let size = [1, 1];
        let bounds = ika_2d::rect([0., 0., 1., 1.]);
        let mut canvas = None;
        for material in materials {
            if self.materials.needs_preparation(material) {
                canvas
                    .get_or_insert_with(|| crate::canvas::Canvas::new(size))
                    .material(bounds, ika_2d::Corners::Round(0.), material);
            }
        }
        let Some(canvas) = canvas else {
            return Ok(false);
        };
        let target = texture_2d(
            &self.device,
            "Ika material preparation",
            size,
            self.format,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        canvas.render(
            self,
            &target.create_view(&Default::default()),
            panko::Color::TRANSPARENT,
        )?;
        Ok(true)
    }

    fn prepare_strokes(&mut self) {
        self.stroke_pipeline.get_or_insert_with(|| {
            let shader = slang_shader(
                &self.device,
                "Ika retained strokes",
                include_str!(concat!(env!("OUT_DIR"), "/stroke.wgsl")),
            );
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
    wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        write_mask: wgpu::ColorWrites::ALL,
    }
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

struct FrameTarget<'a> {
    view: &'a wgpu::TextureView,
    clear: wgpu::Color,
    background: Option<&'a wgpu::TextureView>,
}

struct FrameBuffers<'a> {
    vertex: &'a wgpu::Buffer,
    index: &'a wgpu::Buffer,
    bindings: &'a wgpu::BindGroup,
}

impl FrameBuffers<'_> {
    fn bind(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline) {
        pass.set_pipeline(pipeline);
        self.bind_buffers(pass);
    }

    fn bind_buffers(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_bind_group(geometry_bindings::DRAWS_GROUP, self.bindings, &[]);
        pass.set_vertex_buffer(0, self.vertex.slice(..));
        pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint32);
    }

    fn draw<'a>(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        draws: impl Iterator<Item = &'a Draw>,
        stroke: Option<(&wgpu::RenderPipeline, &wgpu::BindGroup)>,
        translucent: bool,
    ) {
        self.bind_buffers(pass);
        let mut stroke_bound = false;
        let mut geometry_bound = false;
        for draw in draws {
            if stroke_bound && !matches!(draw.kind, DrawKind::Stroke { .. }) {
                pass.set_vertex_buffer(0, self.vertex.slice(..));
                stroke_bound = false;
            }
            match &draw.kind {
                #[cfg(target_arch = "wasm32")]
                DrawKind::External {
                    image,
                    pipeline: video,
                } => {
                    pass.set_pipeline(video);
                    pass.set_bind_group(geometry_bindings::IMAGE_GROUP, image, &[]);
                    pass.draw_indexed(draw.indices.clone(), 0, 0..1);
                    geometry_bound = false;
                }
                DrawKind::Geometry { texture, .. } => {
                    if !geometry_bound {
                        pass.set_pipeline(pipeline);
                        geometry_bound = true;
                    }
                    pass.set_bind_group(geometry_bindings::IMAGE_GROUP, &**texture, &[]);
                    pass.draw_indexed(draw.indices.clone(), 0, 0..1);
                }
                DrawKind::Stroke { path, points } => {
                    let (pipeline, white) =
                        stroke.expect("retained strokes use the opaque depth pass");
                    if !stroke_bound {
                        pass.set_pipeline(pipeline);
                        pass.set_bind_group(geometry_bindings::IMAGE_GROUP, white, &[]);
                        stroke_bound = true;
                        geometry_bound = false;
                    }
                    pass.set_vertex_buffer(0, path.segments.slice(..));
                    pass.draw(draw.indices.clone(), 0..*points);
                }
                DrawKind::Mesh(mesh) => {
                    mesh.bind(pass, translucent);
                    if let Some(generated) = &mesh.generated {
                        pass.set_vertex_buffer(0, generated.vertices.slice(..));
                        pass.set_index_buffer(
                            generated.indices.slice(..),
                            wgpu::IndexFormat::Uint32,
                        );
                        pass.draw_indexed_indirect(&generated.indirect, 0);
                        pass.set_vertex_buffer(0, self.vertex.slice(..));
                        pass.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint32);
                    } else {
                        pass.draw_indexed(draw.indices.clone(), 0, 0..1);
                    }
                    geometry_bound = false;
                }
                _ => unreachable!("material must bind its own pipeline"),
            }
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
        && let DrawKind::Geometry {
            texture: previous,
            coverage: previous_coverage,
        } = &last.kind
        && Arc::ptr_eq(previous, &texture)
        && last.indices.end == indices.start
        && *previous_coverage == coverage
    {
        last.indices.end = indices.end;
    } else {
        draws.push(Draw {
            indices,
            kind: DrawKind::Geometry { texture, coverage },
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
    let image_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Ika image layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: geometry_bindings::IMAGE_BINDING,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: image_type,
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: geometry_bindings::IMAGE_SAMPLER_BINDING,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Ika WebGPU layout"),
        bind_group_layouts: &[Some(scene_layout), Some(&image_layout)],
        immediate_size: 0,
    });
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

fn geometry_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    (vertex, entry): (&str, &str),
    vertex_layout: wgpu::VertexBufferLayout<'_>,
    depth: Option<wgpu::DepthStencilState>,
    targets: &[Option<wgpu::ColorTargetState>],
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(entry),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vertex),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_layout)],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets,
        }),
        primitive: Default::default(),
        depth_stencil: depth,
        multisample: wgpu::MultisampleState {
            count: SAMPLES,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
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
        let origin = Vec2::from_array(region.origin.map(|v| v as f32));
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
        let origin = Vec2::from_array(region.origin.map(|value| value as f32));
        let viewport = Vec2::from_array(region.size.map(|value| value as f32));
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
                    position: face
                        .as_ref()
                        .map_or([point.x * 2. - 1., 1. - point.y * 2., 0.], |face| {
                            face.positions[index]
                        }),
                    local,
                    uv: if let Some(uv) = uv_transform {
                        uv.transform_point2(Vec2::from_array(local)).to_array()
                    } else if mode == 0 {
                        [0.; 2]
                    } else {
                        [
                            (local[0] - bounds.min.x) / bounds.width(),
                            (local[1] - bounds.min.y) / bounds.height(),
                        ]
                    },
                    draw,
                    normal: face
                        .as_ref()
                        .and_then(|face| face.normals.get(index))
                        .map_or([0; 4], |&normal| pack_normal(normal)),
                }
            });
        self.mesh(vertices, &primitive.mesh.indices)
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
        let origin = Vec2::from_array(region.origin.map(|value| value as f32));
        let viewport = Vec2::from_array(region.size.map(|value| value as f32));
        let clips = self.clips.len() as u32;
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
                [x.x, y.x, offset.x * face.weight_z, offset.x],
                [x.y, y.y, offset.y * face.weight_z, offset.y],
                [0., 0., face.clip_depth[0], face.clip_depth[1]],
                [0., 0., face.weight_z, 1.],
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
            clips: [clips, self.clips.len() as u32],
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

    fn image_quad(
        &mut self,
        opacity: f32,
        place: impl Fn(Vec2) -> (Vec2, Vec2),
    ) -> Result<Range<u32>, String> {
        let draw = self.paints.len() as u32;
        self.paints.push(Paint {
            axis_opacity: [0., 0., 0., opacity],
            image: [2, 0, 0, 0],
            ..Paint::zeroed()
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

fn quad_fits_layer(geometry: &Geometry, layer: Region, target: Region) -> bool {
    let &[[left, top], [right, y], [x, bottom], [u, v]] = geometry.mesh.vertices.as_slice() else {
        return false;
    };
    if geometry.mesh.indices != [0, 1, 2, 2, 3, 0]
        || [right, top, left, bottom] != [x, y, u, v]
        || left >= right
        || top >= bottom
        || layer.size.contains(&0)
    {
        return false;
    }
    let layer_min = Vec2::from_array(layer.origin.map(|value| value as f32));
    let layer_max = layer_min + Vec2::from_array(layer.size.map(|value| value as f32));
    let target_min = Vec2::from_array(target.origin.map(|value| value as f32));
    let target_max = target_min + Vec2::from_array(target.size.map(|value| value as f32));
    geometry.mesh.vertices.iter().all(|&point| {
        let point = geometry
            .transform
            .transform_point2(Vec2::from_array(point))
            .clamp(target_min, target_max);
        point.cmpge(layer_min).all() && point.cmple(layer_max).all()
    })
}

fn region_uv(parent: Region, child: Region, uv: Vec2) -> Vec2 {
    let vector = |point: [u32; 2]| Vec2::from_array(point.map(|value| value as f32));
    (vector(child.origin) + uv * vector(child.size) - vector(parent.origin)) / vector(parent.size)
}

fn image_block_size(format: wgpu::TextureFormat) -> u32 {
    format
        .block_copy_size(None)
        .expect("uncompressed image texture format")
}

fn image_view(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    size: [u32; 2],
    pixels: &[u8],
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    let image = texture_2d(
        device,
        "Ika bitmap",
        size,
        format,
        1,
        wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
    );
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
    image.create_view(&Default::default())
}

fn bind_image(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    bind_resource(
        device,
        layout,
        sampler,
        wgpu::BindingResource::TextureView(view),
    )
}

fn bind_resource(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    resource: wgpu::BindingResource<'_>,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Ika image"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: geometry_bindings::IMAGE_BINDING,
                resource,
            },
            wgpu::BindGroupEntry {
                binding: geometry_bindings::IMAGE_SAMPLER_BINDING,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

mod scratch;
mod shader;
mod transparency;

mod upload;
