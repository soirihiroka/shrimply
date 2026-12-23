//! Shared WebGPU pipeline, bind-group, buffer, texture, sampler, pass, and shader helpers.

use std::borrow::Cow;
use wgpu::util::DeviceExt;

pub struct Stage<P> {
    pub pipeline: P,
    pub layout: wgpu::BindGroupLayout,
}

impl Stage<wgpu::RenderPipeline> {
    pub fn fullscreen(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        vertex_entry: &str,
        fragment_entry: &str,
        format: wgpu::TextureFormat,
        group: u32,
    ) -> Self {
        let pipeline = render_pipeline(
            device,
            fragment_entry,
            None,
            shader,
            (vertex_entry, fragment_entry),
            None,
            None,
            &[Some(color_target(format, None))],
            1,
        );
        let layout = pipeline.get_bind_group_layout(group);
        Self { pipeline, layout }
    }

    pub fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        group: u32,
        entries: &[wgpu::BindGroupEntry<'_>],
        target: &wgpu::TextureView,
    ) {
        let input = bind_group(device, "Ika compositor input", &self.layout, entries);
        let mut pass = render_pass(
            encoder,
            "Ika texture compositor",
            &[Some(color_attachment(
                target,
                None,
                // SAFETY: `Stage::fullscreen` uses `blend: None` and `ColorWrites::ALL`,
                // and `draw` renders a fullscreen triangle overwriting every pixel in `target`.
                wgpu::LoadOp::DontCare(unsafe { wgpu::LoadOpDontCare::enabled() }),
                wgpu::StoreOp::Store,
            ))],
            None,
        );
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(group, &input, &[]);
        pass.draw(0..3, 0..1);
    }
}

impl Stage<wgpu::ComputePipeline> {
    pub fn compute(
        device: &wgpu::Device,
        shader: &wgpu::ShaderModule,
        entry: &str,
        group: u32,
    ) -> Self {
        let pipeline = compute_pipeline(device, entry, None, shader, entry);
        let layout = pipeline.get_bind_group_layout(group);
        Self { pipeline, layout }
    }
}

pub fn wgsl_module<'a>(
    device: &wgpu::Device,
    label: &str,
    source: impl Into<Cow<'a, str>>,
) -> wgpu::ShaderModule {
    let source = match source.into() {
        Cow::Borrowed(s) => Cow::Borrowed(s.trim_end_matches('\0')),
        Cow::Owned(mut s) => {
            while s.ends_with('\0') {
                s.pop();
            }
            Cow::Owned(s)
        }
    };
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source),
    })
}

pub fn buffer(
    device: &wgpu::Device,
    label: &str,
    size: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: false,
    })
}

pub fn buffer_init_bytes(
    device: &wgpu::Device,
    label: &str,
    contents: &[u8],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents,
        usage,
    })
}

pub fn texture_2d(
    device: &wgpu::Device,
    label: &str,
    [width, height]: [u32; 2],
    mip_level_count: u32,
    sample_count: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count,
        sample_count,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        texture_binding_view_dimension: None,
        view_formats: &[],
    })
}

pub fn mip_view(texture: &wgpu::Texture, base_mip_level: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        base_mip_level,
        mip_level_count: Some(1),
        ..Default::default()
    })
}

pub fn texture_view_2d(
    device: &wgpu::Device,
    label: &str,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    sample_count: u32,
    usage: wgpu::TextureUsages,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = texture_2d(device, label, size, 1, sample_count, format, usage);
    let view = texture.create_view(&Default::default());
    (texture, view)
}

pub fn bgl_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    ty: wgpu::BindingType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    }
}

pub fn bgl_buffer(
    binding: u32,
    visibility: wgpu::ShaderStages,
    ty: wgpu::BufferBindingType,
    has_dynamic_offset: bool,
    min_binding_size: Option<u64>,
) -> wgpu::BindGroupLayoutEntry {
    bgl_entry(
        binding,
        visibility,
        wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset,
            min_binding_size: min_binding_size.and_then(wgpu::BufferSize::new),
        },
    )
}

pub fn texture_binding(filterable: bool, multisampled: bool) -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled,
    }
}

pub fn bgl_texture(
    binding: u32,
    visibility: wgpu::ShaderStages,
    filterable: bool,
    multisampled: bool,
) -> wgpu::BindGroupLayoutEntry {
    bgl_entry(
        binding,
        visibility,
        texture_binding(filterable, multisampled),
    )
}

pub fn bgl_sampler(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    bgl_entry(
        binding,
        visibility,
        wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
    )
}

pub fn bind_group_layout(
    device: &wgpu::Device,
    label: &str,
    entries: &[wgpu::BindGroupLayoutEntry],
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries,
    })
}

pub fn pipeline_layout(
    device: &wgpu::Device,
    label: &str,
    layouts: &[Option<&wgpu::BindGroupLayout>],
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: layouts,
        immediate_size: 0,
    })
}

pub fn bg_entry<'a>(binding: u32, resource: wgpu::BindingResource<'a>) -> wgpu::BindGroupEntry<'a> {
    wgpu::BindGroupEntry { binding, resource }
}

pub fn bg_buf(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    bg_entry(binding, buffer.as_entire_binding())
}

pub fn bg_tex(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    bg_entry(binding, wgpu::BindingResource::TextureView(view))
}

pub fn bg_sampler(binding: u32, sampler: &wgpu::Sampler) -> wgpu::BindGroupEntry<'_> {
    bg_entry(binding, wgpu::BindingResource::Sampler(sampler))
}

pub fn bind_group(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    entries: &[wgpu::BindGroupEntry<'_>],
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries,
    })
}

pub fn compute_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: Option<&wgpu::PipelineLayout>,
    module: &wgpu::ShaderModule,
    entry_point: &str,
) -> wgpu::ComputePipeline {
    let cache = pipeline_cache(device);
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout,
        module,
        entry_point: Some(entry_point),
        compilation_options: Default::default(),
        cache: cache.as_ref(),
    })
}

pub fn dispatch_compute(
    encoder: &mut wgpu::CommandEncoder,
    label: Option<&str>,
    pipeline: &wgpu::ComputePipeline,
    bindings: &wgpu::BindGroup,
    [x, y, z]: [u32; 3],
) {
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label,
        timestamp_writes: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bindings, &[]);
    pass.dispatch_workgroups(x, y, z);
}

pub fn dispatch_2d(pass: &mut wgpu::ComputePass<'_>, [w, h]: [u32; 2], [cols, rows, _]: [u32; 3]) {
    pass.dispatch_workgroups(w.div_ceil(cols), h.div_ceil(rows), 1);
}

pub fn color_target(
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend,
        write_mask: wgpu::ColorWrites::ALL,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_pipeline<'a>(
    device: &wgpu::Device,
    label: &str,
    layout: Option<&wgpu::PipelineLayout>,
    module: &wgpu::ShaderModule,
    (vertex_entry, fragment_entry): (&str, &str),
    vertex_buffer: Option<wgpu::VertexBufferLayout<'a>>,
    depth_stencil: Option<wgpu::DepthStencilState>,
    targets: &[Option<wgpu::ColorTargetState>],
    samples: u32,
) -> wgpu::RenderPipeline {
    let buffers = vertex_buffer.map(Some);
    let buffers: &[Option<wgpu::VertexBufferLayout<'_>>] = match &buffers {
        Some(b) => std::slice::from_ref(b),
        None => &[],
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vertex_entry),
            compilation_options: Default::default(),
            buffers,
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment_entry),
            compilation_options: Default::default(),
            targets,
        }),
        primitive: Default::default(),
        depth_stencil,
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        multiview_mask: None,
        cache: pipeline_cache(device).as_ref(),
    })
}

pub fn blend_component(
    src_factor: wgpu::BlendFactor,
    dst_factor: wgpu::BlendFactor,
) -> wgpu::BlendComponent {
    wgpu::BlendComponent {
        src_factor,
        dst_factor,
        operation: wgpu::BlendOperation::Add,
    }
}

pub fn uniform_blend(
    src_factor: wgpu::BlendFactor,
    dst_factor: wgpu::BlendFactor,
) -> wgpu::BlendState {
    let component = blend_component(src_factor, dst_factor);
    wgpu::BlendState {
        color: component,
        alpha: component,
    }
}

pub fn color_attachment<'a>(
    view: &'a wgpu::TextureView,
    resolve_target: Option<&'a wgpu::TextureView>,
    load: wgpu::LoadOp<wgpu::Color>,
    store: wgpu::StoreOp,
) -> wgpu::RenderPassColorAttachment<'a> {
    wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target,
        ops: wgpu::Operations { load, store },
    }
}

pub fn depth_attachment<'a>(
    view: &'a wgpu::TextureView,
    load: wgpu::LoadOp<f32>,
    store: wgpu::StoreOp,
) -> wgpu::RenderPassDepthStencilAttachment<'a> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations { load, store }),
        stencil_ops: None,
    }
}

pub fn render_pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    label: &str,
    color_attachments: &[Option<wgpu::RenderPassColorAttachment<'_>>],
    depth_stencil_attachment: Option<wgpu::RenderPassDepthStencilAttachment<'_>>,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments,
        depth_stencil_attachment,
        ..Default::default()
    })
}

pub fn sampler(
    device: &wgpu::Device,
    label: &str,
    linear: bool,
    mipmap_linear: bool,
    address: [wgpu::AddressMode; 2],
) -> wgpu::Sampler {
    let filter = if linear {
        wgpu::FilterMode::Linear
    } else {
        wgpu::FilterMode::Nearest
    };
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: address[0],
        address_mode_v: address[1],
        mag_filter: filter,
        min_filter: filter,
        mipmap_filter: if mipmap_linear {
            wgpu::MipmapFilterMode::Linear
        } else {
            wgpu::MipmapFilterMode::Nearest
        },
        ..Default::default()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn map_buffer_sync(
    device: &wgpu::Device,
    buffer: &wgpu::Buffer,
    submission: Option<wgpu::SubmissionIndex>,
) -> Result<(), String> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: submission,
            timeout: None,
        })
        .map_err(|error| format!("wait for WebGPU readback: {error}"))?;
    receiver
        .recv()
        .map_err(|error| format!("receive WebGPU pixels: {error}"))?
        .map_err(|error| format!("map WebGPU pixels: {error}"))
}

#[cfg(not(target_arch = "wasm32"))]
mod pipeline_cache_store {
    use std::{
        hash::{Hash, Hasher},
        path::{Path, PathBuf},
        sync::{
            LazyLock, Mutex, OnceLock,
            atomic::{AtomicU64, Ordering},
        },
    };

    struct Entry {
        device: wgpu::Device,
        cache: wgpu::PipelineCache,
        path: PathBuf,
        saved_hash: u64,
    }

    struct FlushState {
        running: bool,
        pending: bool,
    }

    static CACHES: LazyLock<Mutex<Vec<Entry>>> = LazyLock::new(|| Mutex::new(Vec::new()));
    static DEFAULT_DIR: OnceLock<PathBuf> = OnceLock::new();
    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
    static FLUSH_LOCK: Mutex<()> = Mutex::new(());
    static FLUSH_STATE: Mutex<FlushState> = Mutex::new(FlushState {
        running: false,
        pending: false,
    });

    pub fn set_default_dir(dir: PathBuf) {
        let _ = DEFAULT_DIR.set(dir);
    }

    fn data_hash(data: &[u8]) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        data.len().hash(&mut hasher);
        data.hash(&mut hasher);
        hasher.finish()
    }

    pub fn default_cache_dir() -> Option<PathBuf> {
        if let Some(dir) = DEFAULT_DIR.get() {
            return Some(dir.clone());
        }
        if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(xdg).join("shrimply").join("wgpu-pipelines"));
        }
        if let Some(dir) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(dir).join("shrimply").join("wgpu-pipelines"));
        }
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(|home| {
                let base = if cfg!(target_os = "macos") {
                    PathBuf::from(home).join("Library").join("Caches")
                } else {
                    PathBuf::from(home).join(".cache")
                };
                base.join("shrimply").join("wgpu-pipelines")
            })
    }

    fn cache_supported(adapter: &wgpu::Adapter) -> bool {
        let info = adapter.get_info();
        // Match Chromium's gpu_driver_bug_list: older Qualcomm Adreno 6xx Vulkan
        // drivers can corrupt or panic inside libllvm-qgl/kgsl when reloading
        // persisted monolithic VkPipelineCache blobs.
        !(info.vendor == 0x5143 && info.name.contains("Adreno (TM) 6"))
    }

    pub fn features(adapter: &wgpu::Adapter) -> wgpu::Features {
        if !cache_supported(adapter) {
            return wgpu::Features::empty();
        }
        adapter.features() & wgpu::Features::PIPELINE_CACHE
    }

    fn unique_path(caches: &[Entry], dir: &Path, key: &str, role: Option<&str>) -> PathBuf {
        let stem = match role.filter(|r| !r.is_empty()) {
            Some(role) => format!("{key}.{role}"),
            None => key.to_owned(),
        };
        let mut candidate = dir.join(&stem);
        if !caches.iter().any(|entry| entry.path == candidate) {
            return candidate;
        }
        for index in 1usize.. {
            candidate = dir.join(format!("{stem}.dev{index}"));
            if !caches.iter().any(|entry| entry.path == candidate) {
                return candidate;
            }
        }
        unreachable!()
    }

    pub fn init(adapter: &wgpu::Adapter, device: &wgpu::Device, dir: &Path, role: Option<&str>) {
        if !cache_supported(adapter) || !device.features().contains(wgpu::Features::PIPELINE_CACHE)
        {
            return;
        }
        let Some(key) = wgpu::util::pipeline_cache_key(&adapter.get_info()) else {
            return;
        };
        let mut caches = CACHES.lock().expect("pipeline cache store poisoned");
        if caches.iter().any(|entry| entry.device == *device) {
            return;
        }
        let base_path = dir.join(&key);
        let path = unique_path(&caches, dir, &key, role);
        let (data, seeded) = match std::fs::read(&path).ok().filter(|bytes| !bytes.is_empty()) {
            Some(bytes) => (Some(bytes), false),
            None if path != base_path => (
                std::fs::read(&base_path)
                    .ok()
                    .filter(|bytes| !bytes.is_empty()),
                true,
            ),
            None => (None, false),
        };
        let saved_hash = if seeded {
            0
        } else {
            data.as_deref().map_or(0, data_hash)
        };
        // SAFETY: `fallback: true` lets wgpu ignore stale or incompatible driver cache bytes.
        let cache = unsafe {
            device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
                label: Some("Ika pipeline cache"),
                data: data.as_deref(),
                fallback: true,
            })
        };
        caches.push(Entry {
            device: device.clone(),
            cache,
            path,
            saved_hash,
        });
    }

    pub fn init_default(adapter: &wgpu::Adapter, device: &wgpu::Device, role: Option<&str>) {
        if let Some(dir) = default_cache_dir() {
            init(adapter, device, &dir, role);
        }
    }

    pub fn get(device: &wgpu::Device) -> Option<wgpu::PipelineCache> {
        let caches = CACHES.lock().expect("pipeline cache store poisoned");
        caches
            .iter()
            .find(|entry| entry.device == *device)
            .map(|entry| entry.cache.clone())
    }

    pub fn flush() {
        let _flush_guard = FLUSH_LOCK
            .lock()
            .expect("pipeline cache flush lock poisoned");
        let snapshot: Vec<(wgpu::PipelineCache, PathBuf, u64)> = {
            let caches = CACHES.lock().expect("pipeline cache store poisoned");
            caches
                .iter()
                .map(|entry| (entry.cache.clone(), entry.path.clone(), entry.saved_hash))
                .collect()
        };
        let mut updated = Vec::new();
        for (cache, path, saved_hash) in snapshot {
            let Some(data) = cache.get_data() else {
                continue;
            };
            if data.is_empty() {
                continue;
            }
            let hash = data_hash(&data);
            if hash == saved_hash {
                continue;
            }
            if let Some(parent) = path.parent()
                && std::fs::create_dir_all(parent).is_err()
            {
                continue;
            }
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp = path.with_extension(format!("tmp.{}.{seq}", std::process::id()));
            if std::fs::write(&tmp, &data).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
                updated.push((path, hash));
            } else {
                let _ = std::fs::remove_file(&tmp);
            }
        }
        if !updated.is_empty() {
            let mut caches = CACHES.lock().expect("pipeline cache store poisoned");
            for (path, hash) in updated {
                if let Some(entry) = caches.iter_mut().find(|entry| entry.path == path) {
                    entry.saved_hash = hash;
                }
            }
        }
    }

    pub fn flush_async() {
        {
            let mut state = FLUSH_STATE
                .lock()
                .expect("pipeline cache flush state poisoned");
            state.pending = true;
            if state.running {
                return;
            }
            state.running = true;
        }
        if std::thread::Builder::new()
            .name("ika-pipeline-cache".into())
            .spawn(|| {
                loop {
                    {
                        let mut state = FLUSH_STATE
                            .lock()
                            .expect("pipeline cache flush state poisoned");
                        if !state.pending {
                            state.running = false;
                            break;
                        }
                        state.pending = false;
                    }
                    flush();
                }
            })
            .is_err()
        {
            let mut state = FLUSH_STATE
                .lock()
                .expect("pipeline cache flush state poisoned");
            state.running = false;
            state.pending = false;
        }
    }
}

pub fn pipeline_cache_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    #[cfg(not(target_arch = "wasm32"))]
    {
        pipeline_cache_store::features(adapter)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = adapter;
        wgpu::Features::empty()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn init_pipeline_cache(adapter: &wgpu::Adapter, device: &wgpu::Device, dir: &std::path::Path) {
    pipeline_cache_store::init(adapter, device, dir, None);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn set_default_pipeline_cache_dir(dir: std::path::PathBuf) {
    pipeline_cache_store::set_default_dir(dir);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn default_pipeline_cache_dir() -> Option<std::path::PathBuf> {
    pipeline_cache_store::default_cache_dir()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn init_default_named_pipeline_cache(
    adapter: &wgpu::Adapter,
    device: &wgpu::Device,
    role: &str,
) {
    pipeline_cache_store::init_default(adapter, device, Some(role));
}

pub fn pipeline_cache(device: &wgpu::Device) -> Option<wgpu::PipelineCache> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        pipeline_cache_store::get(device)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = device;
        None
    }
}

pub fn flush_pipeline_cache() {
    #[cfg(not(target_arch = "wasm32"))]
    pipeline_cache_store::flush();
}

pub fn flush_pipeline_cache_async() {
    #[cfg(not(target_arch = "wasm32"))]
    pipeline_cache_store::flush_async();
}

/// Unified GPU memory cache budget derived from `wgpu::AdapterInfo` and `wgpu::Limits`,
/// with optional runtime override from user preferences (0 = automatic).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuCacheBudget {
    pub total_bytes: u64,
    pub buffer_pool_bytes: u64,
    pub buffer_pool_count: usize,
    pub scratch_bytes: usize,
    pub scratch_textures: usize,
    pub image_cache_bytes: usize,
    pub image_cache_entries: usize,
    pub background_cache_bytes: usize,
    pub retained_layers_bytes: usize,
    pub shader_targets_bytes: usize,
    pub layered_doc_bytes: usize,
    pub layered_flat_bytes: usize,
    pub ebi_target_bytes: usize,
}

impl GpuCacheBudget {
    pub fn from_total(total_bytes: u64) -> Self {
        const MIB: u64 = 1024 * 1024;
        let total = total_bytes.clamp(128 * MIB, 8 * 1024 * MIB);
        let clamp_u = |v: u64, lo: u64, hi: u64| v.clamp(lo, hi) as usize;
        let buffer_pool_bytes = (total / 3).clamp(64 * MIB, 2 * 1024 * MIB);
        let buffer_pool_count = ((buffer_pool_bytes / (4 * MIB)) as usize).clamp(24, 128);
        let scratch_bytes = clamp_u(total / 4, 64 * MIB, 1024 * MIB);
        let scratch_textures = (scratch_bytes / (2 * 1024 * 1024)).clamp(32, 128);
        let image_cache_bytes = clamp_u(total / 4, 64 * MIB, 1024 * MIB);
        let image_cache_entries = (image_cache_bytes / (2 * 1024 * 1024)).clamp(32, 128);
        Self {
            total_bytes: total,
            buffer_pool_bytes,
            buffer_pool_count,
            scratch_bytes,
            scratch_textures,
            image_cache_bytes,
            image_cache_entries,
            background_cache_bytes: clamp_u(total / 16, 16 * MIB, 256 * MIB),
            retained_layers_bytes: clamp_u(total / 8, 32 * MIB, 512 * MIB),
            shader_targets_bytes: clamp_u(total / 16, 16 * MIB, 256 * MIB),
            layered_doc_bytes: clamp_u(total / 4, 64 * MIB, 1024 * MIB),
            layered_flat_bytes: clamp_u(total / 4, 64 * MIB, 1024 * MIB),
            ebi_target_bytes: clamp_u(total / 12, 24 * MIB, 256 * MIB),
        }
    }
}

mod gpu_budget_store {
    use super::GpuCacheBudget;
    use std::sync::atomic::{AtomicU64, Ordering};

    const MIB: u64 = 1024 * 1024;
    // Conservative default before any adapter is registered.
    const FALLBACK_AUTO_BYTES: u64 = 512 * MIB;

    static AUTO_BYTES: AtomicU64 = AtomicU64::new(FALLBACK_AUTO_BYTES);
    static USER_BYTES: AtomicU64 = AtomicU64::new(0);
    static GENERATION: AtomicU64 = AtomicU64::new(1);

    pub fn register_adapter(adapter: &wgpu::Adapter) {
        let info = adapter.get_info();
        let limits = adapter.limits();
        let auto = match info.device_type {
            wgpu::DeviceType::DiscreteGpu => 1536 * MIB,
            wgpu::DeviceType::IntegratedGpu
                if limits.max_storage_buffer_binding_size >= 512 * MIB
                    && limits.max_buffer_size >= 1024 * MIB =>
            {
                768 * MIB
            }
            _ => 384 * MIB,
        };
        if AUTO_BYTES.swap(auto, Ordering::AcqRel) != auto {
            GENERATION.fetch_add(1, Ordering::Release);
        }
    }

    pub fn set_user_bytes(bytes: Option<u64>) {
        let value = bytes.unwrap_or(0);
        if USER_BYTES.swap(value, Ordering::AcqRel) != value {
            GENERATION.fetch_add(1, Ordering::Release);
        }
    }

    pub fn generation() -> u64 {
        GENERATION.load(Ordering::Acquire)
    }

    pub fn current() -> GpuCacheBudget {
        let user = USER_BYTES.load(Ordering::Acquire);
        let total = if user > 0 {
            user
        } else {
            AUTO_BYTES.load(Ordering::Acquire)
        };
        GpuCacheBudget::from_total(total)
    }
}

pub fn register_adapter_memory_budget(adapter: &wgpu::Adapter) {
    gpu_budget_store::register_adapter(adapter);
}

pub fn set_user_gpu_memory_budget_bytes(bytes: Option<u64>) {
    gpu_budget_store::set_user_bytes(bytes);
}

pub fn gpu_cache_budget() -> GpuCacheBudget {
    gpu_budget_store::current()
}

pub fn gpu_cache_budget_generation() -> u64 {
    gpu_budget_store::generation()
}

/// Open a wgpu device, enabling multi-planar NV12 and Android external
/// HardwareBuffer Vulkan extensions when supported so MediaCodec frames can
/// bridge directly into wgpu textures.
pub async fn request_device(
    adapter: &wgpu::Adapter,
    desc: &wgpu::DeviceDescriptor<'_>,
) -> Result<(wgpu::Device, wgpu::Queue), String> {
    let mut optional = wgpu::Features::empty();
    if cfg!(any(target_os = "android", windows)) {
        optional |= wgpu::Features::TEXTURE_FORMAT_NV12;
    }
    if cfg!(any(target_os = "linux", target_os = "macos", windows)) {
        optional |= wgpu::Features::TEXTURE_FORMAT_16BIT_NORM;
    }
    let enhanced = wgpu::DeviceDescriptor {
        required_features: desc.required_features | (adapter.features() & optional),
        ..desc.clone()
    };
    #[cfg(any(target_os = "android", target_os = "linux", windows))]
    if let Some(open) = open_platform_vulkan_device(adapter, &enhanced)
        && let Ok(pair) = unsafe { adapter.create_device_from_hal(open, &enhanced) }
    {
        return Ok(pair);
    }
    adapter
        .request_device(&enhanced)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(any(target_os = "android", target_os = "linux", windows))]
fn open_platform_vulkan_device(
    adapter: &wgpu::Adapter,
    desc: &wgpu::DeviceDescriptor<'_>,
) -> Option<wgpu::hal::OpenDevice<wgpu::hal::api::Vulkan>> {
    use wgpu::hal::api::Vulkan;

    let hal_adapter = unsafe { adapter.as_hal::<Vulkan>() }?;
    let caps = hal_adapter.physical_device_capabilities();

    #[cfg(target_os = "android")]
    let required: &[&std::ffi::CStr] =
        &[ash::android::external_memory_android_hardware_buffer::NAME];
    #[cfg(target_os = "linux")]
    let required: &[&std::ffi::CStr] = &[
        ash::khr::external_memory_fd::NAME,
        ash::ext::external_memory_dma_buf::NAME,
    ];
    #[cfg(windows)]
    let required: &[&std::ffi::CStr] = &[ash::khr::external_memory_win32::NAME];

    if !required.iter().all(|ext| caps.supports_extension(ext)) {
        return None;
    }

    #[cfg(target_os = "android")]
    let candidates: &[&std::ffi::CStr] = &[
        ash::android::external_memory_android_hardware_buffer::NAME,
        ash::ext::queue_family_foreign::NAME,
        ash::khr::external_memory::NAME,
        ash::khr::dedicated_allocation::NAME,
        ash::khr::get_memory_requirements2::NAME,
        ash::khr::bind_memory2::NAME,
    ];
    #[cfg(target_os = "linux")]
    let candidates: &[&std::ffi::CStr] = &[
        ash::khr::external_memory::NAME,
        ash::khr::external_memory_fd::NAME,
        ash::ext::external_memory_dma_buf::NAME,
        ash::ext::image_drm_format_modifier::NAME,
        ash::khr::image_format_list::NAME,
        ash::ext::queue_family_foreign::NAME,
        ash::khr::dedicated_allocation::NAME,
        ash::khr::get_memory_requirements2::NAME,
        ash::khr::bind_memory2::NAME,
    ];
    #[cfg(windows)]
    let candidates: &[&std::ffi::CStr] = &[
        ash::khr::external_memory::NAME,
        ash::khr::external_memory_win32::NAME,
        ash::khr::dedicated_allocation::NAME,
        ash::khr::get_memory_requirements2::NAME,
        ash::khr::bind_memory2::NAME,
    ];

    let extra: Vec<&std::ffi::CStr> = candidates
        .iter()
        .copied()
        .filter(|ext| caps.supports_extension(ext))
        .collect();

    unsafe {
        hal_adapter
            .open_with_callback(
                desc.required_features,
                &desc.required_limits,
                &desc.memory_hints,
                Some(Box::new(|args| {
                    for ext in &extra {
                        if !args.extensions.contains(ext) {
                            args.extensions.push(ext);
                        }
                    }
                })),
            )
            .ok()
    }
}
