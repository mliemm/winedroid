use super::MemoryStats;

pub fn time_zone_id() -> Option<String> {
    None
}

pub fn memory() -> MemoryStats {
    MemoryStats::default()
}

pub fn thread_cpu_nanos() -> Option<u64> {
    None
}

pub fn resident_bytes() -> Option<u64> {
    None
}

pub fn process_cpu_micros() -> Option<(u64, u64)> {
    None
}

pub fn random_bytes(_buffer: &mut [u8]) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}
