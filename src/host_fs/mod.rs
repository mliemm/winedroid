use std::ffi::CStr;
use std::io;

#[cfg(not(any(unix, windows)))]
compile_error!(
    "host_fs has no directory-handle backend for this target: only unix and windows are implemented"
);

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::{lock_is_busy, map_granularity, Dir, FileHandle, MappedRegion};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{lock_is_busy, map_granularity, Dir, FileHandle, MappedRegion};

#[cfg(test)]
mod contract_tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    pub volume: u64,
    pub index: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    File,
    Directory,
    Symlink,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat {
    pub identity: FileIdentity,
    pub kind: FileKind,
    pub len: u64,
    pub links: u64,
    pub modified_millis: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeStats {
    pub block_size: u64,
    pub total_blocks: u64,
    pub free_blocks: u64,
    pub available_blocks: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockKind {
    Shared,
    Exclusive,
    Unlock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameMode {
    Replace,
    NoReplace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenFlags(u32);

impl OpenFlags {
    pub const NONE: Self = Self(0);
    pub const READ: Self = Self(1 << 0);
    pub const WRITE: Self = Self(1 << 1);
    pub const CREATE: Self = Self(1 << 2);
    pub const EXCLUSIVE: Self = Self(1 << 3);
    pub const TRUNCATE: Self = Self(1 << 4);
    pub const APPEND: Self = Self(1 << 5);
    pub const NOFOLLOW: Self = Self(1 << 6);
    pub const DIRECTORY: Self = Self(1 << 7);
    pub const NONBLOCK: Self = Self(1 << 8);

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn difference(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

#[cfg(windows)]
const LEAF_SEPARATORS: &[u8] = b"/\\";
#[cfg(not(windows))]
const LEAF_SEPARATORS: &[u8] = b"/";

#[cfg(windows)]
const LEAF_STREAM_SEPARATORS: &[u8] = b":";
#[cfg(not(windows))]
const LEAF_STREAM_SEPARATORS: &[u8] = b"";

pub fn validate_leaf(name: &CStr) -> io::Result<()> {
    let bytes = name.to_bytes();
    if bytes.is_empty()
        || matches!(bytes, b"." | b"..")
        || bytes.iter().any(|byte| LEAF_SEPARATORS.contains(byte))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "directory capability requires one relative path component",
        ));
    }
    if bytes
        .iter()
        .any(|byte| LEAF_STREAM_SEPARATORS.contains(byte))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "directory capability refuses a colon because Windows reads it as an alternate data stream",
        ));
    }
    Ok(())
}
