use std::ffi::CString;
use std::sync::{Once, OnceLock};

use super::super::bridge::CallContext;
use super::super::guest_context;
use super::abi_types::{EINVAL, ENOENT};
use super::env;
use super::export::in_libc;
use super::fd_table::{self, FdEntry, FdKind};
use super::fs_result::from_host;
use super::fs_stat;
use super::guest_mem::{write_bytes, write_value};
use super::linux_abi::{at, open};
use super::time_handlers::leaked_buffer;

const EEXIST: i32 = 17;

// cite: bionic stdio.h#L_tmpnam
const L_TMPNAM: usize = 4096;
// cite: bionic mktemp.c#MIN_X, TEMPCHARS
const MIN_X: usize = 6;
const TEMPCHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
// cite: bionic tmpfile.cpp#__get_TMPDIR
const DEFAULT_TMPDIR: &str = "/data/local/tmp";

static TMPNAM_BUFFER: OnceLock<usize> = OnceLock::new();

pub fn anonymous_file() -> i64 {
    let Some(context) = guest_context::current() else {
        return -2;
    };
    let template = context.temp_dir.join("wd-anon-XXXXXX");
    let Ok(template) = CString::new(template.as_os_str().as_encoded_bytes()) else {
        return -22;
    };
    let mut bytes = template.into_bytes_with_nul();
    let fd = unsafe { libc::mkstemp(bytes.as_mut_ptr() as *mut libc::c_char) };
    if fd < 0 {
        return from_host();
    }
    unsafe { libc::unlink(bytes.as_ptr() as *const libc::c_char) };
    fd_table::adopt(
        fd,
        FdEntry::new(
            FdKind::Host,
            context.temp_dir.join("anon").display().to_string(),
            open::RDWR,
        ),
    );
    i64::from(fd)
}

pub fn placeholder_fd() -> i64 {
    let fd = unsafe { libc::open(c"/dev/null".as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        from_host()
    } else {
        i64::from(fd)
    }
}

fn fill_random(slot: &mut [u8]) {
    for byte in slot.iter_mut() {
        *byte = TEMPCHARS[unsafe { libc::arc4random_uniform(TEMPCHARS.len() as u32) } as usize];
    }
}

pub fn random_suffix() -> [u8; 6] {
    let mut suffix = [0u8; 6];
    fill_random(&mut suffix);
    suffix
}

fn tmpdir() -> Vec<u8> {
    // cite: bionic tmpfile.cpp#__get_TMPDIR
    env::lookup(b"TMPDIR").unwrap_or_else(|| DEFAULT_TMPDIR.as_bytes().to_vec())
}

fn tmpnam_template() -> Vec<u8> {
    // cite: bionic tmpfile.cpp#tmpnam
    let mut path = tmpdir();
    path.extend_from_slice(b"/tmpnam.XXXXXXXXXX");
    path.truncate(L_TMPNAM - 1);
    path
}

fn mktemp_name(path: &mut [u8]) -> Result<(), i32> {
    // cite: bionic mktemp.c#mktemp_internal, MIN_X
    let end = path.len();
    if end < MIN_X {
        return Err(EINVAL);
    }
    let mut start = end;
    while start > 0 && path[start - 1] == b'X' {
        start -= 1;
    }
    if end - start < MIN_X {
        return Err(EINVAL);
    }
    let mut tries = i32::MAX;
    loop {
        fill_random(&mut path[start..]);
        match fs_stat::stat_at(at::FDCWD, path, at::SYMLINK_NOFOLLOW) {
            Err(ENOENT) => return Ok(()),
            Err(errno) => return Err(errno),
            Ok(_) => {}
        }
        tries -= 1;
        if tries == 0 {
            return Err(EEXIST);
        }
    }
}

fn tmpnam(context: &mut CallContext) {
    // cite: bionic tmpfile.cpp#tmpnam
    let mut path = tmpnam_template();
    let outcome = mktemp_name(&mut path);
    let buffer = if context.arg_ptr(0) == 0 {
        leaked_buffer(&TMPNAM_BUFFER, L_TMPNAM)
    } else {
        context.arg_ptr(0)
    };
    write_bytes(buffer, &path);
    write_value::<u8>(buffer + path.len(), 0);
    match outcome {
        Ok(()) => context.ret_ptr(buffer),
        Err(errno) => {
            context.set_errno(errno);
            context.ret_ptr(0);
        }
    }
}

pub fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        in_libc("tmpnam", tmpnam);
    });
}

#[cfg(test)]
mod tests {
    use std::ffi::CString;
    use std::sync::Mutex;

    use super::*;
    use crate::native::io_test_support::IoGuest;
    use crate::native::thread_test_support::shim;

    static SERIAL: Mutex<()> = Mutex::new(());

    fn text(pointer: usize) -> String {
        String::from_utf8_lossy(unsafe { std::ffi::CStr::from_ptr(pointer as *const _) }.to_bytes())
            .into_owned()
    }

    fn set_tmpdir(value: &str) {
        let name = CString::new("TMPDIR").unwrap();
        let value = CString::new(value).unwrap();
        assert_eq!(
            shim("setenv")
                .ptr(name.as_ptr() as usize)
                .ptr(value.as_ptr() as usize)
                .i32(1)
                .invoke()
                .unwrap()
                .i32(),
            0
        );
    }

    fn clear_tmpdir() {
        let name = CString::new("TMPDIR").unwrap();
        assert_eq!(
            shim("unsetenv")
                .ptr(name.as_ptr() as usize)
                .invoke()
                .unwrap()
                .i32(),
            0
        );
    }

    #[test]
    fn tmpnam_with_a_null_buffer_reuses_one_static_buffer_holding_a_name_that_does_not_exist() {
        // cite: bionic tmpfile.cpp#tmpnam, __get_TMPDIR
        // cite: bionic mktemp.c#mktemp_internal, MIN_X, TEMPCHARS
        let _guard = SERIAL.lock().unwrap();
        let _guest = IoGuest::new("tmpnam-static");
        clear_tmpdir();

        let first = shim("tmpnam").ptr(0).invoke().unwrap().u64() as usize;
        let second = shim("tmpnam").ptr(0).invoke().unwrap().u64() as usize;
        assert_eq!(first, second);
        assert_ne!(first, 0);

        let path = text(first);
        let prefix = "/data/local/tmp/tmpnam.";
        assert!(path.starts_with(prefix), "{path}");
        assert_eq!(path.len(), prefix.len() + 10);
        assert!(path[prefix.len()..]
            .bytes()
            .all(|byte| TEMPCHARS.contains(&byte)));
        assert_eq!(
            fs_stat::stat_at(at::FDCWD, path.as_bytes(), at::SYMLINK_NOFOLLOW).err(),
            Some(ENOENT)
        );
    }

    #[test]
    fn tmpnam_writes_into_the_caller_buffer_under_the_guest_tmpdir() {
        // cite: bionic tmpfile.cpp#tmpnam, __get_TMPDIR
        let _guard = SERIAL.lock().unwrap();
        let guest = IoGuest::new("tmpnam-buffer");
        std::fs::create_dir_all(guest.host("cache")).unwrap();
        set_tmpdir(&guest.guest("cache"));

        let mut buffer = vec![0u8; L_TMPNAM];
        let result = shim("tmpnam")
            .ptr(buffer.as_mut_ptr() as usize)
            .invoke()
            .unwrap()
            .u64() as usize;
        clear_tmpdir();

        assert_eq!(result, buffer.as_ptr() as usize);
        let path = text(result);
        let prefix = format!("{}/tmpnam.", guest.guest("cache"));
        assert!(path.starts_with(&prefix), "{path}");
        assert_eq!(path.len(), prefix.len() + 10);
        assert_eq!(
            fs_stat::stat_at(at::FDCWD, path.as_bytes(), at::SYMLINK_NOFOLLOW).err(),
            Some(ENOENT)
        );
    }

    #[test]
    fn tmpnam_truncates_the_template_to_l_tmpnam_and_fails_with_einval_without_trailing_xs() {
        // cite: bionic stdio.h#L_tmpnam
        // cite: bionic tmpfile.cpp#tmpnam
        // cite: bionic mktemp.c#mktemp_internal, MIN_X
        let _guard = SERIAL.lock().unwrap();
        let _guest = IoGuest::new("tmpnam-long");
        set_tmpdir(&"a".repeat(L_TMPNAM));

        let mut buffer = vec![0u8; L_TMPNAM];
        let result = shim("tmpnam")
            .ptr(buffer.as_mut_ptr() as usize)
            .invoke()
            .unwrap()
            .u64();
        let errno = unsafe { *libc::__error() };
        clear_tmpdir();

        assert_eq!(result, 0);
        assert_eq!(errno, EINVAL);
        assert!(buffer[..L_TMPNAM - 1].iter().all(|byte| *byte == b'a'));
        assert_eq!(buffer[L_TMPNAM - 1], 0);
    }
}
