use std::ffi::CStr;
use std::fs::File;
use std::io;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::path::Path;
use std::ptr;

use rustix::fs::{self, AtFlags, Dir as RustixDir, FileType, Mode, OFlags, Stat as RustixStat};

use super::{
    validate_leaf, FileIdentity, FileKind, LockKind, OpenFlags, RenameMode, Stat, VolumeStats,
};

const DIRECTORY_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
const FILE_MODE: Mode = Mode::RUSR
    .union(Mode::WUSR)
    .union(Mode::RGRP)
    .union(Mode::WGRP)
    .union(Mode::ROTH)
    .union(Mode::WOTH);
const DIRECTORY_MODE: Mode = Mode::RWXU.union(Mode::RWXG).union(Mode::RWXO);

#[derive(Clone, Debug)]
pub struct Dir {
    fd: std::sync::Arc<OwnedFd>,
}

pub struct FileHandle {
    file: File,
}

pub struct MappedRegion {
    pointer: *mut std::ffi::c_void,
    length: usize,
}

impl MappedRegion {
    pub fn pointer(&self) -> *mut u8 {
        self.pointer.cast::<u8>()
    }
}

impl Drop for MappedRegion {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.pointer, self.length);
        }
    }
}

pub fn lock_is_busy(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::WouldBlock
        || matches!(
            error.raw_os_error(),
            Some(libc::EACCES) | Some(libc::EAGAIN)
        )
}

pub fn map_granularity() -> usize {
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if page <= 0 {
        return 1;
    }
    page as usize
}

impl Dir {
    pub fn open_ambient(path: &Path) -> io::Result<Self> {
        let fd = fs::open(path, DIRECTORY_FLAGS, Mode::empty()).map_err(io::Error::from)?;
        Ok(Self {
            fd: std::sync::Arc::new(fd),
        })
    }

    pub fn open_child(&self, name: &CStr) -> io::Result<Self> {
        validate_leaf(name)?;
        let fd =
            fs::openat(&self.fd, name, DIRECTORY_FLAGS, Mode::empty()).map_err(io::Error::from)?;
        Ok(Self {
            fd: std::sync::Arc::new(fd),
        })
    }

    pub fn duplicate(&self) -> io::Result<Self> {
        Ok(self.clone())
    }

    pub fn identity(&self) -> io::Result<FileIdentity> {
        fs::fstat(&self.fd)
            .map(identity_from_stat)
            .map_err(io::Error::from)
    }

    pub fn stat(&self) -> io::Result<Stat> {
        fs::fstat(&self.fd).map(stat_from).map_err(io::Error::from)
    }

    pub fn stat_child(&self, name: &CStr) -> io::Result<Stat> {
        validate_leaf(name)?;
        fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW)
            .map(stat_from)
            .map_err(io::Error::from)
    }

    pub fn open_child_file(&self, name: &CStr, flags: OpenFlags) -> io::Result<FileHandle> {
        validate_leaf(name)?;
        let fd = fs::openat(&self.fd, name, oflags(flags), FILE_MODE).map_err(io::Error::from)?;
        Ok(FileHandle {
            file: File::from(fd),
        })
    }

    pub fn open_child_file_reporting_creation(
        &self,
        name: &CStr,
        flags: OpenFlags,
    ) -> io::Result<(FileHandle, bool)> {
        validate_leaf(name)?;
        if !flags.contains(OpenFlags::CREATE) || flags.contains(OpenFlags::EXCLUSIVE) {
            let handle = self.open_child_file(name, flags)?;
            return Ok((handle, flags.contains(OpenFlags::CREATE)));
        }
        let existing = flags.difference(OpenFlags::CREATE);
        loop {
            match fs::openat(
                &self.fd,
                name,
                oflags(flags.union(OpenFlags::EXCLUSIVE)),
                FILE_MODE,
            ) {
                Ok(fd) => {
                    return Ok((
                        FileHandle {
                            file: File::from(fd),
                        },
                        true,
                    ));
                }
                Err(rustix::io::Errno::EXIST) => {
                    match fs::openat(&self.fd, name, oflags(existing), FILE_MODE) {
                        Ok(fd) => {
                            return Ok((
                                FileHandle {
                                    file: File::from(fd),
                                },
                                false,
                            ));
                        }
                        Err(rustix::io::Errno::NOENT) => continue,
                        Err(error) => return Err(io::Error::from(error)),
                    }
                }
                Err(error) => return Err(io::Error::from(error)),
            }
        }
    }

    pub fn mkdir_child(&self, name: &CStr) -> io::Result<()> {
        validate_leaf(name)?;
        fs::mkdirat(&self.fd, name, DIRECTORY_MODE).map_err(io::Error::from)
    }

    pub fn unlink_child(&self, name: &CStr, directory: bool) -> io::Result<()> {
        validate_leaf(name)?;
        let flags = if directory {
            AtFlags::REMOVEDIR
        } else {
            AtFlags::empty()
        };
        fs::unlinkat(&self.fd, name, flags).map_err(io::Error::from)
    }

    pub fn rename_child(
        &self,
        from: &CStr,
        to: &Dir,
        to_name: &CStr,
        mode: RenameMode,
    ) -> io::Result<()> {
        validate_leaf(from)?;
        validate_leaf(to_name)?;
        match mode {
            RenameMode::Replace => fs::renameat(&self.fd, from, &to.fd, to_name),
            RenameMode::NoReplace => {
                fs::renameat_with(&self.fd, from, &to.fd, to_name, fs::RenameFlags::NOREPLACE)
            }
        }
        .map_err(io::Error::from)
    }

    pub fn read_dir_names(&self) -> io::Result<Vec<String>> {
        let directory =
            fs::openat(&self.fd, c".", DIRECTORY_FLAGS, Mode::empty()).map_err(io::Error::from)?;
        let mut entries = RustixDir::new(directory).map_err(io::Error::from)?;
        let mut names = Vec::new();
        for entry in &mut entries {
            let entry = entry.map_err(io::Error::from)?;
            let bytes = entry.file_name().to_bytes();
            if matches!(bytes, b"." | b"..") {
                continue;
            }
            if let Ok(name) = std::str::from_utf8(bytes) {
                names.push(name.to_owned());
            }
        }
        Ok(names)
    }

    pub fn volume_stats(&self) -> io::Result<VolumeStats> {
        let stat = fs::fstatvfs(&self.fd).map_err(io::Error::from)?;
        Ok(VolumeStats {
            block_size: stat.f_frsize,
            total_blocks: stat.f_blocks,
            free_blocks: stat.f_bfree,
            available_blocks: stat.f_bavail,
        })
    }

    pub fn sync(&self) -> io::Result<()> {
        fs::fsync(&self.fd).map_err(io::Error::from)
    }

    pub fn set_readonly(&self, readonly: bool) -> io::Result<()> {
        let stat = fs::fstat(&self.fd).map_err(io::Error::from)?;
        fs::fchmod(&self.fd, mode_without_write(stat, readonly)).map_err(io::Error::from)
    }

    pub fn set_child_readonly(&self, name: &CStr, readonly: bool) -> io::Result<()> {
        validate_leaf(name)?;
        let stat =
            fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW).map_err(io::Error::from)?;
        if FileType::from_raw_mode(stat.st_mode) == FileType::Symlink {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        let mode = mode_without_write(stat, readonly);
        chmod_leaf_without_following(&self.fd, name, mode)
    }

    pub fn can_access(&self, write: bool) -> io::Result<()> {
        fs::accessat(
            &self.fd,
            c".",
            if write {
                fs::Access::WRITE_OK
            } else {
                fs::Access::READ_OK
            },
            AtFlags::empty(),
        )
        .map_err(io::Error::from)
    }

    pub fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        self.fd.as_fd()
    }

    pub fn open_leaf(&self, name: &CStr, flags: OFlags, mode: Mode) -> io::Result<OwnedFd> {
        validate_leaf(name)?;
        fs::openat(&self.fd, name, flags, mode).map_err(io::Error::from)
    }

    pub fn open_leaf_reporting_creation(
        &self,
        name: &CStr,
        flags: OFlags,
        mode: Mode,
    ) -> io::Result<(OwnedFd, bool)> {
        validate_leaf(name)?;
        if !flags.contains(OFlags::CREATE) || flags.contains(OFlags::EXCL) {
            let fd = fs::openat(&self.fd, name, flags, mode).map_err(io::Error::from)?;
            return Ok((fd, flags.contains(OFlags::CREATE)));
        }
        let existing = flags.difference(OFlags::CREATE);
        loop {
            match fs::openat(&self.fd, name, flags | OFlags::EXCL, mode) {
                Ok(fd) => return Ok((fd, true)),
                Err(rustix::io::Errno::EXIST) => match fs::openat(&self.fd, name, existing, mode) {
                    Ok(fd) => return Ok((fd, false)),
                    Err(rustix::io::Errno::NOENT) => continue,
                    Err(error) => return Err(io::Error::from(error)),
                },
                Err(error) => return Err(io::Error::from(error)),
            }
        }
    }

    pub fn stat_leaf(&self, name: &CStr) -> io::Result<RustixStat> {
        validate_leaf(name)?;
        fs::statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW).map_err(io::Error::from)
    }

    pub fn unlink_leaf(&self, name: &CStr) -> io::Result<()> {
        validate_leaf(name)?;
        fs::unlinkat(&self.fd, name, AtFlags::empty()).map_err(io::Error::from)
    }

    pub fn raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }
}

impl FileHandle {
    pub fn from_owned_fd(fd: OwnedFd) -> Self {
        Self {
            file: File::from(fd),
        }
    }

    pub fn identity(&self) -> io::Result<FileIdentity> {
        fs::fstat(&self.file)
            .map(identity_from_stat)
            .map_err(io::Error::from)
    }

    pub fn stat(&self) -> io::Result<Stat> {
        fs::fstat(&self.file)
            .map(stat_from)
            .map_err(io::Error::from)
    }

    pub fn truncate(&self, len: u64) -> io::Result<()> {
        fs::ftruncate(&self.file, len).map_err(io::Error::from)
    }

    pub fn sync(&self) -> io::Result<()> {
        fs::fsync(&self.file).map_err(io::Error::from)
    }

    pub fn read_at(&self, buffer: &mut [u8], offset: u64) -> io::Result<usize> {
        std::os::unix::fs::FileExt::read_at(&self.file, buffer, offset)
    }

    pub fn write_at(&self, buffer: &[u8], offset: u64) -> io::Result<usize> {
        std::os::unix::fs::FileExt::write_at(&self.file, buffer, offset)
    }

    pub fn lock(&self, kind: LockKind, offset: u64, length: u64) -> io::Result<()> {
        let lock_type = match kind {
            LockKind::Shared => libc::F_RDLCK,
            LockKind::Exclusive => libc::F_WRLCK,
            LockKind::Unlock => libc::F_UNLCK,
        } as i16;
        set_lock(self.file.as_raw_fd(), lock_type, offset, length).map_err(lock_error)
    }

    pub fn relock(&self, kind: LockKind, offset: u64, length: u64) -> io::Result<()> {
        self.lock(kind, offset, length)
    }

    pub fn query_lock(&self, offset: u64, length: u64) -> io::Result<LockKind> {
        let mut lock = libc::flock {
            l_start: offset as libc::off_t,
            l_len: length as libc::off_t,
            l_pid: 0,
            l_type: libc::F_WRLCK as i16,
            l_whence: libc::SEEK_SET as i16,
        };
        if unsafe { libc::fcntl(self.file.as_raw_fd(), libc::F_OFD_GETLK, &mut lock) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let lock_type = lock.l_type as i32;
        Ok(if lock_type == libc::F_RDLCK as i32 {
            LockKind::Shared
        } else if lock_type == libc::F_WRLCK as i32 {
            LockKind::Exclusive
        } else {
            LockKind::Unlock
        })
    }

    pub fn map_shared(&self, offset: u64, length: usize) -> io::Result<MappedRegion> {
        let pointer = unsafe {
            libc::mmap(
                ptr::null_mut(),
                length,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                self.file.as_raw_fd(),
                offset as libc::off_t,
            )
        };
        if pointer == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(MappedRegion { pointer, length })
    }

    pub fn into_file(self) -> File {
        self.file
    }

    pub fn raw_fd(&self) -> RawFd {
        self.file.as_raw_fd()
    }
}

fn oflags(flags: OpenFlags) -> OFlags {
    let mut out = OFlags::CLOEXEC;
    if flags.contains(OpenFlags::READ) && flags.contains(OpenFlags::WRITE) {
        out = out.union(OFlags::RDWR);
    } else if flags.contains(OpenFlags::WRITE) {
        out = out.union(OFlags::WRONLY);
    } else {
        out = out.union(OFlags::RDONLY);
    }
    if flags.contains(OpenFlags::CREATE) {
        out = out.union(OFlags::CREATE);
    }
    if flags.contains(OpenFlags::EXCLUSIVE) {
        out = out.union(OFlags::EXCL);
    }
    if flags.contains(OpenFlags::TRUNCATE) {
        out = out.union(OFlags::TRUNC);
    }
    if flags.contains(OpenFlags::APPEND) {
        out = out.union(OFlags::APPEND);
    }
    if flags.contains(OpenFlags::NOFOLLOW) {
        out = out.union(OFlags::NOFOLLOW);
    }
    if flags.contains(OpenFlags::DIRECTORY) {
        out = out.union(OFlags::DIRECTORY);
    }
    if flags.contains(OpenFlags::NONBLOCK) {
        out = out.union(OFlags::NONBLOCK);
    }
    out
}

fn mode_without_write(stat: RustixStat, readonly: bool) -> Mode {
    let mode = Mode::from_raw_mode(stat.st_mode as _);
    if readonly {
        mode & !(Mode::WUSR | Mode::WGRP | Mode::WOTH)
    } else {
        mode | Mode::WUSR
    }
}

fn identity_from_stat(stat: RustixStat) -> FileIdentity {
    FileIdentity {
        volume: stat.st_dev as u64,
        index: stat.st_ino as u64,
    }
}

fn stat_from(stat: RustixStat) -> Stat {
    let kind = match FileType::from_raw_mode(stat.st_mode) {
        FileType::RegularFile => FileKind::File,
        FileType::Directory => FileKind::Directory,
        FileType::Symlink => FileKind::Symlink,
        _ => FileKind::Other,
    };
    let modified_millis = i128::from(stat.st_mtime)
        .saturating_mul(1000)
        .saturating_add(i128::from(stat.st_mtime_nsec) / 1_000_000)
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64;
    Stat {
        identity: identity_from_stat(stat),
        kind,
        len: stat.st_size.max(0) as u64,
        links: stat.st_nlink as u64,
        modified_millis,
    }
}

fn set_lock(fd: RawFd, lock_type: i16, start: u64, length: u64) -> Result<(), i32> {
    let mut lock = libc::flock {
        l_start: start as libc::off_t,
        l_len: length as libc::off_t,
        l_pid: 0,
        l_type: lock_type,
        l_whence: libc::SEEK_SET as i16,
    };
    loop {
        let result = unsafe { libc::fcntl(fd, libc::F_OFD_SETLK, &mut lock) };
        if result == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::EINTR) {
            return Err(error.raw_os_error().unwrap_or(libc::EIO));
        }
    }
}

fn lock_error(code: i32) -> io::Error {
    io::Error::from_raw_os_error(code)
}

#[cfg(target_os = "macos")]
fn chmod_leaf_without_following(directory: &OwnedFd, leaf: &CStr, mode: Mode) -> io::Result<()> {
    fs::chmodat(directory, leaf, mode, AtFlags::SYMLINK_NOFOLLOW).map_err(io::Error::from)
}

#[cfg(not(target_os = "macos"))]
fn chmod_leaf_without_following(directory: &OwnedFd, leaf: &CStr, mode: Mode) -> io::Result<()> {
    let file = fs::openat(
        directory,
        leaf,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(io::Error::from)?;
    fs::fchmod(&file, mode).map_err(io::Error::from)
}

#[allow(dead_code)]
fn owned_fd_from_raw(fd: RawFd) -> OwnedFd {
    unsafe { OwnedFd::from_raw_fd(fd) }
}
