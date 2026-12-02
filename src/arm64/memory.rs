use std::fmt;

// cite: bionic mman-common.h#PROT_READ, PROT_WRITE, PROT_EXEC

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permissions {
    pub read: bool,
    pub write: bool,
    pub execute: bool,
}

impl Permissions {
    pub const NONE: Self = Self {
        read: false,
        write: false,
        execute: false,
    };

    pub const READ: Self = Self {
        read: true,
        write: false,
        execute: false,
    };

    pub const READ_WRITE: Self = Self {
        read: true,
        write: true,
        execute: false,
    };

    pub const READ_EXECUTE: Self = Self {
        read: true,
        write: false,
        execute: true,
    };

    pub const READ_WRITE_EXECUTE: Self = Self {
        read: true,
        write: true,
        execute: true,
    };

    pub fn from_flags(flags: u32) -> Self {
        Self {
            read: flags & 1 != 0,
            write: flags & 2 != 0,
            execute: flags & 4 != 0,
        }
    }

    pub fn flags(self) -> u32 {
        let mut flags = 0;
        if self.read {
            flags |= 1;
        }
        if self.write {
            flags |= 2;
        }
        if self.execute {
            flags |= 4;
        }
        flags
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Unmapped { address: u64, size: u8 },
    Permission { address: u64, size: u8, write: bool },
    Misaligned { address: u64, size: u8 },
}

impl Fault {
    pub fn address(self) -> u64 {
        match self {
            Self::Unmapped { address, .. }
            | Self::Permission { address, .. }
            | Self::Misaligned { address, .. } => address,
        }
    }

    pub fn size(self) -> u8 {
        match self {
            Self::Unmapped { size, .. }
            | Self::Permission { size, .. }
            | Self::Misaligned { size, .. } => size,
        }
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unmapped { address, size } => {
                write!(formatter, "unmapped {size} byte access at {address:#x}")
            }
            Self::Permission {
                address,
                size,
                write,
            } => {
                let kind = if *write { "write" } else { "read" };
                write!(formatter, "denied {kind} of {size} bytes at {address:#x}")
            }
            Self::Misaligned { address, size } => {
                write!(formatter, "misaligned {size} byte access at {address:#x}")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapError {
    Empty,
    Overflow { base: u64, size: u64 },
    Overlap { base: u64, size: u64 },
}

impl fmt::Display for MapError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("region has zero size"),
            Self::Overflow { base, size } => {
                write!(formatter, "region {base:#x} plus {size:#x} overflows")
            }
            Self::Overlap { base, size } => {
                write!(
                    formatter,
                    "region {base:#x} plus {size:#x} overlaps a mapped region"
                )
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Region {
    pub base: u64,
    pub permissions: Permissions,
    pub name: String,
    pub data: Vec<u8>,
}

impl Region {
    pub fn size(&self) -> u64 {
        self.data.len() as u64
    }

    pub fn end(&self) -> u64 {
        self.base + self.size()
    }

    pub fn contains(&self, address: u64) -> bool {
        address >= self.base && address < self.end()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddressSpace {
    regions: Vec<Region>,
}

impl AddressSpace {
    pub fn new() -> Self {
        Self {
            regions: Vec::new(),
        }
    }

    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    #[cfg(all(target_arch = "x86_64", windows))]
    pub(super) fn append_image(&mut self, mut image: Self) {
        self.regions.append(&mut image.regions);
    }

    pub fn map(
        &mut self,
        base: u64,
        size: u64,
        permissions: Permissions,
        name: &str,
    ) -> Result<(), MapError> {
        if size == 0 {
            return Err(MapError::Empty);
        }
        let end = base
            .checked_add(size)
            .ok_or(MapError::Overflow { base, size })?;
        for region in &self.regions {
            if base < region.end() && region.base < end {
                return Err(MapError::Overlap { base, size });
            }
        }
        self.regions.push(Region {
            base,
            permissions,
            name: name.to_owned(),
            data: vec![0; size as usize],
        });
        self.regions.sort_by_key(|region| region.base);
        Ok(())
    }

    pub fn map_bytes(
        &mut self,
        base: u64,
        bytes: &[u8],
        permissions: Permissions,
        name: &str,
    ) -> Result<(), MapError> {
        self.map(base, bytes.len() as u64, permissions, name)?;
        self.write_bytes(base, bytes)
            .map_err(|_| MapError::Overlap {
                base,
                size: bytes.len() as u64,
            })
    }

    pub fn unmap(&mut self, base: u64) -> Option<Region> {
        let index = self.regions.iter().position(|region| region.base == base)?;
        Some(self.regions.remove(index))
    }

    pub fn protect(&mut self, base: u64, permissions: Permissions) -> bool {
        match self.regions.iter_mut().find(|region| region.base == base) {
            Some(region) => {
                region.permissions = permissions;
                true
            }
            None => false,
        }
    }

    pub fn find(&self, address: u64) -> Option<&Region> {
        self.regions.iter().find(|region| region.contains(address))
    }

    pub fn find_mut(&mut self, address: u64) -> Option<&mut Region> {
        self.regions
            .iter_mut()
            .find(|region| region.contains(address))
    }

    pub fn total_size(&self) -> u64 {
        self.regions.iter().map(Region::size).sum()
    }

    fn locate(&self, address: u64, size: u8, write: bool) -> Result<usize, Fault> {
        let Some(index) = self
            .regions
            .iter()
            .position(|region| region.contains(address))
        else {
            return Err(Fault::Unmapped { address, size });
        };
        let region = &self.regions[index];
        let end = address + u64::from(size);
        if end > region.end() {
            return Err(Fault::Unmapped { address, size });
        }
        if write && !region.permissions.write {
            return Err(Fault::Permission {
                address,
                size,
                write,
            });
        }
        if !write && !region.permissions.read {
            return Err(Fault::Permission {
                address,
                size,
                write,
            });
        }
        Ok(index)
    }

    pub fn read_bytes(&self, address: u64, out: &mut [u8]) -> Result<(), Fault> {
        if out.is_empty() {
            return Ok(());
        }
        let size = out.len().min(u8::MAX as usize) as u8;
        let index = self.locate(address, size, false)?;
        let region = &self.regions[index];
        let offset = (address - region.base) as usize;
        out.copy_from_slice(&region.data[offset..offset + out.len()]);
        Ok(())
    }

    pub fn write_bytes(&mut self, address: u64, bytes: &[u8]) -> Result<(), Fault> {
        if bytes.is_empty() {
            return Ok(());
        }
        let size = bytes.len().min(u8::MAX as usize) as u8;
        let index = self.locate(address, size, true)?;
        let region = &mut self.regions[index];
        let offset = (address - region.base) as usize;
        region.data[offset..offset + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }

    pub fn read_u8(&self, address: u64) -> Result<u8, Fault> {
        let mut buffer = [0u8; 1];
        self.read_bytes(address, &mut buffer)?;
        Ok(buffer[0])
    }

    pub fn read_u16(&self, address: u64) -> Result<u16, Fault> {
        let mut buffer = [0u8; 2];
        self.read_bytes(address, &mut buffer)?;
        Ok(u16::from_le_bytes(buffer))
    }

    pub fn read_u32(&self, address: u64) -> Result<u32, Fault> {
        let mut buffer = [0u8; 4];
        self.read_bytes(address, &mut buffer)?;
        Ok(u32::from_le_bytes(buffer))
    }

    pub fn read_u64(&self, address: u64) -> Result<u64, Fault> {
        let mut buffer = [0u8; 8];
        self.read_bytes(address, &mut buffer)?;
        Ok(u64::from_le_bytes(buffer))
    }

    pub fn read_u128(&self, address: u64) -> Result<u128, Fault> {
        let mut buffer = [0u8; 16];
        self.read_bytes(address, &mut buffer)?;
        Ok(u128::from_le_bytes(buffer))
    }

    pub fn write_u8(&mut self, address: u64, value: u8) -> Result<(), Fault> {
        self.write_bytes(address, &[value])
    }

    pub fn write_u16(&mut self, address: u64, value: u16) -> Result<(), Fault> {
        self.write_bytes(address, &value.to_le_bytes())
    }

    pub fn write_u32(&mut self, address: u64, value: u32) -> Result<(), Fault> {
        self.write_bytes(address, &value.to_le_bytes())
    }

    pub fn write_u64(&mut self, address: u64, value: u64) -> Result<(), Fault> {
        self.write_bytes(address, &value.to_le_bytes())
    }

    pub fn write_u128(&mut self, address: u64, value: u128) -> Result<(), Fault> {
        self.write_bytes(address, &value.to_le_bytes())
    }

    pub fn read_c_string(&self, address: u64, limit: usize) -> Result<Vec<u8>, Fault> {
        let mut bytes = Vec::new();
        let mut cursor = address;
        while bytes.len() < limit {
            let byte = self.read_u8(cursor)?;
            if byte == 0 {
                return Ok(bytes);
            }
            bytes.push(byte);
            cursor += 1;
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_rejects_zero_size_and_overlap() {
        let mut space = AddressSpace::new();
        assert_eq!(
            space.map(0x1000, 0, Permissions::READ, "empty"),
            Err(MapError::Empty)
        );
        assert!(space
            .map(0x1000, 0x1000, Permissions::READ, "first")
            .is_ok());
        assert_eq!(
            space.map(0x1800, 0x1000, Permissions::READ, "second"),
            Err(MapError::Overlap {
                base: 0x1800,
                size: 0x1000
            })
        );
        assert!(space
            .map(0x2000, 0x1000, Permissions::READ, "third")
            .is_ok());
    }

    #[test]
    fn reads_and_writes_stay_inside_the_region() {
        let mut space = AddressSpace::new();
        space
            .map(0x1000, 0x100, Permissions::READ_WRITE, "data")
            .unwrap();
        space.write_u32(0x1000, 0xdead_beef).unwrap();
        assert_eq!(space.read_u32(0x1000), Ok(0xdead_beef));
        assert_eq!(
            space.read_u32(0x10fe),
            Err(Fault::Unmapped {
                address: 0x10fe,
                size: 4
            })
        );
        assert_eq!(
            space.read_u32(0x2000),
            Err(Fault::Unmapped {
                address: 0x2000,
                size: 4
            })
        );
    }

    #[test]
    fn write_to_a_read_only_region_is_a_permission_fault() {
        let mut space = AddressSpace::new();
        space.map(0x1000, 0x100, Permissions::READ, "text").unwrap();
        assert_eq!(
            space.write_u8(0x1000, 1),
            Err(Fault::Permission {
                address: 0x1000,
                size: 1,
                write: true
            })
        );
        assert_eq!(space.read_u8(0x1000), Ok(0));
    }

    #[test]
    fn permissions_round_trip_through_mman_flags() {
        assert_eq!(Permissions::from_flags(1), Permissions::READ);
        assert_eq!(Permissions::from_flags(3), Permissions::READ_WRITE);
        assert_eq!(Permissions::from_flags(5), Permissions::READ_EXECUTE);
        assert_eq!(Permissions::from_flags(7), Permissions::READ_WRITE_EXECUTE);
        assert_eq!(Permissions::READ_WRITE_EXECUTE.flags(), 7);
    }

    #[test]
    fn c_string_read_stops_at_the_terminator() {
        let mut space = AddressSpace::new();
        space
            .map(0x1000, 0x100, Permissions::READ_WRITE, "strings")
            .unwrap();
        space.write_bytes(0x1000, b"libc.so\0").unwrap();
        assert_eq!(space.read_c_string(0x1000, 64), Ok(b"libc.so".to_vec()));
    }
}
