use super::{Caches, MIB, MemoryPressure};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
#[derive(serde::Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostCacheBudget {
    pub still_cache_bytes: usize,
    pub layered_host_bytes: usize,
}

impl HostCacheBudget {
    pub fn from_host_ram(total_ram_bytes: u64) -> Self {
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
fn read_meminfo() -> Option<String> {
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
    if HOST_RAM_BYTES.load(Ordering::Acquire) == 0
        && let Some(total) = parse_meminfo_kib(&meminfo, "MemTotal:")
    {
        let _ = HOST_RAM_BYTES.compare_exchange(0, total, Ordering::AcqRel, Ordering::Acquire);
    }
    Some(meminfo)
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
        if !super::begin_poll(&LAST_POLL_MS, POLL_INTERVAL_MS) {
            return pressure();
        }
        let Some(meminfo) = read_meminfo() else {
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
        } else if avail < 4096 * MIB || (current >= MemoryPressure::Moderate && avail < 6144 * MIB)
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
        {
            let _ = read_meminfo();
            bytes = HOST_RAM_BYTES.load(Ordering::Acquire);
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

#[derive(serde::Serialize, Debug)]
pub struct RamUsage {
    pub total_bytes: Option<u64>,
    pub available_bytes: Option<u64>,
    pub process_resident_bytes: Option<u64>,
    pub pressure: MemoryPressure,
    pub cache_policy: HostCacheBudget,
    pub caches: Caches,
}

pub(super) fn snapshot() -> RamUsage {
    #[cfg(target_os = "linux")]
    let (available_bytes, process_resident_bytes) = (
        read_meminfo().and_then(|info| parse_meminfo_kib(&info, "MemAvailable:")),
        std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|info| parse_meminfo_kib(&info, "VmRSS:")),
    );
    #[cfg(not(target_os = "linux"))]
    let (available_bytes, process_resident_bytes) = (None, None);
    let total = HOST_RAM_BYTES.load(Ordering::Acquire);
    RamUsage {
        total_bytes: (total > 0).then_some(total),
        available_bytes,
        process_resident_bytes,
        pressure: pressure(),
        cache_policy: current(),
        caches: Caches::new(),
    }
}
