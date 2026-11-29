use std::ffi::CString;

use super::MemoryStats;

extern "C" {
    fn mach_host_self() -> libc::mach_port_t;
}

fn sysctl_u64(name: &str) -> Option<u64> {
    let name = CString::new(name).ok()?;
    let mut value: u64 = 0;
    let mut length = std::mem::size_of::<u64>();
    let status = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            &mut value as *mut _ as *mut libc::c_void,
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return None;
    }
    Some(value)
}

pub fn time_zone_id() -> Option<String> {
    let target = std::fs::read_link("/etc/localtime").ok()?;
    let text = target.to_string_lossy().into_owned();
    text.split_once("zoneinfo/")
        .map(|(_, zone)| zone.to_string())
}

pub fn memory() -> MemoryStats {
    let page = sysctl_u64("hw.pagesize").unwrap_or(16384);
    let mut stats = MemoryStats {
        total: sysctl_u64("hw.memsize").unwrap_or(0),
        ..MemoryStats::default()
    };
    let mut vm: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
    let mut count = (std::mem::size_of::<libc::vm_statistics64>()
        / std::mem::size_of::<libc::integer_t>())
        as libc::mach_msg_type_number_t;
    let status = unsafe {
        libc::host_statistics64(
            mach_host_self(),
            libc::HOST_VM_INFO64,
            &mut vm as *mut _ as *mut libc::integer_t,
            &mut count,
        )
    };
    if status == 0 {
        stats.vm_stats_available = true;
        stats.free = u64::from(vm.free_count.saturating_sub(vm.speculative_count)) * page;
        let used = u64::from(vm.internal_page_count.saturating_sub(vm.purgeable_count))
            + u64::from(vm.wire_count)
            + u64::from(vm.compressor_page_count);
        stats.available = stats.total.saturating_sub(used * page);
        stats.cached = u64::from(vm.external_page_count) * page;
        stats.active = u64::from(vm.active_count) * page;
        stats.inactive = u64::from(vm.inactive_count) * page;
        stats.anonymous = u64::from(vm.internal_page_count) * page;
    }
    let mut swap: libc::xsw_usage = unsafe { std::mem::zeroed() };
    let mut length = std::mem::size_of::<libc::xsw_usage>();
    let name = CString::new("vm.swapusage").expect("no nul");
    if unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            &mut swap as *mut _ as *mut libc::c_void,
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    } == 0
    {
        stats.swap_total = swap.xsu_total;
        stats.swap_free = swap.xsu_avail;
    }
    stats
}

pub fn thread_cpu_nanos() -> Option<u64> {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    let result = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut now) };
    if result != 0 {
        return None;
    }
    let seconds = u64::try_from(now.tv_sec).ok()?;
    Some(
        seconds
            .saturating_mul(1_000_000_000)
            .saturating_add(now.tv_nsec as u64),
    )
}

pub fn resident_bytes() -> Option<u64> {
    let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_taskinfo>() as i32;
    let read = unsafe {
        libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTASKINFO,
            0,
            &mut info as *mut _ as *mut libc::c_void,
            size,
        )
    };
    if read != size {
        return None;
    }
    Some(info.pti_resident_size)
}

pub fn process_cpu_micros() -> Option<(u64, u64)> {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) } != 0 {
        return None;
    }
    let micros = |value: libc::timeval| {
        u64::try_from(value.tv_sec)
            .unwrap_or(0)
            .saturating_mul(1_000_000)
            .saturating_add(u64::try_from(value.tv_usec).unwrap_or(0))
    };
    Some((micros(usage.ru_utime), micros(usage.ru_stime)))
}

pub fn random_bytes(buffer: &mut [u8]) -> std::io::Result<()> {
    for chunk in buffer.chunks_mut(256) {
        let status = unsafe { libc::getentropy(chunk.as_mut_ptr().cast(), chunk.len()) };
        if status != 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}
