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

pub fn bg_tlas<'a>(binding: u32, tlas: &'a wgpu::Tlas) -> wgpu::BindGroupEntry<'a> {
    wgpu::BindGroupEntry {
        binding,
        resource: tlas.as_binding(),
    }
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

/// Chrome-style 3-tier memory pressure level with hysteresis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum MemoryPressure {
    None = 0,
    Moderate = 1,
    Critical = 2,
}

impl MemoryPressure {
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Moderate,
            2 => Self::Critical,
            _ => Self::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostCacheBudget {
    pub still_cache_bytes: usize,
    pub layered_host_bytes: usize,
}

impl HostCacheBudget {
    pub fn from_host_ram(total_ram_bytes: u64) -> Self {
        const MIB: u64 = 1024 * 1024;
        let cap = |bytes: u64, lo: u64, hi: u64| {
            usize::try_from(bytes.clamp(lo, hi)).unwrap_or(usize::MAX)
        };
        if cfg!(target_os = "android") {
            return Self {
                still_cache_bytes: cap(128 * MIB, 128 * MIB, 128 * MIB),
                layered_host_bytes: cap(128 * MIB, 128 * MIB, 128 * MIB),
            };
        }
        Self {
            still_cache_bytes: cap(total_ram_bytes / 12, 512 * MIB, 4 * 1024 * MIB),
            layered_host_bytes: cap(total_ram_bytes / 24, 256 * MIB, 2 * 1024 * MIB),
        }
    }
}

impl GpuCacheBudget {
    pub fn from_total(total_bytes: u64) -> Self {
        const MIB: u64 = 1024 * 1024;
        let total = total_bytes.clamp(128 * MIB, 8 * 1024 * MIB);
        let clamp_u = |v: u64, lo: u64, hi: u64| v.clamp(lo, hi) as usize;
        // Partition sub-caches so their sum stays near 1x total_bytes rather than >2x,
        // leaving headroom for NVDEC hardware surfaces, swapchain, and desktop apps.
        let buffer_pool_bytes = (total / 5).clamp(64 * MIB, 1024 * MIB);
        let buffer_pool_count = ((buffer_pool_bytes / (4 * MIB)) as usize).clamp(24, 128);
        let scratch_bytes = clamp_u(total / 6, 48 * MIB, 512 * MIB);
        let scratch_textures = (scratch_bytes / (2 * 1024 * 1024)).clamp(24, 96);
        let image_cache_bytes = clamp_u(total / 6, 48 * MIB, 512 * MIB);
        let image_cache_entries = (image_cache_bytes / (2 * 1024 * 1024)).clamp(24, 128);
        Self {
            total_bytes: total,
            buffer_pool_bytes,
            buffer_pool_count,
            scratch_bytes,
            scratch_textures,
            image_cache_bytes,
            image_cache_entries,
            background_cache_bytes: clamp_u(total / 24, 16 * MIB, 128 * MIB),
            retained_layers_bytes: clamp_u(total / 12, 24 * MIB, 256 * MIB),
            shader_targets_bytes: clamp_u(total / 24, 16 * MIB, 128 * MIB),
            layered_doc_bytes: clamp_u(total / 6, 48 * MIB, 512 * MIB),
            layered_flat_bytes: clamp_u(total / 8, 48 * MIB, 512 * MIB),
            ebi_target_bytes: clamp_u(total / 16, 24 * MIB, 192 * MIB),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn monotonic_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
}

mod gpu_budget_store {
    use super::{GpuCacheBudget, MemoryPressure};
    use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

    const MIB: u64 = 1024 * 1024;
    // Conservative default before any adapter is registered.
    const FALLBACK_AUTO_BYTES: u64 = 512 * MIB;
    const POLL_INTERVAL_MS: u64 = 100;
    const REACTIVE_COOLDOWN_MS: u64 = 4_000;
    #[cfg(not(target_arch = "wasm32"))]
    const STEP_DOWN_COOLDOWN_MS: u64 = 5_000;
    const EMERGENCY_CAP_BYTES: u64 = 128 * MIB;
    const QUANTIZE_BYTES: u64 = 64 * MIB;

    static AUTO_BYTES: AtomicU64 = AtomicU64::new(FALLBACK_AUTO_BYTES);
    static USER_BYTES: AtomicU64 = AtomicU64::new(0);
    static PRESSURE_CAP_BYTES: AtomicU64 = AtomicU64::new(0);
    static HEADROOM_BYTES: AtomicU64 = AtomicU64::new(u64::MAX);
    static PRESSURE_LEVEL: AtomicU8 = AtomicU8::new(0);
    static GENERATION: AtomicU64 = AtomicU64::new(1);
    #[cfg(not(target_arch = "wasm32"))]
    static LAST_POLL_MS: AtomicU64 = AtomicU64::new(0);
    #[cfg(not(target_arch = "wasm32"))]
    static REACTIVE_CRITICAL_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
    #[cfg(not(target_arch = "wasm32"))]
    static STEP_DOWN_NOT_BEFORE_MS: AtomicU64 = AtomicU64::new(0);
    #[cfg(any(target_os = "android", target_os = "linux", windows))]
    static ADAPTER: std::sync::Mutex<Option<wgpu::Adapter>> = std::sync::Mutex::new(None);

    fn base_total_bytes() -> u64 {
        let user = USER_BYTES.load(Ordering::Acquire);
        if user > 0 {
            user
        } else {
            AUTO_BYTES.load(Ordering::Acquire)
        }
    }

    fn commit_pressure(level: MemoryPressure, cap: u64) {
        let level_changed = PRESSURE_LEVEL.swap(level as u8, Ordering::AcqRel) != level as u8;
        let cap_changed = PRESSURE_CAP_BYTES.swap(cap, Ordering::AcqRel) != cap;
        if level_changed || cap_changed {
            GENERATION.fetch_add(1, Ordering::Release);
        }
    }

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
        #[cfg(any(target_os = "android", target_os = "linux", windows))]
        if let Ok(mut slot) = ADAPTER.lock() {
            *slot = Some(adapter.clone());
        }
        if AUTO_BYTES.swap(auto, Ordering::AcqRel) != auto {
            GENERATION.fetch_add(1, Ordering::Release);
        }
        // Probe live VRAM budget immediately so cache ceilings adapt before first upload.
        #[cfg(not(target_arch = "wasm32"))]
        {
            LAST_POLL_MS.store(0, Ordering::Release);
            let _ = poll_pressure();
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

    pub fn pressure() -> MemoryPressure {
        MemoryPressure::from_u8(PRESSURE_LEVEL.load(Ordering::Acquire))
    }

    pub fn headroom_bytes() -> Option<u64> {
        let bytes = HEADROOM_BYTES.load(Ordering::Acquire);
        (bytes != u64::MAX).then_some(bytes)
    }

    pub fn report_critical() {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let now = super::monotonic_ms().max(1);
            REACTIVE_CRITICAL_UNTIL_MS
                .fetch_max(now.saturating_add(REACTIVE_COOLDOWN_MS), Ordering::AcqRel);
            STEP_DOWN_NOT_BEFORE_MS
                .fetch_max(now.saturating_add(STEP_DOWN_COOLDOWN_MS), Ordering::AcqRel);
        }
        commit_pressure(MemoryPressure::Critical, EMERGENCY_CAP_BYTES);
    }

    #[cfg(any(target_os = "android", target_os = "linux", windows))]
    fn query_vulkan_vram_budget() -> Option<(u64, u64)> {
        let adapter = ADAPTER.lock().ok()?.clone()?;
        let hal_adapter = unsafe { adapter.as_hal::<wgpu::hal::api::Vulkan>() }?;
        let shared = hal_adapter.shared_instance();
        if shared.instance_api_version() < ash::vk::API_VERSION_1_1
            || !hal_adapter
                .physical_device_capabilities()
                .supports_extension(ash::ext::memory_budget::NAME)
        {
            return None;
        }
        let raw_instance = shared.raw_instance();
        let phys = hal_adapter.raw_physical_device();
        let dev_props = unsafe { raw_instance.get_physical_device_properties(phys) };
        if dev_props.api_version < ash::vk::API_VERSION_1_1 {
            return None;
        }
        let mut budget = ash::vk::PhysicalDeviceMemoryBudgetPropertiesEXT::default();
        let mut props = ash::vk::PhysicalDeviceMemoryProperties2::default().push_next(&mut budget);
        unsafe {
            raw_instance.get_physical_device_memory_properties2(phys, &mut props);
        }
        let mp = props.memory_properties;
        let heap_count = (mp.memory_heap_count as usize).min(mp.memory_heaps.len());
        let mut total_budget = 0u64;
        let mut total_usage = 0u64;
        for i in 0..heap_count {
            if mp.memory_heaps[i]
                .flags
                .contains(ash::vk::MemoryHeapFlags::DEVICE_LOCAL)
            {
                total_budget = total_budget.saturating_add(budget.heap_budget[i]);
                total_usage = total_usage.saturating_add(budget.heap_usage[i]);
            }
        }
        (total_budget > 0).then_some((total_budget, total_usage))
    }

    pub fn poll_pressure() -> MemoryPressure {
        #[cfg(target_arch = "wasm32")]
        {
            return pressure();
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let now = super::monotonic_ms().max(1);
            let prev_poll = LAST_POLL_MS.load(Ordering::Acquire);
            if prev_poll != 0 && now.saturating_sub(prev_poll) < POLL_INTERVAL_MS {
                return pressure();
            }
            if LAST_POLL_MS
                .compare_exchange(prev_poll, now, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return pressure();
            }

            #[cfg(any(target_os = "android", target_os = "linux", windows))]
            let queried = query_vulkan_vram_budget();
            #[cfg(not(any(target_os = "android", target_os = "linux", windows)))]
            let queried: Option<(u64, u64)> = None;

            // Re-read after the Vulkan query so a concurrent report_critical() is never clobbered.
            let commit_now = super::monotonic_ms().max(1);
            let reactive = commit_now < REACTIVE_CRITICAL_UNTIL_MS.load(Ordering::Acquire);
            let current_level = pressure();
            let base = base_total_bytes();

            let (raw_level, ceiling) = if let Some((total_budget, total_usage)) = queried {
                let headroom = total_budget.saturating_sub(total_usage);
                HEADROOM_BYTES.store(headroom, Ordering::Release);
                let enter_mod = (768 * MIB).min(total_budget / 2);
                let exit_mod = (1024 * MIB).min(total_budget.saturating_mul(3) / 4);
                let level = if reactive
                    || headroom <= 320 * MIB
                    || (current_level == MemoryPressure::Critical && headroom < 480 * MIB)
                {
                    MemoryPressure::Critical
                } else if headroom <= enter_mod
                    || (current_level >= MemoryPressure::Moderate && headroom < exit_mod)
                {
                    MemoryPressure::Moderate
                } else {
                    MemoryPressure::None
                };
                // Keep a 640 MiB floor (and at least half of the live VRAM heap
                // budget) free for CUDA/NVDEC surfaces, swapchain, and MSAA targets.
                let reserve_cap = total_budget.saturating_sub(640 * MIB).min(total_budget / 2);
                let ceiling = (reserve_cap / QUANTIZE_BYTES * QUANTIZE_BYTES)
                    .clamp(EMERGENCY_CAP_BYTES, 8 * 1024 * MIB);
                (level, Some(ceiling))
            } else if reactive {
                (MemoryPressure::Critical, None)
            } else {
                (MemoryPressure::None, None)
            };

            // Dwell before stepping down and recover at most one tier per cooldown
            // so trimming caches cannot cause sawtooth oscillation on 2-4 GiB GPUs.
            let next_level = if raw_level > current_level {
                STEP_DOWN_NOT_BEFORE_MS.fetch_max(
                    commit_now.saturating_add(STEP_DOWN_COOLDOWN_MS),
                    Ordering::AcqRel,
                );
                raw_level
            } else if raw_level < current_level {
                if commit_now < STEP_DOWN_NOT_BEFORE_MS.load(Ordering::Acquire) {
                    current_level
                } else {
                    STEP_DOWN_NOT_BEFORE_MS.fetch_max(
                        commit_now.saturating_add(STEP_DOWN_COOLDOWN_MS),
                        Ordering::AcqRel,
                    );
                    match current_level {
                        MemoryPressure::Critical => MemoryPressure::Moderate,
                        MemoryPressure::Moderate | MemoryPressure::None => MemoryPressure::None,
                    }
                }
            } else {
                current_level
            };

            let next_cap = match next_level {
                MemoryPressure::Critical => EMERGENCY_CAP_BYTES,
                MemoryPressure::Moderate => {
                    let half = ((base / 2) / QUANTIZE_BYTES * QUANTIZE_BYTES).max(256 * MIB);
                    let capped = ceiling.map_or(half, |c| half.min(c));
                    capped.max(EMERGENCY_CAP_BYTES)
                }
                MemoryPressure::None => match ceiling {
                    Some(c) if c < base => c,
                    _ => 0,
                },
            };

            commit_pressure(next_level, next_cap);
            next_level
        }
    }

    pub fn current() -> GpuCacheBudget {
        let base = base_total_bytes();
        let cap = PRESSURE_CAP_BYTES.load(Ordering::Acquire);
        let total = if cap > 0 { base.min(cap) } else { base };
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

pub fn vram_pressure() -> MemoryPressure {
    gpu_budget_store::pressure()
}

pub fn vram_headroom_bytes() -> Option<u64> {
    gpu_budget_store::headroom_bytes()
}

pub fn poll_vram_pressure() -> MemoryPressure {
    gpu_budget_store::poll_pressure()
}

pub fn report_vram_pressure_critical() {
    gpu_budget_store::report_critical();
}

#[cfg(not(target_arch = "wasm32"))]
fn send_deferred<T: Send + 'static>(
    queue: &std::sync::OnceLock<std::sync::mpsc::Sender<Box<dyn std::any::Any + Send>>>,
    name: &'static str,
    value: T,
) {
    if !std::mem::needs_drop::<T>() {
        return;
    }
    let tx = queue.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Box<dyn std::any::Any + Send>>();
        let _ = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                while let Ok(item) = rx.recv() {
                    drop(item);
                }
            });
        tx
    });
    let _ = tx.send(Box::new(value));
}

/// Defer releasing GPU buffers, textures, and completed frame keepalives onto a
/// dedicated OS thread so UI submissions and mutex-protected pools never block.
#[cfg(not(target_arch = "wasm32"))]
pub fn defer_drop<T: Send + 'static>(value: T) {
    static GPU_REAPER: std::sync::OnceLock<std::sync::mpsc::Sender<Box<dyn std::any::Any + Send>>> =
        std::sync::OnceLock::new();
    send_deferred(&GPU_REAPER, "ika-gpu-reaper", value);
}

/// Browser WebGPU handles are single-threaded; drop inline on wasm32.
#[cfg(target_arch = "wasm32")]
pub fn defer_drop<T>(value: T) {
    drop(value);
}

/// Defer slow media/decoder/CUDA teardowns onto a separate OS thread so they
/// never head-of-line block fast GPU buffer and hardware-surface releases.
#[cfg(not(target_arch = "wasm32"))]
pub fn defer_slow_drop<T: Send + 'static>(value: T) {
    static MEDIA_REAPER: std::sync::OnceLock<
        std::sync::mpsc::Sender<Box<dyn std::any::Any + Send>>,
    > = std::sync::OnceLock::new();
    send_deferred(&MEDIA_REAPER, "ika-media-reaper", value);
}

/// Browser teardowns stay single-threaded on wasm32.
#[cfg(target_arch = "wasm32")]
pub fn defer_slow_drop<T>(value: T) {
    drop(value);
}

mod host_budget_store {
    use super::{HostCacheBudget, MemoryPressure};
    use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

    const MIB: u64 = 1024 * 1024;
    #[cfg(target_os = "linux")]
    const POLL_INTERVAL_MS: u64 = 1_000;

    static HOST_RAM_BYTES: AtomicU64 = AtomicU64::new(0);
    static PRESSURE_LEVEL: AtomicU8 = AtomicU8::new(0);
    static GENERATION: AtomicU64 = AtomicU64::new(1);
    #[cfg(target_os = "linux")]
    static LAST_POLL_MS: AtomicU64 = AtomicU64::new(0);

    #[cfg(target_os = "linux")]
    fn parse_meminfo_kib(meminfo: &str, prefix: &str) -> Option<u64> {
        let line = meminfo.lines().find(|l| l.starts_with(prefix))?;
        let kib = line.split_whitespace().nth(1)?.parse::<u64>().ok()?;
        kib.checked_mul(1024)
    }

    #[cfg(target_os = "linux")]
    fn detect_linux_ram_bytes() -> Option<u64> {
        let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
        parse_meminfo_kib(&meminfo, "MemTotal:")
    }

    pub fn register(bytes: u64) {
        if bytes > 0 && HOST_RAM_BYTES.swap(bytes, Ordering::AcqRel) != bytes {
            GENERATION.fetch_add(1, Ordering::Release);
        }
    }

    pub fn generation() -> u64 {
        GENERATION.load(Ordering::Acquire)
    }

    pub fn pressure() -> MemoryPressure {
        MemoryPressure::from_u8(PRESSURE_LEVEL.load(Ordering::Acquire))
    }

    pub fn poll_pressure() -> MemoryPressure {
        #[cfg(not(target_os = "linux"))]
        {
            pressure()
        }
        #[cfg(target_os = "linux")]
        {
            let now = super::monotonic_ms().max(1);
            let prev = LAST_POLL_MS.load(Ordering::Acquire);
            if prev != 0 && now.saturating_sub(prev) < POLL_INTERVAL_MS {
                return pressure();
            }
            if LAST_POLL_MS
                .compare_exchange(prev, now, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return pressure();
            }
            let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") else {
                return pressure();
            };
            let Some(avail) = parse_meminfo_kib(&meminfo, "MemAvailable:") else {
                return pressure();
            };
            let current = pressure();
            let next = if avail < 1536 * MIB
                || (current == MemoryPressure::Critical && avail < 2560 * MIB)
            {
                MemoryPressure::Critical
            } else if avail < 4096 * MIB
                || (current >= MemoryPressure::Moderate && avail < 6144 * MIB)
            {
                MemoryPressure::Moderate
            } else {
                MemoryPressure::None
            };
            if PRESSURE_LEVEL.swap(next as u8, Ordering::AcqRel) != next as u8 {
                GENERATION.fetch_add(1, Ordering::Release);
            }
            next
        }
    }

    pub fn current() -> HostCacheBudget {
        let mut bytes = HOST_RAM_BYTES.load(Ordering::Acquire);
        if bytes == 0 {
            #[cfg(target_os = "linux")]
            if let Some(detected) = detect_linux_ram_bytes() {
                HOST_RAM_BYTES.store(detected, Ordering::Release);
                bytes = detected;
            }
            if bytes == 0 {
                bytes = 8 * 1024 * MIB;
            }
        }
        let base = HostCacheBudget::from_host_ram(bytes);
        let min_still = (128 * MIB) as usize;
        let min_layered = (128 * MIB) as usize;
        match pressure() {
            MemoryPressure::None => base,
            MemoryPressure::Moderate => HostCacheBudget {
                still_cache_bytes: (base.still_cache_bytes / 2)
                    .max(256 * 1024 * 1024)
                    .min(base.still_cache_bytes),
                layered_host_bytes: (base.layered_host_bytes / 2)
                    .max(min_layered)
                    .min(base.layered_host_bytes),
            },
            MemoryPressure::Critical => HostCacheBudget {
                still_cache_bytes: base.still_cache_bytes.min(min_still),
                layered_host_bytes: base.layered_host_bytes.min(min_layered),
            },
        }
    }
}

pub fn register_host_memory_bytes(bytes: u64) {
    host_budget_store::register(bytes);
}

pub fn host_cache_budget() -> HostCacheBudget {
    host_budget_store::current()
}

pub fn host_cache_budget_generation() -> u64 {
    host_budget_store::generation()
}

pub fn host_ram_pressure() -> MemoryPressure {
    host_budget_store::pressure()
}

pub fn poll_host_ram_pressure() -> MemoryPressure {
    host_budget_store::poll_pressure()
}

/// Opt into wgpu's native hardware ray-query extension (`VK_KHR_ray_query` / DXR 1.1 /
/// Metal 3 `MTLRayTracing`) and acceleration-structure limits whenever the adapter supports it.
pub fn enable_optional_ray_query(adapter: &wgpu::Adapter, desc: &mut wgpu::DeviceDescriptor<'_>) {
    #[cfg(target_arch = "wasm32")]
    let _ = (adapter, desc);
    #[cfg(not(target_arch = "wasm32"))]
    if adapter
        .features()
        .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
    {
        desc.required_features |= wgpu::Features::EXPERIMENTAL_RAY_QUERY;
        desc.required_limits = desc
            .required_limits
            .clone()
            .using_minimum_supported_acceleration_structure_values()
            .or_worse_values_from(&adapter.limits());
        // SAFETY: Hardware ray queries are only requested when the adapter explicitly advertises
        // `Features::EXPERIMENTAL_RAY_QUERY`, and all acceleration structures are built before use.
        desc.experimental_features = unsafe { wgpu::ExperimentalFeatures::enabled() };
    }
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
    let base = wgpu::DeviceDescriptor {
        required_features: desc.required_features | (adapter.features() & optional),
        ..desc.clone()
    };
    let mut enhanced = base.clone();
    enable_optional_ray_query(adapter, &mut enhanced);
    let rt_added = enhanced.required_features != base.required_features;
    #[cfg(any(target_os = "android", target_os = "linux", windows))]
    if let Some(open) = open_platform_vulkan_device(adapter, &enhanced)
        && let Ok(pair) = unsafe { adapter.create_device_from_hal(open, &enhanced) }
    {
        return Ok(pair);
    }
    match adapter.request_device(&enhanced).await {
        Ok(pair) => Ok(pair),
        Err(_) if rt_added => {
            #[cfg(any(target_os = "android", target_os = "linux", windows))]
            if let Some(open) = open_platform_vulkan_device(adapter, &base)
                && let Ok(pair) = unsafe { adapter.create_device_from_hal(open, &base) }
            {
                return Ok(pair);
            }
            adapter
                .request_device(&base)
                .await
                .map_err(|e| e.to_string())
        }
        Err(e) => Err(e.to_string()),
    }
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
        ash::ext::memory_budget::NAME,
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
        ash::ext::memory_budget::NAME,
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
        ash::ext::memory_budget::NAME,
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
