use super::{Caches, MIB, MemoryPressure};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

/// Charge the texel payload across all mip levels. Driver padding is backend-specific.
pub fn texture_bytes(desc: &wgpu::TextureDescriptor<'_>) -> usize {
    // Transient attachments on tile-based GPUs can stay in tile memory.
    if cfg!(any(
        target_os = "android",
        target_os = "ios",
        target_os = "macos"
    )) && desc
        .usage
        .contains(wgpu::TextureUsages::TRANSIENT_ATTACHMENT)
    {
        return 0;
    }
    // wgpu's footprint is for a single sample.
    let bytes = desc
        .theoretical_memory_footprint()
        .saturating_mul(u64::from(desc.sample_count));
    usize::try_from(bytes).unwrap_or(usize::MAX)
}

/// GPU cache limits derived from `wgpu::AdapterInfo` and `wgpu::Limits`,
/// with optional runtime override from user preferences (0 = automatic).
#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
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

// Conservative default before any adapter is registered.
const FALLBACK_AUTO_BYTES: u64 = 512 * MIB;
#[cfg(not(target_arch = "wasm32"))]
const POLL_INTERVAL_MS: u64 = 100;
#[cfg(not(target_arch = "wasm32"))]
const REACTIVE_COOLDOWN_MS: u64 = 4_000;
#[cfg(not(target_arch = "wasm32"))]
const STEP_DOWN_COOLDOWN_MS: u64 = 5_000;
const EMERGENCY_CAP_BYTES: u64 = 128 * MIB;
#[cfg(not(target_arch = "wasm32"))]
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
fn query_vulkan_vram_budget(device: Option<&wgpu::Device>) -> Option<(u64, u64)> {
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
    if let Some(device) = device {
        // A second renderer may have registered a different adapter. A model
        // name or PCI device ID cannot distinguish two identical boards.
        let hal_device = unsafe { device.as_hal::<wgpu::hal::api::Vulkan>() }?;
        if hal_device.raw_physical_device() != phys
            || hal_device.shared_instance().raw_instance().handle() != raw_instance.handle()
        {
            return None;
        }
    }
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

#[cfg(not(any(target_os = "android", target_os = "linux", windows)))]
fn query_vulkan_vram_budget(_: Option<&wgpu::Device>) -> Option<(u64, u64)> {
    None
}

pub fn poll_pressure() -> MemoryPressure {
    #[cfg(target_arch = "wasm32")]
    {
        return pressure();
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if !super::begin_poll(&LAST_POLL_MS, POLL_INTERVAL_MS) {
            return pressure();
        }
        let queried = query_vulkan_vram_budget(None);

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

/// WebGPU allocation figures cover this device. The driver's device-local
/// heap figures cover the registered adapter and can include other allocations.
#[derive(serde::Serialize, Debug)]
pub struct VramUsage {
    pub adapter_budget_bytes: Option<u64>,
    pub adapter_usage_bytes: Option<u64>,
    pub device_allocated_bytes: Option<u64>,
    pub device_reserved_bytes: Option<u64>,
    pub pressure: MemoryPressure,
    pub cache_policy: GpuCacheBudget,
    pub caches: Caches,
}

pub(super) fn snapshot(device: &wgpu::Device) -> VramUsage {
    let heap = query_vulkan_vram_budget(Some(device));
    let report = device.generate_allocator_report();
    VramUsage {
        adapter_budget_bytes: heap.map(|(budget, _)| budget),
        adapter_usage_bytes: heap.map(|(_, usage)| usage),
        device_allocated_bytes: report.as_ref().map(|r| r.total_allocated_bytes),
        device_reserved_bytes: report.map(|r| r.total_reserved_bytes),
        pressure: pressure(),
        cache_policy: current(),
        caches: Caches::new(),
    }
}
