#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{
    memory, process_cpu_micros, random_bytes, resident_bytes, thread_cpu_nanos, time_zone_id,
};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{
    memory, process_cpu_micros, random_bytes, resident_bytes, thread_cpu_nanos, time_zone_id,
};

#[cfg(not(any(target_os = "macos", windows)))]
mod unsupported;
#[cfg(not(any(target_os = "macos", windows)))]
pub use unsupported::{
    memory, process_cpu_micros, random_bytes, resident_bytes, thread_cpu_nanos, time_zone_id,
};

#[derive(Default, Clone, Copy)]
pub struct MemoryStats {
    pub vm_stats_available: bool,
    pub total: u64,
    pub free: u64,
    pub available: u64,
    pub cached: u64,
    pub active: u64,
    pub inactive: u64,
    pub anonymous: u64,
    pub swap_total: u64,
    pub swap_free: u64,
}
