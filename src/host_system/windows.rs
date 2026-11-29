use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::Security::Cryptography::{
    BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetProcessTimes, GetThreadTimes,
};

use super::MemoryStats;

pub fn time_zone_id() -> Option<String> {
    std::env::var("TZ")
        .ok()
        .map(|zone| zone.trim_start_matches(':').to_owned())
        .filter(|zone| !zone.is_empty())
}

pub fn memory() -> MemoryStats {
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let result = unsafe { GlobalMemoryStatusEx(&mut status) };
    if result == 0 {
        return MemoryStats::default();
    }
    let swap_total = status.ullTotalPageFile.saturating_sub(status.ullTotalPhys);
    let swap_free = status.ullAvailPageFile.saturating_sub(status.ullAvailPhys);
    MemoryStats {
        vm_stats_available: true,
        total: status.ullTotalPhys,
        free: status.ullAvailPhys,
        available: status.ullAvailPhys,
        cached: 0,
        active: status.ullTotalPhys.saturating_sub(status.ullAvailPhys),
        inactive: 0,
        anonymous: 0,
        swap_total,
        swap_free,
    }
}

pub fn thread_cpu_nanos() -> Option<u64> {
    let (user, kernel) = times(unsafe { GetCurrentThread() }, GetThreadTimes)?;
    Some(user.saturating_add(kernel).saturating_mul(100))
}

pub fn resident_bytes() -> Option<u64> {
    let mut counters: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let result = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    if result == 0 {
        return None;
    }
    Some(counters.WorkingSetSize as u64)
}

pub fn process_cpu_micros() -> Option<(u64, u64)> {
    let (user, kernel) = times(unsafe { GetCurrentProcess() }, GetProcessTimes)?;
    Some((user / 10, kernel / 10))
}

fn times(
    handle: windows_sys::Win32::Foundation::HANDLE,
    read: unsafe extern "system" fn(
        windows_sys::Win32::Foundation::HANDLE,
        *mut FILETIME,
        *mut FILETIME,
        *mut FILETIME,
        *mut FILETIME,
    ) -> windows_sys::core::BOOL,
) -> Option<(u64, u64)> {
    let mut creation: FILETIME = unsafe { std::mem::zeroed() };
    let mut exit: FILETIME = unsafe { std::mem::zeroed() };
    let mut kernel: FILETIME = unsafe { std::mem::zeroed() };
    let mut user: FILETIME = unsafe { std::mem::zeroed() };
    let result = unsafe { read(handle, &mut creation, &mut exit, &mut kernel, &mut user) };
    if result == 0 {
        return None;
    }
    Some((filetime_ticks(user), filetime_ticks(kernel)))
}

fn filetime_ticks(value: FILETIME) -> u64 {
    (u64::from(value.dwHighDateTime) << 32) | u64::from(value.dwLowDateTime)
}

pub fn random_bytes(buffer: &mut [u8]) -> std::io::Result<()> {
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status < 0 {
        return Err(std::io::Error::from_raw_os_error(status));
    }
    Ok(())
}
