//! Memory pressure and on-demand diagnostics. Cache charges can include
//! shared resources. They are not additional allocations or additive totals.
mod ram;
mod vram;

pub use ram::{
    HostCacheBudget, RamUsage, current as host_cache_budget,
    generation as host_cache_budget_generation, poll_pressure as poll_host_ram_pressure,
    pressure as host_ram_pressure, register as register_host_memory_bytes,
};
use std::collections::BTreeMap;
pub use vram::{
    GpuCacheBudget, VramUsage, current as gpu_cache_budget,
    generation as gpu_cache_budget_generation, headroom_bytes as vram_headroom_bytes,
    poll_pressure as poll_vram_pressure, pressure as vram_pressure,
    register_adapter as register_adapter_memory_budget,
    report_critical as report_vram_pressure_critical,
    set_user_bytes as set_user_gpu_memory_budget_bytes, texture_bytes,
};

const MIB: u64 = 1024 * 1024;

#[derive(serde::Serialize, Clone, Copy, Debug)]
pub struct CacheUsage {
    pub bytes: usize,
    pub entries: usize,
}

impl From<(usize, usize)> for CacheUsage {
    fn from((bytes, entries): (usize, usize)) -> Self {
        Self { bytes, entries }
    }
}

pub type Caches = BTreeMap<&'static str, CacheUsage>;

/// A renderer snapshot, never collected during ordinary rendering. Missing
/// counters are unavailable on this backend, not zero-byte allocations.
#[derive(serde::Serialize, Debug)]
pub struct MemoryUsage {
    pub ram: RamUsage,
    pub vram: Option<VramUsage>,
}

impl MemoryUsage {
    pub fn capture(device: Option<&wgpu::Device>) -> Self {
        Self {
            ram: ram::snapshot(),
            vram: device.map(vram::snapshot),
        }
    }
}

/// Pressure level with hysteresis for cache trimming.
#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

#[cfg(not(target_arch = "wasm32"))]
fn monotonic_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
}

#[cfg(not(target_arch = "wasm32"))]
fn begin_poll(last: &std::sync::atomic::AtomicU64, interval_ms: u64) -> bool {
    use std::sync::atomic::Ordering;
    let now = monotonic_ms().max(1);
    let prev = last.load(Ordering::Acquire);
    (prev == 0 || now.saturating_sub(prev) >= interval_ms)
        && last
            .compare_exchange(prev, now, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
}
