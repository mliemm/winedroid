pub const PROGRAM_NAME: &str = "app_process64";
pub const SDK: &str = "35";
pub const RELEASE: &str = "15";
pub const CODENAME: &str = "REL";
pub const BRAND: &str = "winedroid";
pub const MANUFACTURER: &str = "winedroid";
pub const MODEL: &str = "generic";
pub const DEVICE: &str = "generic";
pub const PRODUCT: &str = "generic";
pub const BOARD: &str = "generic";
pub const HARDWARE: &str = "generic";
pub const CPU_ABI: &str = "arm64-v8a";
pub const FINGERPRINT: &str = "winedroid/generic/generic:15/UNKNOWN/0:user/release-keys";
pub const DISPLAY_ID: &str = "UNKNOWN.0";
pub const KERNEL_RELEASE: &str = "6.1.0-winedroid";
pub const KERNEL_VERSION: &str = "#1 SMP PREEMPT";
pub const HOST_NAME: &str = "localhost";
pub const DOMAIN_NAME: &str = "localdomain";
pub const APP_UID: u32 = 10000;
pub const APP_GID: u32 = 10000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_follows_the_android_build_fingerprint_layout() {
        let parts: Vec<&str> = FINGERPRINT.split('/').collect();
        assert_eq!(parts.len(), 6);
        assert_eq!(parts[0], BRAND);
        assert_eq!(parts[1], PRODUCT);
        assert_eq!(parts[2], format!("{DEVICE}:{RELEASE}"));
        assert_eq!(parts[5], "release-keys");
    }
}
