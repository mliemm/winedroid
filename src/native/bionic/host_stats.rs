use std::ffi::CString;

use super::sysinfo::sysctl_u64;

pub use crate::host_system::MemoryStats;

pub const TICKS_PER_SECOND: u64 = 100;

#[derive(Default, Clone, Copy)]
pub struct TaskStats {
    pub virtual_size: u64,
    pub resident_size: u64,
    pub faults: u64,
    pub pageins: u64,
    pub threads: u64,
    pub parent: i32,
    pub group: u32,
    pub start_seconds: u64,
    pub user_ticks: u64,
    pub system_ticks: u64,
    pub max_resident: u64,
    pub flags: u32,
    pub voluntary_switches: u64,
    pub involuntary_switches: u64,
}

const PROC_FLAG_TRACED: u32 = 0x800;

pub fn task() -> TaskStats {
    let mut info: libc::proc_taskallinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_taskallinfo>() as i32;
    let read = unsafe {
        libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTASKALLINFO,
            0,
            &mut info as *mut _ as *mut libc::c_void,
            size,
        )
    };
    let mut stats = TaskStats::default();
    if read == size {
        stats.virtual_size = info.ptinfo.pti_virtual_size;
        stats.resident_size = info.ptinfo.pti_resident_size;
        stats.faults = info.ptinfo.pti_faults as u64;
        stats.pageins = info.ptinfo.pti_pageins as u64;
        stats.threads = info.ptinfo.pti_threadnum as u64;
        stats.parent = info.pbsd.pbi_ppid as i32;
        stats.group = info.pbsd.pbi_pgid;
        stats.start_seconds = info.pbsd.pbi_start_tvsec;
        stats.flags = info.pbsd.pbi_flags;
    }
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    let ticks = |value: libc::timeval| {
        value.tv_sec as u64 * TICKS_PER_SECOND + value.tv_usec as u64 * TICKS_PER_SECOND / 1_000_000
    };
    stats.user_ticks = ticks(usage.ru_utime);
    stats.system_ticks = ticks(usage.ru_stime);
    stats.max_resident = usage.ru_maxrss as u64;
    stats.voluntary_switches = usage.ru_nvcsw as u64;
    stats.involuntary_switches = usage.ru_nivcsw as u64;
    stats
}

extern "C" {
    fn mach_host_self() -> libc::mach_port_t;
    fn mach_task_self() -> libc::mach_port_t;
}

pub fn memory() -> MemoryStats {
    crate::host_system::memory()
}

pub fn boot_seconds() -> i64 {
    let mut boot = libc::timeval {
        tv_sec: 0,
        tv_usec: 0,
    };
    let mut length = std::mem::size_of::<libc::timeval>();
    let name = CString::new("kern.boottime").expect("no nul");
    unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            &mut boot as *mut _ as *mut libc::c_void,
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    boot.tv_sec
}

pub fn uptime_seconds() -> f64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(libc::CLOCK_REALTIME, &mut now) };
    (now.tv_sec - boot_seconds()) as f64 + now.tv_nsec as f64 / 1e9
}

pub fn load_average() -> [f64; 3] {
    let mut loads = [0f64; 3];
    unsafe { libc::getloadavg(loads.as_mut_ptr(), 3) };
    loads
}

pub fn cpu_count() -> u64 {
    sysctl_u64("hw.logicalcpu").unwrap_or(1).max(1)
}

pub fn cpu_count_max() -> u64 {
    sysctl_u64("hw.logicalcpu_max").unwrap_or(1).max(1)
}

pub fn timebase_hz() -> u64 {
    sysctl_u64("hw.tbfrequency").unwrap_or(24_000_000)
}

pub fn cpu_ticks() -> Vec<[u64; 4]> {
    let mut count: libc::natural_t = 0;
    let mut info: libc::processor_info_array_t = std::ptr::null_mut();
    let mut length: libc::mach_msg_type_number_t = 0;
    let status = unsafe {
        libc::host_processor_info(
            mach_host_self(),
            libc::PROCESSOR_CPU_LOAD_INFO,
            &mut count,
            &mut info,
            &mut length,
        )
    };
    if status != 0 || info.is_null() {
        return Vec::new();
    }
    let loads = unsafe {
        std::slice::from_raw_parts(info as *const libc::processor_cpu_load_info, count as usize)
    };
    let ticks = loads
        .iter()
        .map(|load| {
            [
                u64::from(load.cpu_ticks[0]),
                u64::from(load.cpu_ticks[1]),
                u64::from(load.cpu_ticks[2]),
                u64::from(load.cpu_ticks[3]),
            ]
        })
        .collect();
    unsafe {
        libc::vm_deallocate(
            mach_task_self(),
            info as libc::vm_address_t,
            length as libc::vm_size_t * 4,
        )
    };
    ticks
}

pub fn is_traced(stats: &TaskStats) -> bool {
    stats.flags & PROC_FLAG_TRACED != 0
}
