use super::MemoryStats;

fn unavailable(primitive: &str) {
    crate::missing::record(
        primitive,
        &format!(
            "FIXME: {primitive} has no implementation for this host\nhost: {}\nnext missing primitive: {primitive}",
            std::env::consts::OS
        ),
    );
}

pub fn time_zone_id() -> Option<String> {
    unavailable("host_system::time_zone_id");
    None
}

pub fn memory() -> MemoryStats {
    unavailable("host_system::memory");
    MemoryStats::default()
}

pub fn thread_cpu_nanos() -> Option<u64> {
    unavailable("host_system::thread_cpu_nanos");
    None
}

pub fn resident_bytes() -> Option<u64> {
    unavailable("host_system::resident_bytes");
    None
}

pub fn process_cpu_micros() -> Option<(u64, u64)> {
    unavailable("host_system::process_cpu_micros");
    None
}

pub fn random_bytes(_buffer: &mut [u8]) -> std::io::Result<()> {
    unavailable("host_system::random_bytes");
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "host_system::random_bytes has no implementation for this host",
    ))
}
