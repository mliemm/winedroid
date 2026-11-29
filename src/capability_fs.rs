use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::fs_notify::{self, NotifiedFile};
use crate::host_fs::{self, Dir, FileKind, OpenFlags, RenameMode};

static TEMPORARY_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct Directory {
    dir: Dir,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataKind {
    File,
    Directory,
    Symlink,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metadata {
    pub kind: MetadataKind,
    pub len: u64,
    pub modified_millis: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeStats {
    pub block_size: u64,
    pub total_blocks: u64,
    pub free_blocks: u64,
    pub available_blocks: u64,
}

#[cfg(target_os = "emscripten")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileIdentity {
    pub device: u64,
    pub inode: u64,
}

struct Parent {
    directory: Dir,
    leaf: CString,
}

impl Directory {
    pub fn open_ambient(path: &Path) -> io::Result<Self> {
        Dir::open_ambient(path).map(|dir| Self { dir })
    }

    pub fn open_child(&self, name: &CStr) -> io::Result<Self> {
        self.dir.open_child(name).map(|dir| Self { dir })
    }

    pub fn host(&self) -> &Dir {
        &self.dir
    }

    pub fn unlink_child(&self, name: &CStr, directory: bool) -> io::Result<()> {
        let target =
            fs_notify::InodeKey::at(&self.dir, name).map(|key| (key, fs_notify::ANY_WATCH));
        if let Some(error) = fs_notify::unsynthesized(None, target, "unlink_child") {
            return Err(error);
        }
        self.dir.unlink_child(name, directory)
    }

    #[cfg(target_os = "emscripten")]
    pub fn identity(&self) -> io::Result<FileIdentity> {
        self.dir.identity().map(|identity| FileIdentity {
            device: identity.volume,
            inode: identity.index,
        })
    }

    #[cfg(target_os = "emscripten")]
    pub fn child_identity(&self, name: &CStr) -> io::Result<FileIdentity> {
        self.dir.stat_child(name).map(|stat| FileIdentity {
            device: stat.identity.volume,
            inode: stat.identity.index,
        })
    }

    pub fn volume_stats(&self, components: &[CString]) -> io::Result<VolumeStats> {
        // cite: libcore Os.java#statvfs
        let stats = match self.target(components)? {
            Target::Directory(dir) => dir.volume_stats(),
            Target::Leaf(parent) => parent.directory.volume_stats(),
        }?;

        Ok(VolumeStats {
            block_size: stats.block_size,
            total_blocks: stats.total_blocks,
            free_blocks: stats.free_blocks,
            available_blocks: stats.available_blocks,
        })
    }

    pub fn metadata(&self, components: &[CString]) -> io::Result<Metadata> {
        match self.target(components)? {
            Target::Directory(dir) => dir.stat().map(metadata_from),
            Target::Leaf(parent) => parent.directory.stat_child(&parent.leaf).map(metadata_from),
        }
    }

    pub fn can_access(&self, components: &[CString], write: bool) -> io::Result<bool> {
        let result = match self.target(components)? {
            Target::Directory(dir) => dir.can_access(write),
            Target::Leaf(parent) => {
                let stat = match parent.directory.stat_child(&parent.leaf) {
                    Ok(stat) => stat,
                    Err(_) => return Ok(false),
                };
                match stat.kind {
                    FileKind::Symlink => return Ok(false),
                    FileKind::Directory => parent
                        .directory
                        .open_child(&parent.leaf)
                        .and_then(|directory| directory.can_access(write)),
                    _ => parent
                        .directory
                        .open_child_file(&parent.leaf, access_flags(write))
                        .map(|_| ()),
                }
            }
        };
        match result {
            Ok(()) => Ok(true),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::PermissionDenied
                        | io::ErrorKind::NotFound
                        | io::ErrorKind::NotADirectory
                ) =>
            {
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }

    pub fn open_read(&self, components: &[CString]) -> io::Result<NotifiedFile> {
        let parent = self.parent(components)?;
        let opening = fs_notify::Opening::begin(&parent.directory, &parent.leaf);
        let handle = parent
            .directory
            .open_child_file(&parent.leaf, OpenFlags::READ.union(OpenFlags::NOFOLLOW))?;
        let hold = fs_notify::Hold::open(opening, &handle, false);
        Ok(NotifiedFile::new(handle.into_file(), hold))
    }

    pub fn read(&self, components: &[CString]) -> io::Result<Vec<u8>> {
        let mut file = self.open_read(components)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    pub fn open_truncate(&self, components: &[CString]) -> io::Result<NotifiedFile> {
        self.open_write(
            components,
            OpenFlags::WRITE
                .union(OpenFlags::CREATE)
                .union(OpenFlags::TRUNCATE),
        )
    }

    pub fn open_append(&self, components: &[CString]) -> io::Result<NotifiedFile> {
        self.open_write(
            components,
            OpenFlags::WRITE
                .union(OpenFlags::CREATE)
                .union(OpenFlags::APPEND),
        )
    }

    pub fn create_new(&self, components: &[CString]) -> io::Result<NotifiedFile> {
        self.open_write(
            components,
            OpenFlags::WRITE
                .union(OpenFlags::CREATE)
                .union(OpenFlags::EXCLUSIVE),
        )
    }

    pub fn mkdir(&self, components: &[CString]) -> io::Result<()> {
        let parent = self.parent(components)?;
        parent.directory.mkdir_child(&parent.leaf)?;
        fs_notify::created(&parent.directory, &parent.leaf, true);
        Ok(())
    }

    pub fn mkdir_all(&self, components: &[CString]) -> io::Result<bool> {
        let mut directories = vec![self.dir.duplicate()?];
        let mut created = false;
        for component in components {
            validate_path_component(component)?;
            if component.as_bytes() == b".." {
                if directories.len() == 1 {
                    return Err(path_escape_error());
                }
                directories.pop();
                continue;
            }

            let parent = directories.last().expect("root capability is retained");
            let child = match parent.open_child(component) {
                Ok(child) => child,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    match parent.mkdir_child(component) {
                        Ok(()) => {
                            created = true;
                            fs_notify::created(parent, component, true);
                        }
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                        Err(error) => return Err(error),
                    }
                    parent.open_child(component)?
                }
                Err(error) => return Err(error),
            };
            directories.push(child);
        }

        Ok(created)
    }

    pub fn clear_write_permission(&self, components: &[CString]) -> io::Result<()> {
        match self.target(components)? {
            Target::Directory(dir) => dir.set_readonly(true),
            Target::Leaf(parent) => {
                let stat = parent.directory.stat_child(&parent.leaf)?;
                if stat.kind == FileKind::Symlink {
                    return Err(io::Error::from(io::ErrorKind::PermissionDenied));
                }
                parent.directory.set_child_readonly(&parent.leaf, true)
            }
        }
    }

    pub fn remove(&self, components: &[CString]) -> io::Result<()> {
        let parent = self.parent(components)?;
        let stat = parent.directory.stat_child(&parent.leaf)?;
        let directory = stat.kind == FileKind::Directory;
        let removal = fs_notify::Removal::prepare(&parent.directory, &parent.leaf);
        parent.directory.unlink_child(&parent.leaf, directory)?;
        if let Some(removal) = removal {
            removal.finish();
        }
        Ok(())
    }

    pub fn rename(
        &self,
        from_components: &[CString],
        to: &Directory,
        to_components: &[CString],
    ) -> io::Result<()> {
        let from = self.parent(from_components)?;
        let to = to.parent(to_components)?;
        let rename =
            fs_notify::Rename::prepare(&from.directory, &from.leaf, &to.directory, &to.leaf, false);
        from.directory
            .rename_child(&from.leaf, &to.directory, &to.leaf, RenameMode::Replace)?;
        rename.finish();
        Ok(())
    }

    pub fn rename_noreplace(
        &self,
        from_components: &[CString],
        to: &Directory,
        to_components: &[CString],
    ) -> io::Result<()> {
        let from = self.parent(from_components)?;
        let to = to.parent(to_components)?;
        let rename =
            fs_notify::Rename::prepare(&from.directory, &from.leaf, &to.directory, &to.leaf, false);
        from.directory
            .rename_child(&from.leaf, &to.directory, &to.leaf, RenameMode::NoReplace)?;
        rename.finish();
        Ok(())
    }

    pub fn read_dir_names(&self, components: &[CString]) -> io::Result<Vec<String>> {
        self.open_directory_path(components)?.read_dir_names()
    }

    pub fn atomic_replace(&self, components: &[CString], bytes: &[u8]) -> io::Result<()> {
        let parent = self.parent(components)?;
        let target = fs_notify::InodeKey::at(&parent.directory, &parent.leaf)
            .map(|key| (key, fs_notify::ANY_WATCH));
        if let Some(error) =
            fs_notify::unsynthesized(Some(&parent.directory), target, "atomic_replace")
        {
            return Err(error);
        }
        let temporary = create_temporary(&parent.directory, &parent.leaf)?;
        let temporary_name = temporary.0;
        let mut file = temporary.1;
        let result = (|| {
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            parent.directory.rename_child(
                &temporary_name,
                &parent.directory,
                &parent.leaf,
                RenameMode::Replace,
            )
        })();
        if result.is_err() {
            let _ = parent.directory.unlink_child(&temporary_name, false);
        }
        result
    }

    pub fn parent_and_leaf(
        &self,
        components: &[CString],
    ) -> io::Result<(Directory, Option<CString>)> {
        match self.target(components)? {
            Target::Leaf(parent) => Ok((
                Directory {
                    dir: parent.directory,
                },
                Some(parent.leaf),
            )),
            Target::Directory(dir) => Ok((Directory { dir }, None)),
        }
    }

    pub fn sync(&self) -> io::Result<()> {
        self.dir.sync()
    }

    pub fn parent_directory_and_leaf(
        &self,
        components: &[CString],
    ) -> io::Result<(Directory, CString)> {
        let parent = self.parent(components)?;
        Ok((
            Directory {
                dir: parent.directory,
            },
            parent.leaf,
        ))
    }

    fn open_write(&self, components: &[CString], flags: OpenFlags) -> io::Result<NotifiedFile> {
        let parent = self.parent(components)?;
        let opening = fs_notify::Opening::begin(&parent.directory, &parent.leaf);
        let (handle, created) = parent
            .directory
            .open_child_file_reporting_creation(&parent.leaf, flags.union(OpenFlags::NOFOLLOW))?;
        if created {
            fs_notify::created(&parent.directory, &parent.leaf, false);
        }
        let hold = fs_notify::Hold::open(opening, &handle, true);
        Ok(NotifiedFile::new(handle.into_file(), hold))
    }

    pub fn inode_key(&self, components: &[CString]) -> io::Result<fs_notify::InodeKey> {
        match self.target(components)? {
            Target::Directory(dir) => fs_notify::InodeKey::of(&dir),
            Target::Leaf(parent) => fs_notify::InodeKey::at(&parent.directory, &parent.leaf)
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound)),
        }
    }

    fn open_directory_path(&self, components: &[CString]) -> io::Result<Dir> {
        let mut directories = vec![self.dir.duplicate()?];
        for component in components {
            validate_path_component(component)?;
            if component.as_bytes() == b".." {
                if directories.len() == 1 {
                    return Err(path_escape_error());
                }
                directories.pop();
                continue;
            }
            let parent = directories.last().expect("root capability is retained");
            directories.push(parent.open_child(component)?);
        }
        Ok(directories.pop().expect("root capability is retained"))
    }

    fn parent(&self, components: &[CString]) -> io::Result<Parent> {
        match self.target(components)? {
            Target::Leaf(parent) => Ok(parent),
            Target::Directory(_) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "path does not name a removable leaf",
            )),
        }
    }

    fn target(&self, components: &[CString]) -> io::Result<Target> {
        let mut directories = vec![self.dir.duplicate()?];
        for (index, component) in components.iter().enumerate() {
            validate_path_component(component)?;
            if component.as_bytes() == b".." {
                if directories.len() == 1 {
                    return Err(path_escape_error());
                }
                directories.pop();
                continue;
            }

            if index + 1 == components.len() {
                return Ok(Target::Leaf(Parent {
                    directory: directories.pop().expect("root capability is retained"),
                    leaf: component.clone(),
                }));
            }

            let parent = directories.last().expect("root capability is retained");
            directories.push(parent.open_child(component)?);
        }

        Ok(Target::Directory(
            directories.pop().expect("root capability is retained"),
        ))
    }
}

#[cfg(unix)]
impl Directory {
    pub fn as_fd(&self) -> std::os::fd::BorrowedFd<'_> {
        self.dir.as_fd()
    }

    pub fn open_leaf(
        &self,
        name: &CStr,
        flags: rustix::fs::OFlags,
        mode: rustix::fs::Mode,
    ) -> io::Result<std::os::fd::OwnedFd> {
        self.dir.open_leaf(name, flags, mode)
    }

    pub fn open_leaf_reporting_creation(
        &self,
        name: &CStr,
        flags: rustix::fs::OFlags,
        mode: rustix::fs::Mode,
    ) -> io::Result<(std::os::fd::OwnedFd, bool)> {
        self.dir.open_leaf_reporting_creation(name, flags, mode)
    }

    pub fn unlink_leaf(&self, name: &CStr) -> io::Result<()> {
        let target =
            fs_notify::InodeKey::at(&self.dir, name).map(|key| (key, fs_notify::ANY_WATCH));
        if let Some(error) = fs_notify::unsynthesized(None, target, "unlink_leaf") {
            return Err(error);
        }
        self.dir.unlink_leaf(name)
    }

    pub fn stat_leaf(&self, name: &CStr) -> io::Result<rustix::fs::Stat> {
        self.dir.stat_leaf(name)
    }
}

enum Target {
    Directory(Dir),
    Leaf(Parent),
}

fn access_flags(write: bool) -> OpenFlags {
    if write {
        OpenFlags::WRITE
            .union(OpenFlags::NONBLOCK)
            .union(OpenFlags::NOFOLLOW)
    } else {
        OpenFlags::READ
            .union(OpenFlags::NONBLOCK)
            .union(OpenFlags::NOFOLLOW)
    }
}

fn validate_path_component(component: &CStr) -> io::Result<()> {
    if component.to_bytes() == b".." {
        return Ok(());
    }
    validate_leaf_component(component)
}

fn validate_leaf_component(component: &CStr) -> io::Result<()> {
    host_fs::validate_leaf(component)
}

fn metadata_from(stat: host_fs::Stat) -> Metadata {
    let kind = match stat.kind {
        FileKind::File => MetadataKind::File,
        FileKind::Directory => MetadataKind::Directory,
        FileKind::Symlink => MetadataKind::Symlink,
        FileKind::Other => MetadataKind::Other,
    };
    Metadata {
        kind,
        len: stat.len,
        modified_millis: stat.modified_millis,
    }
}

fn create_temporary(parent: &Dir, destination: &CStr) -> io::Result<(CString, File)> {
    for _ in 0..128 {
        let sequence = TEMPORARY_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let name = CString::new(format!(
            ".{}.winedroid-{}-{sequence}",
            destination.to_string_lossy(),
            std::process::id()
        ))
        .expect("generated temporary filename has no NUL");
        let flags = OpenFlags::WRITE
            .union(OpenFlags::CREATE)
            .union(OpenFlags::EXCLUSIVE)
            .union(OpenFlags::NOFOLLOW);
        match parent.open_child_file(&name, flags) {
            Ok(handle) => return Ok((name, handle.into_file())),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }

    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "failed to allocate a unique temporary filename",
    ))
}

fn path_escape_error() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "relative path escapes its directory capability",
    )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    #[cfg(unix)]
    fn link_directory(target: &Path, link: &Path) {
        std::os::unix::fs::symlink(target, link).expect("test symlink should be created");
    }

    #[cfg(windows)]
    fn link_directory(target: &Path, link: &Path) {
        use std::os::windows::process::CommandExt;

        let output = std::process::Command::new("cmd")
            .arg("/c")
            .raw_arg(format!(
                "mklink /J \"{}\" \"{}\"",
                link.display(),
                target.display()
            ))
            .output()
            .expect("mklink should run");
        assert!(
            output.status.success(),
            "junction creation failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[cfg(unix)]
    fn link_file(target: &Path, link: &Path) {
        std::os::unix::fs::symlink(target, link).expect("test symlink should be created");
    }

    #[cfg(windows)]
    fn link_file(target: &Path, link: &Path) {
        std::os::windows::fs::symlink_file(target, link)
            .expect("test file symlink should be created");
    }

    static FIXTURE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn read_dir_names_on_the_capability_root_is_repeatable() {
        // cite: bionic fcntl.cpp#F_DUPFD_CLOEXEC
        // cite: bionic open.cpp#openat
        let fixture = Fixture::new("read_dir_names_repeatable");
        fs::create_dir(fixture.root.join("alpha")).unwrap();
        fs::create_dir(fixture.root.join("beta")).unwrap();
        let root = Directory::open_ambient(&fixture.root).unwrap();

        let mut first = root.read_dir_names(&[]).unwrap();
        first.sort();
        assert_eq!(first, vec!["alpha".to_owned(), "beta".to_owned()]);

        let mut nested = root.read_dir_names(&[cstring("alpha")]).unwrap();
        nested.sort();
        assert!(nested.is_empty());

        let mut second = root.read_dir_names(&[]).unwrap();
        second.sort();
        assert_eq!(
            second,
            vec!["alpha".to_owned(), "beta".to_owned()],
            "a second listing of the same root must see the same entries as the first"
        );
    }

    #[test]
    fn capability_rejects_slash_and_absolute_component_injection() {
        let fixture = Fixture::new("component_injection");
        fs::create_dir(fixture.root.join("inside")).unwrap();
        fs::create_dir(fixture.root.join("outside")).unwrap();
        fs::write(fixture.root.join("outside/value"), b"outside").unwrap();
        let held = Directory::open_ambient(&fixture.root.join("inside")).unwrap();

        assert!(held.open_truncate(&[cstring("../outside/value")]).is_err());
        let absolute = fixture.root.join("absolute");
        assert!(held
            .open_truncate(&[cstring(absolute.to_str().unwrap())])
            .is_err());

        assert_eq!(
            fs::read(fixture.root.join("outside/value")).unwrap(),
            b"outside"
        );
        assert!(!absolute.exists());
    }

    #[test]
    fn rename_noreplace_preserves_a_concurrent_destination() {
        let fixture = Fixture::new("rename_noreplace");
        fs::write(fixture.root.join("source"), b"source").unwrap();
        fs::write(fixture.root.join("destination"), b"destination").unwrap();
        let root = Directory::open_ambient(&fixture.root).unwrap();

        let error = root
            .rename_noreplace(&[cstring("source")], &root, &[cstring("destination")])
            .unwrap_err();

        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(fixture.root.join("source")).unwrap(), b"source");
        assert_eq!(
            fs::read(fixture.root.join("destination")).unwrap(),
            b"destination"
        );
    }

    #[test]
    fn atomic_replace_writes_the_new_bytes_and_leaves_no_temporary() {
        let fixture = Fixture::new("atomic_replace");
        fs::create_dir_all(fixture.root.join("preferences")).unwrap();
        fs::write(fixture.root.join("preferences/store"), b"old").unwrap();
        let root = Directory::open_ambient(&fixture.root).unwrap();

        root.atomic_replace(&[cstring("preferences"), cstring("store")], b"new")
            .unwrap();

        assert_eq!(
            fs::read(fixture.root.join("preferences/store")).unwrap(),
            b"new"
        );
        let mut names = root.read_dir_names(&[cstring("preferences")]).unwrap();
        names.sort();
        assert_eq!(names, vec!["store".to_owned()]);
    }

    #[test]
    fn mkdir_all_creates_nested_directories_once() {
        let fixture = Fixture::new("mkdir_all");
        let root = Directory::open_ambient(&fixture.root).unwrap();

        assert!(root
            .mkdir_all(&[cstring("created"), cstring("nested")])
            .unwrap());
        assert!(fixture.root.join("created/nested").is_dir());
        assert!(!root
            .mkdir_all(&[cstring("created"), cstring("nested")])
            .unwrap());
    }

    #[test]
    fn openat_truncate_stays_in_held_parent_after_path_swap() {
        let fixture = Fixture::new("truncate_parent_swap");
        fs::create_dir(fixture.root.join("inside")).unwrap();
        fs::write(fixture.root.join("inside/value"), b"inside").unwrap();
        fs::create_dir(fixture.root.join("outside")).unwrap();
        fs::write(fixture.root.join("outside/value"), b"outside").unwrap();
        let root = Directory::open_ambient(&fixture.root).unwrap();
        let held = root.open_child(cstr("inside")).unwrap();

        fs::rename(fixture.root.join("inside"), fixture.root.join("moved")).unwrap();
        link_directory(&fixture.root.join("outside"), &fixture.root.join("inside"));
        held.open_truncate(&[cstring("value")]).unwrap();

        assert_eq!(fs::read(fixture.root.join("moved/value")).unwrap(), b"");
        assert_eq!(
            fs::read(fixture.root.join("outside/value")).unwrap(),
            b"outside"
        );
    }

    #[test]
    fn openat_truncate_rejects_a_final_symlink() {
        let fixture = Fixture::new("truncate_leaf_symlink");
        fs::create_dir(fixture.root.join("inside")).unwrap();
        fs::create_dir(fixture.root.join("outside")).unwrap();
        fs::write(fixture.root.join("outside/value"), b"outside").unwrap();
        link_file(
            &fixture.root.join("outside/value"),
            &fixture.root.join("inside/value"),
        );
        let root = Directory::open_ambient(&fixture.root).unwrap();

        assert!(root
            .open_truncate(&[cstring("inside"), cstring("value")])
            .is_err());
        assert_eq!(
            fs::read(fixture.root.join("outside/value")).unwrap(),
            b"outside"
        );
    }

    #[test]
    fn mkdirat_and_unlinkat_stay_in_held_parent() {
        let fixture = Fixture::new("mkdir_unlink_parent_swap");
        fs::create_dir(fixture.root.join("inside")).unwrap();
        fs::write(fixture.root.join("inside/remove"), b"inside").unwrap();
        fs::create_dir(fixture.root.join("outside")).unwrap();
        fs::write(fixture.root.join("outside/remove"), b"outside").unwrap();
        let root = Directory::open_ambient(&fixture.root).unwrap();
        let held = root.open_child(cstr("inside")).unwrap();

        fs::rename(fixture.root.join("inside"), fixture.root.join("moved")).unwrap();
        link_directory(&fixture.root.join("outside"), &fixture.root.join("inside"));
        held.mkdir(&[cstring("created")]).unwrap();
        held.remove(&[cstring("remove")]).unwrap();
        held.remove(&[cstring("created")]).unwrap();

        assert!(!fixture.root.join("moved/remove").exists());
        assert!(!fixture.root.join("moved/created").exists());
        assert_eq!(
            fs::read(fixture.root.join("outside/remove")).unwrap(),
            b"outside"
        );
    }

    #[test]
    fn renameat_uses_both_held_parents_after_path_swaps() {
        let fixture = Fixture::new("rename_parent_swap");
        for name in [
            "source",
            "destination",
            "outside_source",
            "outside_destination",
        ] {
            fs::create_dir(fixture.root.join(name)).unwrap();
        }
        fs::write(fixture.root.join("source/value"), b"inside").unwrap();
        fs::write(fixture.root.join("outside_source/value"), b"outside").unwrap();
        let root = Directory::open_ambient(&fixture.root).unwrap();
        let source = root.open_child(cstr("source")).unwrap();
        let destination = root.open_child(cstr("destination")).unwrap();

        fs::rename(
            fixture.root.join("source"),
            fixture.root.join("moved_source"),
        )
        .unwrap();
        fs::rename(
            fixture.root.join("destination"),
            fixture.root.join("moved_destination"),
        )
        .unwrap();
        link_directory(
            &fixture.root.join("outside_source"),
            &fixture.root.join("source"),
        );
        link_directory(
            &fixture.root.join("outside_destination"),
            &fixture.root.join("destination"),
        );
        source
            .rename(&[cstring("value")], &destination, &[cstring("renamed")])
            .unwrap();

        assert!(!fixture.root.join("moved_source/value").exists());
        assert_eq!(
            fs::read(fixture.root.join("moved_destination/renamed")).unwrap(),
            b"inside"
        );
        assert_eq!(
            fs::read(fixture.root.join("outside_source/value")).unwrap(),
            b"outside"
        );
        assert!(!fixture.root.join("outside_destination/renamed").exists());
    }

    #[test]
    fn atomic_replace_and_mkdir_all_stay_in_held_root_after_path_swap() {
        let fixture = Fixture::new("atomic_replace_root_swap");
        fs::create_dir_all(fixture.root.join("inside/preferences")).unwrap();
        fs::create_dir_all(fixture.root.join("outside/preferences")).unwrap();
        fs::write(fixture.root.join("outside/preferences/store"), b"outside").unwrap();
        let inside = fixture.root.join("inside");
        let held = Directory::open_ambient(&inside).unwrap();

        fs::rename(&inside, fixture.root.join("moved")).unwrap();
        link_directory(&fixture.root.join("outside"), &inside);
        held.mkdir_all(&[cstring("created"), cstring("nested")])
            .unwrap();
        held.atomic_replace(&[cstring("preferences"), cstring("store")], b"inside")
            .unwrap();

        assert!(fixture.root.join("moved/created/nested").is_dir());
        assert_eq!(
            fs::read(fixture.root.join("moved/preferences/store")).unwrap(),
            b"inside"
        );
        assert!(!fixture.root.join("outside/created").exists());
        assert_eq!(
            fs::read(fixture.root.join("outside/preferences/store")).unwrap(),
            b"outside"
        );
    }

    fn cstr(value: &str) -> &CStr {
        CStr::from_bytes_with_nul(match value {
            "inside" => b"inside\0",
            "source" => b"source\0",
            "destination" => b"destination\0",
            _ => unreachable!(),
        })
        .unwrap()
    }

    fn cstring(value: &str) -> CString {
        CString::new(value).unwrap()
    }

    struct Fixture {
        root: std::path::PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let sequence = FIXTURE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "winedroid-capability-fs-{name}-{}-{sequence}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self { root }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}
