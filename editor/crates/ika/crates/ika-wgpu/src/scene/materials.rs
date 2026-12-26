//! Composable WGSL surfaces for 2D geometry.
//!
//! Implement `fn material(input: SurfaceInput) -> vec4f` and return straight
//! RGBA. `input.uv` is normalized to the shape bounds, `input.local` and
//! `input.bounds` use its logical coordinates, and `input.pixel` uses the
//! current compositing layer's top-left pixel origin. `param(index)` reads
//! four input vectors. `backdrop(pixel)` samples the already-composited layer
//! as premultiplied RGBA. `frosted_backdrop(pixel)` applies an optional Gaussian
//! prefilter. Both return transparent if backdrop sampling is off.

use super::*;
use crate::gpu;
use crate::shaders::backdrop_blur as blur_bindings;
use crate::shaders::builtin_materials::{
    ALL as BUILTIN_SHADERS, COLOR_WHEEL, COUNT as BUILTIN_COUNT, EGGSHELL, GLASS, HATCHES, LAYER,
    MARBLE, PAPER, RIPPLE, STRETCH, WHEEL_ARC,
};
pub(crate) use crate::shaders::builtin_materials::{SHADOW, WAVEFORM};
use crate::shaders::material_layer::{self as bindings, SurfaceUniforms};
use shrimply_resource_pipeline::fingerprint::digest_bytes;
use std::sync::OnceLock;
use wgpu::{BufferBindingType, ShaderStages};

mod presets;
pub use presets::{
    ColorWheel, EdgePocket, Eggshell, Glass, Hatches, Marble, Paper, Popover, Ripple, WheelArc,
};

pub(super) const SHADER_LIMIT: usize = 64 * 1024;
const UNIFORM_BYTES: usize = std::mem::size_of::<SurfaceUniforms>();
const SURFACE_ADAPTER: &str = include_str!(concat!(env!("OUT_DIR"), "/surface_adapter.wgsl"));
include!(concat!(env!("OUT_DIR"), "/surface_adapter_layout.rs"));

const _: () = assert!(
    bindings::SURFACE_GROUP == 1
        && bindings::IMAGE_GROUP == 1
        && bindings::IMAGE_SAMPLER_GROUP == 1
        && bindings::IKA_SURFACE_LAYER_GROUP == 1
        && bindings::LAYER_VALUES_GROUP == 1
        && blur_bindings::SOURCE_GROUP == 0
        && blur_bindings::SOURCE_SAMPLER_GROUP == 0
        && blur_bindings::BLUR_INPUT_GROUP == 0
        && blur_bindings::SOURCE_BINDING == bindings::IMAGE_BINDING
        && blur_bindings::SOURCE_SAMPLER_BINDING == bindings::IMAGE_SAMPLER_BINDING
        && blur_bindings::BLUR_INPUT_BINDING == bindings::SURFACE_BINDING
        && std::mem::size_of::<blur_bindings::BlurUniforms>() == UNIFORM_BYTES
        && std::mem::offset_of!(blur_bindings::BlurUniforms, viewport)
            == std::mem::offset_of!(SurfaceUniforms, viewport)
);

struct BlurPlan {
    size: [u32; 2],
    sigma: f32,
    sigma_rem: f32,
    uv_bounds: [f32; 4],
    scissors: [[u32; 4]; 2],
    shift: u32,
    downsample_steps: usize,
    down_stages: [u32; 2],
    down_sizes: [[u32; 2]; 2],
    down_scissors: [[u32; 4]; 2],
}

impl BlurPlan {
    fn overlap_scissor(&self) -> [u32; 4] {
        if self.downsample_steps > 0 {
            self.down_scissors[self.downsample_steps - 1]
        } else {
            self.scissors[0]
        }
    }
}

pub(super) fn geometry_screen_rect(geometry: &Geometry, region: Region) -> [u32; 4] {
    let origin = gpu::u32_vec2(region.origin);
    let points = gpu::transformed_corners(geometry.bounds, geometry.transform).map(|p| p - origin);
    screen_rect(points, 1., region.size)
}

/// Conservatively computes the screen-space interior rectangle guaranteed to be
/// 100% opaquely covered by an axis-aligned solid quad (after all clips and
/// corner rounding), or `[0; 4]` if smaller than 64x64 or rotated/excluded.
pub(super) fn opaque_interior_rect(geometry: &Geometry, region: Region) -> [u32; 4] {
    let &[[left, top], [right, y], [x, bottom], [u, v]] = geometry.mesh.vertices.as_slice() else {
        return [0; 4];
    };
    if geometry.mesh.indices != gpu::QUAD_INDICES
        || [right, top, left, bottom] != [x, y, u, v]
        || left > geometry.bounds.min.x
        || right < geometry.bounds.max.x
        || top > geometry.bounds.min.y
        || bottom < geometry.bounds.max.y
    {
        return [0; 4];
    }
    let m = geometry.transform.matrix2;
    if m.x_axis.y != 0. || m.y_axis.x != 0. || m.x_axis.x <= 0. || m.y_axis.y <= 0. {
        return [0; 4];
    }
    let origin = gpu::u32_vec2(region.origin);
    let limit = gpu::u32_vec2(region.size);
    let safe_lo = |v: Vec2| {
        Vec2::new(
            if v.x <= 0. { 0. } else { (v.x + 1.).ceil() },
            if v.y <= 0. { 0. } else { (v.y + 1.).ceil() },
        )
    };
    let safe_hi = |v: Vec2| {
        Vec2::new(
            if v.x >= limit.x {
                limit.x
            } else {
                (v.x - 1.).floor()
            },
            if v.y >= limit.y {
                limit.y
            } else {
                (v.y - 1.).floor()
            },
        )
    };
    let mut lo = safe_lo(
        geometry
            .transform
            .transform_point2(Vec2::new(geometry.bounds.min.x, geometry.bounds.min.y))
            - origin,
    );
    let mut hi = safe_hi(
        geometry
            .transform
            .transform_point2(Vec2::new(geometry.bounds.max.x, geometry.bounds.max.y))
            - origin,
    );
    for clip in geometry.clips.iter() {
        if clip.exclude {
            return [0; 4];
        }
        let cm = clip.inverse.matrix2;
        if cm.x_axis.y != 0. || cm.y_axis.x != 0. || cm.x_axis.x <= 0. || cm.y_axis.y <= 0. {
            return [0; 4];
        }
        let sx = cm.x_axis.x.recip();
        let sy = cm.y_axis.y.recip();
        let to_screen = |p: Vec2| {
            Vec2::new(
                (p.x - clip.inverse.translation.x) * sx,
                (p.y - clip.inverse.translation.y) * sy,
            ) - origin
        };
        let radius = clip.corners.fitted_radius(clip.bounds);
        let full_lo = safe_lo(to_screen(Vec2::new(clip.bounds.min.x, clip.bounds.min.y)));
        let full_hi = safe_hi(to_screen(Vec2::new(clip.bounds.max.x, clip.bounds.max.y)));
        if radius > 0. {
            // A rounded rectangle's exact opaque interior contains both its
            // full-width middle band (inset only vertically by radius) and its
            // full-height middle band (inset only horizontally by radius).
            let r_lo = safe_lo(to_screen(Vec2::new(
                clip.bounds.min.x + radius,
                clip.bounds.min.y + radius,
            )));
            let r_hi = safe_hi(to_screen(Vec2::new(
                clip.bounds.max.x - radius,
                clip.bounds.max.y - radius,
            )));
            let h_lo = lo.max(Vec2::new(full_lo.x, r_lo.y));
            let h_hi = hi.min(Vec2::new(full_hi.x, r_hi.y));
            let v_lo = lo.max(Vec2::new(r_lo.x, full_lo.y));
            let v_hi = hi.min(Vec2::new(r_hi.x, full_hi.y));
            let h_area = (h_hi.x - h_lo.x).max(0.) * (h_hi.y - h_lo.y).max(0.);
            let v_area = (v_hi.x - v_lo.x).max(0.) * (v_hi.y - v_lo.y).max(0.);
            if h_area >= v_area {
                lo = h_lo;
                hi = h_hi;
            } else {
                lo = v_lo;
                hi = v_hi;
            }
        } else {
            lo = lo.max(full_lo);
            hi = hi.min(full_hi);
        }
    }
    let lo = lo.clamp(Vec2::ZERO, limit);
    let hi = hi.clamp(Vec2::ZERO, limit);
    let w = (hi.x - lo.x).max(0.) as u32;
    let h = (hi.y - lo.y).max(0.) as u32;
    if w >= 64 && h >= 64 {
        [lo.x as u32, lo.y as u32, w, h]
    } else {
        [0; 4]
    }
}

fn screen_rect(points: [Vec2; 4], pad: f32, region_size: [u32; 2]) -> [u32; 4] {
    let limit = gpu::u32_vec2(region_size);
    let pad = Vec2::splat(pad.max(0.));
    let min = points.into_iter().reduce(Vec2::min).unwrap_or(Vec2::ZERO) - pad;
    let max = points.into_iter().reduce(Vec2::max).unwrap_or(Vec2::ZERO) + pad;
    let lo = min.floor().clamp(Vec2::ZERO, limit);
    let hi = max.ceil().clamp(Vec2::ZERO, limit);
    [
        lo.x as u32,
        lo.y as u32,
        (hi.x - lo.x) as u32,
        (hi.y - lo.y) as u32,
    ]
}

pub(super) fn region_rect_in_pass(parent: Region, child: Region, pad: u32) -> [u32; 4] {
    let x0 = child.origin[0]
        .saturating_sub(parent.origin[0])
        .saturating_sub(pad)
        .min(parent.size[0]);
    let y0 = child.origin[1]
        .saturating_sub(parent.origin[1])
        .saturating_sub(pad)
        .min(parent.size[1]);
    let x1 = child.origin[0]
        .saturating_add(child.size[0])
        .saturating_sub(parent.origin[0])
        .saturating_add(pad)
        .min(parent.size[0]);
    let y1 = child.origin[1]
        .saturating_add(child.size[1])
        .saturating_sub(parent.origin[1])
        .saturating_add(pad)
        .min(parent.size[1]);
    [x0, y0, x1.saturating_sub(x0), y1.saturating_sub(y0)]
}

fn rects_overlap(a: [u32; 4], b: [u32; 4]) -> bool {
    a[2] > 0
        && a[3] > 0
        && b[2] > 0
        && b[3] > 0
        && a[0] < b[0].saturating_add(b[2])
        && b[0] < a[0].saturating_add(a[2])
        && a[1] < b[1].saturating_add(b[3])
        && b[1] < a[1].saturating_add(a[3])
}

pub(super) fn rect_union(a: [u32; 4], b: [u32; 4]) -> [u32; 4] {
    if a[2] == 0 || a[3] == 0 {
        return b;
    }
    if b[2] == 0 || b[3] == 0 {
        return a;
    }
    let x0 = a[0].min(b[0]);
    let y0 = a[1].min(b[1]);
    let x1 = (a[0] + a[2]).max(b[0] + b[2]);
    let y1 = (a[1] + a[3]).max(b[1] + b[3]);
    [x0, y0, x1 - x0, y1 - y0]
}

fn rect_contained_in(inner: [u32; 4], outer: [u32; 4], margin: u32) -> bool {
    inner[2] > 0
        && inner[3] > 0
        && outer[2] > 0
        && outer[3] > 0
        && inner[0].saturating_add(margin) >= outer[0]
        && inner[1].saturating_add(margin) >= outer[1]
        && inner[0].saturating_add(inner[2])
            <= outer[0].saturating_add(outer[2]).saturating_add(margin)
        && inner[1].saturating_add(inner[3])
            <= outer[1].saturating_add(outer[3]).saturating_add(margin)
}

// Merge overlapping footprints while keeping disjoint regions (such as top and
// bottom bars) separate so untouched middle tiles are neither copied nor blurred.
fn footprints(rects: impl Iterator<Item = [u32; 4]>) -> Vec<[u32; 4]> {
    let mut merged: Vec<[u32; 4]> = Vec::new();
    for mut rect in rects.filter(|r| r[2] > 0 && r[3] > 0) {
        let mut i = 0;
        while i < merged.len() {
            if rects_overlap(merged[i], rect) {
                rect = rect_union(merged.swap_remove(i), rect);
                i = 0;
            } else {
                i += 1;
            }
        }
        merged.push(rect);
    }
    merged
}

fn blur_plan(
    points: [Vec2; 4],
    region_size: [u32; 2],
    sigma: f32,
    displacement: f32,
    uv_bounds: [f32; 4],
    variable: bool,
) -> Option<BlurPlan> {
    let size = gpu::u32_vec2(region_size);
    let pad = Vec2::splat(displacement.max(0.) + 2.);
    let min = points.into_iter().reduce(Vec2::min)? - pad;
    let max = points.into_iter().reduce(Vec2::max)? + pad;
    // Halve working resolution per axis while keeping working sigma >= 2 texels
    // (Nyquist alias-free, Skia SkBlurEngine rule), up to 1/8 resolution.
    let mut shift = 0usize;
    if !variable {
        while shift < 3 {
            let next_factor = 1u32 << (shift + 1);
            if sigma >= 2. * next_factor as f32
                && region_size[0] >= next_factor
                && region_size[1] >= next_factor
            {
                shift += 1;
            } else {
                break;
            }
        }
    }
    let factor = 1u32 << shift;
    let box_var = ((factor * factor - 1) as f32) / 12.;
    let sigma_rem = (sigma * sigma - box_var).max(0.).sqrt();
    // Collapse 4x reduction (shift >= 2) into a single 4-tap 4x4 box pass (stage 5).
    let (downsample_steps, divs, down_stages): (usize, [u32; 2], [u32; 2]) = match shift {
        0 => (0, [1, 1], [4, 4]),
        1 => (1, [2, 1], [4, 4]),
        2 => (1, [4, 1], [5, 4]),
        _ => (2, [4, 8], [5, 4]),
    };
    let mut down_sizes = [[0u32; 2]; 2];
    for k in 0..downsample_steps {
        let div = divs[k];
        down_sizes[k] = [region_size[0].div_ceil(div), region_size[1].div_ceil(div)];
    }
    let blur_size = if downsample_steps > 0 {
        down_sizes[downsample_steps - 1]
    } else {
        region_size
    };
    let scissor_for = |target_size: [u32; 2], pad: Vec2, extra: Vec2| {
        let bounds = gpu::u32_vec2(target_size);
        let scale = bounds / size;
        let lo = ((min - pad) * scale - extra)
            .floor()
            .clamp(Vec2::ZERO, bounds);
        let hi = ((max + pad) * scale + extra)
            .ceil()
            .clamp(Vec2::ZERO, bounds);
        [
            lo.x as u32,
            lo.y as u32,
            (hi.x - lo.x) as u32,
            (hi.y - lo.y) as u32,
        ]
    };
    let extra = if shift > 0 { Vec2::ONE } else { Vec2::ZERO };
    let vertical = scissor_for(blur_size, Vec2::ZERO, extra);
    if vertical[2] == 0 || vertical[3] == 0 {
        return None;
    }
    let support = (3. * sigma_rem).ceil();
    let pad_axis = support + (support / 24.).max(1.) + 4.;
    let horizontal = scissor_for(blur_size, Vec2::new(0., pad_axis), extra);
    let mut down_scissors = [[0u32; 4]; 2];
    for k in 0..downsample_steps {
        down_scissors[k] = scissor_for(down_sizes[k], Vec2::splat(pad_axis), Vec2::splat(2.));
    }
    Some(BlurPlan {
        size: blur_size,
        sigma,
        sigma_rem,
        uv_bounds,
        scissors: [horizontal, vertical],
        shift: shift as u32,
        downsample_steps,
        down_stages,
        down_sizes,
        down_scissors,
    })
}

fn flag(value: bool) -> f32 {
    f32::from(u8::from(value))
}

#[derive(Clone, Copy, Hash, Eq, PartialEq)]
#[repr(usize)]
pub(super) enum Output {
    Over = 0,
    Replace = 1,
    Add = 2,
    DestinationOut = 3,
    DestinationIn = 4,
}

impl Output {
    const COUNT: usize = 5;

    pub(super) fn for_surface(material: Material<'_>) -> Self {
        if material.backdrop.is_some() {
            Self::Replace
        } else {
            Self::Over
        }
    }

    fn blend(self) -> Option<wgpu::BlendState> {
        use wgpu::BlendFactor::{One, OneMinusSrcAlpha, SrcAlpha, Zero};
        match self {
            Self::Over => Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            Self::Replace => None,
            Self::Add => Some(gpu::uniform_blend(One, One)),
            Self::DestinationOut => Some(gpu::uniform_blend(Zero, OneMinusSrcAlpha)),
            Self::DestinationIn => Some(gpu::uniform_blend(Zero, SrcAlpha)),
        }
    }
}

pub(super) type BuiltinTable = [OnceLock<Arc<wgpu::RenderPipeline>>; BUILTIN_COUNT * Output::COUNT];

pub(super) fn builtin_index(source: &str) -> Option<usize> {
    BUILTIN_SHADERS.iter().rposition(|&&b| {
        source.len() == b.len() && (std::ptr::eq(source.as_ptr(), b.as_ptr()) || source == b)
    })
}

pub(super) fn builtin_slot(index: usize, output: Output) -> usize {
    index * Output::COUNT + output as usize
}

pub(super) fn compile_builtin(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    index: usize,
    output: Output,
) -> Result<wgpu::RenderPipeline, String> {
    compile_pipeline(device, layout, format, BUILTIN_SHADERS[index], output, true)
}

pub(super) fn get_builtin<'a>(
    table: &'a BuiltinTable,
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    index: usize,
    output: Output,
) -> &'a Arc<wgpu::RenderPipeline> {
    table[builtin_slot(index, output)].get_or_init(|| {
        Arc::new(
            compile_builtin(device, layout, format, index, output)
                .expect("built-in Ika surface shader"),
        )
    })
}

pub(super) struct Prepared {
    pipeline: Arc<wgpu::RenderPipeline>,
    offset: u32,
    pub(super) backdrop: bool,
    pub(super) bounds: Option<[u32; 4]>,
    pub(super) copy_bounds: [u32; 4],
    caster_bounds: Option<[u32; 4]>,
    sibling_batchable: bool,
    blur: Option<BlurPlan>,
    pyramid_levels: u32,
    bounded_pyramid: bool,
    layer: Option<wgpu::TextureView>,
    values: Option<wgpu::Buffer>,
}

impl GpuRenderer {
    /// Prepare compositing, shadow and glass shaders on a worker. On-demand rendering
    /// and the worker share each pipeline, including during concurrent startup.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn prepare_layer_pipeline(&self) -> impl FnOnce() + Send + 'static + use<> {
        let device = self.device.clone();
        let format = self.format;
        let layout = self.materials.pipeline_layout.clone();
        let builtins = self.materials.builtins.clone();
        let composite = self.backdrop_composite.clone();
        let scene_layout = self.pipeline_layout.clone();
        let shader = self.geometry_shader.clone();
        move || {
            for (shader, output) in [
                (LAYER, Output::Over),
                (SHADOW, Output::Over),
                (GLASS, Output::Replace),
            ] {
                let index = builtin_index(shader).expect("built-in material");
                get_builtin(&builtins, &device, &layout, format, index, output);
            }
            composite.get_or_init(|| {
                compile_backdrop_composite(&device, &scene_layout, &shader, format)
            });
        }
    }
}

pub(super) fn compile_gaussian_pipeline(
    device: &wgpu::Device,
    bindings: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let layout = gpu::pipeline_layout(device, "Ika backdrop blur layout", &[Some(bindings)]);
    let shader = gpu::wgsl_module(
        device,
        "Ika separable Gaussian backdrop",
        blur_bindings::WGSL,
    );
    gpu::render_pipeline(
        device,
        "Ika Gaussian backdrop",
        Some(&layout),
        &shader,
        (blur_bindings::VERTEX_ENTRY, blur_bindings::FRAGMENT_ENTRY),
        None,
        None,
        &[Some(gpu::color_target(format, None))],
        1,
    )
}

pub(super) fn compile_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    source: &str,
    output: Output,
    builtin: bool,
) -> Result<wgpu::RenderPipeline, String> {
    let adapter = SURFACE_ADAPTER;
    #[cfg(ika_webgl)]
    let (source, adapter) = if device.as_webgpu().is_none() {
        let source = if let Some(index) = builtin_index(source) {
            crate::shaders::WEBGL_MATERIALS[index].ok_or("This material requires WebGPU")?
        } else {
            source
        };
        (
            source,
            include_str!(concat!(env!("OUT_DIR"), "/webgl/surface_adapter.wgsl")),
        )
    } else {
        (source, adapter)
    };
    let source = if builtin {
        std::borrow::Cow::Borrowed(source)
    } else {
        let source = format!("{adapter}\n{source}");
        validate(&source)?;
        std::borrow::Cow::Owned(source)
    };
    let entry = if output == Output::Replace {
        bindings::SURFACE_BACKDROP_ENTRY
    } else {
        bindings::SURFACE_OVERLAY_ENTRY
    };
    let blend = output.blend();
    let module = gpu::wgsl_module(device, "Ika surface shader", source);
    Ok(geometry_pipeline(
        device,
        layout,
        &module,
        (bindings::VERTEX_ENTRY, entry),
        Vertex::LAYOUT,
        None,
        &[Some(gpu::color_target(format, blend))],
    ))
}

type BindingKey = (
    Option<wgpu::TextureView>,
    Option<wgpu::TextureView>,
    Option<wgpu::Buffer>,
);

#[derive(Default)]
struct BindingCache {
    current: HashMap<BindingKey, Arc<wgpu::BindGroup>>,
    previous: HashMap<BindingKey, Arc<wgpu::BindGroup>>,
}

pub(super) struct Renderer {
    pub(super) bindings: wgpu::BindGroupLayout,
    pub(super) pipeline_layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    fallback: wgpu::TextureView,
    empty_values: std::cell::OnceCell<wgpu::Buffer>,
    pub(super) values: Cache<Arc<str>, wgpu::Buffer>,
    pub(super) builtins: Arc<BuiltinTable>,
    source_digests: HashMap<(usize, usize), (Arc<str>, [u8; 32])>,
    pub(super) pipelines: Cache<([u8; 32], Output), wgpu::RenderPipeline>,
    input_bytes: Vec<u8>,
    input_stride: usize,
    max_buffer_size: u64,
    input_buffer: upload::Upload,
    common_binding: std::cell::OnceCell<Arc<wgpu::BindGroup>>,
    binding_cache: std::cell::RefCell<BindingCache>,
    pub(super) gaussian: std::cell::OnceCell<wgpu::RenderPipeline>,
    blit: std::cell::OnceCell<wgpu::RenderPipeline>,
    bound_inputs: Option<wgpu::Buffer>,
}

impl Renderer {
    #[cfg(target_os = "android")]
    pub(super) fn prepare_stretch(&self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        get_builtin(
            &self.builtins,
            device,
            &self.pipeline_layout,
            format,
            builtin_index(STRETCH).expect("stretch shader"),
            Output::Over,
        );
    }

    pub(super) fn new(
        device: &wgpu::Device,
        scene: &wgpu::BindGroupLayout,
        sampler: wgpu::Sampler,
        fallback: wgpu::TextureView,
    ) -> Self {
        let f = ShaderStages::FRAGMENT;
        let entries = [
            gpu::bgl_texture(bindings::IMAGE_BINDING, f, true, false),
            gpu::bgl_sampler(bindings::IMAGE_SAMPLER_BINDING, f),
            gpu::bgl_buffer(
                bindings::SURFACE_BINDING,
                ShaderStages::VERTEX_FRAGMENT,
                BufferBindingType::Uniform,
                true,
                Some(UNIFORM_BYTES as u64),
            ),
            gpu::bgl_texture(bindings::IKA_SURFACE_LAYER_BINDING, f, true, false),
            gpu::bgl_buffer(
                bindings::LAYER_VALUES_BINDING,
                f,
                BufferBindingType::Storage { read_only: true },
                false,
                Some(4),
            ),
        ];
        let entries = &entries[..];
        #[cfg(ika_webgl)]
        let entries = if device.as_webgpu().is_none() {
            &entries[..entries.len() - 1]
        } else {
            entries
        };
        let bindings = gpu::bind_group_layout(device, "Ika material bindings", entries);
        let pipeline_layout = gpu::pipeline_layout(
            device,
            "Ika material pipeline layout",
            &[Some(scene), Some(&bindings)],
        );
        Self {
            bindings,
            pipeline_layout,
            sampler,
            fallback,
            empty_values: Default::default(),
            values: Cache::new(16 * 1024 * 1024, 128),
            builtins: Arc::new(std::array::from_fn(|_| OnceLock::new())),
            source_digests: HashMap::new(),
            pipelines: Cache::new(1024 * 1024, 32),
            input_bytes: Vec::new(),
            input_stride: UNIFORM_BYTES
                .next_multiple_of(device.limits().min_uniform_buffer_offset_alignment as usize),
            max_buffer_size: device.limits().max_buffer_size,
            input_buffer: upload::Upload::default(),
            common_binding: Default::default(),
            binding_cache: std::cell::RefCell::new(BindingCache::default()),
            gaussian: Default::default(),
            blit: Default::default(),
            bound_inputs: None,
        }
    }

    pub(super) fn begin_frame(&mut self) {
        self.input_bytes.clear();
        let cache = self.binding_cache.get_mut();
        cache.previous.clear();
        std::mem::swap(&mut cache.previous, &mut cache.current);
    }

    pub(super) fn discard_bindings(&mut self) {
        let cache = self.binding_cache.get_mut();
        cache.current.clear();
        cache.previous.clear();
    }

    pub(super) fn source_digest(&mut self, source: &str) -> [u8; 32] {
        let key = (source.as_ptr() as usize, source.len());
        if let Some((cached, digest)) = self.source_digests.get(&key)
            && cached.as_ref() == source
        {
            return *digest;
        }
        let digest = digest_bytes(source.as_bytes());
        if self.source_digests.len() >= 64 {
            self.source_digests.clear();
        }
        self.source_digests.insert(key, (Arc::from(source), digest));
        digest
    }

    pub(super) fn needs_preparation(&mut self, material: Material<'_>) -> bool {
        let output = Output::for_surface(material);
        let missing = match builtin_index(material.wgsl) {
            Some(index) => self.builtins[builtin_slot(index, output)].get().is_none(),
            None => {
                let digest = self.source_digest(material.wgsl);
                self.pipelines.get(&(digest, output)).is_none()
            }
        };
        missing
            || matches!(material.backdrop, Some(Backdrop::Gaussian { sigma, .. }) if sigma > 0.)
                && self.gaussian.get().is_none()
    }

    pub(super) fn upload_inputs(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<(), String> {
        if self.input_bytes.is_empty() {
            return Ok(());
        }
        let buffer = self.input_buffer.write(
            device,
            queue,
            "Ika surface inputs",
            &self.input_bytes,
            wgpu::BufferUsages::UNIFORM,
        )?;
        if self.bound_inputs.as_ref() != Some(&buffer) {
            self.common_binding.take();
            self.discard_bindings();
            self.bound_inputs = Some(buffer);
        }
        Ok(())
    }

    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        material: Material<'_>,
        values: Option<&LayerValues>,
        geometry: &Geometry,
        region: Region,
    ) -> Result<Prepared, String> {
        let origin = gpu::u32_vec2(region.origin);
        let points =
            gpu::transformed_corners(geometry.bounds, geometry.transform).map(|p| p - origin);
        let mut inputs =
            std::array::from_fn(|row| material.inputs.get(row).copied().unwrap_or_default());
        let builtin = builtin_index(material.wgsl);
        let is_glass =
            builtin.is_some_and(|i| std::ptr::eq(BUILTIN_SHADERS[i].as_ptr(), GLASS.as_ptr()));
        let is_shadow =
            builtin.is_some_and(|i| std::ptr::eq(BUILTIN_SHADERS[i].as_ptr(), SHADOW.as_ptr()));
        let mut uv_bounds = [0., 0., 1., 1.];
        let mut has_uv_clip = false;
        if is_glass && inputs[2][3].abs() > 0.5 {
            // Clamp backdrop Gaussian sampling strictly inside edge-pocket bounds
            // (preserving vertical bleed into scrolling content on the open inner side)
            // so adjacent sidebars, rails, or dark modal scrims never bleed in.
            let size = gpu::u32_vec2(region.size).max(Vec2::ONE);
            let inv = size.recip();
            let min = points.into_iter().reduce(Vec2::min).unwrap_or(Vec2::ZERO);
            let max = points.into_iter().reduce(Vec2::max).unwrap_or(size);
            let pad = Vec2::splat(1.5);
            let lo = ((min + pad) * inv).clamp(Vec2::ZERO, Vec2::ONE);
            let hi = ((max - pad).max(min) * inv).clamp(lo, Vec2::ONE);
            let top_edge = inputs[2][3] > 0.0;
            uv_bounds = [
                lo.x,
                if top_edge { lo.y } else { 0.0 },
                hi.x,
                if top_edge { 1.0 } else { hi.y },
            ];
            inputs[3] = uv_bounds;
            has_uv_clip = true;
        }
        let variable = has_uv_clip && inputs[2][1] > 0.;
        if variable {
            // Both passes sample the sidebar blur ramp in local points.
            set_local_transform(&mut inputs, geometry.transform.inverse(), origin);
        }
        let axes = geometry.transform.matrix2;
        let scale = axes.x_axis.length().max(axes.y_axis.length());
        // Edge pockets use the same slot for the overlap in points.
        let mode = if is_glass && !has_uv_clip {
            inputs[2][0]
        } else {
            0.
        };
        let interactive = mode < 0.;
        let action = is_glass && !has_uv_clip && mode == 0. && inputs[3][0] != 0.;
        let menu = mode == 3.;
        let alert = mode == 4.;
        let sidebar = mode == 6.;
        // Interactive glass stores a resting radius in points, with an
        // independent 16pt outer ray, even when filtering is disabled.
        let lens_displacement = if interactive && inputs[3][0] != 0. {
            inputs[1][2].max(16.) * scale
        } else {
            0.
        };
        let mut pyramid_levels = 0;
        let (blur_sigma, area, bounds, copy_bounds) = match material.backdrop {
            Some(Backdrop::Gaussian {
                sigma,
                displacement,
            }) if sigma > 0. && (interactive || action || menu || alert || sidebar) => {
                // Quarter-resolution glass pyramid covers diffuse fills, menus,
                // alerts, sidebars, and floating action pills in one shared pass.
                let displacement = displacement.max(lens_displacement);
                let bleed = if sidebar {
                    sigma * scale
                } else if menu {
                    0.28 * displacement
                } else if action {
                    0.45 * sigma
                } else {
                    0.
                };
                let radius = (if action {
                    bleed
                } else {
                    (6.4 * scale).max(bleed)
                })
                .max(2.);
                pyramid_levels = 1 + (radius.log2() - 0.35).ceil().clamp(2., 4.) as u32;
                // Exact geometric cascade for 9-tap bilinear reduction (±3.435 src
                // texels per mip) starting at 1/4 res plus final trilinear reach is
                // ~3.94 * 2^levels - 12; round up to 4.0 * 2^levels so LoadOp::DontCare
                // never reads outside a padded mip scissor.
                let high_lod_disp = if menu {
                    0.7 * displacement
                } else if action {
                    displacement
                } else {
                    0.
                };
                let pad = if sidebar {
                    displacement * scale
                } else {
                    (4. * (1 << pyramid_levels) as f32 + high_lod_disp).max(displacement + 4.)
                };
                let mut copy = screen_rect(points, pad, region.size);
                if sidebar {
                    // The 4x4 reduction must never read an uncopied texel
                    // beyond the edge of a reused snapshot.
                    for axis in 0..2 {
                        let end = (copy[axis] + copy[axis + 2]).next_multiple_of(4);
                        copy[axis] &= !3;
                        copy[axis + 2] = end.min(region.size[axis]) - copy[axis];
                    }
                }
                (
                    sigma,
                    None,
                    Some(screen_rect(points, 2., region.size)),
                    copy,
                )
            }
            Some(Backdrop::Gaussian {
                sigma,
                displacement,
            }) if sigma > 0. => {
                let sigma = sigma.clamp(0., 128.);
                let displacement = displacement.max(0.);
                let padded_disp = displacement * 1.15;
                let plan = blur_plan(points, region.size, sigma, padded_disp, uv_bounds, variable);
                let blur_sigma = plan.as_ref().map_or(sigma, |p| p.sigma_rem);
                let shift = plan.as_ref().map_or(0, |p| p.shift);
                let support = (3. * blur_sigma).ceil();
                let step = (support / 24.).max(1.);
                let taps = (support / step).ceil();
                (
                    blur_sigma,
                    plan,
                    Some(screen_rect(points, 2., region.size)),
                    screen_rect(
                        points,
                        padded_disp + taps * step + (3u32 << shift) as f32 + 6.,
                        region.size,
                    ),
                )
            }
            Some(_) => {
                if is_glass {
                    let refraction = if interactive {
                        lens_displacement
                    } else {
                        material.inputs[1][1].abs().clamp(0., 128.)
                    };
                    (
                        0.,
                        None,
                        Some(screen_rect(points, 2., region.size)),
                        screen_rect(points, refraction * 1.15 + 4., region.size),
                    )
                } else {
                    (0., None, None, [0, 0, region.size[0], region.size[1]])
                }
            }
            None => (0., None, None, [0, 0, 0, 0]),
        };
        let values = values
            .map(|values| self.layer_values(device, values))
            .transpose()?
            .flatten();
        let mut prepared = self.prepare_program(
            device,
            format,
            geometry.bounds,
            region.size,
            material.wgsl,
            builtin,
            Output::for_surface(material),
            inputs,
            blur_sigma,
            has_uv_clip,
            None,
            values,
        )?;
        prepared.blur = area;
        prepared.bounds = bounds;
        prepared.pyramid_levels = pyramid_levels;
        prepared.bounded_pyramid = sidebar;
        prepared.copy_bounds = copy_bounds;
        prepared.sibling_batchable = is_glass && !has_uv_clip && (interactive || action);
        if is_shadow && inputs[1][2] >= 0. && inputs[1][3] != 3. && inputs[1][3] != 4. {
            let caster = ika_2d::rect(inputs[2]);
            let caster_pts =
                gpu::transformed_corners(caster, geometry.transform).map(|p| p - origin);
            prepared.caster_bounds = Some(screen_rect(caster_pts, 2., region.size));
        }
        Ok(prepared)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_layer(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        region: Region,
        child_region: Region,
        effect: &LayerEffect,
        opacity: f32,
        (source_origin, layer): ([u32; 2], wgpu::TextureView),
    ) -> Result<Prepared, String> {
        let size = region.size;
        let mut inputs = [[0.; 4]; 6];
        let mut buffer = None;
        let origin_vec = gpu::u32_vec2(source_origin);
        let max_side = size[0].max(size[1]) as f32;
        let mut output = Output::Over;
        let mut shader = LAYER;
        match effect {
            LayerEffect::Pixel(_) | LayerEffect::Compute(_) => {
                unreachable!("pixel filters resolve with the Ika compositor")
            }
            LayerEffect::Normal => unreachable!("normal layers use the image pipeline"),
            LayerEffect::Blend(mode) | LayerEffect::BlendLinear(mode) => {
                inputs[0] = [
                    1.,
                    opacity,
                    f32::from(*mode as u8),
                    flag(matches!(effect, LayerEffect::BlendLinear(_))),
                ];
                output = Output::Replace;
            }
            LayerEffect::Composite { operation, linear } => {
                let mode = match operation {
                    Composite::Over => 0.,
                    Composite::In => 1.,
                    Composite::Out => 2.,
                    Composite::Atop => 3.,
                    Composite::Xor => 4.,
                    Composite::Arithmetic(coefficients) => {
                        inputs[1] = *coefficients;
                        5.
                    }
                };
                inputs[0] = [12., opacity, mode, flag(*linear)];
                output = Output::Replace;
            }
            LayerEffect::Hsv {
                hue_turns,
                saturation,
                value,
            } => {
                inputs[0] = [2., opacity, 0., 0.];
                inputs[1] = [*hue_turns, *saturation, *value, 0.];
            }
            LayerEffect::Outline {
                sigma,
                alpha_gain,
                color,
            } => {
                if *sigma > 4. {
                    return Err("Ika outline blur exceeds its maximum radius".into());
                }
                inputs[0] = [3., opacity, *sigma, *alpha_gain];
                inputs[1] = color.to_array();
            }
            LayerEffect::Blur { sigma, horizontal } => {
                inputs[0] = [4., opacity, sigma.clamp(0., max_side), flag(*horizontal)];
            }
            LayerEffect::Add => {
                inputs[0][1] = opacity;
                output = Output::Add;
            }
            LayerEffect::DestinationOut => {
                inputs[0][1] = opacity;
                output = Output::DestinationOut;
            }
            LayerEffect::Mask { luminance, invert } => {
                inputs[0] = [8., opacity, flag(*luminance), 0.];
                output = if *invert {
                    Output::DestinationOut
                } else {
                    Output::DestinationIn
                };
            }
            LayerEffect::AlphaThreshold { lower, upper } => {
                inputs[0] = [5., opacity, *lower, *upper];
            }
            LayerEffect::Displace {
                amplitude,
                frequency,
            } => {
                inputs[0] = [7., opacity, amplitude.x, amplitude.y];
                inputs[1] = [frequency.x, frequency.y, origin_vec.x, origin_vec.y];
            }
            LayerEffect::ColorMatrix { rows, linear } => {
                inputs[0] = [9., opacity, flag(*linear), 0.];
                for (index, &[r, g, b, a, bias]) in rows.iter().enumerate() {
                    inputs[index + 1] = [r, g, b, a];
                    inputs[5][index] = bias;
                }
            }
            LayerEffect::Offset(shift) => inputs[0] = [10., opacity, shift.x, shift.y],
            LayerEffect::Stretch {
                amount,
                origin,
                extent,
            } => {
                shader = STRETCH;
                inputs[0] = [0., opacity, amount.x, amount.y];
                inputs[1] = [origin.x, origin.y, extent.x, extent.y];
            }
            LayerEffect::DirectionalBlur { sigma, linear } => {
                let direction = sigma.try_normalize().unwrap_or(Vec2::X);
                inputs[0] = [11., opacity, sigma.length().min(max_side), flag(*linear)];
                inputs[1] = [direction.x, direction.y, 0., 0.];
            }
            LayerEffect::DisplacementMap {
                axes: [x, y],
                channels,
                linear,
            } => {
                inputs[0] = [13., opacity, f32::from(channels[0]), f32::from(channels[1])];
                inputs[1] = [x.x, x.y, y.x, y.y];
                inputs[2][0] = flag(*linear);
                output = Output::Replace;
            }
            LayerEffect::ComponentTransfer {
                channels,
                values,
                linear,
            } => {
                inputs[0] = [15., opacity, flag(*linear), 0.];
                inputs[1..5].copy_from_slice(channels);
                buffer = self.layer_values(device, values)?;
            }
            LayerEffect::Morphology {
                step,
                radius,
                erode,
            } => {
                inputs[0] = [14., opacity, step.x, step.y];
                inputs[1] = [*radius as f32, flag(*erode), 0., 0.];
            }
            LayerEffect::Lighting { light, to_local } => {
                let [r, g, b, _] = light.color.to_array();
                let (mode, position) = match light.source {
                    LightSource::Distant(direction) => (0., direction),
                    LightSource::Point(position) => (1., position),
                    LightSource::Spot {
                        position,
                        direction,
                        exponent,
                        cone_cosine,
                    } => {
                        inputs[3][..3].copy_from_slice(&direction.to_array());
                        inputs[5][2..].copy_from_slice(&[exponent, cone_cosine]);
                        (2., position)
                    }
                };
                let [x, y, z] = position.to_array();
                inputs[0] = [16., opacity, mode, flag(light.linear)];
                inputs[1] = [r, g, b, light.surface_scale];
                inputs[2] = [x, y, z, light.strength];
                inputs[3][3] = light.specular_exponent.unwrap_or(0.);
                set_local_transform(&mut inputs, *to_local, origin_vec);
            }
            LayerEffect::Turbulence {
                to_local,
                frequency,
                tile,
                octaves,
                fractal,
                linear,
                lattice,
            } => {
                let mut base = *frequency;
                if let Some(tile) = tile {
                    let tile_size = Vec2::new(tile.width(), tile.height());
                    let align = |f: f32, s: f32| {
                        let cycles = f * s;
                        let [low, high] = [cycles.floor(), cycles.ceil()];
                        if cycles == 0. {
                            0.
                        } else if cycles * cycles < low * high {
                            low / s
                        } else {
                            high / s
                        }
                    };
                    base = Vec2::new(align(base.x, tile_size.x), align(base.y, tile_size.y));
                    let cells = (tile_size * base).round();
                    let end = (Vec2::new(tile.min.x, tile.min.y) * base).floor() + cells;
                    inputs[3] = [cells.x, cells.y, end.x, end.y];
                }
                inputs[0] = [17., opacity, flag(*fractal), flag(*linear)];
                inputs[1] = [base.x, base.y, (*octaves).min(16) as f32, 0.];
                set_local_transform(&mut inputs, *to_local, origin_vec);
                buffer = self.layer_values(device, lattice)?;
            }
        }
        let mut prepared = self.prepare_program(
            device,
            format,
            ika_2d::rect([0., 0., 1., 1.]),
            size,
            shader,
            builtin_index(shader),
            output,
            inputs,
            0.,
            false,
            Some(layer),
            buffer,
        )?;
        if prepared.backdrop {
            let rect = region_rect_in_pass(region, child_region, 2);
            prepared.bounds = Some(rect);
            prepared.copy_bounds = rect;
        }
        Ok(prepared)
    }

    fn layer_values(
        &mut self,
        device: &wgpu::Device,
        values: &LayerValues,
    ) -> Result<Option<wgpu::Buffer>, String> {
        if values.samples.is_empty() {
            return Ok(None);
        }
        let buffer = gpu::cache_try_get_or_insert(
            &mut self.values,
            Arc::clone(&values.key),
            || -> Result<_, String> {
                let bytes = std::mem::size_of_val(&*values.samples);
                if bytes > device.limits().max_storage_buffer_binding_size as usize {
                    return Err("Ika layer data exceeds the WebGPU storage binding limit".into());
                }
                Ok((
                    gpu::buffer_init(
                        device,
                        "Ika immutable layer values",
                        &values.samples,
                        wgpu::BufferUsages::STORAGE,
                    ),
                    bytes,
                ))
            },
        )?;
        Ok(Some(buffer.as_ref().clone()))
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_program(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        bounds: ika_2d::Rect,
        size: [u32; 2],
        source: &str,
        builtin: Option<usize>,
        output: Output,
        inputs: [[f32; 4]; 6],
        blur_sigma: f32,
        has_uv_clip: bool,
        layer: Option<wgpu::TextureView>,
        values: Option<wgpu::Buffer>,
    ) -> Result<Prepared, String> {
        if (builtin.is_none() && source.len() > SHADER_LIMIT)
            || !blur_sigma.is_finite()
            || inputs.iter().flatten().any(|v| !v.is_finite())
        {
            return Err("surface shader source or inputs exceed their limits".into());
        }
        let backdrop = output == Output::Replace;
        let pipeline = if let Some(index) = builtin {
            #[cfg(ika_webgl)]
            if device.as_webgpu().is_none() && crate::shaders::WEBGL_MATERIALS[index].is_none() {
                return Err("This material requires WebGPU".into());
            }
            get_builtin(
                &self.builtins,
                device,
                &self.pipeline_layout,
                format,
                index,
                output,
            )
            .clone()
        } else {
            let key = (self.source_digest(source), output);
            let layout = &self.pipeline_layout;
            gpu::cache_try_get_or_insert(&mut self.pipelines, key, || {
                compile_pipeline(device, layout, format, source, output, false)
                    .map(|p| (p, source.len()))
            })?
        };
        let [width, height] = size.map(|value| value as f32);
        let backdrop_flag = if backdrop {
            if has_uv_clip { 2. } else { 1. }
        } else {
            0.
        };
        let uniforms = SurfaceUniforms::new(
            inputs,
            [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y],
            [width.recip(), height.recip(), backdrop_flag, blur_sigma],
        );
        let start = self.input_bytes.len();
        let offset =
            u32::try_from(start).map_err(|_| "Ika material offset exceeds WebGPU limits")?;
        if start as u64 + self.input_stride as u64 > self.max_buffer_size {
            return Err("Ika material inputs exceed the WebGPU buffer limit".into());
        }
        self.input_bytes.resize(start + self.input_stride, 0);
        self.input_bytes[start..start + UNIFORM_BYTES].copy_from_slice(uniforms.as_bytes());
        Ok(Prepared {
            pipeline,
            offset,
            backdrop,
            bounds: None,
            copy_bounds: [0; 4],
            caster_bounds: None,
            sibling_batchable: false,
            blur: None,
            pyramid_levels: 0,
            bounded_pyramid: false,
            layer,
            values,
        })
    }

    fn bind(
        &self,
        device: &wgpu::Device,
        backdrop: Option<&wgpu::TextureView>,
        filtered: Option<&wgpu::TextureView>,
        material: &Prepared,
    ) -> Arc<wgpu::BindGroup> {
        let layer = filtered.or(material.layer.as_ref());
        let create = || {
            let [image, sampler, inputs, layer] = [
                gpu::bg_tex(bindings::IMAGE_BINDING, backdrop.unwrap_or(&self.fallback)),
                gpu::bg_sampler(bindings::IMAGE_SAMPLER_BINDING, &self.sampler),
                gpu::bg_entry(
                    bindings::SURFACE_BINDING,
                    wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: self
                            .bound_inputs
                            .as_ref()
                            .expect("uploaded Ika material uniforms"),
                        offset: 0,
                        size: wgpu::BufferSize::new(UNIFORM_BYTES as u64),
                    }),
                ),
                gpu::bg_tex(
                    bindings::IKA_SURFACE_LAYER_BINDING,
                    layer.unwrap_or(&self.fallback),
                ),
            ];
            let bind = |entries: &[wgpu::BindGroupEntry<'_>]| {
                Arc::new(gpu::bind_group(
                    device,
                    "Ika surface bind group",
                    &self.bindings,
                    entries,
                ))
            };
            #[cfg(ika_webgl)]
            if device.as_webgpu().is_none() {
                return bind(&[image, sampler, inputs, layer]);
            }
            let values = material.values.as_ref().unwrap_or_else(|| {
                self.empty_values.get_or_init(|| {
                    gpu::buffer(
                        device,
                        "Ika empty layer values",
                        4,
                        wgpu::BufferUsages::STORAGE,
                    )
                })
            });
            bind(&[
                image,
                sampler,
                inputs,
                layer,
                gpu::bg_buf(bindings::LAYER_VALUES_BINDING, values),
            ])
        };
        if backdrop.is_none() && layer.is_none() && material.values.is_none() {
            return Arc::clone(self.common_binding.get_or_init(create));
        }
        let key = (backdrop.cloned(), layer.cloned(), material.values.clone());
        let mut cache = self.binding_cache.borrow_mut();
        if let Some(bindings) = cache.current.get(&key) {
            return Arc::clone(bindings);
        }
        let bindings = cache.previous.remove(&key).unwrap_or_else(create);
        cache.current.insert(key, Arc::clone(&bindings));
        bindings
    }
}

fn validate(source: &str) -> Result<(), String> {
    let module = gpu::validate_wgsl(source, "surface")?;
    let resources = module
        .global_variables
        .iter()
        .filter(|(_, variable)| variable.binding.is_some())
        .count();
    if resources != SURFACE_ADAPTER_RESOURCES
        || module.entry_points.len() != SURFACE_ADAPTER_ENTRIES
    {
        return Err("a surface shader may only use Ika's inputs and entry points".into());
    }
    Ok(())
}

pub(super) struct FlatFrame<'a> {
    renderer: &'a GpuRenderer,
    buffers: &'a FrameBuffers<'a>,
    passes: &'a [Pass],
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
        }
    }

    pub(super) fn render(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        index_pass: usize,
        clear: wgpu::Color,
        seed: Option<Draw>,
        level: usize,
    ) {
        if FLAT_SAMPLES == 1 {
            self.render_1x(encoder, index_pass, clear, seed, level);
        } else {
            self.render_msaa(encoder, index_pass, clear, seed, level);
        }
        self.renderer
            .apply_filter(encoder, &self.passes[index_pass]);
    }

    fn render_1x(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        index_pass: usize,
        clear: wgpu::Color,
        mut seed: Option<Draw>,
        level: usize,
    ) {
        let pass = &self.passes[index_pass];
        let gpu = self.renderer;
        let Some(first_backdrop) = pass.draws.iter().position(Draw::reads_backdrop) else {
            // Render directly to the 1x target without any transient MSAA texture or resolve.
            let mut rp = begin(
                encoder,
                &pass.target,
                None,
                wgpu::LoadOp::Clear(clear),
                wgpu::StoreOp::Store,
            );
            self.draw_segment(&mut rp, seed.as_ref(), &pass.draws);
            drop(rp);
            return;
        };
        let target_tex = pass.target.texture();
        let direct = target_tex.usage().contains(wgpu::TextureUsages::COPY_SRC)
            && target_tex.format() == gpu.format
            && target_tex.dimension() == wgpu::TextureDimension::D2
            && target_tex.depth_or_array_layers() == 1
            && target_tex.sample_count() == 1
            && [target_tex.width(), target_tex.height()] == pass.size;
        let canvas =
            (!direct).then(|| gpu.scratch_target(scratch::Kind::Backdrop, pass.size, level * 2));
        let main_view = canvas.as_ref().map_or(&pass.target, |t| &t.view);
        let main_tex = canvas.as_ref().map_or(target_tex, |t| &t.texture);
        {
            let mut before = begin(
                encoder,
                main_view,
                None,
                wgpu::LoadOp::Clear(clear),
                wgpu::StoreOp::Store,
            );
            self.draw_segment(
                &mut before,
                seed.take().as_ref(),
                &pass.draws[..first_backdrop],
            );
        }
        let mut snapshot: Option<Arc<scratch::Target>> = None;
        let mut index = first_backdrop;
        loop {
            let batch_end = backdrop_batch_end(&pass.draws, index);
            let next_backdrop = pass.draws[batch_end..]
                .iter()
                .position(Draw::reads_backdrop)
                .map(|offset| batch_end + offset);
            let segment_end = next_backdrop.unwrap_or(pass.draws.len());
            let batch = &pass.draws[index..batch_end];
            let trailing = &pass.draws[batch_end..segment_end];
            if !direct && next_backdrop.is_none() {
                let src = canvas.as_ref().expect("1x scratch canvas");
                let filtered = self.prepare_backdrop_batch(encoder, level, src, batch);
                let mut rp = begin(
                    encoder,
                    &pass.target,
                    None,
                    // SAFETY: `blit_backdrop` draws a fullscreen triangle with `blend: None`
                    // overwriting every pixel in `pass.target`.
                    wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() }),
                    wgpu::StoreOp::Store,
                );
                self.blit_backdrop(&mut rp, src);
                self.draw_backdrop_batch(&mut rp, batch, &filtered, &src.view, trailing);
                break;
            }
            let snap = &*snapshot.get_or_insert_with(|| {
                let slot = if direct { level * 2 } else { level * 2 + 1 };
                gpu.scratch_target(scratch::Kind::Backdrop, pass.size, slot)
            });
            for copy_rect in footprints(batch.iter().map(Draw::backdrop_copy_bounds)) {
                let origin = wgpu::Origin3d {
                    x: copy_rect[0],
                    y: copy_rect[1],
                    z: 0,
                };
                let mut src_copy = main_tex.as_image_copy();
                src_copy.origin = origin;
                let mut dst_copy = snap.texture.as_image_copy();
                dst_copy.origin = origin;
                encoder.copy_texture_to_texture(
                    src_copy,
                    dst_copy,
                    wgpu::Extent3d {
                        width: copy_rect[2],
                        height: copy_rect[3],
                        depth_or_array_layers: 1,
                    },
                );
            }
            let filtered = self.prepare_backdrop_batch(encoder, level, snap, batch);
            {
                let mut rp = begin(
                    encoder,
                    main_view,
                    None,
                    wgpu::LoadOp::Load,
                    wgpu::StoreOp::Store,
                );
                self.draw_backdrop_batch(&mut rp, batch, &filtered, &snap.view, trailing);
            }
            match next_backdrop {
                Some(next) => index = next,
                None => break,
            }
        }
    }

    fn render_msaa(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        index_pass: usize,
        clear: wgpu::Color,
        mut seed: Option<Draw>,
        level: usize,
    ) {
        let pass = &self.passes[index_pass];
        let gpu = self.renderer;
        let msaa_target = gpu.scratch_target(msaa_kind(&pass.draws), pass.size, level);
        let msaa = &msaa_target.view;
        let Some(first_backdrop) = pass.draws.iter().position(Draw::reads_backdrop) else {
            let mut rp = begin(
                encoder,
                msaa,
                Some(&pass.target),
                wgpu::LoadOp::Clear(clear),
                wgpu::StoreOp::Discard,
            );
            self.draw_segment(&mut rp, seed.as_ref(), &pass.draws);
            drop(rp);
            return;
        };
        let mut slot = 0usize;
        let mut backdrop = gpu.scratch_target(scratch::Kind::Backdrop, pass.size, level * 2);
        {
            let mut before = begin(
                encoder,
                msaa,
                Some(&backdrop.view),
                wgpu::LoadOp::Clear(clear),
                wgpu::StoreOp::Store,
            );
            self.draw_segment(
                &mut before,
                seed.take().as_ref(),
                &pass.draws[..first_backdrop],
            );
        }
        let mut index = first_backdrop;
        loop {
            let batch_end = backdrop_batch_end(&pass.draws, index);
            let next_backdrop = pass.draws[batch_end..]
                .iter()
                .position(Draw::reads_backdrop)
                .map(|offset| batch_end + offset);
            let segment_end = next_backdrop.unwrap_or(pass.draws.len());
            let batch = &pass.draws[index..batch_end];
            // A dependent layer reads a resolved snapshot, then blends its
            // complete result back into the preserved parent's samples.
            let filtered = self.prepare_backdrop_batch(encoder, level, &backdrop, batch);
            let next = next_backdrop.map(|next| {
                slot = 1 - slot;
                (
                    next,
                    gpu.scratch_target(scratch::Kind::Backdrop, pass.size, level * 2 + slot),
                )
            });
            let (resolve, store) = match &next {
                Some((_, target)) => (&target.view, wgpu::StoreOp::Store),
                None => (&pass.target, wgpu::StoreOp::Discard),
            };
            {
                let mut rp = begin(encoder, msaa, Some(resolve), wgpu::LoadOp::Load, store);
                self.draw_backdrop_batch(
                    &mut rp,
                    batch,
                    &filtered,
                    &backdrop.view,
                    &pass.draws[batch_end..segment_end],
                );
            }
            match next {
                Some((next_index, target)) => {
                    backdrop = target;
                    index = next_index;
                }
                None => break,
            }
        }
    }

    fn prepare_backdrop_batch(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        level: usize,
        backdrop: &scratch::Target,
        batch: &[Draw],
    ) -> Vec<Option<Arc<scratch::Target>>> {
        let mut filtered = vec![None; batch.len()];
        let glass = batch
            .iter()
            .filter_map(Draw::material)
            .filter(|m| m.pyramid_levels > 0);
        if let Some(material) = glass.clone().max_by_key(|m| m.pyramid_levels) {
            let bounds = footprints(glass.map(|m| m.copy_bounds));
            let pyramid = self.glass_pyramid(encoder, level, backdrop, material, &bounds);
            for (draw, target) in batch.iter().zip(&mut filtered) {
                if draw.material().is_some_and(|m| m.pyramid_levels > 0) {
                    *target = Some(pyramid.clone());
                }
            }
        }
        let mut touched_sizes: Vec<[u32; 2]> = Vec::new();
        let mut group: Vec<(usize, &Prepared, &BlurPlan)> = Vec::new();
        let mut group_size: Option<[u32; 2]> = None;

        let flush_group =
            |this: &Self,
             encoder: &mut wgpu::CommandEncoder,
             group: &mut Vec<(usize, &Prepared, &BlurPlan)>,
             group_size: &mut Option<[u32; 2]>,
             touched_sizes: &mut Vec<[u32; 2]>,
             filtered: &mut [Option<Arc<scratch::Target>>]| {
                let Some(size) = group_size.take() else {
                    return;
                };
                let first_touch = !touched_sizes.contains(&size);
                if first_touch {
                    touched_sizes.push(size);
                }
                let result = this.blur_backdrop_group(
                    encoder,
                    level,
                    &backdrop.view,
                    size,
                    group,
                    first_touch,
                );
                for (idx, _, _) in group.drain(..) {
                    filtered[idx] = Some(result.clone());
                }
            };

        for (idx, draw) in batch.iter().enumerate() {
            if !draw.reads_backdrop() {
                continue;
            }
            match &draw.kind {
                DrawKind::Material(material) => {
                    let Some(plan) = material.blur.as_ref() else {
                        continue;
                    };
                    let compatible = group_size == Some(plan.size)
                        && group.iter().all(|(_, _, prev)| {
                            (prev.sigma == plan.sigma && prev.uv_bounds == plan.uv_bounds)
                                || !rects_overlap(prev.overlap_scissor(), plan.overlap_scissor())
                        });
                    if !compatible {
                        flush_group(
                            self,
                            encoder,
                            &mut group,
                            &mut group_size,
                            &mut touched_sizes,
                            &mut filtered,
                        );
                        group_size = Some(plan.size);
                    }
                    group.push((idx, material, plan));
                }
                _ => {
                    flush_group(
                        self,
                        encoder,
                        &mut group,
                        &mut group_size,
                        &mut touched_sizes,
                        &mut filtered,
                    );
                    filtered[idx] = self.prepare_backdrop(encoder, level, backdrop, draw);
                }
            }
        }
        flush_group(
            self,
            encoder,
            &mut group,
            &mut group_size,
            &mut touched_sizes,
            &mut filtered,
        );
        filtered
    }

    fn draw_backdrop_batch(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        batch: &[Draw],
        filtered: &[Option<Arc<scratch::Target>>],
        backdrop: &wgpu::TextureView,
        trailing: &[Draw],
    ) {
        let mut state = self.buffers.begin(pass);
        for (draw, blurred) in batch.iter().zip(filtered) {
            if draw.reads_backdrop() {
                self.draw_backdrop(
                    pass,
                    &mut state,
                    draw,
                    backdrop,
                    blurred.as_ref().map(|target| &target.view),
                );
            } else {
                self.draw_draws(pass, &mut state, std::slice::from_ref(draw));
            }
        }
        self.draw_draws(pass, &mut state, trailing);
    }

    fn prepare_backdrop(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        level: usize,
        backdrop: &scratch::Target,
        draw: &Draw,
    ) -> Option<Arc<scratch::Target>> {
        match &draw.kind {
            DrawKind::BackdropLayer { pass, seed, .. } => {
                // Fast path: when a BackdropLayer starts directly with its single
                // backdrop batch (e.g. an opacity-fading glass dropdown/alert),
                // sample the parent backdrop directly without allocating a second
                // full-screen scratch target or running an 18MB seed copy pass.
                if FLAT_SAMPLES == 1 {
                    let child = &self.passes[*pass];
                    if child.filter.is_none()
                        && child.draws.first().is_some_and(Draw::reads_backdrop)
                    {
                        let batch_end = backdrop_batch_end(&child.draws, 0);
                        if !child.draws[batch_end..].iter().any(Draw::reads_backdrop) {
                            let batch = &child.draws[..batch_end];
                            let trailing = &child.draws[batch_end..];
                            let filtered =
                                self.prepare_backdrop_batch(encoder, level + 1, backdrop, batch);
                            let mut rp = begin(
                                encoder,
                                &child.target,
                                None,
                                // SAFETY: `draw_backdrop_composite` only samples `draw.screen_bounds`,
                                // which `blit_backdrop` fully overwrites with `blend: None`.
                                wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() }),
                                wgpu::StoreOp::Store,
                            );
                            let [sx, sy, sw, sh] = draw.screen_bounds;
                            if sw > 0 && sh > 0 {
                                rp.set_scissor_rect(sx, sy, sw, sh);
                                self.blit_backdrop(&mut rp, backdrop);
                                rp.set_scissor_rect(0, 0, child.size[0], child.size[1]);
                            }
                            self.draw_backdrop_batch(
                                &mut rp,
                                batch,
                                &filtered,
                                &backdrop.view,
                                trailing,
                            );
                            return None;
                        }
                    }
                }
                let gpu = self.renderer;
                let seed = Draw {
                    indices: seed.clone(),
                    kind: DrawKind::Geometry {
                        texture: backdrop
                            .image_bind(|| gpu.bind_image(&gpu.sampler, &backdrop.view)),
                        coverage: Coverage::Opaque,
                        pipeline: GeometryPipeline::Standard,
                    },
                    screen_bounds: [0; 4],
                    opaque_bounds: [0; 4],
                };
                self.render(
                    encoder,
                    *pass,
                    wgpu::Color::TRANSPARENT,
                    Some(seed),
                    level + 1,
                );
                None
            }
            #[cfg(target_arch = "wasm32")]
            DrawKind::External { .. } => unreachable!("videos do not read the backdrop"),
            DrawKind::Material(_)
            | DrawKind::Geometry { .. }
            | DrawKind::Stroke { .. }
            | DrawKind::Mesh(_) => {
                unreachable!("materials are batched before prepare_backdrop")
            }
        }
    }

    fn draw_backdrop(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        state: &mut PassState,
        draw: &Draw,
        backdrop: &wgpu::TextureView,
        filtered: Option<&wgpu::TextureView>,
    ) {
        match &draw.kind {
            DrawKind::Material(material) => {
                self.draw_material(pass, state, draw, material, Some(backdrop), filtered);
            }
            DrawKind::BackdropLayer {
                texture, opacity, ..
            } => {
                self.draw_backdrop_composite(pass, state, draw, texture, *opacity);
            }
            _ => unreachable!("only backdrop readers split the render pass"),
        }
    }

    fn blur_pipeline(&self) -> &wgpu::RenderPipeline {
        let gpu = self.renderer;
        gpu.materials.gaussian.get_or_init(|| {
            compile_gaussian_pipeline(&gpu.device, &gpu.materials.bindings, gpu.format)
        })
    }

    fn glass_pyramid(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        level: usize,
        backdrop: &scratch::Target,
        material: &Prepared,
        bounds: &[[u32; 4]],
    ) -> Arc<scratch::Target> {
        let gpu = self.renderer;
        let size = [backdrop.texture.width(), backdrop.texture.height()];
        // Keep the 2x2 reduction grid fixed when a viewport grows by one
        // pixel. Round out to the last mip block and extend the edge texels.
        let block = 1 << material.pyramid_levels;
        let padded = size.map(|n| n.next_multiple_of(block));
        let mips = material.pyramid_levels.saturating_sub(1).max(1);
        let pyramid = gpu.scratch_target(
            scratch::Kind::BackdropPyramid(mips),
            padded.map(|n| (n / 4).max(1)),
            level,
        );
        let mut source = &backdrop.view;
        for (mip, target) in pyramid.mips.iter().enumerate() {
            let step = 4 << mip;
            let span = |start: u32, length: u32, axis: usize| {
                let end = start + length;
                let end = if end == size[axis] { padded[axis] } else { end };
                (start / step, end.div_ceil(step) - start / step)
            };
            let binding = gpu
                .materials
                .bind(&gpu.device, Some(source), None, material);
            let load = if material.bounded_pyramid {
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
            } else {
                // SAFETY: The pyramid pipeline uses `blend: None` and overwrites every
                // texel inside each padded footprint; glass shaders only sample inside
                // those padded footprints for this batch.
                wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() })
            };
            let mut pass = begin(encoder, target, None, load, wgpu::StoreOp::Store);
            pass.set_pipeline(self.blur_pipeline());
            pass.set_bind_group(
                blur_bindings::SOURCE_GROUP,
                binding.as_ref(),
                &[material.offset],
            );
            let stage = if mip == 0 { 2 } else { 3 };
            for &[x, y, width, height] in bounds {
                let (left, w) = span(x, width, 0);
                let (top, h) = span(y, height, 1);
                pass.set_scissor_rect(left, top, w, h);
                pass.draw(0..3, stage..stage + 1);
            }
            source = target;
        }
        pyramid
    }

    fn blur_backdrop_group(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        level: usize,
        backdrop: &wgpu::TextureView,
        size: [u32; 2],
        group: &[(usize, &Prepared, &BlurPlan)],
        first_touch: bool,
    ) -> Arc<scratch::Target> {
        let gpu = self.renderer;
        let [horizontal, result] = [
            scratch::Kind::BackdropHorizontal,
            scratch::Kind::BackdropGaussian,
        ]
        .map(|kind| gpu.scratch_target(kind, size, level));
        let blur = self.blur_pipeline();
        let dont_care = || {
            // SAFETY: The Gaussian blur pipeline uses `blend: None` and overwrites every
            // texel inside each draw's scissor rect; `blur_plan` pads horizontal scissors
            // by the full vertical support so vertical taps never sample unwritten texels.
            wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() })
        };
        let load_h = dont_care();
        let load_v = if first_touch {
            dont_care()
        } else {
            wgpu::LoadOp::Load
        };
        let steps = group[0].2.downsample_steps;
        let mut down_target: Option<Arc<scratch::Target>> = None;
        for step_idx in 0..steps {
            let source = down_target.as_ref().map_or(backdrop, |target| &target.view);
            let next_size = group[0].2.down_sizes[step_idx];
            let stage = group[0].2.down_stages[step_idx];
            let next = gpu.scratch_target(scratch::Kind::BackdropDownsample, next_size, level);
            let bindings: Vec<_> = group
                .iter()
                .map(|(_, material, _)| {
                    gpu.materials
                        .bind(&gpu.device, Some(source), None, material)
                })
                .collect();
            let mut p = begin(encoder, &next.view, None, dont_care(), wgpu::StoreOp::Store);
            p.set_pipeline(blur);
            for ((_, material, plan), binding) in group.iter().zip(&bindings) {
                let [x, y, w, h] = plan.down_scissors[step_idx];
                if w > 0 && h > 0 {
                    p.set_scissor_rect(x, y, w, h);
                    p.set_bind_group(
                        blur_bindings::SOURCE_GROUP,
                        binding.as_ref(),
                        &[material.offset],
                    );
                    p.draw(0..3, stage..stage + 1);
                }
            }
            drop(p);
            down_target = Some(next);
        }
        let blur_source = down_target.as_ref().map_or(backdrop, |target| &target.view);
        for (axis, target, source, load) in [
            (0u32, &horizontal.view, blur_source, load_h),
            (1u32, &result.view, &horizontal.view, load_v),
        ] {
            let bindings: Vec<_> = group
                .iter()
                .map(|(_, material, _)| {
                    gpu.materials
                        .bind(&gpu.device, Some(source), None, material)
                })
                .collect();
            let mut p = begin(encoder, target, None, load, wgpu::StoreOp::Store);
            p.set_pipeline(blur);
            for ((_, material, plan), binding) in group.iter().zip(&bindings) {
                let [x, y, w, h] = plan.scissors[axis as usize];
                p.set_scissor_rect(x, y, w, h);
                p.set_bind_group(
                    blur_bindings::SOURCE_GROUP,
                    binding.as_ref(),
                    &[material.offset],
                );
                p.draw(0..3, axis..axis + 1);
            }
        }
        result
    }

    fn blit_backdrop(&self, pass: &mut wgpu::RenderPass<'_>, source: &scratch::Target) {
        const BLIT_WGSL: &str = "
            @group(0) @binding(0) var src: texture_2d<f32>;
            @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                let x = f32((i << 1u) & 2u);
                let y = f32(i & 2u);
                return vec4f(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
            }
            @fragment fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
                return textureLoad(src, vec2i(pos.xy), 0);
            }
        ";
        let gpu = self.renderer;
        let pipeline = gpu.materials.blit.get_or_init(|| {
            let layout = gpu::pipeline_layout(
                &gpu.device,
                "Ika backdrop copy layout",
                &[Some(&gpu.image_layout)],
            );
            let shader = gpu::wgsl_module(&gpu.device, "Ika backdrop copy", BLIT_WGSL);
            gpu::render_pipeline(
                &gpu.device,
                "Ika backdrop copy",
                Some(&layout),
                &shader,
                ("vs", "fs"),
                None,
                None,
                &[Some(gpu::color_target(gpu.format, None))],
                1,
            )
        });
        let bg = source.image_bind(|| gpu.bind_image(&gpu.sampler, &source.view));
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bg.as_ref(), &[]);
        pass.draw(0..3, 0..1);
    }

    fn draw_backdrop_composite(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        state: &mut PassState,
        draw: &Draw,
        texture: &Arc<wgpu::BindGroup>,
        opacity: f32,
    ) {
        let opacity = f64::from(opacity);
        state.set_pipeline(pass, self.renderer.backdrop_composite_pipeline());
        pass.set_blend_constant(wgpu::Color {
            r: opacity,
            g: opacity,
            b: opacity,
            a: opacity,
        });
        state.clear_group1();
        pass.set_bind_group(geometry_bindings::IMAGE_GROUP, &**texture, &[]);
        pass.draw_indexed(draw.indices.clone(), 0, 0..1);
    }

    fn draw_segment(&self, pass: &mut wgpu::RenderPass<'_>, seed: Option<&Draw>, draws: &[Draw]) {
        let mut state = self.buffers.begin(pass);
        if let Some(seed) = seed {
            self.draw_draws(pass, &mut state, std::slice::from_ref(seed));
        }
        self.draw_draws(pass, &mut state, draws);
    }

    fn draw_draws(&self, pass: &mut wgpu::RenderPass<'_>, state: &mut PassState, draws: &[Draw]) {
        for draw in draws {
            if let Some(material) = draw.material() {
                self.draw_material(pass, state, draw, material, None, None);
            } else {
                let pipeline = match draw.kind {
                    DrawKind::Geometry {
                        pipeline: GeometryPipeline::Flat,
                        ..
                    } => &self.renderer.flat_pipeline,
                    DrawKind::Geometry {
                        pipeline: GeometryPipeline::PlusDarker,
                        ..
                    } => self.renderer.darker_pipeline(),
                    _ => &self.renderer.pipeline,
                };
                self.buffers
                    .draw_one(pass, state, pipeline, draw, None, false);
            }
        }
    }

    fn draw_material(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        state: &mut PassState,
        draw: &Draw,
        material: &Prepared,
        backdrop: Option<&wgpu::TextureView>,
        filtered: Option<&wgpu::TextureView>,
    ) {
        let gpu = self.renderer;
        let bindings = gpu
            .materials
            .bind(&gpu.device, backdrop, filtered, material);
        state.set_pipeline(pass, &material.pipeline);
        state.clear_group1();
        pass.set_bind_group(
            self::bindings::SURFACE_GROUP,
            &*bindings,
            &[material.offset],
        );
        pass.draw_indexed(draw.indices.clone(), 0, 0..1);
    }
}

fn must_precede(earlier: &Draw, later: &Draw) -> bool {
    if matches!(
        (&earlier.kind, &later.kind),
        (DrawKind::BackdropLayer { .. }, _) | (_, DrawKind::BackdropLayer { .. })
    ) {
        return true;
    }
    if (earlier.reads_backdrop() && earlier.backdrop_bounds().is_none())
        || (later.reads_backdrop() && later.backdrop_bounds().is_none())
    {
        return true;
    }
    if rects_overlap(earlier.screen_bounds, later.screen_bounds) {
        return true;
    }
    if earlier.reads_backdrop()
        && rects_overlap(earlier.backdrop_copy_bounds(), later.screen_bounds)
    {
        return true;
    }
    if later.reads_backdrop() && rects_overlap(earlier.screen_bounds, later.backdrop_copy_bounds())
    {
        return true;
    }
    false
}

/// Drop draws completely hidden behind a later opaque rectangle (such as an
/// opaque modal sheet or dialog) when no surviving intervening backdrop reader
/// samples their pixels.
pub(super) fn cull_occluded_draws(draws: &mut Vec<Draw>) {
    if !draws.iter().any(|d| d.opaque_bounds[2] > 0) {
        return;
    }
    let mut keep = vec![true; draws.len()];
    // Each entry: (opaque_rect, backdrop copy_bounds of surviving draws drawn
    // earlier than this occluder that could still sample inside opaque_rect).
    let mut occluders: Vec<([u32; 4], Vec<[u32; 4]>)> = Vec::new();
    for i in (0..draws.len()).rev() {
        let sb = draws[i].screen_bounds;
        let occluded = sb[2] > 0
            && sb[3] > 0
            && occluders.iter().any(|(occ, needed)| {
                rect_contained_in(sb, *occ, 0) && !needed.iter().any(|&r| rects_overlap(sb, r))
            });
        if occluded {
            keep[i] = false;
            continue;
        }
        if draws[i].reads_backdrop() {
            let need = if draws[i].backdrop_bounds().is_none() {
                [0, 0, u32::MAX, u32::MAX]
            } else {
                draws[i].backdrop_copy_bounds()
            };
            for (_, needed) in &mut occluders {
                needed.push(need);
            }
        }
        if draws[i].opaque_bounds[2] > 0 {
            occluders.push((draws[i].opaque_bounds, Vec::new()));
        }
    }
    let mut idx = 0;
    draws.retain(|_| {
        let k = keep[idx];
        idx += 1;
        k
    });
}

pub(super) fn reorder_backdrop_draws(draws: &mut [Draw]) {
    let Some(first_backdrop) = draws.iter().position(Draw::reads_backdrop) else {
        return;
    };
    // Hoist non-backdrop draws ahead of earlier non-overlapping backdrop readers
    // so independent background geometry finishes in the initial clear pass.
    for pos in first_backdrop + 1..draws.len() {
        if draws[pos].reads_backdrop() {
            continue;
        }
        let mut dst = pos;
        let mut crossed_backdrop = false;
        let mut best = pos;
        while dst > 0 && !must_precede(&draws[dst - 1], &draws[pos]) {
            dst -= 1;
            if draws[dst].reads_backdrop() {
                crossed_backdrop = true;
                best = dst;
            }
        }
        if crossed_backdrop {
            draws[best..=pos].rotate_right(1);
        }
    }
    // Hoist Gaussian blur backdrop draws (edge pockets) ahead of earlier
    // non-overlapping glass controls only when every blur draw behind glass can
    // clear all preceding non-blur backdrop readers (so top+bottom edge pockets
    // are never split across separate passes, and relative order is preserved).
    let is_non_blur_backdrop =
        |d: &Draw| d.reads_backdrop() && d.material().is_none_or(|m| m.blur.is_none());
    let blur_indices: Vec<usize> = (1..draws.len())
        .filter(|&i| {
            draws[i].material().is_some_and(|m| m.blur.is_some())
                && draws[..i].iter().any(is_non_blur_backdrop)
        })
        .collect();
    if !blur_indices.is_empty() {
        let mut targets = Vec::with_capacity(blur_indices.len());
        let mut all_clear = true;
        for &pos in &blur_indices {
            let mut dst = pos;
            let mut best = pos;
            while dst > 0 && !must_precede(&draws[dst - 1], &draws[pos]) {
                dst -= 1;
                if is_non_blur_backdrop(&draws[dst]) {
                    best = dst;
                }
            }
            if best == pos || draws[..best].iter().any(is_non_blur_backdrop) {
                all_clear = false;
                break;
            }
            targets.push((best, pos));
        }
        if all_clear {
            for (inserted, (best, pos)) in targets.into_iter().enumerate() {
                let dst = best + inserted;
                draws[dst..=pos].rotate_right(1);
            }
        }
    }
}

fn can_batch_backdrop(existing: &[Draw], candidate: &Draw) -> bool {
    let Some(cand_bounds) = candidate.backdrop_bounds() else {
        return false;
    };
    let cand_copy = candidate.backdrop_copy_bounds();
    let cand_mat = candidate.material();
    let cand_blur = cand_mat.and_then(|m| m.blur.as_ref());
    let cand_sibling = cand_mat.is_some_and(|m| m.sibling_batchable);
    for (idx, prev) in existing.iter().enumerate() {
        if prev.reads_backdrop() {
            let prev_sibling = prev.material().is_some_and(|m| m.sibling_batchable);
            // Keep sibling chrome separate from preceding edge-pocket blur batches
            // so top/bottom floating bars stay together in one shared pyramid.
            if cand_sibling && prev.material().is_some_and(|m| m.blur.is_some()) {
                return false;
            }
            let test_rect = if cand_sibling && prev_sibling {
                cand_bounds
            } else {
                cand_copy
            };
            if rects_overlap(prev.screen_bounds, test_rect) {
                return false;
            }
        } else {
            let tight = prev
                .material()
                .and_then(|m| m.caster_bounds)
                .unwrap_or(prev.screen_bounds);
            // A sibling control's own exterior cutout shadow sits immediately before it
            // and never paints inside `cand_bounds`, so it does not require a pass split.
            if cand_sibling
                && prev.material().is_some_and(|m| {
                    m.caster_bounds.is_some() && rect_contained_in(tight, cand_bounds, 4)
                })
            {
                continue;
            }
            let attached_to_sibling = cand_sibling
                && existing[..idx].iter().any(|prior| {
                    prior.reads_backdrop()
                        && prior.material().is_some_and(|m| m.sibling_batchable)
                        && rect_contained_in(tight, prior.screen_bounds, 4)
                });
            let (prev_rect, test_rect) = if attached_to_sibling {
                (tight, cand_bounds)
            } else {
                (prev.screen_bounds, cand_copy)
            };
            if rects_overlap(prev_rect, test_rect) {
                return false;
            }
        }
        // A clipped pyramid must be reduced independently of other lenses.
        if let (Some(a), Some(b)) = (prev.material(), cand_mat)
            && a.pyramid_levels > 0
            && b.pyramid_levels > 0
            && (a.bounded_pyramid || b.bounded_pyramid)
        {
            return false;
        }
        if let (Some(a), Some(b)) = (prev.material().and_then(|m| m.blur.as_ref()), cand_blur)
            && a.size == b.size
            && (a.sigma != b.sigma || a.uv_bounds != b.uv_bounds)
            && rects_overlap(a.scissors[1], b.scissors[1])
        {
            return false;
        }
    }
    true
}

fn backdrop_batch_end(draws: &[Draw], start: usize) -> usize {
    if draws[start].backdrop_bounds().is_none() {
        return start + 1;
    }
    let mut last_backdrop = start;
    let mut end = start + 1;
    while end < draws.len() {
        if draws[end].reads_backdrop() {
            if !can_batch_backdrop(&draws[start..end], &draws[end]) {
                break;
            }
            last_backdrop = end;
        }
        end += 1;
    }
    last_backdrop + 1
}

fn set_local_transform(inputs: &mut [[f32; 4]; 6], to_local: Affine2, origin: Vec2) {
    inputs[4] = to_local.matrix2.to_cols_array();
    inputs[5][..2].copy_from_slice(&to_local.transform_point2(origin).to_array());
}

fn begin<'encoder>(
    encoder: &'encoder mut wgpu::CommandEncoder,
    msaa: &wgpu::TextureView,
    resolve_target: Option<&wgpu::TextureView>,
    load: wgpu::LoadOp<wgpu::Color>,
    store: wgpu::StoreOp,
) -> wgpu::RenderPass<'encoder> {
    let color = [Some(gpu::color_attachment(
        msaa,
        resolve_target,
        load,
        store,
    ))];
    gpu::render_pass(encoder, "Ika 2D layer", &color, None)
}
