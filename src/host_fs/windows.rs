use std::ffi::CStr;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    FileFsFullSizeInformation as FileFsFullSizeInformationClass, FileRenameInformationEx,
    NtCreateFile, NtQueryVolumeInformationFile, NtSetInformationFile, FILE_CREATE,
    FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_REPARSE_POINT,
    FILE_OVERWRITE, FILE_SYNCHRONOUS_IO_NONALERT,
};
use windows_sys::Win32::Foundation::{
    RtlNtStatusToDosError, HANDLE, INVALID_HANDLE_VALUE, STATUS_LOCK_NOT_GRANTED, UNICODE_STRING,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FileBasicInfo, FileCaseSensitiveInfo, FileDispositionInfo, FileDispositionInfoEx,
    FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo, FlushFileBuffers,
    GetFileInformationByHandle, GetFileInformationByHandleEx, GetFinalPathNameByHandleW,
    LockFileEx, SetFileInformationByHandle, UnlockFileEx, BY_HANDLE_FILE_INFORMATION, DELETE,
    FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_APPEND_DATA, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_BASIC_INFO,
    FILE_CASE_SENSITIVE_INFO, FILE_DELETE_CHILD, FILE_DISPOSITION_FLAG_DELETE,
    FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
    FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_ID_BOTH_DIR_INFO,
    FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_RENAME_INFO, FILE_SHARE_DELETE,
    FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TRAVERSE, FILE_WRITE_ATTRIBUTES,
    LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, OPEN_EXISTING, SYNCHRONIZE,
    VOLUME_NAME_DOS,
};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_WRITE, PAGE_READWRITE,
};
use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
use windows_sys::Win32::System::IO::{IO_STATUS_BLOCK, OVERLAPPED};

use super::{
    validate_leaf, FileIdentity, FileKind, LockKind, OpenFlags, RenameMode, Stat, VolumeStats,
};

const ERROR_INVALID_PARAMETER: i32 = 87;
const ERROR_LOCK_VIOLATION: i32 = 33;
const ERROR_NOT_LOCKED: i32 = 158;
const ERROR_ACCESS_DENIED: i32 = 5;
const ERROR_INVALID_HANDLE: i32 = 6;
const ERROR_NO_MORE_FILES: i32 = 18;
const FILE_RENAME_FLAG_REPLACE_IF_EXISTS: u32 = 0x0000_0001;
const FILE_RENAME_FLAG_POSIX_SEMANTICS: u32 = 0x0000_0002;
const FILE_RENAME_FLAG_IGNORE_READONLY_ATTRIBUTE: u32 = 0x0000_0008;
const FILE_CS_FLAG_CASE_SENSITIVE_DIR: u32 = 0x0000_0001;
const VERBATIM_PREFIX: &[u16] = &[b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];
const VERBATIM_UNC_PREFIX: &[u16] = &[
    b'\\' as u16,
    b'\\' as u16,
    b'?' as u16,
    b'\\' as u16,
    b'U' as u16,
    b'N' as u16,
    b'C' as u16,
    b'\\' as u16,
];
const UNC_PREFIX: &[u16] = &[b'\\' as u16, b'\\' as u16];
const DIRECTORY_ACCESS: u32 = FILE_LIST_DIRECTORY | FILE_TRAVERSE | FILE_READ_ATTRIBUTES;
const DIRECTORY_FLUSH_ACCESS: u32 = FILE_LIST_DIRECTORY
    | FILE_ADD_FILE
    | FILE_ADD_SUBDIRECTORY
    | FILE_DELETE_CHILD
    | FILE_READ_ATTRIBUTES;
const SHARE_ALL: u32 = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
const DIRECTORY_BUFFER_BYTES: usize = 64 * 1024;

#[repr(C)]
#[derive(Default)]
struct FileFsFullSizeInformation {
    total_allocation_units: i64,
    caller_available_allocation_units: i64,
    actual_available_allocation_units: i64,
    sectors_per_allocation_unit: u32,
    bytes_per_sector: u32,
}

pub struct Dir {
    handle: Arc<OwnedHandle>,
    path: PathBuf,
}

impl Clone for Dir {
    fn clone(&self) -> Self {
        Self {
            handle: Arc::clone(&self.handle),
            path: self.path.clone(),
        }
    }
}

impl std::fmt::Debug for Dir {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Dir")
            .field("path", &self.path)
            .finish()
    }
}

pub struct FileHandle {
    file: File,
    path: PathBuf,
}

pub struct MappedRegion {
    address: *mut std::ffi::c_void,
}

impl MappedRegion {
    pub fn pointer(&self) -> *mut u8 {
        self.address.cast::<u8>()
    }
}

impl Drop for MappedRegion {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(
                windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS {
                    Value: self.address,
                },
            );
        }
    }
}

pub fn lock_is_busy(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::WouldBlock || is_lock_conflict(error)
}

fn is_lock_conflict(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(ERROR_LOCK_VIOLATION) | Some(STATUS_LOCK_NOT_GRANTED)
    )
}

pub fn map_granularity() -> usize {
    let mut info: SYSTEM_INFO = unsafe { std::mem::zeroed() };
    unsafe { GetSystemInfo(&mut info) };
    let granularity = info.dwAllocationGranularity as usize;
    if granularity == 0 {
        return 64 * 1024;
    }
    granularity
}

impl Dir {
    pub fn open_ambient(path: &Path) -> io::Result<Self> {
        let wide = wide_path(path)?;
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                DIRECTORY_ACCESS,
                SHARE_ALL,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let handle = unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) };
        if attributes_of(handle.as_raw_handle())? & FILE_ATTRIBUTE_DIRECTORY == 0 {
            return Err(io::Error::from(io::ErrorKind::NotADirectory));
        }
        let path = final_path(handle.as_raw_handle())?;
        Ok(Self {
            handle: Arc::new(handle),
            path,
        })
    }

    pub fn open_child(&self, name: &CStr) -> io::Result<Self> {
        validate_leaf(name)?;
        let handle = nt_open(
            self.raw(),
            name,
            DIRECTORY_ACCESS | FILE_READ_ATTRIBUTES,
            FILE_OPEN,
            FILE_DIRECTORY_FILE | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
        )?;
        let handle = unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) };
        let path = final_path(handle.as_raw_handle())?;
        Ok(Self {
            handle: Arc::new(handle),
            path,
        })
    }

    pub fn duplicate(&self) -> io::Result<Self> {
        Ok(self.clone())
    }

    pub fn identity(&self) -> io::Result<FileIdentity> {
        identity_of(self.raw())
    }

    pub fn stat(&self) -> io::Result<Stat> {
        stat_of(self.raw())
    }

    pub fn stat_child(&self, name: &CStr) -> io::Result<Stat> {
        validate_leaf(name)?;
        let handle = nt_open(
            self.raw(),
            name,
            FILE_READ_ATTRIBUTES,
            FILE_OPEN,
            FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
        )?;
        let handle = unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) };
        stat_of(handle.as_raw_handle())
    }

    pub fn open_child_file(&self, name: &CStr, flags: OpenFlags) -> io::Result<FileHandle> {
        validate_leaf(name)?;
        let (handle, _) = self.open_child_file_reporting_creation(name, flags)?;
        Ok(handle)
    }

    pub fn open_child_file_reporting_creation(
        &self,
        name: &CStr,
        flags: OpenFlags,
    ) -> io::Result<(FileHandle, bool)> {
        validate_leaf(name)?;
        let mut access = FILE_READ_ATTRIBUTES;
        if flags.contains(OpenFlags::READ) {
            access |= FILE_GENERIC_READ;
        }
        if flags.contains(OpenFlags::WRITE) && !flags.contains(OpenFlags::APPEND) {
            access |= FILE_GENERIC_WRITE;
        }
        if flags.contains(OpenFlags::APPEND) {
            access |= FILE_APPEND_DATA;
        }
        let mut options = FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT;
        if flags.contains(OpenFlags::DIRECTORY) {
            options |= FILE_DIRECTORY_FILE;
        } else {
            options |= FILE_NON_DIRECTORY_FILE;
        }
        let existing =
            if flags.contains(OpenFlags::TRUNCATE) && !flags.contains(OpenFlags::NOFOLLOW) {
                FILE_OVERWRITE
            } else {
                FILE_OPEN
            };
        if !flags.contains(OpenFlags::CREATE) || flags.contains(OpenFlags::EXCLUSIVE) {
            let disposition = if flags.contains(OpenFlags::EXCLUSIVE) {
                FILE_CREATE
            } else {
                existing
            };
            let handle = self.finish_open(name, access, disposition, options, flags)?;
            return Ok((handle, flags.contains(OpenFlags::CREATE)));
        }
        let mut collision: Option<io::Error> = None;
        loop {
            match nt_open(self.raw(), name, access, FILE_CREATE, options) {
                Ok(handle) => {
                    let handle = unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) };
                    let handle = self.finish_handle(handle, flags)?;
                    return Ok((handle, true));
                }
                Err(collision_error) if is_name_collision(&collision_error) => {
                    match nt_open(self.raw(), name, access, existing, options) {
                        Ok(handle) => {
                            let handle =
                                unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) };
                            if !leaf_matches(&final_path(handle.as_raw_handle())?, name) {
                                return Err(collision_error);
                            }
                            let handle = self.finish_handle(handle, flags)?;
                            return Ok((handle, false));
                        }
                        Err(error) if is_not_found(&error) => {
                            if let Some(previous) = collision.take() {
                                return Err(previous);
                            }
                            collision = Some(collision_error);
                            continue;
                        }
                        Err(error) => return Err(error),
                    }
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn finish_open(
        &self,
        name: &CStr,
        access: u32,
        disposition: u32,
        options: u32,
        flags: OpenFlags,
    ) -> io::Result<FileHandle> {
        let handle = nt_open(self.raw(), name, access, disposition, options)?;
        let handle = unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) };
        self.finish_handle(handle, flags)
    }

    fn finish_handle(&self, handle: OwnedHandle, flags: OpenFlags) -> io::Result<FileHandle> {
        let attributes = attributes_of(handle.as_raw_handle())?;
        if flags.contains(OpenFlags::NOFOLLOW) && attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "directory capability refuses to follow a reparse point",
            ));
        }
        let path = final_path(handle.as_raw_handle())?;
        let file = File::from(handle);
        if flags.contains(OpenFlags::TRUNCATE) {
            file.set_len(0)?;
        }
        Ok(FileHandle { file, path })
    }

    pub fn mkdir_child(&self, name: &CStr) -> io::Result<()> {
        validate_leaf(name)?;
        let handle = nt_open(
            self.raw(),
            name,
            DIRECTORY_ACCESS | FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES | DELETE,
            FILE_CREATE,
            FILE_DIRECTORY_FILE | FILE_SYNCHRONOUS_IO_NONALERT,
        )?;
        let handle = unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) };
        if let Err(error) = set_case_sensitive(handle.as_raw_handle()) {
            record_case_sensitive_names_missing(&error);
        }
        Ok(())
    }

    pub fn unlink_child(&self, name: &CStr, directory: bool) -> io::Result<()> {
        validate_leaf(name)?;
        let mut options = FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT;
        if directory {
            options |= FILE_DIRECTORY_FILE;
        } else {
            options |= FILE_NON_DIRECTORY_FILE;
        }
        let handle = nt_open(
            self.raw(),
            name,
            DELETE | FILE_READ_ATTRIBUTES,
            FILE_OPEN,
            options,
        )?;
        let handle = unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) };
        let disposition = FILE_DISPOSITION_INFO_EX {
            Flags: FILE_DISPOSITION_FLAG_DELETE
                | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS
                | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
        };
        let result = unsafe {
            SetFileInformationByHandle(
                handle.as_raw_handle() as HANDLE,
                FileDispositionInfoEx,
                (&disposition as *const FILE_DISPOSITION_INFO_EX).cast(),
                std::mem::size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
            )
        };
        if result != 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_INVALID_PARAMETER) {
            return Err(error);
        }
        let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
        let result = unsafe {
            SetFileInformationByHandle(
                handle.as_raw_handle() as HANDLE,
                FileDispositionInfo,
                (&disposition as *const FILE_DISPOSITION_INFO).cast(),
                std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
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
        let handle = nt_open(
            self.raw(),
            from,
            DELETE | FILE_READ_ATTRIBUTES,
            FILE_OPEN,
            FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
        )?;
        let handle = unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) };
        let name = wide_leaf(to_name)?;
        let name_bytes = name.len() * std::mem::size_of::<u16>();
        let header = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
        let mut buffer = vec![0u64; (header + name_bytes).div_ceil(std::mem::size_of::<u64>())];
        let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        unsafe {
            (*info).Anonymous.Flags = FILE_RENAME_FLAG_IGNORE_READONLY_ATTRIBUTE
                | match mode {
                    RenameMode::Replace => {
                        FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS
                    }
                    RenameMode::NoReplace => 0,
                };
            (*info).RootDirectory = to.raw() as HANDLE;
            (*info).FileNameLength = name_bytes as u32;
            ptr::copy_nonoverlapping(name.as_ptr(), (*info).FileName.as_mut_ptr(), name.len());
        }
        let class = FileRenameInformationEx;
        let mut cleared_readonly = false;
        loop {
            let mut status_block: IO_STATUS_BLOCK = unsafe { std::mem::zeroed() };
            let status = unsafe {
                NtSetInformationFile(
                    handle.as_raw_handle() as HANDLE,
                    &mut status_block,
                    info.cast(),
                    (buffer.len() * std::mem::size_of::<u64>()) as u32,
                    class,
                )
            };
            if status >= 0 {
                return Ok(());
            }
            let error = nt_error(status);
            if cleared_readonly
                || !matches!(mode, RenameMode::Replace)
                || error.raw_os_error() != Some(ERROR_ACCESS_DENIED)
            {
                return Err(error);
            }
            if self.set_child_readonly(to_name, false).is_err() {
                return Err(error);
            }
            cleared_readonly = true;
        }
    }

    pub fn read_dir_names(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        let mut buffer = vec![0u8; DIRECTORY_BUFFER_BYTES];
        let mut class = FileIdBothDirectoryRestartInfo;
        loop {
            let result = unsafe {
                GetFileInformationByHandleEx(
                    self.raw() as HANDLE,
                    class,
                    buffer.as_mut_ptr().cast(),
                    buffer.len() as u32,
                )
            };
            if result == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(ERROR_NO_MORE_FILES) {
                    return Ok(names);
                }
                return Err(error);
            }
            class = FileIdBothDirectoryInfo;
            let mut offset = 0usize;
            loop {
                let entry = unsafe { buffer.as_ptr().add(offset).cast::<FILE_ID_BOTH_DIR_INFO>() };
                let name_length = unsafe { (*entry).FileNameLength } as usize / 2;
                let name_pointer = unsafe { (*entry).FileName.as_ptr() };
                let units = unsafe { std::slice::from_raw_parts(name_pointer, name_length) };
                if !matches!(units, [0x2e] | [0x2e, 0x2e]) {
                    names.push(String::from_utf16_lossy(units));
                }
                let next = unsafe { (*entry).NextEntryOffset } as usize;
                if next == 0 {
                    break;
                }
                offset += next;
            }
        }
    }

    pub fn volume_stats(&self) -> io::Result<VolumeStats> {
        let mut info = FileFsFullSizeInformation::default();
        let mut status_block: IO_STATUS_BLOCK = unsafe { std::mem::zeroed() };
        let status = unsafe {
            NtQueryVolumeInformationFile(
                self.raw() as HANDLE,
                &mut status_block,
                (&mut info as *mut FileFsFullSizeInformation).cast(),
                std::mem::size_of::<FileFsFullSizeInformation>() as u32,
                FileFsFullSizeInformationClass,
            )
        };
        if status < 0 {
            return Err(nt_error(status));
        }
        let block_size = u64::from(info.sectors_per_allocation_unit)
            .saturating_mul(u64::from(info.bytes_per_sector));
        if block_size == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "volume reports a zero cluster size",
            ));
        }
        Ok(VolumeStats {
            block_size,
            total_blocks: info.total_allocation_units.max(0) as u64,
            free_blocks: info.actual_available_allocation_units.max(0) as u64,
            available_blocks: info.caller_available_allocation_units.max(0) as u64,
        })
    }

    pub fn sync(&self) -> io::Result<()> {
        let handle = nt_open(
            self.raw(),
            c"",
            DIRECTORY_FLUSH_ACCESS,
            FILE_OPEN,
            FILE_DIRECTORY_FILE | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
        )?;
        let handle = unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) };
        let result = unsafe { FlushFileBuffers(handle.as_raw_handle() as HANDLE) };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn set_readonly(&self, readonly: bool) -> io::Result<()> {
        set_readonly(self.raw(), readonly)
    }

    pub fn set_child_readonly(&self, name: &CStr, readonly: bool) -> io::Result<()> {
        validate_leaf(name)?;
        let handle = nt_open(
            self.raw(),
            name,
            FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES,
            FILE_OPEN,
            FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
        )?;
        let handle = unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) };
        set_readonly(handle.as_raw_handle(), readonly)
    }

    pub fn can_access(&self, write: bool) -> io::Result<()> {
        let access = if write {
            FILE_GENERIC_WRITE | FILE_READ_ATTRIBUTES
        } else {
            FILE_GENERIC_READ | FILE_READ_ATTRIBUTES
        };
        let handle = nt_open(
            self.raw(),
            c"",
            access,
            FILE_OPEN,
            FILE_DIRECTORY_FILE | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
        )?;
        drop(unsafe { OwnedHandle::from_raw_handle(handle as RawHandle) });
        Ok(())
    }

    fn raw(&self) -> RawHandle {
        self.handle.as_raw_handle()
    }
}

impl FileHandle {
    pub fn identity(&self) -> io::Result<FileIdentity> {
        identity_of(self.raw())
    }

    pub fn stat(&self) -> io::Result<Stat> {
        stat_of(self.raw())
    }

    pub fn truncate(&self, len: u64) -> io::Result<()> {
        self.file.set_len(len)
    }

    pub fn sync(&self) -> io::Result<()> {
        self.file.sync_all()
    }

    pub fn read_at(&self, buffer: &mut [u8], offset: u64) -> io::Result<usize> {
        std::os::windows::fs::FileExt::seek_read(&self.file, buffer, offset)
    }

    pub fn write_at(&self, buffer: &[u8], offset: u64) -> io::Result<usize> {
        std::os::windows::fs::FileExt::seek_write(&self.file, buffer, offset)
    }

    pub fn lock(&self, kind: LockKind, offset: u64, length: u64) -> io::Result<()> {
        match kind {
            LockKind::Unlock => self.unlock(offset, length),
            LockKind::Shared => self.lock_range(offset, length, false),
            LockKind::Exclusive => self.lock_range(offset, length, true),
        }
    }

    pub fn relock(&self, kind: LockKind, offset: u64, length: u64) -> io::Result<()> {
        record_relock_limitation();
        self.unlock(offset, length)?;
        match self.lock(kind, offset, length) {
            Ok(()) => Ok(()),
            Err(error) => {
                let _ = self.lock(LockKind::Shared, offset, length);
                Err(error)
            }
        }
    }

    pub fn query_lock(&self, offset: u64, length: u64) -> io::Result<LockKind> {
        match self.lock_range(offset, length, true) {
            Ok(()) => {
                self.unlock(offset, length)?;
                return Ok(LockKind::Unlock);
            }
            Err(error) if is_lock_conflict(&error) => {}
            Err(error) => return Err(error),
        }
        match self.lock_range(offset, length, false) {
            Ok(()) => {
                self.unlock(offset, length)?;
                Ok(LockKind::Shared)
            }
            Err(error) if is_lock_conflict(&error) => Ok(LockKind::Exclusive),
            Err(error) => Err(error),
        }
    }

    pub fn map_shared(&self, offset: u64, length: usize) -> io::Result<MappedRegion> {
        let mapping = unsafe {
            CreateFileMappingW(
                self.raw() as HANDLE,
                ptr::null(),
                PAGE_READWRITE,
                0,
                0,
                ptr::null(),
            )
        };
        if mapping.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mapping = unsafe { OwnedHandle::from_raw_handle(mapping as RawHandle) };
        let view = unsafe {
            MapViewOfFile(
                mapping.as_raw_handle() as HANDLE,
                FILE_MAP_WRITE,
                (offset >> 32) as u32,
                offset as u32,
                length,
            )
        };
        if view.Value.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(MappedRegion {
            address: view.Value,
        })
    }

    pub fn into_file(self) -> File {
        self.file
    }

    fn raw(&self) -> RawHandle {
        self.file.as_raw_handle()
    }

    fn lock_range(&self, offset: u64, length: u64, exclusive: bool) -> io::Result<()> {
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.Anonymous.Anonymous.Offset = offset as u32;
        overlapped.Anonymous.Anonymous.OffsetHigh = (offset >> 32) as u32;
        let mut flags = LOCKFILE_FAIL_IMMEDIATELY;
        if exclusive {
            flags |= LOCKFILE_EXCLUSIVE_LOCK;
        }
        let result = unsafe {
            LockFileEx(
                self.raw() as HANDLE,
                flags,
                0,
                length as u32,
                (length >> 32) as u32,
                &mut overlapped,
            )
        };
        if result == 0 {
            let error = io::Error::last_os_error();
            return Err(error);
        }
        Ok(())
    }

    fn unlock(&self, offset: u64, length: u64) -> io::Result<()> {
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.Anonymous.Anonymous.Offset = offset as u32;
        overlapped.Anonymous.Anonymous.OffsetHigh = (offset >> 32) as u32;
        let result = unsafe {
            UnlockFileEx(
                self.raw() as HANDLE,
                0,
                length as u32,
                (length >> 32) as u32,
                &mut overlapped,
            )
        };
        if result == 0 {
            let error = io::Error::last_os_error();
            if !matches!(
                error.raw_os_error(),
                Some(ERROR_NOT_LOCKED) | Some(ERROR_INVALID_HANDLE)
            ) {
                return Err(error);
            }
        }
        Ok(())
    }
}

fn nt_open(
    root: RawHandle,
    name: &CStr,
    access: u32,
    disposition: u32,
    options: u32,
) -> io::Result<RawHandle> {
    let wide = wide_leaf(name)?;
    let name_bytes = wide.len() * std::mem::size_of::<u16>();
    let unicode = UNICODE_STRING {
        Length: name_bytes as u16,
        MaximumLength: name_bytes as u16,
        Buffer: wide.as_ptr() as *mut u16,
    };
    let attributes = OBJECT_ATTRIBUTES {
        Length: std::mem::size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: root as HANDLE,
        ObjectName: &unicode,
        Attributes: windows_sys::Win32::Foundation::OBJ_CASE_INSENSITIVE,
        SecurityDescriptor: ptr::null(),
        SecurityQualityOfService: ptr::null(),
    };
    let mut status_block: IO_STATUS_BLOCK = unsafe { std::mem::zeroed() };
    let mut handle: HANDLE = ptr::null_mut();
    let status = unsafe {
        NtCreateFile(
            &mut handle,
            access | SYNCHRONIZE,
            &attributes,
            &mut status_block,
            ptr::null(),
            FILE_ATTRIBUTE_NORMAL,
            SHARE_ALL,
            disposition,
            options,
            ptr::null(),
            0,
        )
    };
    if status < 0 {
        return Err(nt_error(status));
    }
    Ok(handle as RawHandle)
}

fn nt_error(status: i32) -> io::Error {
    let code = unsafe { RtlNtStatusToDosError(status) };
    io::Error::from_raw_os_error(code as i32)
}

fn wide_leaf(name: &CStr) -> io::Result<Vec<u16>> {
    let bytes = name.to_bytes();
    let text = std::str::from_utf8(bytes).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "directory capability requires a UTF-8 path component",
        )
    })?;
    Ok(text.encode_utf16().collect())
}

fn wide_path(path: &Path) -> io::Result<Vec<u16>> {
    let text: Vec<u16> = path.as_os_str().encode_wide().collect();
    if text.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path contains an interior NUL",
        ));
    }
    let mut wide = if !path.is_absolute() {
        text
    } else {
        let normalized: Vec<u16> = text
            .iter()
            .map(|unit| {
                if *unit == u16::from(b'/') {
                    u16::from(b'\\')
                } else {
                    *unit
                }
            })
            .collect();
        if normalized.starts_with(VERBATIM_PREFIX) {
            normalized
        } else if normalized.starts_with(UNC_PREFIX) {
            let mut prefixed = VERBATIM_UNC_PREFIX.to_vec();
            prefixed.extend_from_slice(&normalized[UNC_PREFIX.len()..]);
            prefixed
        } else {
            let mut prefixed = VERBATIM_PREFIX.to_vec();
            prefixed.extend_from_slice(&normalized);
            prefixed
        }
    };
    wide.push(0);
    Ok(wide)
}

fn final_path(handle: RawHandle) -> io::Result<PathBuf> {
    let mut buffer = vec![0u16; 512];
    loop {
        let written = unsafe {
            GetFinalPathNameByHandleW(
                handle as HANDLE,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                VOLUME_NAME_DOS,
            )
        };
        if written == 0 {
            return Err(io::Error::last_os_error());
        }
        if (written as usize) < buffer.len() {
            let text = String::from_utf16_lossy(&buffer[..written as usize]);
            return Ok(PathBuf::from(text));
        }
        buffer.resize(written as usize + 1, 0);
    }
}

fn information(handle: RawHandle) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    let result = unsafe { GetFileInformationByHandle(handle as HANDLE, &mut info) };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info)
}

fn identity_of(handle: RawHandle) -> io::Result<FileIdentity> {
    let info = information(handle)?;
    Ok(FileIdentity {
        volume: u64::from(info.dwVolumeSerialNumber),
        index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
    })
}

fn attributes_of(handle: RawHandle) -> io::Result<u32> {
    Ok(information(handle)?.dwFileAttributes)
}

fn stat_of(handle: RawHandle) -> io::Result<Stat> {
    let info = information(handle)?;
    let kind = if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        record_file_kind_other_missing();
        FileKind::Symlink
    } else if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        record_directory_stat_size_missing();
        FileKind::Directory
    } else {
        FileKind::File
    };
    let len = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
    Ok(Stat {
        identity: FileIdentity {
            volume: u64::from(info.dwVolumeSerialNumber),
            index: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
        },
        kind,
        len,
        links: u64::from(info.nNumberOfLinks),
        modified_millis: filetime_millis(
            info.ftLastWriteTime.dwLowDateTime,
            info.ftLastWriteTime.dwHighDateTime,
        ),
    })
}

fn filetime_millis(low: u32, high: u32) -> i64 {
    let ticks = (u64::from(high) << 32) | u64::from(low);
    if ticks == 0 {
        return 0;
    }
    const WINDOWS_TO_UNIX_EPOCH_100NS: u64 = 116_444_736_000_000_000;
    let unix_ticks = ticks.saturating_sub(WINDOWS_TO_UNIX_EPOCH_100NS);
    (unix_ticks / 10_000) as i64
}

fn set_readonly(handle: RawHandle, readonly: bool) -> io::Result<()> {
    let info = information(handle)?;
    let attributes = if readonly {
        info.dwFileAttributes | FILE_ATTRIBUTE_READONLY
    } else {
        info.dwFileAttributes & !FILE_ATTRIBUTE_READONLY
    };
    let basic = FILE_BASIC_INFO {
        CreationTime: 0,
        LastAccessTime: 0,
        LastWriteTime: 0,
        ChangeTime: 0,
        FileAttributes: attributes,
    };
    let result = unsafe {
        SetFileInformationByHandle(
            handle as HANDLE,
            FileBasicInfo,
            (&basic as *const FILE_BASIC_INFO).cast(),
            std::mem::size_of::<FILE_BASIC_INFO>() as u32,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn is_name_collision(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(80) | Some(183))
}

fn is_not_found(error: &io::Error) -> bool {
    matches!(error.raw_os_error(), Some(2) | Some(3))
}

fn set_case_sensitive(handle: RawHandle) -> io::Result<()> {
    let info = FILE_CASE_SENSITIVE_INFO {
        Flags: FILE_CS_FLAG_CASE_SENSITIVE_DIR,
    };
    let result = unsafe {
        SetFileInformationByHandle(
            handle as HANDLE,
            FileCaseSensitiveInfo,
            (&info as *const FILE_CASE_SENSITIVE_INFO).cast(),
            std::mem::size_of::<FILE_CASE_SENSITIVE_INFO>() as u32,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn leaf_matches(path: &Path, name: &CStr) -> bool {
    let Some(leaf) = path.file_name() else {
        return false;
    };
    leaf.to_str() == std::str::from_utf8(name.to_bytes()).ok()
}

fn record_case_sensitive_names_missing(error: &io::Error) {
    static RECORDED: AtomicBool = AtomicBool::new(false);
    if RECORDED.swap(true, Ordering::Relaxed) {
        return;
    }
    crate::missing::record(
        "case-sensitive directory names",
        &format!(
            "FIXME: SetFileInformationByHandle(FileCaseSensitiveInfo) failed for a directory created by host_fs::Dir::mkdir_child: {error}\nhost: windows\nnext missing primitive: case-sensitive directory names"
        ),
    );
}

fn record_relock_limitation() {
    static RECORDED: AtomicBool = AtomicBool::new(false);
    if RECORDED.swap(true, Ordering::Relaxed) {
        return;
    }
    crate::missing::record(
        "atomic byte-range lock type change",
        "FIXME: host_fs::FileHandle::relock releases the range before reacquiring it because LockFileEx cannot change a byte-range lock type in one call\nhost: windows\nnext missing primitive: atomic byte-range lock type change",
    );
}

fn record_directory_stat_size_missing() {
    static RECORDED: AtomicBool = AtomicBool::new(false);
    if RECORDED.swap(true, Ordering::Relaxed) {
        return;
    }
    crate::missing::record(
        "directory stat size",
        "FIXME: host_fs::Stat::len is 0 for a Windows directory because GetFileInformationByHandle reports no size for a directory, while a Unix directory reports its directory block size\nhost: windows\nnext missing primitive: directory stat size",
    );
}

fn record_file_kind_other_missing() {
    static RECORDED: AtomicBool = AtomicBool::new(false);
    if RECORDED.swap(true, Ordering::Relaxed) {
        return;
    }
    crate::missing::record(
        "file kind other",
        "FIXME: host_fs::Stat::kind reports FileKind::Symlink for every Windows reparse point, so a reparse type that is not a link can never be reported as FileKind::Other the way a Unix FIFO, socket, or device is\nhost: windows\nnext missing primitive: file kind other",
    );
}
