//! Unified GPU path tracer for `ika::scene_3d::Scene`:
//! uses native `wgpu::Features::EXPERIMENTAL_RAY_QUERY` (hardware BLAS/TLAS on Vulkan,
//! DX12, and Metal 3) whenever supported, with an automatic GPU compute BVH fallback.

use crate::shaders::scene_raytrace as shader;
use ika_compositing::wgpu_util::{self, Stage};
use panko::{Aabb3, Mat4, Vec3, math::landscape::DensityGrid};
use shader::{RtField, RtFieldNode, RtInstance};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
mod landscape;
pub use landscape::LandscapeIndex;

pub use crate::shaders::scene_raytrace::{RaytraceParams, RtBvhNode, RtTriangle};

pub struct Batch {
    pub triangles: std::ops::Range<usize>,
    pub transforms: Vec<[[f32; 4]; 3]>,
    pub tints: Vec<u32>,
}

pub struct Plan {
    batches: Vec<Batch>,
    pub(crate) params: RaytraceParams,
    triangles: Vec<RtTriangle>,
    fields: Vec<RtField>,
    field_nodes: Vec<RtFieldNode>,
    strand_instances: Vec<RtInstance>,
    strand_ids: Option<Arc<[i64]>>,
    plant_layout: DefaultHasher,
    density: Option<Arc<DensityGrid>>,
    optix: Option<(f32, bool)>,
    revision: u64,
}

impl Plan {
    pub fn new(params: RaytraceParams, triangles: Vec<RtTriangle>) -> Self {
        let mut batches = Vec::new();
        if !triangles.is_empty() {
            batches.push(Batch {
                tints: Vec::new(),
                triangles: 0..triangles.len(),
                transforms: vec![Mat4::IDENTITY.to_affine_rows()],
            });
        }
        Self::from_batches(params, triangles, batches).expect("identity ray-tracing batch")
    }

    pub fn from_batches(
        mut params: RaytraceParams,
        triangles: Vec<RtTriangle>,
        batches: Vec<Batch>,
    ) -> Result<Self, String> {
        let mut start = 0;
        for batch in &batches {
            if batch.triangles.start != start
                || batch.triangles.is_empty()
                || batch.transforms.is_empty()
                || (!batch.tints.is_empty() && batch.tints.len() != batch.transforms.len())
            {
                return Err("invalid ray-tracing geometry range".into());
            }
            start = batch.triangles.end;
        }
        if start != triangles.len() {
            return Err("ray-tracing geometry range mismatch".into());
        }
        // The pilot count is derived from the validated sample budget.
        // Raw uniforms must never underflow the production ray count.
        params.adaptive = [0.; 4];
        params.temporal = [0.; 4];
        params.grid_origin = [0.; 4];
        params.grid_size = [0.; 4];
        params.tri_count = start
            .try_into()
            .map_err(|_| "too many ray-tracing triangles")?;
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Ok(Self {
            batches,
            params,
            triangles,
            fields: Vec::new(),
            field_nodes: Vec::new(),
            strand_instances: Vec::new(),
            strand_ids: None,
            plant_layout: DefaultHasher::new(),
            density: None,
            optix: None,
            revision: NEXT.fetch_add(1, Ordering::Relaxed),
        })
    }

    pub fn with_lighting(
        mut self,
        light: Option<[f32; 4]>,
        sun: Option<[f32; 3]>,
        sky: Option<[f32; 3]>,
        haze: Option<[f32; 4]>,
        bounces: Option<u32>,
        sun_radius: Option<f32>,
    ) -> Self {
        if let Some(r) = sun_radius {
            self.params.sampling[0] = r.clamp(0., 45.).to_radians().tan();
        }
        if let Some(v) = light {
            self.params.light_dir = v
        }
        if let Some(v) = sun {
            self.params.sun[..3].copy_from_slice(&v)
        }
        if let Some(v) = sky {
            self.params.sky_top[..3].copy_from_slice(&v);
            self.params.sky_horizon[..3].copy_from_slice(&v)
        }
        if let Some(v) = haze {
            self.params.haze = v
        }
        if let Some(n) = bounces {
            self.params.sampling[3] = n.min(2) as f32
        }
        self
    }

    /// HDR denoising before tone mapping. Blend is the fraction of original radiance retained.
    pub fn with_optix(mut self, blend: f32, upscale: bool) -> Result<Self, String> {
        if self.params.land[0] <= 0. || !(0.0..=1.0).contains(&blend) {
            return Err("OptiX requires a landscape and a blend in 0..=1".into());
        }
        if !cfg!(ika_optix) {
            return Err("OptiX requires a native Linux build with CUDA and OptiX headers".into());
        }
        if upscale
            && (!self.params.width.is_multiple_of(2) || !self.params.height.is_multiple_of(2))
        {
            return Err("OptiX 2x reconstruction requires even output dimensions".into());
        }
        self.optix = Some((blend, upscale));
        Ok(self)
    }

    /// Accumulate consecutive HDR frames. Passing zero starts a new shot.
    pub fn with_history(mut self, frame: u32) -> Result<Self, String> {
        if self.optix.is_none() || frame >= 1 << 24 || self.params.weight_z.abs() <= 1.0e-6 {
            return Err("history requires perspective, OptiX and a 24-bit frame index".into());
        }
        self.params.temporal[0] = (frame + 1) as f32;
        Ok(self)
    }

    pub fn with_exposure(mut self, stops: f32) -> Self {
        self.params.sampling[1] = stops.clamp(-24., 24.).exp2();
        self
    }

    pub fn with_volume(
        mut self,
        kernels: &[[[f32; 4]; 3]],
        scatter: [f32; 4],
        camera_to_world: [[f32; 4]; 3],
    ) -> Result<Self, String> {
        let rows = kernels.as_flattened();
        self.params
            .volume
            .get_mut(..rows.len())
            .ok_or("too many volume kernels")?
            .copy_from_slice(rows);
        self.params.sampling[2] = kernels.len() as f32;
        self.params.scatter = scatter;
        self.params.camera_to_world = camera_to_world;
        Ok(self)
    }

    /// X-fastest extinction samples per world unit. The exterior is vacuum.
    pub fn with_density_grid(mut self, grid: Arc<DensityGrid>) -> Result<Self, String> {
        let inverse = grid.validated_inverse()?;
        if grid.samples.iter().all(|&v| v == 0.) {
            self.density = None;
            self.params.grid_size = [0.; 4];
            self.params.grid_origin = [0.; 4];
            return Ok(self);
        }
        let DensityGrid {
            origin,
            spacing,
            size,
            ..
        } = *grid;
        self.params.grid_origin = [origin[0], origin[1], origin[2], spacing.recip()];
        self.params.grid_size = [
            size[0] as f32,
            size[1] as f32,
            size[2] as f32,
            f32::from(grid.basis.is_some()),
        ];
        self.params.grid_inverse = inverse;
        self.density = Some(grid);
        Ok(self)
    }

    fn density_view(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
        let [width, height, depth_or_array_layers, _] =
            self.params.grid_size.map(|d| (d as u32).max(1));
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Ika extinction"),
            dimension: wgpu::TextureDimension::D3,
            texture_binding_view_dimension: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers,
            },
            format: wgpu::TextureFormat::R32Float,
            mip_level_count: 1,
            sample_count: 1,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        if let Some(density) = &self.density {
            crate::scene::write_image_pixels(
                queue,
                &texture,
                bytemuck::cast_slice(&density.samples),
            );
        }
        texture.create_view(&Default::default())
    }

    pub(crate) fn output_revision<C>(&self, textures: &[crate::scene::MeshTexture<'_, C>]) -> u64 {
        if textures.is_empty() {
            return self.revision;
        }
        // Live scene textures can change without rebuilding the geometry plan.
        let mut hash = DefaultHasher::new();
        self.revision.hash(&mut hash);
        for texture in textures {
            texture.revision.hash(&mut hash);
            texture.size.hash(&mut hash);
            std::mem::discriminant(&texture.pixels).hash(&mut hash);
        }
        hash.finish()
    }

    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(self.triangles.as_slice())
            + size_of_val(self.fields.as_slice())
            + size_of_val(self.field_nodes.as_slice())
            + size_of_val(self.strand_instances.as_slice())
            + self.strand_ids.as_deref().map_or(0, size_of_val)
            + self.density.as_deref().map_or(0, |grid| {
                size_of_val(grid) + size_of_val(grid.samples.as_ref())
            })
            + self
                .batches
                .iter()
                .map(|b| size_of_val(b.transforms.as_slice()) + size_of_val(b.tints.as_slice()))
                .sum::<usize>()
    }
}

#[derive(Default)]
pub(crate) struct RaytracePipelines {
    sw: std::cell::OnceCell<Stage<wgpu::ComputePipeline>>,
    hw: std::cell::OnceCell<Stage<wgpu::ComputePipeline>>,
    landscape: std::cell::OnceCell<LandscapePipelines>,
    sampler: std::cell::OnceCell<wgpu::Sampler>,
}

impl From<RtBvhNode> for RtFieldNode {
    fn from(node: RtBvhNode) -> Self {
        let [offset, count, next, _] = node.range;
        debug_assert!(count <= 1 && next <= 1 << f32::MANTISSA_DIGITS);
        let mut field = Self::new(node.bmin, node.bmax);
        field.bmin[3] = next as f32;
        if count == 1 {
            field.bmax[3] = (offset + 1) as f32;
        }
        field
    }
}

fn combined_bounds<T>(items: &[T], bounds: fn(&T) -> Aabb3) -> Aabb3 {
    let mut result = bounds(&items[0]);
    for item in &items[1..] {
        result.merge(bounds(item));
    }
    result
}

// Estimate child traversal cost with eight centroid bins on the long
// axis. For a fixed parent the common area denominator cancels.
fn area_split<T>(
    items: &mut [T],
    bounds: fn(&T) -> Aabb3,
    center: impl Fn(Aabb3) -> f32,
) -> Option<usize> {
    const BINS: usize = 8;
    if items.len() < BINS {
        return None;
    }
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for item in items.iter() {
        let c = center(bounds(item));
        lo = lo.min(c);
        hi = hi.max(c);
    }
    if hi <= lo {
        return None;
    }
    let scale = BINS as f32 / (hi - lo);
    let bin = |b| (((center(b) - lo) * scale) as usize).min(BINS - 1);
    let mut bins = [(0usize, Aabb3::EMPTY); BINS];
    for item in items.iter() {
        let b = bounds(item);
        let (count, extent) = &mut bins[bin(b)];
        *count += 1;
        extent.merge(b);
    }
    let cost = |b: Aabb3, n: usize| {
        let d = b.max - b.min;
        (d.x * d.y + d.y * d.z + d.z * d.x) * n as f32
    };
    let mut suffix = [Aabb3::EMPTY; BINS];
    let mut right = Aabb3::EMPTY;
    for i in (1..BINS).rev() {
        right.merge(bins[i].1);
        suffix[i] = right;
    }
    let mut left = Aabb3::EMPTY;
    let mut n = 0;
    let mut best = f32::INFINITY;
    let mut split = None;
    // Bound recursion even when most centers fall in a single bin.
    let minimum = items.len().div_ceil(BINS);
    for (i, &(count, b)) in bins[..BINS - 1].iter().enumerate() {
        left.merge(b);
        n += count;
        if n < minimum || items.len() - n < minimum {
            continue;
        }
        let score = cost(left, n) + cost(suffix[i + 1], items.len() - n);
        if score < best {
            best = score;
            split = Some(i);
        }
    }
    let plane = split?;
    let mut mid = 0;
    for i in 0..items.len() {
        if bin(bounds(&items[i])) <= plane {
            items.swap(mid, i);
            mid += 1;
        }
    }
    Some(mid)
}

// Threaded trees use the same absolute skip indices at both levels. Triangle indices
// stay local to their mesh, just like primitive_index in a hardware ray query.
fn build_tree<T, N: Default + From<RtBvhNode>>(
    items: &mut [T],
    offset: u32,
    leaf_size: usize,
    nodes: &mut Vec<N>,
    bounds: fn(&T) -> Aabb3,
) {
    let index = nodes.len();
    let Aabb3 { min: lo, max: hi } = combined_bounds(items, bounds);
    nodes.push(N::default());
    let count = if items.len() <= leaf_size {
        items.len() as u32
    } else {
        let d = hi - lo;
        let axis = if d.x >= d.y && d.x >= d.z {
            0
        } else if d.y >= d.z {
            1
        } else {
            2
        };
        let center = |b: Aabb3| b.min.to_array()[axis] + b.max.to_array()[axis];
        let mid = if leaf_size == 1
            && let Some(mid) = area_split(items, bounds, center)
        {
            mid
        } else {
            let mid = items.len() / 2;
            items.select_nth_unstable_by(mid, |a, b| {
                center(bounds(a)).total_cmp(&center(bounds(b)))
            });
            mid
        };
        let (left, right) = items.split_at_mut(mid);
        build_tree(left, offset, leaf_size, nodes, bounds);
        build_tree(right, offset + mid as u32, leaf_size, nodes, bounds);
        0
    };
    nodes[index] = RtBvhNode::new(
        [lo.x, lo.y, lo.z, 0.],
        [hi.x, hi.y, hi.z, 0.],
        [offset, count, nodes.len() as u32, 0],
    )
    .into();
}

fn triangle_bounds(t: &RtTriangle) -> Aabb3 {
    let points = [t.v0, t.v1, t.v2].map(|v| Vec3::new(v[0], v[1], v[2]));
    Aabb3::from_points(&points).expect("a triangle has three vertices")
}

fn placement(model: Mat4, span: [u32; 4]) -> Result<RtInstance, String> {
    let inverse = model.inverse().to_affine_rows();
    if !inverse.iter().flatten().all(|v| v.is_finite()) {
        return Err("singular ray-tracing instance".into());
    }
    let [x, y, z] = inverse;
    Ok(RtInstance::new(x, y, z, span))
}

fn placements(
    batches: &[Batch],
    triangles: &mut std::borrow::Cow<'_, [RtTriangle]>,
    hardware: bool,
) -> Result<(Vec<RtInstance>, Vec<RtBvhNode>), String> {
    let mut nodes = Vec::new();
    let mut rows = Vec::new();
    for (id, batch) in batches.iter().enumerate() {
        let bounds = (!hardware)
            .then(|| combined_bounds(&triangles[batch.triangles.clone()], triangle_bounds));
        for (i, &matrix) in batch.transforms.iter().enumerate() {
            let model = Mat4::from_affine_rows(matrix);
            let tint = batch.tints.get(i).copied().unwrap_or(0xffffff);
            let instance = placement(model, [batch.triangles.start as u32, 0, tint, 0])?;
            let world = bounds.map(|b| b.transformed(model)).unwrap_or_default();
            rows.push((instance, id, world));
        }
    }
    if rows.is_empty() {
        nodes.push(RtBvhNode::new([0.; 4], [0.; 4], [0; 4]));
        return Ok((
            vec![RtInstance::new([0.; 4], [0.; 4], [0.; 4], [0; 4])],
            nodes,
        ));
    }
    if !hardware {
        build_tree(&mut rows, 0, 1, &mut nodes, |row| row.2);
        let mut roots = Vec::new();
        for batch in batches {
            roots.push(nodes.len() as u32);
            build_tree(
                &mut triangles.to_mut()[batch.triangles.clone()],
                0,
                4,
                &mut nodes,
                triangle_bounds,
            );
        }
        for (instance, id, _) in &mut rows {
            instance.span[1] = roots[*id];
        }
    }
    Ok((
        rows.into_iter().map(|(instance, _, _)| instance).collect(),
        nodes,
    ))
}

fn storage_buffer<T: crate::gpu::UploadBytes>(
    device: &wgpu::Device,
    label: &str,
    items: &[T],
) -> Result<wgpu::Buffer, String> {
    // Runtime arrays still require one bindable element for an empty scene.
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size_of_val(items).max(size_of::<T>()) as u64,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: !items.is_empty(),
    });
    if !items.is_empty() {
        buffer
            .slice(..)
            .get_mapped_range_mut()
            .map_err(|e| format!("map {label}: {e}"))?
            .copy_from_slice(T::as_bytes(items));
        buffer.unmap();
    }
    Ok(buffer)
}

struct LandscapeHistory {
    plant_layout: u64,
    frame: f32,
    strand_ids: Option<Arc<[i64]>>,
    field_count: usize,
    fields: wgpu::Buffer,
    instances: wgpu::Buffer,
    camera: wgpu::Buffer,
    light: wgpu::TextureView,
}

struct LandscapePipelines {
    previous: std::cell::Cell<Option<LandscapeHistory>>,
    temporal: std::cell::OnceCell<Stage<wgpu::RenderPipeline>>,
    module: wgpu::ShaderModule,
    trace: [std::cell::OnceCell<Result<Stage<wgpu::RenderPipeline>, String>>; 3],
    resolve: Stage<wgpu::RenderPipeline>,
}

const LAYER_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const LAYERS: usize = 3;

impl LandscapePipelines {
    fn new(device: &wgpu::Device, output: wgpu::TextureFormat) -> Self {
        let module = wgpu_util::wgsl_module(device, "Ika analytic landscape", shader::WGSL);
        Self {
            previous: Default::default(),
            temporal: Default::default(),
            trace: Default::default(),
            resolve: Stage::fullscreen(
                device,
                &module,
                shader::BED_VERTEX_ENTRY,
                shader::BED_RESOLVE_ENTRY,
                output,
                0,
            ),
            module,
        }
    }

    fn trace(
        &self,
        device: &wgpu::Device,
        entry: &'static str,
    ) -> Result<&Stage<wgpu::RenderPipeline>, String> {
        let index = match entry {
            shader::BED_FRAGMENT_ENTRY => 0,
            shader::BED_PARALLEL_ENTRY => 1,
            shader::BED_MOVING_ENTRY => 2,
            _ => unreachable!(),
        };
        self.trace[index]
            .get_or_init(|| {
                let targets =
                    [(); LAYERS].map(|_| Some(wgpu_util::color_target(LAYER_FORMAT, None)));
                let errors = device.push_error_scope(wgpu::ErrorFilter::Validation);
                let pipeline = wgpu_util::render_pipeline(
                    device,
                    "Ika landscape trace",
                    None,
                    &self.module,
                    (shader::BED_VERTEX_ENTRY, entry),
                    None,
                    None,
                    &targets,
                    1,
                );
                if let Some(error) = pollster::block_on(errors.pop()) {
                    return Err(format!("compile Ika {entry}: {error}"));
                }
                Ok(Stage {
                    layout: pipeline.get_bind_group_layout(0),
                    pipeline,
                })
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    fn draw(
        &self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        encoder: &mut wgpu::CommandEncoder,
        plan: &Plan,
        (params, [width, height]): (&wgpu::Buffer, [u32; 2]),
        target: &wgpu::TextureView,
    ) -> Result<(), String> {
        let profile = std::env::var_os("IKA_PROFILE_RAYS").is_some();
        if plan.optix.is_some() {
            let info = device.adapter_info();
            if info.backend != wgpu::Backend::Vulkan || info.vendor != 0x10de {
                return Err("OptiX requires an NVIDIA Vulkan device".into());
            }
        }
        let adaptive = plan.params.adaptive[0] > 0.;
        let samples = plan.params.samples.max(1);
        // A raw Ika plan can bypass Ebi's validated sample range.
        if samples > 256 {
            return Err("analytic landscape supports up to 256 samples per pixel".into());
        }
        const INITIAL_SAMPLES: u32 = 4096;
        const MAX_SAMPLES: u32 = 32_768;
        const PATH_WIDTH: u32 = 256;
        let software = device.adapter_info().device_type == wgpu::DeviceType::Cpu;
        let capacity = if software {
            INITIAL_SAMPLES
        } else {
            MAX_SAMPLES
        };
        let sum_bytes = u64::from(capacity) * size_of::<shader::SampleSums>() as u64;
        let limits = device.limits();
        // Three scene buffers plus the tile header and per-path output.
        let supports = |bindings, bytes| {
            limits.max_storage_buffers_per_shader_stage >= bindings
                && limits.max_storage_buffers_in_fragment_stage >= bindings
                && bytes
                    <= limits
                        .max_storage_buffer_binding_size
                        .min(limits.max_buffer_size)
        };
        let supports_paths = supports(5, sum_bytes);
        // Keep fixed sampling available when writable fragment storage is
        // unavailable. An explicit adaptive budget must never silently change.
        let batched = if adaptive {
            if !supports_paths {
                return Err("adaptive landscape exceeds device fragment storage limits".into());
            }
            Some(self.trace(device, shader::BED_PARALLEL_ENTRY)?)
        } else if samples >= 8 && supports_paths {
            self.trace(device, shader::BED_PARALLEL_ENTRY).ok()
        } else {
            None
        };
        let parallel = batched.is_some();
        let temporal = plan.params.temporal[0] > 0.;
        let moving = temporal && samples == 1;
        // Keep one pipeline for the whole shot, including frame zero, to
        // avoid compiling a second copy of the complete terrain tracer.
        let stride = size_of::<shader::PlantMotion>() as u64;
        let motion_bytes = u64::from(width) * u64::from(height) * stride;
        if moving && !supports(6, motion_bytes) {
            return Err("plant motion exceeds device fragment storage limits".into());
        }
        let trace = match batched {
            Some(stage) => stage,
            None if moving => self.trace(device, shader::BED_MOVING_ENTRY)?,
            None => self.trace(device, shader::BED_FRAGMENT_ENTRY)?,
        };
        if profile {
            eprintln!("Ika landscape parallel paths: {parallel}");
        }
        let upload_start = std::time::Instant::now();
        let fields = storage_buffer(device, "Ika analytic inputs", &plan.fields)?;
        let nodes = storage_buffer(device, "Ika analytic BVH", &plan.field_nodes)?;
        let plant_layout = plan.plant_layout.finish();
        let history = self.previous.take().filter(|h| {
            h.plant_layout == plant_layout
                && h.frame + 1. == plan.params.temporal[0]
                && h.field_count == plan.fields.len()
                && h.strand_ids.is_some() == plan.strand_ids.is_some()
                && (moving || h.strand_ids == plan.strand_ids)
                && h.light.texture().width() == plan.params.width
                && h.light.texture().height() == plan.params.height
        });
        // span.x is unused by analytic traversal. Put the previous slot there
        // only when IDs change, leaving static batches allocation-free.
        let mut placements = std::borrow::Cow::Borrowed(plan.strand_instances.as_slice());
        if moving
            && let Some(current) = &plan.strand_ids
            && let Some(previous) = history.as_ref().and_then(|h| h.strand_ids.as_ref())
            && current != previous
        {
            let slots = previous
                .iter()
                .enumerate()
                .map(|(i, &id)| (id, i as u32))
                .collect::<std::collections::HashMap<_, _>>();
            for (placement, id) in placements.to_mut().iter_mut().zip(current.iter()) {
                placement.span[0] = slots.get(id).copied().unwrap_or(u32::MAX);
            }
        }
        let instances = storage_buffer(device, "Ika strand placements", &placements)?;
        let motion = moving.then(|| {
            wgpu_util::buffer(
                device,
                "Ika plant displacement",
                motion_bytes,
                wgpu::BufferUsages::STORAGE,
            )
        });
        let upload = upload_start.elapsed();
        let mut desc = crate::texture_descriptor_2d(
            "Ika landscape layers",
            [width, height],
            1,
            1,
            LAYER_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        desc.size.depth_or_array_layers = LAYERS as u32;
        if plan.optix.is_some() {
            desc.usage |= wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST;
        }
        let texture = device.create_texture(&desc);
        let layers = |texture: &wgpu::Texture| {
            std::array::from_fn::<_, LAYERS, _>(|layer| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: layer as u32,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
        };
        let views = layers(&texture);
        let attachments_for = |op| {
            move |view| {
                Some(wgpu_util::color_attachment(
                    view,
                    None,
                    wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    op,
                ))
            }
        };
        let mut attachments = views.each_ref().map(attachments_for(wgpu::StoreOp::Store));
        let scratch = if parallel {
            let header = wgpu_util::buffer(
                device,
                "Ika landscape tile",
                5 * 4,
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );
            let sums = wgpu_util::buffer(
                device,
                "Ika landscape paths",
                sum_bytes,
                wgpu::BufferUsages::STORAGE,
            );
            // The path pass only writes storage. Discard its color targets
            // without touching earlier tiles in the full-size guide texture.
            desc.size.width = PATH_WIDTH;
            desc.size.height = capacity.div_ceil(PATH_WIDTH);
            let targets = layers(&device.create_texture(&desc));
            Some((header, sums, targets))
        } else {
            None
        };
        let discard = scratch.as_ref().map(|(_, _, views)| {
            views
                .each_ref()
                .map(attachments_for(wgpu::StoreOp::Discard))
        });
        let density = plan.density_view(device, queue);
        let mut bindings = vec![
            wgpu_util::bg_buf(shader::PARAMS_BINDING, params),
            wgpu_util::bg_tex(shader::DENSITY_GRID_BINDING, &density),
            wgpu_util::bg_buf(shader::FIELDS_BINDING, &fields),
            wgpu_util::bg_buf(shader::FIELD_NODES_BINDING, &nodes),
            wgpu_util::bg_buf(shader::INSTANCES_BINDING, &instances),
        ];
        if let Some((header, sums, _)) = &scratch {
            bindings.extend([
                wgpu_util::bg_buf(shader::SAMPLE_TILE_BINDING, header),
                wgpu_util::bg_buf(shader::SAMPLE_SUMS_BINDING, sums),
            ]);
        }
        if let Some(motion) = &motion {
            let (old_fields, old_instances) = history
                .as_ref()
                .map_or((&fields, &instances), |h| (&h.fields, &h.instances));
            bindings.extend([
                wgpu_util::bg_buf(shader::PRIOR_FIELDS_BINDING, old_fields),
                wgpu_util::bg_buf(shader::PRIOR_INSTANCES_BINDING, old_instances),
                wgpu_util::bg_buf(shader::PLANT_MOTION_BINDING, motion),
            ]);
        }
        let inputs = wgpu_util::bind_group(device, "Ika landscape input", &trace.layout, &bindings);
        // Keep at most one landscape tile in flight. Scissoring alone still
        // lets a long offline render fill the display GPU's entire queue.
        // Aim for one refresh interval and limit growth across scene changes.
        use std::time::{Duration, Instant};
        const TARGET: Duration = Duration::from_millis(16);

        // A software adapter may compile the pipeline on its first poll.
        // It does not share the desktop GPU's execution queue.
        let timeout = (!software).then_some(Duration::from_secs(2));
        let mut tile_count = 0u64;
        let mut slowest = Duration::ZERO;
        let mut total = Duration::ZERO;
        let mut budget = INITIAL_SAMPLES;
        let mut y = 0;
        while y < height {
            let rows = (budget / samples / 16).clamp(1, 16).min(height - y);
            let mut x = 0;
            while x < width {
                let columns = (budget / samples / rows).max(1).min(width - x);
                let mut tile = device.create_command_encoder(&Default::default());
                let area = columns * rows;
                let paths = area * (samples - plan.params.adaptive[2] as u32);
                let pitch = PATH_WIDTH.min(paths);
                let stages = if let Some((header, _, _)) = &scratch {
                    queue.write_buffer(
                        header,
                        0,
                        bytemuck::cast_slice(&[x, y, columns, area, pitch]),
                    );
                    (if adaptive { 1 } else { 2 })..=3
                } else {
                    0..=0
                };
                for stage in stages {
                    let (targets, rect) = if stage == 2 {
                        (
                            discard.as_ref().expect("parallel targets"),
                            [0, 0, pitch, paths.div_ceil(pitch)],
                        )
                    } else {
                        (&attachments, [x, y, columns, rows])
                    };
                    let mut pass =
                        wgpu_util::render_pass(&mut tile, "Ika landscape trace", targets, None);
                    pass.set_pipeline(&trace.pipeline);
                    pass.set_bind_group(0, &inputs, &[]);
                    let [left, top, w, h] = rect;
                    pass.set_scissor_rect(left, top, w, h);
                    pass.draw(0..3, stage..stage + 1);
                }
                let started = Instant::now();
                let submission_index = crate::submit(queue, tile)?;
                device
                    .poll(wgpu::PollType::Wait {
                        submission_index,
                        timeout,
                    })
                    .map_err(|e| format!("landscape tile at ({x}, {y}) failed: {e}"))?;
                let elapsed = started.elapsed();
                tile_count += 1;
                total += elapsed;
                slowest = slowest.max(elapsed);
                if !software {
                    if elapsed > TARGET * 2 {
                        budget = (budget / 2).max(rows * samples);
                    } else if elapsed < TARGET / 2 && columns * rows * samples >= budget / 2 {
                        budget = (budget * 2).min(MAX_SAMPLES);
                    }
                }
                if x == 0 && y == 0 {
                    for layer in attachments.iter_mut().flatten() {
                        layer.ops.load = wgpu::LoadOp::Load;
                    }
                }
                x += columns;
            }
            y += rows;
        }
        if profile {
            eprintln!("Ika landscape buffer creation and upload: {upload:?}");
            eprintln!(
                "Ika landscape submit and wait: {tile_count} tiles, {total:?} total, {slowest:?} slowest"
            );
        }
        let array_view = wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        };
        // Keep the two trace-resolution guides when OptiX replaces beauty.
        // Their spare alpha channels carry hit distance and moving coverage.
        let guides = temporal.then(|| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_array_layer: 1,
                ..array_view.clone()
            })
        });
        #[cfg(ika_optix)]
        let texture = if let Some((blend, upscale)) = plan.optix {
            let started = Instant::now();
            let beauty = landscape::denoise_landscape(device, queue, texture, blend, upscale)?;
            if profile {
                eprintln!(
                    "Ika OptiX HDR via Vulkan external memory: {:?}, {width}x{height} input, original blend {blend}",
                    started.elapsed()
                );
            }
            beauty
        } else {
            texture
        };
        let layers = texture.create_view(&array_view);
        let array = if let Some(guides) = guides {
            let [width, height] = [texture.width(), texture.height()];
            let stage = self.temporal.get_or_init(|| {
                wgpu_util::Stage::fullscreen(
                    device,
                    &self.module,
                    shader::BED_VERTEX_ENTRY,
                    shader::BED_HISTORY_ENTRY,
                    LAYER_FORMAT,
                    0,
                )
            });
            // Multi-sample lighting uses averaged guides with no unique plant hit.
            let motion = motion.unwrap_or_else(|| {
                wgpu_util::buffer(
                    device,
                    "Ika unused displacement",
                    stride,
                    wgpu::BufferUsages::STORAGE,
                )
            });
            let (camera, light) = history
                .as_ref()
                .map_or((params, &layers), |h| (&h.camera, &h.light));
            let output = device.create_texture(&crate::texture_descriptor_2d(
                "Ika temporal HDR",
                [width, height],
                1,
                1,
                LAYER_FORMAT,
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            ));
            stage.draw(
                device,
                encoder,
                0,
                &[
                    wgpu_util::bg_buf(shader::PARAMS_BINDING, params),
                    wgpu_util::bg_tex(shader::BED_LAYERS_BINDING, &layers),
                    wgpu_util::bg_tex(shader::BED_GUIDES_BINDING, &guides),
                    wgpu_util::bg_buf(shader::PRIOR_CAMERA_BINDING, camera),
                    wgpu_util::bg_tex(shader::PRIOR_LIGHT_BINDING, light),
                    wgpu_util::bg_buf(shader::PLANT_MOTION_BINDING, &motion),
                ],
                &output.create_view(&Default::default()),
            );
            let result = output.create_view(&array_view);
            self.previous.set(Some(LandscapeHistory {
                plant_layout,
                frame: plan.params.temporal[0],
                strand_ids: plan.strand_ids.clone(),
                field_count: plan.fields.len(),
                fields,
                instances,
                camera: params.clone(),
                light: result.clone(),
            }));
            result
        } else {
            layers
        };
        self.resolve.draw(
            device,
            encoder,
            0,
            &[
                wgpu_util::bg_buf(shader::PARAMS_BINDING, params),
                wgpu_util::bg_tex(shader::BED_LAYERS_BINDING, &array),
            ],
            target,
        );
        Ok(())
    }
}

impl RaytracePipelines {
    pub(crate) fn discard_history(&self) {
        if let Some(pipelines) = self.landscape.get() {
            pipelines.previous.set(None);
        }
    }

    pub(crate) fn encode(
        &self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        encoder: &mut wgpu::CommandEncoder,
        plan: &Plan,
        (atlas_view, premultiplied): &(wgpu::TextureView, bool),
        layout: &panko::math::atlas::Atlas,
        target: &wgpu::TextureView,
    ) -> Result<(), String> {
        let mut params = plan.params;
        params.adaptive[3] = f32::from(plan.optix.is_some());
        // Scale the focal plane and ray footprint together to preserve framing.
        if matches!(plan.optix, Some((_, true))) {
            params.adaptive[3] = 2.;
            params.width /= 2;
            params.height /= 2;
            params.zoom *= 0.5;
        }
        let (width, height) = (params.width, params.height);
        let limits = device.limits();
        let row_bytes = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        params.row_stride = row_bytes / 4;
        let max_bytes = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        if plan.density.is_some() {
            if limits.max_texture_dimension_3d
                < params.grid_size[..3].iter().copied().fold(0., f32::max) as u32
            {
                return Err("density grid exceeds device 3D texture limit".into());
            }
            if std::env::var_os("IKA_PROFILE_RAYS").is_some() {
                eprintln!("Ika GPU density grid {:?}", &params.grid_size[..3]);
            }
        }
        let params_buf = wgpu_util::buffer_init_bytes(
            device,
            "Ika RT params",
            params.as_bytes(),
            wgpu::BufferUsages::UNIFORM,
        );
        if params.land[0] > 0. {
            if size_of_val(plan.fields.as_slice())
                .max(size_of_val(plan.field_nodes.as_slice()))
                .max(size_of_val(plan.strand_instances.as_slice())) as u64
                > max_bytes
            {
                return Err("landscape storage exceeds device limits".into());
            }
            if std::env::var_os("IKA_PROFILE_RAYS").is_some() {
                eprintln!(
                    "Ika wgpu fragment BVH, {width}x{height}, {} samples, 0 triangles, {} placements, {} volume kernels",
                    params.samples,
                    plan.strand_instances.len(),
                    params.sampling[2]
                );
                eprintln!(
                    "Ika analytic surfaces: {} fields, {} BVH nodes, 2 neural materials, {} image tiles",
                    plan.fields.len(),
                    plan.field_nodes.len(),
                    layout.tiles.len()
                );
            }
            return self
                .landscape
                .get_or_init(|| LandscapePipelines::new(device, target.texture().format()))
                .draw(
                    (device, queue),
                    encoder,
                    plan,
                    (&params_buf, [width, height]),
                    target,
                );
        }
        let out_bytes = u64::from(row_bytes) * u64::from(height);
        if out_bytes.max(size_of_val(plan.triangles.as_slice()) as u64) > max_bytes {
            return Err("ray-tracing storage exceeds device limits".into());
        }
        let instance_count = plan
            .batches
            .iter()
            .map(|b| b.transforms.len())
            .sum::<usize>();
        if (instance_count * size_of::<RtInstance>()) as u64 > max_bytes {
            return Err("instance storage exceeds device limits".into());
        }
        let use_hw = !plan.triangles.is_empty()
            && instance_count <= limits.max_tlas_instance_count.min(1 << 24) as usize
            && device
                .features()
                .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY);
        if std::env::var_os("IKA_PROFILE_RAYS").is_some() {
            let traversal = if use_hw {
                "hardware ray queries"
            } else {
                "compute BVH"
            };
            eprintln!(
                "Ika wgpu {traversal}, {width}x{height}, {} samples, {} triangles, {instance_count} placements, {} volume kernels",
                params.samples,
                plan.triangles.len(),
                params.sampling[2]
            );
        }
        let mut tri_upload = std::borrow::Cow::Borrowed(plan.triangles.as_slice());
        // Patch atlas coordinates only when needed. The software BVH also
        // needs a private copy to sort triangles without mutating the plan.
        if !layout.tiles.is_empty() {
            for tri in tri_upload.to_mut() {
                if tri.n0[3] > 0.5 {
                    let index = tri.uv2_pad[2] as usize;
                    if index >= layout.tiles.len() {
                        return Err("invalid ray-tracing texture index".into());
                    }
                    tri.atlas = layout.region(index, tri.atlas);
                    tri.n0[3] = if *premultiplied { 2. } else { 1. };
                }
            }
        } else if tri_upload.iter().any(|tri| tri.n0[3] > 0.5) {
            return Err("missing ray-tracing texture".into());
        }
        let (instances, bvh_nodes) = placements(&plan.batches, &mut tri_upload, use_hw)?;
        if size_of_val(bvh_nodes.as_slice()) as u64 > max_bytes {
            return Err("BVH exceeds device limits".into());
        }
        let instance_buf = storage_buffer(device, "Ika RT instances", &instances)?;
        let tri_buf = storage_buffer(device, "Ika RT triangles", &tri_upload)?;
        let out_buf = wgpu_util::buffer(
            device,
            "Ika RT output",
            out_bytes,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        );
        let (_blas_keepalive, tlas_opt) =
            if use_hw {
                let mut verts: Vec<[f32; 3]> = Vec::with_capacity(tri_upload.len() * 3);
                for t in tri_upload.iter() {
                    verts.push([t.v0[0], t.v0[1], t.v0[2]]);
                    verts.push([t.v1[0], t.v1[1], t.v1[2]]);
                    verts.push([t.v2[0], t.v2[1], t.v2[2]]);
                }
                let blas_vbuf = wgpu_util::buffer_init_bytes(
                    device,
                    "Ika RT BLAS vertices",
                    bytemuck::cast_slice(&verts),
                    wgpu::BufferUsages::BLAS_INPUT,
                );
                let sizes = plan
                .batches
                .iter()
                .map(|batch| wgpu::BlasTriangleGeometrySizeDescriptor {
                    vertex_format: wgpu::VertexFormat::Float32x3,
                    vertex_count: (batch.triangles.len() * 3) as u32,
                    index_format: None,
                    index_count: None,
                    // A zero cutoff always accepts the hit in scene_hit_accepted.
                    // Let the traversal hardware commit these triangles directly.
                    flags: if tri_upload[batch.triangles.clone()].iter().all(|t| t.v2[3] == 0.0) {
                        wgpu::AccelerationStructureGeometryFlags::OPAQUE
                    } else {
                        wgpu::AccelerationStructureGeometryFlags::NO_DUPLICATE_ANY_HIT_INVOCATION
                    },
                })
                .collect::<Vec<_>>();
                let blases = sizes
                    .iter()
                    .map(|size_desc| {
                        device.create_blas(
                            &wgpu::CreateBlasDescriptor {
                                label: Some("Ika RT BLAS"),
                                flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE
                                    | wgpu::AccelerationStructureFlags::LOW_MEMORY,
                                update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                            },
                            wgpu::BlasGeometrySizeDescriptors::Triangles {
                                descriptors: vec![size_desc.clone()],
                            },
                        )
                    })
                    .collect::<Vec<_>>();
                let mut tlas = device.create_tlas(&wgpu::CreateTlasDescriptor {
                    label: Some("Ika RT TLAS"),
                    max_instances: instance_count as u32,
                    flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                    update_mode: wgpu::AccelerationStructureUpdateMode::Build,
                });
                let mut slot = 0;
                for (batch, blas) in plan.batches.iter().zip(&blases) {
                    for &matrix in &batch.transforms {
                        tlas[slot] = Some(wgpu::TlasInstance::new(
                            blas,
                            bytemuck::cast(matrix),
                            slot as u32,
                            0xFF,
                            0,
                            wgpu::AccelerationStructureInstanceFlags::empty(),
                        ));
                        slot += 1;
                    }
                }
                let entries = plan
                    .batches
                    .iter()
                    .zip(&blases)
                    .zip(&sizes)
                    .map(|((batch, blas), size_desc)| wgpu::BlasBuildEntry {
                        blas,
                        geometry: wgpu::BlasGeometries::TriangleGeometries(vec![
                            wgpu::BlasTriangleGeometry {
                                size: size_desc,
                                vertex_buffer: &blas_vbuf,
                                first_vertex: (batch.triangles.start * 3) as u32,
                                vertex_stride: 12,
                                index_buffer: None,
                                first_index: None,
                                transform_buffer: None,
                                transform_buffer_offset: None,
                            },
                        ]),
                    })
                    .collect::<Vec<_>>();
                encoder.build_acceleration_structures(entries.iter(), std::iter::once(&tlas));
                (Some((blases, blas_vbuf)), Some(tlas))
            } else {
                (None, None)
            };

        let (pipeline, source) = if use_hw {
            (&self.hw, shader::WGSL_HW_RT)
        } else {
            (&self.sw, shader::WGSL)
        };
        let stage = pipeline.get_or_init(|| {
            let module = wgpu_util::wgsl_module(device, "Ika scene raytrace", source);
            Stage::compute(device, &module, shader::RAYTRACE_MAIN_ENTRY, 0)
        });
        let bvh_buf;
        let acceleration = if let Some(tlas) = &tlas_opt {
            wgpu_util::bg_tlas(shader::SCENE_TLAS_BINDING, tlas)
        } else {
            bvh_buf = storage_buffer(device, "Ika RT BVH", &bvh_nodes)?;
            wgpu_util::bg_buf(shader::BVH_NODES_BINDING, &bvh_buf)
        };
        let sampler = self.sampler.get_or_init(|| {
            wgpu_util::sampler(
                device,
                "Ika RT atlas sampler",
                true,
                true,
                [wgpu::AddressMode::ClampToEdge; 2],
            )
        });
        let density = plan.density_view(device, queue);
        let bindings = [
            wgpu_util::bg_buf(shader::PARAMS_BINDING, &params_buf),
            wgpu_util::bg_tex(shader::DENSITY_GRID_BINDING, &density),
            wgpu_util::bg_buf(shader::OUTPUT_PIXELS_BINDING, &out_buf),
            wgpu_util::bg_buf(shader::TRIANGLES_BINDING, &tri_buf),
            wgpu_util::bg_buf(shader::INSTANCES_BINDING, &instance_buf),
            acceleration,
            wgpu_util::bg_tex(shader::ATLAS_TEXTURE_BINDING, atlas_view),
            wgpu_util::bg_sampler(shader::ATLAS_SAMPLER_BINDING, sampler),
        ];
        let bg = wgpu_util::bind_group(device, "Ika RT bind group", &stage.layout, &bindings);
        wgpu_util::dispatch_compute(
            encoder,
            Some("Ika mesh raytrace"),
            &stage.pipeline,
            &bg,
            [width.div_ceil(8), height.div_ceil(8), 1],
        );
        let target = target.texture();
        encoder.copy_buffer_to_texture(
            wgpu::TexelCopyBufferInfo {
                buffer: &out_buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes),
                    rows_per_image: Some(height),
                },
            },
            target.as_image_copy(),
            target.size(),
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_raytrace_hw_rt_wgsl_passes_naga_validation() {
        assert!(shader::WGSL_HW_RT.starts_with("enable wgpu_ray_query;"));
        let module = naga::front::wgsl::parse_str(shader::WGSL_HW_RT).unwrap_or_else(|e| {
            panic!(
                "parse scene_raytrace_hw_rt.wgsl failed:\n{}",
                e.emit_to_string(shader::WGSL_HW_RT)
            )
        });
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::RAY_QUERY,
        );
        validator.validate(&module).unwrap_or_else(|e| {
            panic!(
                "validate scene_raytrace_hw_rt.wgsl failed:\n{}",
                e.emit_to_string(shader::WGSL_HW_RT)
            )
        });
    }
}
