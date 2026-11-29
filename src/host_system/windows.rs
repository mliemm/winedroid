use std::cmp::Ordering;

use windows_sys::Win32::Foundation::{ERROR_SUCCESS, FILETIME, SYSTEMTIME};
use windows_sys::Win32::Security::Cryptography::{
    BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
};
use windows_sys::Win32::System::SystemInformation::{
    GetLocalTime, GetSystemTime, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, GetProcessTimes, GetThreadTimes,
};
use windows_sys::Win32::System::Time::{
    GetDynamicTimeZoneInformation, DYNAMIC_TIME_ZONE_INFORMATION, TIME_ZONE_ID_INVALID,
};

use super::MemoryStats;

const TIME_ZONE_INFORMATION_KEY: &str = "SYSTEM\\CurrentControlSet\\Control\\TimeZoneInformation";
const TIME_ZONES_KEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Time Zones";

pub fn time_zone_id() -> Option<String> {
    if let Some(zone) = std::env::var("TZ")
        .ok()
        .map(|zone| zone.trim_start_matches(':').to_owned())
        .filter(|zone| !zone.is_empty())
    {
        return Some(zone);
    }
    if let Some(zone) = windows_zone_key_name().and_then(|name| iana_id_for_windows_zone(&name)) {
        return Some(zone);
    }
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    unsafe {
        GetSystemTime(&mut utc);
        GetLocalTime(&mut local);
    }
    offset_zone_id(utc, local)
}

fn windows_zone_key_name() -> Option<String> {
    registry_string(TIME_ZONE_INFORMATION_KEY, "TimeZoneKeyName")
        .or_else(dynamic_time_zone_key_name)
}

fn dynamic_time_zone_key_name() -> Option<String> {
    let mut info: DYNAMIC_TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
    let result = unsafe { GetDynamicTimeZoneInformation(&mut info) };
    if result == TIME_ZONE_ID_INVALID {
        return None;
    }
    let name = String::from_utf16_lossy(&info.TimeZoneKeyName);
    let name = name.trim_end_matches('\0').trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_owned())
    }
}

fn iana_id_for_windows_zone(zone_key_name: &str) -> Option<String> {
    let subkey = format!("{TIME_ZONES_KEY}\\{zone_key_name}");
    registry_string(&subkey, "IANA ID")
}

fn registry_string(subkey: &str, value: &str) -> Option<String> {
    let subkey = wide_string(subkey);
    let value = wide_string(value);
    let mut key: HKEY = std::ptr::null_mut();
    let status =
        unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut key) };
    if status != ERROR_SUCCESS {
        return None;
    }
    let result = read_registry_string(key, value.as_ptr());
    unsafe { RegCloseKey(key) };
    result
}

fn read_registry_string(key: HKEY, value: *const u16) -> Option<String> {
    let mut kind = 0u32;
    let mut size = 0u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            value,
            std::ptr::null(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS || kind != REG_SZ || size < 2 {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    let status = unsafe {
        RegQueryValueExW(
            key,
            value,
            std::ptr::null(),
            &mut kind,
            buffer.as_mut_ptr(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS || kind != REG_SZ {
        return None;
    }
    let units: Vec<u16> = buffer
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let text = String::from_utf16_lossy(&units);
    let text = text.trim_end_matches('\0').trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_owned())
    }
}

fn wide_string(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn offset_zone_id(utc: SYSTEMTIME, local: SYSTEMTIME) -> Option<String> {
    let mut seconds = i64::from(seconds_of_day(local)) - i64::from(seconds_of_day(utc));
    match (local.wYear, local.wMonth, local.wDay).cmp(&(utc.wYear, utc.wMonth, utc.wDay)) {
        Ordering::Greater => seconds += 86_400,
        Ordering::Less => seconds -= 86_400,
        Ordering::Equal => {}
    }
    let minutes = (seconds + 30).div_euclid(60);
    if minutes == 0 {
        return Some("UTC".to_owned());
    }
    let magnitude = minutes.unsigned_abs();
    let hours = magnitude / 60;
    if hours > 18 {
        return None;
    }
    let sign = if minutes < 0 { '-' } else { '+' };
    Some(format!("{sign}{hours:02}:{:02}", magnitude % 60))
}

fn seconds_of_day(value: SYSTEMTIME) -> u32 {
    u32::from(value.wHour) * 3_600 + u32::from(value.wMinute) * 60 + u32::from(value.wSecond)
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
        return Err(std::io::Error::other(format!(
            "BCryptGenRandom failed with NTSTATUS {status:#010x}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn burn_cpu(minimum: Duration) -> u64 {
        let start = Instant::now();
        let mut accumulator = 0u64;
        while start.elapsed() < minimum {
            for value in 0..4096u64 {
                accumulator = accumulator.wrapping_add(value.rotate_left(7) ^ accumulator);
            }
        }
        accumulator
    }

    fn system_time(
        year: u16,
        month: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
    ) -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: year,
            wMonth: month,
            wDayOfWeek: 0,
            wDay: day,
            wHour: hour,
            wMinute: minute,
            wSecond: second,
            wMilliseconds: 0,
        }
    }

    fn configured_zone() -> Option<String> {
        std::env::var("TZ")
            .ok()
            .map(|zone| zone.trim_start_matches(':').to_owned())
            .filter(|zone| !zone.is_empty())
    }

    fn is_iana_region_id(zone: &str) -> bool {
        let parts: Vec<&str> = zone.split('/').collect();
        parts.len() >= 2
            && parts[0].starts_with(|c: char| c.is_ascii_uppercase())
            && parts.iter().all(|part| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+'))
            })
    }

    fn is_offset_fallback(zone: &str) -> bool {
        if zone == "UTC" {
            return true;
        }
        let Some(rest) = zone.strip_prefix('+').or_else(|| zone.strip_prefix('-')) else {
            return false;
        };
        let Some((hours, minutes)) = rest.split_once(':') else {
            return false;
        };
        hours.len() == 2
            && minutes.len() == 2
            && hours.chars().all(|digit| digit.is_ascii_digit())
            && minutes.chars().all(|digit| digit.is_ascii_digit())
    }

    #[test]
    fn memory_reports_physical_totals_with_vm_stats_available() {
        let stats = memory();
        assert!(stats.vm_stats_available);
        assert!(stats.total > 0);
        assert!(stats.available <= stats.total);
        assert!(stats.free <= stats.total);
        assert!(stats.swap_free <= stats.swap_total);
        assert!(stats.swap_total < 1 << 63);
        assert_eq!(stats.active, stats.total - stats.available);
        assert_eq!(stats.cached, 0);
        assert_eq!(stats.inactive, 0);
        assert_eq!(stats.anonymous, 0);
        assert_eq!(memory().total, stats.total);
    }

    #[test]
    fn thread_cpu_nanos_advances_with_real_work() {
        let before = thread_cpu_nanos().expect("GetThreadTimes must report thread CPU time");
        let deadline = Instant::now() + Duration::from_secs(10);
        let after = loop {
            burn_cpu(Duration::from_millis(20));
            let now = thread_cpu_nanos().expect("GetThreadTimes must report thread CPU time");
            if now > before || Instant::now() > deadline {
                break now;
            }
        };
        assert!(after > 0);
        assert!(after > before, "thread CPU time stayed at {before}");
    }

    #[test]
    fn process_cpu_micros_advances_with_real_work() {
        let (user_before, system_before) =
            process_cpu_micros().expect("GetProcessTimes must report process CPU time");
        let deadline = Instant::now() + Duration::from_secs(10);
        let (user_after, system_after) = loop {
            burn_cpu(Duration::from_millis(20));
            let now = process_cpu_micros().expect("GetProcessTimes must report process CPU time");
            if now.0 > user_before || Instant::now() > deadline {
                break now;
            }
        };
        assert!(user_after >= user_before);
        assert!(system_after >= system_before);
        assert!(user_after > 0);
        assert!(
            user_after > user_before,
            "process user time stayed at {user_before}"
        );
    }

    #[test]
    fn resident_bytes_is_positive_and_below_physical_memory() {
        let resident = resident_bytes().expect("GetProcessMemoryInfo must report the working set");
        let total = memory().total;
        assert!(resident > 0);
        assert!(
            resident >= 1 << 20,
            "working set {resident} is implausibly small"
        );
        assert!(
            resident < total,
            "working set {resident} vs physical {total}"
        );
    }

    #[test]
    fn random_bytes_fills_buffers_and_accepts_an_empty_one() {
        let mut first = [0u8; 64];
        let mut second = [0u8; 64];
        random_bytes(&mut first).expect("BCryptGenRandom must fill a 64 byte buffer");
        random_bytes(&mut second).expect("BCryptGenRandom must fill a 64 byte buffer");
        assert_ne!(first, second);
        assert_ne!(first, [0u8; 64]);
        let mut large = vec![0u8; 4096];
        random_bytes(&mut large).expect("BCryptGenRandom must fill a 4096 byte buffer");
        assert!(large.iter().any(|byte| *byte != 0));
        random_bytes(&mut []).expect("BCryptGenRandom must accept an empty buffer");
    }

    #[test]
    fn time_zone_id_names_the_host_zone() {
        let configured = configured_zone();
        let zone = time_zone_id().expect("host_system::time_zone_id must name the host zone");
        assert!(!zone.is_empty());
        assert!(!zone.contains(char::is_whitespace));
        match configured {
            Some(configured) => assert_eq!(zone, configured),
            None => assert!(
                crate::tzdata::zone_rules_for_id(&zone).is_some() || is_iana_region_id(&zone),
                "{zone} is neither a zone id the guest tz database can parse nor an IANA region id"
            ),
        }
    }

    #[test]
    fn time_zone_id_returns_an_iana_region_id_or_the_documented_offset_fallback() {
        let zone = time_zone_id().expect("host_system::time_zone_id must name the host zone");
        match configured_zone() {
            Some(configured) => assert_eq!(zone, configured),
            None => assert!(
                is_iana_region_id(&zone) || is_offset_fallback(&zone),
                "{zone} is neither an IANA region id nor the documented offset fallback"
            ),
        }
    }

    #[test]
    fn time_zone_id_reads_the_registry_iana_id_for_taipei_standard_time_when_present() {
        let registry_key_name = registry_string(TIME_ZONE_INFORMATION_KEY, "TimeZoneKeyName");
        let host_zone = windows_zone_key_name();
        assert_eq!(registry_key_name, host_zone);
        let registry_iana_id = registry_string(
            &format!("{TIME_ZONES_KEY}\\Taipei Standard Time"),
            "IANA ID",
        );
        if host_zone.as_deref() != Some("Taipei Standard Time") {
            return;
        }
        if let Some(iana_id) = &registry_iana_id {
            assert_eq!(iana_id, "Asia/Taipei");
        }
        if configured_zone().is_some() {
            return;
        }
        let zone = time_zone_id().expect("host_system::time_zone_id must name the host zone");
        match registry_iana_id {
            Some(iana_id) => assert_eq!(zone, iana_id),
            None => assert!(
                is_offset_fallback(&zone),
                "{zone} is not the documented offset fallback used when the registry IANA ID is absent"
            ),
        }
    }

    #[test]
    fn offset_zone_id_derives_the_local_offset_from_utc_and_local_time() {
        let utc = system_time(2024, 6, 1, 12, 0, 0);
        let cases = [
            (system_time(2024, 6, 1, 20, 0, 0), Some("+08:00")),
            (system_time(2024, 6, 1, 4, 0, 0), Some("-08:00")),
            (system_time(2024, 6, 1, 17, 30, 0), Some("+05:30")),
            (system_time(2024, 6, 1, 12, 0, 0), Some("UTC")),
            (system_time(2024, 6, 2, 1, 30, 0), Some("+13:30")),
            (system_time(2024, 5, 31, 22, 30, 0), Some("-13:30")),
            (system_time(2024, 6, 1, 20, 0, 1), Some("+08:00")),
            (system_time(2024, 6, 1, 19, 59, 59), Some("+08:00")),
        ];
        for (local, expected) in cases {
            assert_eq!(
                offset_zone_id(utc, local).as_deref(),
                expected,
                "local {}:{}:{}",
                local.wHour,
                local.wMinute,
                local.wSecond
            );
        }
    }
}
