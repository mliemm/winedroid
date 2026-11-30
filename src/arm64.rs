pub mod classify;
pub mod decode;
pub mod execute;
pub mod image;
pub mod memory;
pub mod regs;
pub mod syscall;

pub const INSTRUCTION_SIZE: u64 = 4;

pub const REGISTER_COUNT: usize = 31;

pub const VECTOR_REGISTER_COUNT: usize = 32;

pub const STACK_ALIGNMENT: u64 = 16;

pub fn align_down(value: u64, alignment: u64) -> u64 {
    value & !(alignment - 1)
}

pub fn align_up(value: u64, alignment: u64) -> u64 {
    value.wrapping_add(alignment - 1) & !(alignment - 1)
}

pub fn sign_extend(value: u64, bits: u32) -> i64 {
    let shift = 64 - bits;
    ((value << shift) as i64) >> shift
}

pub fn truncate_to(value: u64, sf: bool) -> u64 {
    if sf {
        value
    } else {
        value & 0xffff_ffff
    }
}

pub fn mask_for(sf: bool) -> u64 {
    if sf {
        u64::MAX
    } else {
        0xffff_ffff
    }
}

pub fn sign_bit(sf: bool) -> u64 {
    if sf {
        1 << 63
    } else {
        1 << 31
    }
}

pub fn width(sf: bool) -> u32 {
    if sf {
        64
    } else {
        32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arm64::decode::decode;
    use crate::arm64::image::{load_image, LoadedImage, SymbolResolver};
    use crate::arm64::memory::{AddressSpace, Permissions};

    const FIXTURE_ENV: &str = "WINEDROID_ARM64_FIXTURE";

    const FIXTURE_CANDIDATES: [&str; 1] = ["lib/arm64-v8a/libwmmt.so"];

    fn fixture() -> Option<Vec<u8>> {
        let mut tried = Vec::new();
        if let Ok(path) = std::env::var(FIXTURE_ENV) {
            match std::fs::read(&path) {
                Ok(data) => return Some(data),
                Err(_) => tried.push(path),
            }
        } else if let Some(root) = std::env::var("HOME")
            .ok()
            .map(|home| std::path::Path::new(&home).join("winedroid-fixtures"))
        {
            for candidate in FIXTURE_CANDIDATES {
                let path = root.join(candidate);
                match std::fs::read(&path) {
                    Ok(data) => return Some(data),
                    Err(_) => tried.push(path.display().to_string()),
                }
            }
        }
        eprintln!(
            "skipping: no libwmmt.so fixture, tried {}; set {FIXTURE_ENV}",
            tried.join(", ")
        );
        None
    }

    struct SentinelSymbols;

    impl SymbolResolver for SentinelSymbols {
        fn resolve(&self, _name: &str) -> Option<u64> {
            Some(0x0000_7f00_0000_0000)
        }
    }

    fn read_u16(data: &[u8], offset: usize) -> Option<u16> {
        let bytes = data.get(offset..offset + 2)?;
        Some(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
        let bytes = data.get(offset..offset + 4)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_u64(data: &[u8], offset: usize) -> Option<u64> {
        let bytes = data.get(offset..offset + 8)?;
        let mut buffer = [0u8; 8];
        buffer.copy_from_slice(bytes);
        Some(u64::from_le_bytes(buffer))
    }

    fn text_section(data: &[u8]) -> Option<Vec<u8>> {
        let section_offset = read_u64(data, 0x28)? as usize;
        let entry_size = read_u16(data, 0x3a)? as usize;
        let section_count = read_u16(data, 0x3c)? as usize;
        let names_index = read_u16(data, 0x3e)? as usize;
        let names_offset =
            read_u64(data, section_offset + names_index * entry_size + 0x18)? as usize;
        let mut text = Vec::new();
        for index in 0..section_count {
            let entry = section_offset + index * entry_size;
            let name_offset = read_u32(data, entry)? as usize;
            let section_type = read_u32(data, entry + 4)?;
            let offset = read_u64(data, entry + 0x18)? as usize;
            let size = read_u64(data, entry + 0x20)? as usize;
            if section_type != 1 {
                continue;
            }
            let start = names_offset + name_offset;
            let end = data[start..].iter().position(|byte| *byte == 0)? + start;
            let name = std::str::from_utf8(&data[start..end]).ok()?;
            if name == ".text" || name.starts_with(".text.") {
                text.extend_from_slice(data.get(offset..offset + size)?);
            }
        }
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    #[test]
    fn align_helpers_round_to_the_requested_boundary() {
        assert_eq!(align_down(0x1234, 0x1000), 0x1000);
        assert_eq!(align_up(0x1234, 0x1000), 0x2000);
        assert_eq!(align_up(0x1000, 0x1000), 0x1000);
        assert_eq!(align_down(0x1000, 0x1000), 0x1000);
    }

    #[test]
    fn sign_extend_widens_from_the_declared_bit_count() {
        assert_eq!(sign_extend(0x1f, 5), -1);
        assert_eq!(sign_extend(0x0f, 5), 15);
        assert_eq!(sign_extend(0x3ff, 10), -1);
        assert_eq!(sign_extend(0x1ff, 10), 511);
    }

    #[test]
    fn truncate_to_zeroes_the_upper_half_for_32_bit_forms() {
        assert_eq!(truncate_to(0xffff_ffff_ffff_ffff, false), 0xffff_ffff);
        assert_eq!(truncate_to(0xffff_ffff_ffff_ffff, true), u64::MAX);
        assert_eq!(mask_for(false), 0xffff_ffff);
        assert_eq!(sign_bit(false), 1 << 31);
        assert_eq!(width(false), 32);
    }

    #[test]
    fn decodes_at_least_98_percent_of_the_libwmmt_text_section() {
        let Some(data) = fixture() else {
            return;
        };
        let Some(text) = text_section(&data) else {
            return;
        };
        let mut decoded = 0usize;
        let mut total = 0usize;
        for chunk in text.chunks_exact(4) {
            let word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            total += 1;
            if decode(word).is_some() {
                decoded += 1;
            }
        }
        assert!(total > 1_000_000, "fixture text section is {total} words");
        println!(
            "arm64 coverage: {decoded} of {total} words decoded, {} undecoded",
            total - decoded
        );
        assert!(
            decoded * 100 >= total * 98,
            "decoded {decoded} of {total} words, below the 98 percent floor"
        );
    }

    #[test]
    #[ignore = "writes the undecoded word list to WINEDROID_ARM64_DUMP when run explicitly"]
    fn dumps_the_undecoded_words_to_the_requested_path() {
        let path = std::env::var("WINEDROID_ARM64_DUMP")
            .expect("WINEDROID_ARM64_DUMP names the file to write");
        let data = fixture().expect("the libwmmt.so fixture is readable");
        let text = text_section(&data).expect("libwmmt.so has a .text section");
        let mut dump = String::new();
        for chunk in text.chunks_exact(4) {
            let word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            if decode(word).is_none() {
                dump.push_str(&format!("{word:08x}\n"));
            }
        }
        std::fs::write(&path, dump).expect("the dump path is writable");
    }

    #[test]
    fn loads_the_libwmmt_image_into_a_guest_address_space() {
        let Some(data) = fixture() else {
            return;
        };
        let mut space = AddressSpace::new();
        let image: LoadedImage = load_image(
            "libwmmt.so",
            &data,
            0x0000_7f00_0000_0000,
            &mut space,
            &SentinelSymbols,
        )
        .expect("libwmmt.so must load");
        assert!(image.base == 0x0000_7f00_0000_0000);
        assert!(!space.regions().is_empty());
        assert!(space
            .regions()
            .iter()
            .any(|region| region.permissions.execute));
        assert!(space
            .regions()
            .iter()
            .any(|region| region.permissions == Permissions::READ_WRITE));
        assert!(image.relocations_applied > 0);
    }
}
