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

pub fn mip_view(texture: &wgpu::Texture, base_mip_level: u32) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        base_mip_level,
        mip_level_count: Some(1),
        ..Default::default()
    })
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
