use std::ffi::CString;
use std::fs;
use std::io;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::{
    lock_is_busy, map_granularity, validate_leaf, Dir, FileKind, LockKind, OpenFlags, RenameMode,
};

static FIXTURE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let sequence = FIXTURE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "winedroid-host-fs-{name}-{}-{sequence}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    fn dir(&self) -> Dir {
        Dir::open_ambient(&self.root).unwrap()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn leaf(value: &str) -> CString {
    CString::new(value).unwrap()
}

fn read_write() -> OpenFlags {
    OpenFlags::READ.union(OpenFlags::WRITE)
}

#[test]
fn posix_rename_replace_overwrites_the_destination_and_keeps_the_source_identity() {
    let fixture = Fixture::new("rename_replace");
    fs::write(fixture.path("source"), b"source").unwrap();
    fs::write(fixture.path("destination"), b"destination").unwrap();
    let root = fixture.dir();
    let source_identity = root.stat_child(&leaf("source")).unwrap().identity;

    root.rename_child(
        &leaf("source"),
        &root,
        &leaf("destination"),
        RenameMode::Replace,
    )
    .unwrap();

    assert!(!fixture.path("source").exists());
    assert_eq!(fs::read(fixture.path("destination")).unwrap(), b"source");
    assert_eq!(
        root.stat_child(&leaf("destination")).unwrap().identity,
        source_identity
    );
}

#[test]
fn posix_rename_noreplace_refuses_an_existing_destination_and_leaves_both_files() {
    let fixture = Fixture::new("rename_noreplace_existing");
    fs::write(fixture.path("source"), b"source").unwrap();
    fs::write(fixture.path("destination"), b"destination").unwrap();
    let root = fixture.dir();

    let error = root
        .rename_child(
            &leaf("source"),
            &root,
            &leaf("destination"),
            RenameMode::NoReplace,
        )
        .unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(fixture.path("source")).unwrap(), b"source");
    assert_eq!(
        fs::read(fixture.path("destination")).unwrap(),
        b"destination"
    );
}

#[test]
fn posix_rename_noreplace_moves_when_the_destination_is_absent() {
    let fixture = Fixture::new("rename_noreplace_absent");
    fs::write(fixture.path("source"), b"source").unwrap();
    let root = fixture.dir();

    root.rename_child(
        &leaf("source"),
        &root,
        &leaf("destination"),
        RenameMode::NoReplace,
    )
    .unwrap();

    assert!(!fixture.path("source").exists());
    assert_eq!(fs::read(fixture.path("destination")).unwrap(), b"source");
}

#[test]
fn rename_child_moves_between_two_held_directories() {
    let fixture = Fixture::new("rename_across");
    fs::create_dir(fixture.path("from")).unwrap();
    fs::create_dir(fixture.path("to")).unwrap();
    fs::write(fixture.path("from/value"), b"value").unwrap();
    let root = fixture.dir();
    let from = root.open_child(&leaf("from")).unwrap();
    let to = root.open_child(&leaf("to")).unwrap();

    from.rename_child(&leaf("value"), &to, &leaf("moved"), RenameMode::Replace)
        .unwrap();

    assert!(!fixture.path("from/value").exists());
    assert_eq!(fs::read(fixture.path("to/moved")).unwrap(), b"value");
}

#[test]
fn posix_rename_of_a_read_only_file_succeeds() {
    let fixture = Fixture::new("rename_readonly");
    fs::write(fixture.path("source"), b"source").unwrap();
    let root = fixture.dir();
    root.set_child_readonly(&leaf("source"), true).unwrap();

    root.rename_child(
        &leaf("source"),
        &root,
        &leaf("renamed"),
        RenameMode::Replace,
    )
    .unwrap();

    assert!(!fixture.path("source").exists());
    assert_eq!(fs::read(fixture.path("renamed")).unwrap(), b"source");
}

#[test]
fn posix_rename_noreplace_of_a_read_only_file_succeeds() {
    let fixture = Fixture::new("rename_readonly_noreplace");
    fs::write(fixture.path("source"), b"source").unwrap();
    let root = fixture.dir();
    root.set_child_readonly(&leaf("source"), true).unwrap();

    root.rename_child(
        &leaf("source"),
        &root,
        &leaf("renamed"),
        RenameMode::NoReplace,
    )
    .unwrap();

    assert!(!fixture.path("source").exists());
    assert_eq!(fs::read(fixture.path("renamed")).unwrap(), b"source");
}

#[test]
fn posix_rename_over_a_read_only_destination_succeeds() {
    let fixture = Fixture::new("rename_ro_dest");
    fs::write(fixture.path("source"), b"source").unwrap();
    fs::write(fixture.path("destination"), b"destination").unwrap();
    let root = fixture.dir();
    root.set_child_readonly(&leaf("destination"), true).unwrap();
    root.rename_child(
        &leaf("source"),
        &root,
        &leaf("destination"),
        RenameMode::Replace,
    )
    .unwrap();

    assert!(!fixture.path("source").exists());
    assert_eq!(fs::read(fixture.path("destination")).unwrap(), b"source");
}

#[test]
fn posix_rename_noreplace_of_a_read_only_source_succeeds() {
    let fixture = Fixture::new("rename_ro_src");
    fs::write(fixture.path("source"), b"source").unwrap();
    let root = fixture.dir();
    root.set_child_readonly(&leaf("source"), true).unwrap();
    root.rename_child(
        &leaf("source"),
        &root,
        &leaf("renamed"),
        RenameMode::NoReplace,
    )
    .unwrap();

    assert!(!fixture.path("source").exists());
    assert_eq!(fs::read(fixture.path("renamed")).unwrap(), b"source");
}

#[test]
fn posix_unlink_of_an_open_file_removes_the_name_and_keeps_the_handle_readable() {
    let fixture = Fixture::new("unlink_open");
    fs::write(fixture.path("held"), b"payload").unwrap();
    let root = fixture.dir();
    let handle = root
        .open_child_file(&leaf("held"), OpenFlags::READ)
        .unwrap();

    root.unlink_child(&leaf("held"), false).unwrap();

    assert_eq!(
        root.stat_child(&leaf("held")).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert!(!fixture.path("held").exists());
    let mut buffer = [0u8; 7];
    assert_eq!(handle.read_at(&mut buffer, 0).unwrap(), 7);
    assert_eq!(&buffer, b"payload");
}

#[test]
fn unlink_child_requires_the_directory_flag_for_a_directory() {
    let fixture = Fixture::new("unlink_directory_flag");
    fs::create_dir(fixture.path("directory")).unwrap();
    let root = fixture.dir();

    assert!(root.unlink_child(&leaf("directory"), false).is_err());
    assert!(fixture.path("directory").is_dir());

    root.unlink_child(&leaf("directory"), true).unwrap();
    assert!(!fixture.path("directory").exists());
}

#[test]
fn unlink_child_requires_the_file_flag_for_a_file() {
    let fixture = Fixture::new("unlink_file_flag");
    fs::write(fixture.path("file"), b"file").unwrap();
    let root = fixture.dir();

    assert!(root.unlink_child(&leaf("file"), true).is_err());
    assert_eq!(fs::read(fixture.path("file")).unwrap(), b"file");
}

#[test]
fn unlink_child_refuses_a_non_empty_directory() {
    let fixture = Fixture::new("unlink_non_empty");
    fs::create_dir(fixture.path("directory")).unwrap();
    fs::write(fixture.path("directory/kept"), b"kept").unwrap();
    let root = fixture.dir();

    assert!(root.unlink_child(&leaf("directory"), true).is_err());
    assert_eq!(fs::read(fixture.path("directory/kept")).unwrap(), b"kept");
}

#[test]
fn posix_shared_byte_range_locks_are_held_by_two_handles_at_once() {
    let fixture = Fixture::new("lock_shared");
    fs::write(fixture.path("locked"), b"locked").unwrap();
    let root = fixture.dir();
    let first = root.open_child_file(&leaf("locked"), read_write()).unwrap();
    let second = root.open_child_file(&leaf("locked"), read_write()).unwrap();
    let observer = root.open_child_file(&leaf("locked"), read_write()).unwrap();

    first.lock(LockKind::Shared, 0, 1).unwrap();
    second.lock(LockKind::Shared, 0, 1).unwrap();

    assert_eq!(observer.query_lock(0, 1).unwrap(), LockKind::Shared);
    first.lock(LockKind::Unlock, 0, 1).unwrap();
    second.lock(LockKind::Unlock, 0, 1).unwrap();
    assert_eq!(observer.query_lock(0, 1).unwrap(), LockKind::Unlock);
}

#[test]
fn posix_exclusive_byte_range_lock_excludes_a_second_handle() {
    let fixture = Fixture::new("lock_exclusive");
    fs::write(fixture.path("locked"), b"locked").unwrap();
    let root = fixture.dir();
    let first = root.open_child_file(&leaf("locked"), read_write()).unwrap();
    let second = root.open_child_file(&leaf("locked"), read_write()).unwrap();

    first.lock(LockKind::Exclusive, 0, 1).unwrap();

    let exclusive = second.lock(LockKind::Exclusive, 0, 1).unwrap_err();
    assert!(lock_is_busy(&exclusive));
    let shared = second.lock(LockKind::Shared, 0, 1).unwrap_err();
    assert!(lock_is_busy(&shared));
    assert_eq!(second.query_lock(0, 1).unwrap(), LockKind::Exclusive);

    first.lock(LockKind::Unlock, 0, 1).unwrap();
    second.lock(LockKind::Exclusive, 0, 1).unwrap();
    second.lock(LockKind::Unlock, 0, 1).unwrap();
}

#[test]
fn relock_upgrades_a_shared_range_to_exclusive() {
    let fixture = Fixture::new("lock_upgrade");
    fs::write(fixture.path("locked"), b"locked").unwrap();
    let root = fixture.dir();
    let first = root.open_child_file(&leaf("locked"), read_write()).unwrap();
    let second = root.open_child_file(&leaf("locked"), read_write()).unwrap();

    first.lock(LockKind::Shared, 0, 1).unwrap();
    second.lock(LockKind::Shared, 0, 1).unwrap();
    assert!(lock_is_busy(
        &first.relock(LockKind::Exclusive, 0, 1).unwrap_err()
    ));

    second.lock(LockKind::Unlock, 0, 1).unwrap();
    first.relock(LockKind::Exclusive, 0, 1).unwrap();
    assert!(lock_is_busy(
        &second.lock(LockKind::Shared, 0, 1).unwrap_err()
    ));

    first.lock(LockKind::Unlock, 0, 1).unwrap();
}

#[test]
fn relock_downgrades_an_exclusive_range_to_shared() {
    let fixture = Fixture::new("lock_downgrade");
    fs::write(fixture.path("locked"), b"locked").unwrap();
    let root = fixture.dir();
    let first = root.open_child_file(&leaf("locked"), read_write()).unwrap();
    let second = root.open_child_file(&leaf("locked"), read_write()).unwrap();

    first.lock(LockKind::Exclusive, 0, 1).unwrap();
    first.relock(LockKind::Shared, 0, 1).unwrap();
    second.lock(LockKind::Shared, 0, 1).unwrap();
    assert!(lock_is_busy(
        &second.lock(LockKind::Exclusive, 0, 1).unwrap_err()
    ));

    first.lock(LockKind::Unlock, 0, 1).unwrap();
    second.lock(LockKind::Unlock, 0, 1).unwrap();
}

#[cfg(windows)]
#[test]
fn relock_records_the_missing_atomic_lock_type_change_because_lockfileex_cannot_change_a_lock_type()
{
    let fixture = Fixture::new("relock_primitive");
    fs::write(fixture.path("locked"), b"locked").unwrap();
    let root = fixture.dir();
    let handle = root.open_child_file(&leaf("locked"), read_write()).unwrap();

    handle.lock(LockKind::Exclusive, 0, 1).unwrap();
    handle.relock(LockKind::Shared, 0, 1).unwrap();

    assert!(
        crate::missing::recorded_entries()
            .iter()
            .any(|entry| entry.primitive == "atomic byte-range lock type change"),
        "LockFileEx has no atomic lock type change, so relock must report the missing primitive instead of hiding the window"
    );
}

#[test]
fn posix_unlock_of_an_unlocked_range_succeeds() {
    let fixture = Fixture::new("unlock_unlocked");
    fs::write(fixture.path("locked"), b"locked").unwrap();
    let root = fixture.dir();
    let handle = root.open_child_file(&leaf("locked"), read_write()).unwrap();

    handle.lock(LockKind::Unlock, 0, 1).unwrap();
    handle.lock(LockKind::Unlock, 4096, 4096).unwrap();
}

#[test]
fn lock_is_busy_recognizes_a_conflicting_lock_and_not_a_missing_file() {
    let fixture = Fixture::new("lock_is_busy");
    fs::write(fixture.path("locked"), b"locked").unwrap();
    let root = fixture.dir();
    let first = root.open_child_file(&leaf("locked"), read_write()).unwrap();
    let second = root.open_child_file(&leaf("locked"), read_write()).unwrap();

    first.lock(LockKind::Exclusive, 0, 1).unwrap();
    let busy = second.lock(LockKind::Exclusive, 0, 1).unwrap_err();
    let missing = root
        .open_child_file(&leaf("absent"), OpenFlags::READ)
        .err()
        .unwrap();

    assert!(lock_is_busy(&busy));
    assert!(!lock_is_busy(&missing));
    assert!(!lock_is_busy(&io::Error::from(io::ErrorKind::NotFound)));
    assert!(!lock_is_busy(&io::Error::from(
        io::ErrorKind::PermissionDenied
    )));
}

#[test]
fn file_identity_survives_a_rename() {
    let fixture = Fixture::new("identity_rename");
    fs::write(fixture.path("source"), b"source").unwrap();
    let root = fixture.dir();
    let handle = root
        .open_child_file(&leaf("source"), OpenFlags::READ)
        .unwrap();
    let identity = handle.identity().unwrap();
    assert_eq!(root.stat_child(&leaf("source")).unwrap().identity, identity);

    root.rename_child(
        &leaf("source"),
        &root,
        &leaf("renamed"),
        RenameMode::Replace,
    )
    .unwrap();

    assert_eq!(handle.identity().unwrap(), identity);
    assert_eq!(
        root.stat_child(&leaf("renamed")).unwrap().identity,
        identity
    );
}

#[test]
fn stat_reports_one_link_for_a_regular_file() {
    let fixture = Fixture::new("stat_links");
    fs::write(fixture.path("file"), b"file").unwrap();
    let root = fixture.dir();

    let stat = root.stat_child(&leaf("file")).unwrap();

    assert_eq!(stat.kind, FileKind::File);
    assert_eq!(stat.links, 1);
    assert_eq!(stat.len, 4);
}

#[test]
fn stat_child_reports_the_directory_kind_for_a_directory() {
    let fixture = Fixture::new("stat_directory");
    fs::create_dir(fixture.path("directory")).unwrap();
    let root = fixture.dir();

    assert_eq!(
        root.stat_child(&leaf("directory")).unwrap().kind,
        FileKind::Directory
    );
    assert_eq!(root.stat().unwrap().kind, FileKind::Directory);
}

#[test]
fn stat_child_reports_not_found_for_a_missing_leaf() {
    let fixture = Fixture::new("stat_child_missing");
    let root = fixture.dir();

    assert_eq!(
        root.stat_child(&leaf("absent")).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
}

#[test]
fn posix_lookup_of_a_differently_cased_name_is_not_found() {
    let fixture = Fixture::new("case_lookup");
    let root = fixture.dir();
    root.mkdir_child(&leaf("held")).unwrap();
    let held = root.open_child(&leaf("held")).unwrap();
    fs::write(fixture.path("held/A.txt"), b"upper").unwrap();

    assert_eq!(
        held.stat_child(&leaf("a.txt")).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert_eq!(
        held.open_child_file(&leaf("a.txt"), OpenFlags::READ)
            .err()
            .unwrap()
            .kind(),
        io::ErrorKind::NotFound
    );
    assert_eq!(held.read_dir_names().unwrap(), vec!["A.txt".to_owned()]);
}

#[test]
fn posix_case_distinct_names_are_two_files_in_a_directory_the_layer_created() {
    let fixture = Fixture::new("case_distinct");
    let root = fixture.dir();
    root.mkdir_child(&leaf("created")).unwrap();

    fs::write(fixture.path("created/A.txt"), b"upper").unwrap();
    fs::write(fixture.path("created/a.txt"), b"lower").unwrap();

    let mut names: Vec<String> = fs::read_dir(fixture.path("created"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["A.txt".to_owned(), "a.txt".to_owned()]);
    assert_eq!(fs::read(fixture.path("created/A.txt")).unwrap(), b"upper");
    assert_eq!(fs::read(fixture.path("created/a.txt")).unwrap(), b"lower");
}

#[cfg(windows)]
#[test]
fn create_without_the_exclusive_flag_refuses_a_case_only_collision_in_a_directory_without_the_case_sensitive_flag(
) {
    let fixture = Fixture::new("case_collision");
    let root = fixture.dir();
    root.open_child_file(
        &leaf("A.txt"),
        OpenFlags::WRITE
            .union(OpenFlags::CREATE)
            .union(OpenFlags::EXCLUSIVE),
    )
    .unwrap();

    let error = root
        .open_child_file(&leaf("a.txt"), OpenFlags::WRITE.union(OpenFlags::CREATE))
        .err()
        .unwrap();

    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(root.read_dir_names().unwrap(), vec!["A.txt".to_owned()]);
}

#[test]
fn map_granularity_is_a_power_of_two_at_least_one_page() {
    let granularity = map_granularity();

    assert!(granularity.is_power_of_two());
    assert!(granularity >= 4096);
}

#[test]
fn map_shared_at_a_granularity_aligned_offset_sees_written_bytes() {
    let fixture = Fixture::new("map_shared");
    let granularity = map_granularity();
    fs::write(fixture.path("mapped"), vec![0u8; granularity * 2]).unwrap();
    let root = fixture.dir();
    let handle = root.open_child_file(&leaf("mapped"), read_write()).unwrap();
    handle.write_at(b"marker", granularity as u64).unwrap();

    let region = handle.map_shared(granularity as u64, 16).unwrap();
    let bytes = unsafe { std::slice::from_raw_parts(region.pointer(), 6) };

    assert_eq!(bytes, b"marker");
}

#[test]
fn validate_leaf_rejects_empty_dot_dotdot_and_a_slash() {
    assert_eq!(
        validate_leaf(&leaf("")).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    assert_eq!(
        validate_leaf(&leaf(".")).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    assert_eq!(
        validate_leaf(&leaf("..")).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    assert_eq!(
        validate_leaf(&leaf("a/b")).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    validate_leaf(&leaf("a")).unwrap();
    validate_leaf(&leaf("...")).unwrap();
}

#[test]
fn a_colon_in_a_leaf_never_creates_an_alternate_data_stream() {
    let fixture = Fixture::new("leaf_colon");
    let root = fixture.dir();

    let result = root.open_child_file(
        &leaf("a:b"),
        OpenFlags::WRITE
            .union(OpenFlags::CREATE)
            .union(OpenFlags::EXCLUSIVE),
    );

    assert!(!fixture.path("a").exists());
    #[cfg(windows)]
    assert_eq!(result.err().unwrap().kind(), io::ErrorKind::InvalidInput);
    #[cfg(not(windows))]
    {
        result.unwrap();
        assert_eq!(root.read_dir_names().unwrap(), vec!["a:b".to_owned()]);
    }
}

#[test]
fn open_with_nofollow_opens_a_regular_file() {
    let fixture = Fixture::new("open_nofollow");
    fs::write(fixture.path("file"), b"file").unwrap();
    let root = fixture.dir();

    let handle = root
        .open_child_file(&leaf("file"), OpenFlags::READ.union(OpenFlags::NOFOLLOW))
        .unwrap();

    assert_eq!(handle.stat().unwrap().len, 4);
}

#[test]
fn open_with_the_directory_flag_requires_a_directory() {
    let fixture = Fixture::new("open_directory");
    fs::create_dir(fixture.path("directory")).unwrap();
    fs::write(fixture.path("file"), b"file").unwrap();
    let root = fixture.dir();

    root.open_child_file(
        &leaf("directory"),
        OpenFlags::READ.union(OpenFlags::DIRECTORY),
    )
    .unwrap();
    assert!(root
        .open_child_file(&leaf("file"), OpenFlags::READ.union(OpenFlags::DIRECTORY))
        .is_err());
}

#[test]
fn open_with_the_exclusive_flag_fails_when_the_file_exists() {
    let fixture = Fixture::new("open_exclusive");
    fs::write(fixture.path("existing"), b"existing").unwrap();
    let root = fixture.dir();
    let flags = OpenFlags::WRITE
        .union(OpenFlags::CREATE)
        .union(OpenFlags::EXCLUSIVE);

    let error = root
        .open_child_file(&leaf("existing"), flags)
        .err()
        .unwrap();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(fixture.path("existing")).unwrap(), b"existing");

    root.open_child_file(&leaf("created"), flags).unwrap();
    assert_eq!(fs::read(fixture.path("created")).unwrap(), b"");
}

#[test]
fn open_with_the_truncate_flag_empties_an_existing_file_and_creates_a_missing_one() {
    let fixture = Fixture::new("open_truncate");
    fs::write(fixture.path("existing"), b"existing").unwrap();
    let root = fixture.dir();
    let flags = OpenFlags::WRITE
        .union(OpenFlags::CREATE)
        .union(OpenFlags::TRUNCATE);

    root.open_child_file(&leaf("existing"), flags).unwrap();
    assert_eq!(fs::read(fixture.path("existing")).unwrap(), b"");

    root.open_child_file(&leaf("created"), flags).unwrap();
    assert_eq!(fs::read(fixture.path("created")).unwrap(), b"");
}

#[test]
fn open_with_the_append_flag_writes_at_the_end_of_the_file() {
    let fixture = Fixture::new("open_append");
    fs::write(fixture.path("log"), b"head").unwrap();
    let root = fixture.dir();
    let flags = OpenFlags::WRITE
        .union(OpenFlags::CREATE)
        .union(OpenFlags::APPEND);

    let mut file = root
        .open_child_file(&leaf("log"), flags)
        .unwrap()
        .into_file();
    file.write_all(b"tail").unwrap();
    file.sync_all().unwrap();
    drop(file);

    assert_eq!(fs::read(fixture.path("log")).unwrap(), b"headtail");
}

#[test]
fn read_dir_names_omits_dot_entries_and_is_repeatable() {
    let fixture = Fixture::new("read_dir_names");
    fs::create_dir(fixture.path("alpha")).unwrap();
    fs::create_dir(fixture.path("beta")).unwrap();
    fs::write(fixture.path("gamma"), b"gamma").unwrap();
    let root = fixture.dir();

    let mut first = root.read_dir_names().unwrap();
    first.sort();
    assert_eq!(
        first,
        vec!["alpha".to_owned(), "beta".to_owned(), "gamma".to_owned()]
    );

    let mut second = root.read_dir_names().unwrap();
    second.sort();
    assert_eq!(second, first);

    let empty = root.open_child(&leaf("alpha")).unwrap();
    assert!(empty.read_dir_names().unwrap().is_empty());
}

#[test]
fn sync_of_a_directory_succeeds() {
    let fixture = Fixture::new("sync_directory");
    fs::create_dir(fixture.path("directory")).unwrap();
    let root = fixture.dir();
    let directory = root.open_child(&leaf("directory")).unwrap();

    directory.sync().unwrap();
    root.sync().unwrap();
}

#[test]
fn volume_stats_reports_a_positive_block_size_and_consistent_totals() {
    let fixture = Fixture::new("volume_stats");
    let root = fixture.dir();

    let stats = root.volume_stats().unwrap();

    assert!(stats.block_size > 0);
    assert!(stats.total_blocks > 0);
    assert!(stats.free_blocks <= stats.total_blocks);
    assert!(stats.available_blocks <= stats.total_blocks);
}

#[test]
fn open_child_file_reporting_creation_reports_creation_once() {
    let fixture = Fixture::new("reporting_creation");
    let root = fixture.dir();
    let flags = OpenFlags::WRITE.union(OpenFlags::CREATE);

    let (_, created) = root
        .open_child_file_reporting_creation(&leaf("file"), flags)
        .unwrap();
    assert!(created);
    let (_, created) = root
        .open_child_file_reporting_creation(&leaf("file"), flags)
        .unwrap();
    assert!(!created);
}

#[test]
fn open_child_rejects_a_leaf_that_is_not_a_directory() {
    let fixture = Fixture::new("open_child_file_leaf");
    fs::write(fixture.path("file"), b"file").unwrap();
    let root = fixture.dir();

    assert!(root.open_child(&leaf("file")).is_err());
    assert!(root.open_child(&leaf("absent")).is_err());
}

#[test]
fn duplicate_shares_the_directory_identity() {
    let fixture = Fixture::new("duplicate");
    let root = fixture.dir();
    let duplicate = root.duplicate().unwrap();

    assert_eq!(duplicate.identity().unwrap(), root.identity().unwrap());
    assert_eq!(duplicate.stat().unwrap().identity, root.identity().unwrap());
}

#[test]
fn mkdir_child_creates_once_and_reports_already_exists() {
    let fixture = Fixture::new("mkdir_child");
    let root = fixture.dir();

    root.mkdir_child(&leaf("directory")).unwrap();
    assert!(fixture.path("directory").is_dir());
    assert_eq!(
        root.mkdir_child(&leaf("directory")).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
}

#[test]
fn truncate_shortens_and_extends_an_open_file() {
    let fixture = Fixture::new("truncate");
    fs::write(fixture.path("file"), b"payload").unwrap();
    let root = fixture.dir();
    let handle = root.open_child_file(&leaf("file"), read_write()).unwrap();

    handle.truncate(3).unwrap();
    assert_eq!(handle.stat().unwrap().len, 3);
    handle.truncate(8).unwrap();
    assert_eq!(handle.stat().unwrap().len, 8);
}

#[test]
fn write_at_and_read_at_round_trip_at_an_explicit_offset() {
    let fixture = Fixture::new("read_write_at");
    fs::write(fixture.path("file"), vec![0u8; 16]).unwrap();
    let root = fixture.dir();
    let handle = root.open_child_file(&leaf("file"), read_write()).unwrap();

    assert_eq!(handle.write_at(b"offset", 4).unwrap(), 6);
    let mut buffer = [0u8; 6];
    assert_eq!(handle.read_at(&mut buffer, 4).unwrap(), 6);
    assert_eq!(&buffer, b"offset");
}

#[test]
fn can_access_reports_read_and_write_for_a_writable_directory() {
    let fixture = Fixture::new("can_access");
    let root = fixture.dir();

    root.can_access(false).unwrap();
    root.can_access(true).unwrap();
}

#[test]
fn open_child_file_rejects_a_leaf_that_escapes_the_held_directory() {
    let fixture = Fixture::new("leaf_escape");
    fs::create_dir(fixture.path("inside")).unwrap();
    fs::write(fixture.path("outside"), b"outside").unwrap();
    let root = fixture.dir();
    let inside = root.open_child(&leaf("inside")).unwrap();

    assert!(inside
        .open_child_file(&leaf("../outside"), OpenFlags::READ)
        .is_err());
    assert!(inside
        .open_child_file(&leaf(".."), OpenFlags::READ)
        .is_err());
    assert_eq!(fs::read(fixture.path("outside")).unwrap(), b"outside");
}

#[cfg(windows)]
#[test]
fn validate_leaf_rejects_a_backslash_because_windows_treats_it_as_a_separator() {
    assert_eq!(
        validate_leaf(&leaf("a\\b")).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    assert_eq!(
        validate_leaf(&leaf("..\\outside")).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
}

#[cfg(windows)]
#[test]
fn open_child_file_rejects_a_backslash_leaf_because_windows_treats_it_as_a_separator() {
    let fixture = Fixture::new("leaf_backslash");
    fs::create_dir_all(fixture.path("inside/nested")).unwrap();
    fs::write(fixture.path("inside/nested/value"), b"nested").unwrap();
    let root = fixture.dir();
    let inside = root.open_child(&leaf("inside")).unwrap();

    assert!(inside
        .open_child_file(&leaf("nested\\value"), OpenFlags::READ)
        .is_err());
    assert_eq!(
        fs::read(fixture.path("inside/nested/value")).unwrap(),
        b"nested"
    );
}

#[test]
fn open_ambient_requires_a_directory() {
    let fixture = Fixture::new("open_ambient_file");
    fs::write(fixture.path("file"), b"file").unwrap();

    assert_eq!(
        Dir::open_ambient(&fixture.path("file")).unwrap_err().kind(),
        io::ErrorKind::NotADirectory
    );
}

#[test]
fn unlink_child_reports_not_found_for_a_missing_leaf() {
    let fixture = Fixture::new("unlink_missing");
    let root = fixture.dir();

    assert_eq!(
        root.unlink_child(&leaf("absent"), false)
            .unwrap_err()
            .kind(),
        io::ErrorKind::NotFound
    );
}

#[test]
fn directory_sync_and_volume_stats_use_the_held_handle_after_a_rename() {
    let fixture = Fixture::new("directory_rename_handle");
    fs::create_dir(fixture.path("directory")).unwrap();
    let root = fixture.dir();
    let directory = root.open_child(&leaf("directory")).unwrap();

    root.rename_child(
        &leaf("directory"),
        &root,
        &leaf("renamed"),
        RenameMode::NoReplace,
    )
    .unwrap();

    directory.sync().unwrap();
    let stats = directory.volume_stats().unwrap();

    assert!(stats.block_size > 0);
    assert!(stats.total_blocks > 0);
    assert!(stats.free_blocks <= stats.total_blocks);
    assert!(stats.available_blocks <= stats.total_blocks);
}

#[cfg(windows)]
#[test]
fn query_lock_reports_the_probe_error_instead_of_claiming_an_exclusive_lock() {
    let fixture = Fixture::new("query_lock_error");
    fs::write(fixture.path("locked"), b"locked").unwrap();
    let root = fixture.dir();
    let handle = root
        .open_child_file(&leaf("locked"), OpenFlags::NONE)
        .unwrap();

    let error = handle.query_lock(0, 1).unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    assert!(!lock_is_busy(&error));
}

#[test]
fn stat_len_of_a_directory_reports_the_host_value_and_records_the_windows_gap() {
    let fixture = Fixture::new("stat_directory_len");
    fs::create_dir(fixture.path("directory")).unwrap();
    let root = fixture.dir();

    let stat = root.stat_child(&leaf("directory")).unwrap();
    let host = fs::metadata(fixture.path("directory")).unwrap();

    assert_eq!(stat.len, host.len());
    #[cfg(windows)]
    {
        assert_eq!(stat.len, 0);
        assert!(
            crate::missing::recorded_entries()
                .iter()
                .any(|entry| entry.primitive == "directory stat size"),
            "GetFileInformationByHandle reports no size for a Windows directory, so the missing primitive must be recorded instead of faking a Unix block size"
        );
    }
    #[cfg(unix)]
    assert!(stat.len > 0);
}

#[cfg(windows)]
#[test]
fn file_kind_other_is_unreachable_on_windows_and_the_gap_is_recorded() {
    use std::os::windows::process::CommandExt;

    let fixture = Fixture::new("file_kind_other");
    fs::create_dir(fixture.path("target")).unwrap();
    let link = fixture.path("link");
    let output = std::process::Command::new("cmd")
        .arg("/c")
        .raw_arg(format!(
            "mklink /J \"{}\" \"{}\"",
            link.display(),
            fixture.path("target").display()
        ))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "junction creation failed: {}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let root = fixture.dir();

    let stat = root.stat_child(&leaf("link")).unwrap();

    assert_eq!(stat.kind, FileKind::Symlink);
    assert!(
        crate::missing::recorded_entries()
            .iter()
            .any(|entry| entry.primitive == "file kind other"),
        "a Windows reparse point is always reported as FileKind::Symlink, so the missing FileKind::Other mapping must be recorded"
    );
    fs::remove_dir(&link).unwrap();
}

#[cfg(windows)]
#[test]
fn open_ambient_reaches_a_directory_whose_name_win32_would_rewrite() {
    let fixture = Fixture::new("ambient_verbatim");
    let root = fixture.dir();
    root.mkdir_child(&leaf("shadow")).unwrap();
    root.mkdir_child(&leaf("shadow.")).unwrap();
    let plain = root.open_child(&leaf("shadow")).unwrap();
    let dotted = root.open_child(&leaf("shadow.")).unwrap();
    assert_ne!(plain.identity().unwrap(), dotted.identity().unwrap());

    let reopened = Dir::open_ambient(&fixture.path("shadow.")).unwrap();

    assert_eq!(reopened.identity().unwrap(), dotted.identity().unwrap());
}

#[cfg(windows)]
#[test]
fn open_ambient_reaches_a_directory_named_like_a_dos_device() {
    let fixture = Fixture::new("ambient_device_name");
    let root = fixture.dir();
    root.mkdir_child(&leaf("NUL")).unwrap();

    let reopened = Dir::open_ambient(&fixture.path("NUL")).unwrap();

    assert_eq!(
        reopened.identity().unwrap(),
        root.open_child(&leaf("NUL")).unwrap().identity().unwrap()
    );
}

#[cfg(windows)]
#[test]
fn open_ambient_accepts_a_path_that_mixes_both_separators() {
    let fixture = Fixture::new("ambient_mixed_separators");
    let root = fixture.dir();
    root.mkdir_child(&leaf("nested")).unwrap();
    let mixed = PathBuf::from(format!("{}/nested", fixture.root.display()));

    let reopened = Dir::open_ambient(&mixed).unwrap();

    assert_eq!(
        reopened.identity().unwrap(),
        root.open_child(&leaf("nested"))
            .unwrap()
            .identity()
            .unwrap()
    );
}
