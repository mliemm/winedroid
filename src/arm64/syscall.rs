use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::arm64::memory::{AddressSpace, Permissions};
use crate::arm64::regs::Registers;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyscallOutcome {
    Continue,
    Stop,
}

pub trait SyscallHandler {
    fn syscall(
        &mut self,
        number: u64,
        registers: &mut Registers,
        memory: &mut AddressSpace,
    ) -> SyscallOutcome;
}

#[derive(Debug, Clone, Default)]
pub struct RecordingSyscalls {
    pub numbers: Vec<u64>,
}

impl SyscallHandler for RecordingSyscalls {
    fn syscall(
        &mut self,
        number: u64,
        registers: &mut Registers,
        _memory: &mut AddressSpace,
    ) -> SyscallOutcome {
        self.numbers.push(number);
        registers.write(0, u64::MAX);
        SyscallOutcome::Continue
    }
}

// cite: bionic unistd.h#__NR_nanosleep, __NR_sigaltstack, __NR_rseq, __NR_membarrier
pub const SYS_READ: u64 = 63;
pub const SYS_WRITE: u64 = 64;
pub const SYS_EXIT: u64 = 93;
pub const SYS_EXIT_GROUP: u64 = 94;
pub const SYS_MMAP: u64 = 222;
pub const SYS_MUNMAP: u64 = 215;
pub const SYS_MPROTECT: u64 = 226;
pub const SYS_BRK: u64 = 214;
pub const SYS_CLOCK_GETTIME: u64 = 113;
pub const SYS_GETTIMEOFDAY: u64 = 169;
pub const SYS_FUTEX: u64 = 98;
pub const SYS_SET_TID_ADDRESS: u64 = 96;
pub const SYS_GETTID: u64 = 178;
pub const SYS_TGKILL: u64 = 131;
pub const SYS_RT_SIGACTION: u64 = 134;
pub const SYS_RT_SIGPROCMASK: u64 = 135;
pub const SYS_OPENAT: u64 = 56;
pub const SYS_CLOSE: u64 = 57;
pub const SYS_FSTAT: u64 = 80;
pub const SYS_NEWFSTATAT: u64 = 79;
pub const SYS_LSEEK: u64 = 62;
pub const SYS_GETRANDOM: u64 = 278;
pub const SYS_PRCTL: u64 = 167;
pub const SYS_IOCTL: u64 = 29;
pub const SYS_MADVISE: u64 = 233;
pub const SYS_SCHED_YIELD: u64 = 124;
pub const SYS_NANOSLEEP: u64 = 101;
pub const SYS_GETPID: u64 = 172;
pub const SYS_GETPPID: u64 = 173;
pub const SYS_GETUID: u64 = 174;
pub const SYS_GETEUID: u64 = 175;
pub const SYS_GETGID: u64 = 176;
pub const SYS_GETEGID: u64 = 177;
pub const SYS_UNAME: u64 = 160;
pub const SYS_SYSINFO: u64 = 179;
pub const SYS_GETCWD: u64 = 17;
pub const SYS_READLINKAT: u64 = 78;
pub const SYS_FACCESSAT: u64 = 48;
pub const SYS_WRITEV: u64 = 66;
pub const SYS_READV: u64 = 65;
pub const SYS_MREMAP: u64 = 216;
pub const SYS_MEMBARRIER: u64 = 283;
pub const SYS_RSEQ: u64 = 293;
pub const SYS_CLOCK_NANOSLEEP: u64 = 115;
pub const SYS_GETRUSAGE: u64 = 165;
pub const SYS_SCHED_GETAFFINITY: u64 = 123;
pub const SYS_SET_ROBUST_LIST: u64 = 99;
pub const SYS_RT_SIGRETURN: u64 = 139;
pub const SYS_RT_SIGPENDING: u64 = 136;
pub const SYS_RT_SIGTIMEDWAIT: u64 = 137;
pub const SYS_RT_SIGQUEUEINFO: u64 = 138;
pub const SYS_RT_SIGSUSPEND: u64 = 133;
pub const SYS_RT_SIGALTSTACK: u64 = 132;
pub const SYS_RT_TGSIGQUEUEINFO: u64 = 240;
pub const SYS_RT_SIGPROCMASK_HOW: u64 = 0;

const MISSING_PRIMITIVE: &str = "AArch64 syscall";

// cite: bionic errno-base.h#EPERM, ESRCH, ENOENT, EBADF, EAGAIN, ENOMEM, EACCES, EFAULT, EBUSY
const EPERM: u64 = 1;
const ESRCH: u64 = 3;
const ENOENT: u64 = 2;
const EBADF: u64 = 9;
const EAGAIN: u64 = 11;
const ENOMEM: u64 = 12;
const EACCES: u64 = 13;
const EFAULT: u64 = 14;
const EBUSY: u64 = 16;
// cite: bionic errno-base.h#EEXIST, ENODEV, ENOTDIR, EISDIR, EINVAL, ENOTTY, EFBIG, ESPIPE, ERANGE
const EEXIST: u64 = 17;
const ENODEV: u64 = 19;
const ENOTDIR: u64 = 20;
const EISDIR: u64 = 21;
const EINVAL: u64 = 22;
const ENOTTY: u64 = 25;
const EFBIG: u64 = 27;
const ESPIPE: u64 = 29;
const ERANGE: u64 = 34;
// cite: bionic errno.h#ENAMETOOLONG, ENOSYS, ELOOP
const ENAMETOOLONG: u64 = 36;
const ENOSYS: u64 = 38;
const ELOOP: u64 = 40;

const PAGE_SIZE: u64 = 4096;
const PATH_MAX: usize = 4096;
const MAX_RW_COUNT: u64 = 0x7fff_f000;
const MAX_GETRANDOM: u64 = 33_554_431;
const SYMLINK_LIMIT: usize = 8;
const NANOS_PER_SECOND: u64 = 1_000_000_000;

// cite: bionic fcntl.h#AT_FDCWD, AT_SYMLINK_NOFOLLOW, AT_NO_AUTOMOUNT, AT_EMPTY_PATH
const AT_FDCWD: i32 = -100;
const AT_SYMLINK_NOFOLLOW: u64 = 0x100;
const AT_NO_AUTOMOUNT: u64 = 0x800;
const AT_EMPTY_PATH: u64 = 0x1000;
// cite: bionic fcntl.h#O_CREAT, O_EXCL, O_TRUNC, O_APPEND, O_DIRECTORY
const O_ACCMODE: u64 = 3;
const O_RDONLY: u64 = 0;
const O_WRONLY: u64 = 1;
const O_RDWR: u64 = 2;
const O_CREAT: u64 = 0o100;
const O_EXCL: u64 = 0o200;
const O_TRUNC: u64 = 0o1000;
const O_APPEND: u64 = 0o2000;
const O_DIRECTORY: u64 = 0o40000;
const SEEK_SET: u64 = 0;
const SEEK_CUR: u64 = 1;
const SEEK_END: u64 = 2;

// cite: bionic stat.h#S_IFREG, S_IFDIR, S_IFLNK, S_IFIFO
const S_IFIFO: u32 = 0o010000;
const S_IFDIR: u32 = 0o040000;
const S_IFREG: u32 = 0o100000;
const S_IFLNK: u32 = 0o120000;
const STAT_SIZE: usize = 128;
const STAT_DEVICE: u64 = 0xfd00;

// cite: bionic mman-common.h#MAP_TYPE, MAP_FIXED, MAP_ANONYMOUS, MAP_FIXED_NOREPLACE, PROT_GROWSDOWN
const MAP_SHARED: u64 = 0x01;
const MAP_PRIVATE: u64 = 0x02;
const MAP_TYPE: u64 = 0x0f;
const MAP_FIXED: u64 = 0x10;
const MAP_ANONYMOUS: u64 = 0x20;
const MAP_FIXED_NOREPLACE: u64 = 0x100000;
const PROT_WRITE: u64 = 0x2;
const PROT_GROWSDOWN: u64 = 0x0100_0000;
const PROT_GROWSUP: u64 = 0x0200_0000;
// cite: bionic mman.h#PROT_BTI, PROT_MTE
const PROT_BTI: u64 = 0x10;
const PROT_MTE: u64 = 0x20;
// cite: bionic mman.h#MAP_SHARED_VALIDATE, MREMAP_MAYMOVE, MREMAP_FIXED
const MAP_SHARED_VALIDATE: u64 = 0x03;
const MREMAP_MAYMOVE: u64 = 1;
const MREMAP_FIXED: u64 = 2;
// cite: bionic mman-common.h#MADV_NORMAL, MADV_WILLNEED, MADV_DONTNEED, MADV_FREE, MADV_DODUMP
const MADV_DONTNEED: u64 = 4;
const MADV_FREE: u64 = 8;
const MADV_HINTS: [u64; 13] = [0, 1, 2, 3, 10, 11, 12, 13, 14, 15, 16, 17, 18];

// cite: bionic time.h#CLOCK_REALTIME, CLOCK_MONOTONIC, CLOCK_BOOTTIME, CLOCK_TAI, TIMER_ABSTIME
const CLOCK_REALTIME: u64 = 0;
const CLOCK_MONOTONIC: u64 = 1;
const CLOCK_PROCESS_CPUTIME_ID: u64 = 2;
const CLOCK_THREAD_CPUTIME_ID: u64 = 3;
const CLOCK_MONOTONIC_RAW: u64 = 4;
const CLOCK_REALTIME_COARSE: u64 = 5;
const CLOCK_MONOTONIC_COARSE: u64 = 6;
const CLOCK_BOOTTIME: u64 = 7;
const CLOCK_TAI: u64 = 11;
const TIMER_ABSTIME: u64 = 1;

// cite: bionic futex.h#FUTEX_WAIT, FUTEX_WAKE, FUTEX_WAIT_BITSET, FUTEX_WAKE_BITSET, FUTEX_CMD_MASK
const FUTEX_WAIT: u64 = 0;
const FUTEX_WAKE: u64 = 1;
const FUTEX_WAIT_BITSET: u64 = 9;
const FUTEX_WAKE_BITSET: u64 = 10;
const FUTEX_PRIVATE_FLAG: u64 = 128;
const FUTEX_CLOCK_REALTIME: u64 = 256;
// cite: bionic futex.h#robust_list_head
const ROBUST_LIST_HEAD_SIZE: u64 = 24;

// cite: bionic random.h#GRND_NONBLOCK, GRND_RANDOM, GRND_INSECURE
const GRND_FLAGS: u64 = 0x7;

// cite: bionic signal.h#SS_ONSTACK, SS_DISABLE, SS_AUTODISARM
const SS_ONSTACK: u32 = 1;
const SS_DISABLE: u32 = 2;
const SS_AUTODISARM: u32 = 1 << 31;
// cite: bionic signal.h#MINSIGSTKSZ, SA_RESTORER
const MINSIGSTKSZ: u64 = 5120;
const SIGSET_SIZE: u64 = 8;
const SIGACTION_SIZE: u64 = 32;
const SIGKILL: u64 = 9;
const SIGSTOP: u64 = 19;
const SIGNAL_COUNT: u64 = 64;
const SIG_BLOCK: u64 = 0;
const SIG_UNBLOCK: u64 = 1;
const SIG_SETMASK: u64 = 2;

// cite: bionic prctl.h#PR_GET_DUMPABLE, PR_SET_NAME, PR_GET_NAME, PR_SET_NO_NEW_PRIVS, PR_SET_VMA
const PR_GET_DUMPABLE: u64 = 3;
const PR_SET_DUMPABLE: u64 = 4;
const PR_SET_NAME: u64 = 15;
const PR_GET_NAME: u64 = 16;
const PR_SET_NO_NEW_PRIVS: u64 = 38;
const PR_GET_NO_NEW_PRIVS: u64 = 39;
const PR_SET_VMA: u64 = 0x5356_4d41;
const PR_SET_VMA_ANON_NAME: u64 = 0;
const TASK_COMM_LEN: usize = 16;

// cite: bionic resource.h#RUSAGE_SELF, RUSAGE_CHILDREN, RUSAGE_THREAD, rusage
const RUSAGE_SELF: i32 = 0;
const RUSAGE_CHILDREN: i32 = -1;
const RUSAGE_THREAD: i32 = 1;
const RUSAGE_SIZE: usize = 144;

// cite: bionic utsname.h#new_utsname, __NEW_UTS_LEN
const UTS_FIELD: usize = 65;
// cite: bionic sysinfo.h#sysinfo
const SYSINFO_SIZE: usize = 112;

// cite: bionic membarrier.h#MEMBARRIER_CMD_QUERY, MEMBARRIER_CMD_GLOBAL, MEMBARRIER_CMD_PRIVATE_EXPEDITED, MEMBARRIER_CMD_REGISTER_PRIVATE_EXPEDITED
const MEMBARRIER_CMD_QUERY: u64 = 0;
const MEMBARRIER_CMD_GLOBAL: u64 = 1;
const MEMBARRIER_CMD_PRIVATE_EXPEDITED: u64 = 8;
const MEMBARRIER_CMD_REGISTER_PRIVATE_EXPEDITED: u64 = 16;

// cite: bionic rseq.h#RSEQ_FLAG_UNREGISTER, cpu_id_start, cpu_id
const RSEQ_FLAG_UNREGISTER: u64 = 1;
const RSEQ_MIN_SIZE: u64 = 32;

// cite: bionic ioctls.h#TCGETS, TIOCGWINSZ, FIONREAD, FIONBIO, FIONCLEX, FIOCLEX
const TTY_IOCTL_MASK: u64 = 0xff00;
const TTY_IOCTL_BASE: u64 = 0x5400;
const FIONREAD: u64 = 0x541b;
const FIONBIO: u64 = 0x5421;
const FIONCLEX: u64 = 0x5450;
const FIOCLEX: u64 = 0x5451;

// cite: bionic uio.h#UIO_MAXIOV
const UIO_MAXIOV: u64 = 1024;

type SysResult = Result<u64, u64>;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Descriptor {
    Input,
    Output,
    Error,
    File {
        path: String,
        position: u64,
        readable: bool,
        writable: bool,
        append: bool,
    },
    Directory {
        path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Node {
    File,
    Directory,
    Link(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AltStack {
    base: u64,
    flags: u32,
    size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RseqRegistration {
    address: u64,
    length: u32,
    signature: u32,
}

#[derive(Debug, Clone)]
pub struct BionicSyscalls {
    pub input: Vec<u8>,
    pub input_position: usize,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub files: BTreeMap<String, Vec<u8>>,
    pub links: BTreeMap<String, String>,
    pub directories: BTreeSet<String>,
    pub cwd: String,
    pub pid: u32,
    pub ppid: u32,
    pub tid: u32,
    pub uid: u32,
    pub euid: u32,
    pub gid: u32,
    pub egid: u32,
    pub cpu_count: u32,
    pub total_ram: u64,
    pub nodename: String,
    pub release: String,
    pub version: String,
    pub brk_start: u64,
    pub brk_current: u64,
    pub mmap_base: u64,
    pub mmap_limit: u64,
    pub max_mapping: u64,
    pub realtime_base_ns: u64,
    pub monotonic_base_ns: u64,
    pub elapsed_ns: u64,
    pub clock_tick_ns: u64,
    pub random_counter: u64,
    pub exit_status: Option<i32>,
    pub clear_child_tid: u64,
    pub robust_list: Option<u64>,
    pub thread_name: [u8; TASK_COMM_LEN],
    pub dumpable: u64,
    pub no_new_privs: u64,
    pub signal_mask: u64,
    signal_actions: BTreeMap<u64, [u64; 4]>,
    alt_stack: Option<AltStack>,
    rseq: Option<RseqRegistration>,
    membarrier_registered: bool,
    descriptors: BTreeMap<i32, Descriptor>,
}

impl Default for BionicSyscalls {
    fn default() -> Self {
        Self::new()
    }
}

impl SyscallHandler for BionicSyscalls {
    fn syscall(
        &mut self,
        number: u64,
        registers: &mut Registers,
        memory: &mut AddressSpace,
    ) -> SyscallOutcome {
        let args = [
            registers.read(0),
            registers.read(1),
            registers.read(2),
            registers.read(3),
            registers.read(4),
            registers.read(5),
        ];
        if number == SYS_EXIT || number == SYS_EXIT_GROUP {
            self.exit_status = Some(args[0] as u32 as i32);
            return SyscallOutcome::Stop;
        }
        let value = match self.dispatch(number, args, memory) {
            Ok(value) => value,
            Err(errno) => errno.wrapping_neg(),
        };
        registers.write(0, value);
        SyscallOutcome::Continue
    }
}

impl BionicSyscalls {
    pub fn new() -> Self {
        let realtime_base_ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0);
        let mut descriptors = BTreeMap::new();
        descriptors.insert(0, Descriptor::Input);
        descriptors.insert(1, Descriptor::Output);
        descriptors.insert(2, Descriptor::Error);
        Self {
            input: Vec::new(),
            input_position: 0,
            stdout: Vec::new(),
            stderr: Vec::new(),
            files: BTreeMap::new(),
            links: BTreeMap::new(),
            directories: BTreeSet::new(),
            cwd: "/".to_owned(),
            pid: 1000,
            ppid: 1,
            tid: 1000,
            uid: 10000,
            euid: 10000,
            gid: 10000,
            egid: 10000,
            cpu_count: 1,
            total_ram: 1 << 32,
            nodename: "localhost".to_owned(),
            release: "6.1.0".to_owned(),
            version: "#1 SMP PREEMPT".to_owned(),
            brk_start: 0x0100_0000_0000,
            brk_current: 0x0100_0000_0000,
            mmap_base: 0x0200_0000_0000,
            mmap_limit: 0x8000_0000_0000,
            max_mapping: 256 << 20,
            realtime_base_ns,
            monotonic_base_ns: 0,
            elapsed_ns: 0,
            clock_tick_ns: 1000,
            random_counter: 0,
            exit_status: None,
            clear_child_tid: 0,
            robust_list: None,
            thread_name: [0; TASK_COMM_LEN],
            dumpable: 1,
            no_new_privs: 0,
            signal_mask: 0,
            signal_actions: BTreeMap::new(),
            alt_stack: None,
            rseq: None,
            membarrier_registered: false,
            descriptors,
        }
    }

    fn dispatch(&mut self, number: u64, a: [u64; 6], memory: &mut AddressSpace) -> SysResult {
        match number {
            SYS_READ => self.sys_read(memory, fd_arg(a[0]), a[1], a[2]),
            SYS_WRITE => self.sys_write(memory, fd_arg(a[0]), a[1], a[2]),
            SYS_READV => self.sys_readv(memory, fd_arg(a[0]), a[1], a[2]),
            SYS_WRITEV => self.sys_writev(memory, fd_arg(a[0]), a[1], a[2]),
            SYS_BRK => Ok(self.sys_brk(memory, a[0])),
            SYS_MMAP => self.sys_mmap(memory, a),
            SYS_MUNMAP => sys_munmap(memory, a[0], a[1]),
            SYS_MPROTECT => sys_mprotect(memory, a[0], a[1], a[2]),
            SYS_MREMAP => self.sys_mremap(memory, a),
            SYS_MADVISE => sys_madvise(memory, a[0], a[1], a[2]),
            SYS_CLOCK_GETTIME => self.sys_clock_gettime(memory, a[0], a[1]),
            SYS_GETTIMEOFDAY => self.sys_gettimeofday(memory, a[0], a[1]),
            SYS_CLOCK_NANOSLEEP => self.sys_clock_nanosleep(memory, a[0], a[1], a[2]),
            SYS_NANOSLEEP => self.sys_nanosleep(memory, a[0]),
            SYS_GETRANDOM => self.sys_getrandom(memory, a[0], a[1], a[2]),
            SYS_FUTEX => sys_futex(memory, a),
            SYS_SET_TID_ADDRESS => {
                self.clear_child_tid = a[0];
                Ok(u64::from(self.tid))
            }
            SYS_GETTID => Ok(u64::from(self.tid)),
            SYS_GETPID => Ok(u64::from(self.pid)),
            SYS_GETPPID => Ok(u64::from(self.ppid)),
            SYS_GETUID => Ok(u64::from(self.uid)),
            SYS_GETEUID => Ok(u64::from(self.euid)),
            SYS_GETGID => Ok(u64::from(self.gid)),
            SYS_GETEGID => Ok(u64::from(self.egid)),
            SYS_SCHED_YIELD => Ok(0),
            SYS_RT_SIGACTION => self.sys_rt_sigaction(memory, a[0], a[1], a[2], a[3]),
            SYS_RT_SIGPROCMASK => self.sys_rt_sigprocmask(memory, a[0], a[1], a[2], a[3]),
            SYS_RT_SIGALTSTACK => self.sys_sigaltstack(memory, a[0], a[1]),
            SYS_SET_ROBUST_LIST => self.sys_set_robust_list(a[0], a[1]),
            SYS_PRCTL => self.sys_prctl(memory, a),
            SYS_SCHED_GETAFFINITY => self.sys_sched_getaffinity(memory, a[0], a[1], a[2]),
            SYS_GETRUSAGE => self.sys_getrusage(memory, a[0], a[1]),
            SYS_UNAME => self.sys_uname(memory, a[0]),
            SYS_SYSINFO => self.sys_sysinfo(memory, a[0]),
            SYS_MEMBARRIER => self.sys_membarrier(a[0], a[1]),
            SYS_RSEQ => self.sys_rseq(memory, a[0], a[1], a[2], a[3]),
            SYS_OPENAT => self.sys_openat(memory, fd_arg(a[0]), a[1], a[2]),
            SYS_CLOSE => self.sys_close(fd_arg(a[0])),
            SYS_FSTAT => self.sys_fstat(memory, fd_arg(a[0]), a[1]),
            SYS_NEWFSTATAT => self.sys_newfstatat(memory, fd_arg(a[0]), a[1], a[2], a[3]),
            SYS_LSEEK => self.sys_lseek(fd_arg(a[0]), a[1], a[2]),
            SYS_READLINKAT => self.sys_readlinkat(memory, fd_arg(a[0]), a[1], a[2], a[3]),
            SYS_FACCESSAT => self.sys_faccessat(memory, fd_arg(a[0]), a[1], a[2]),
            SYS_IOCTL => self.sys_ioctl(memory, fd_arg(a[0]), a[1], a[2]),
            SYS_GETCWD => self.sys_getcwd(memory, a[0], a[1]),
            _ => missing(number, "is not implemented"),
        }
    }

    fn sys_read(
        &mut self,
        memory: &mut AddressSpace,
        fd: i32,
        buffer: u64,
        count: u64,
    ) -> SysResult {
        let saved = self.snapshot(fd);
        let data = self.read_descriptor(fd, count)?;
        if copy_out(memory, buffer, &data).is_err() {
            self.restore(fd, saved);
            return Err(EFAULT);
        }
        Ok(data.len() as u64)
    }

    fn sys_write(
        &mut self,
        memory: &mut AddressSpace,
        fd: i32,
        buffer: u64,
        count: u64,
    ) -> SysResult {
        self.check_writable_descriptor(fd)?;
        let data = copy_in(memory, buffer, count.min(MAX_RW_COUNT))?;
        self.write_descriptor(fd, &data)
    }

    fn sys_readv(&mut self, memory: &mut AddressSpace, fd: i32, iov: u64, count: u64) -> SysResult {
        let vectors = read_iovecs(memory, iov, count)?;
        let total = vectors
            .iter()
            .try_fold(0u64, |sum, (_, length)| sum.checked_add(*length))
            .ok_or(EINVAL)?;
        let saved = self.snapshot(fd);
        let data = self.read_descriptor(fd, total)?;
        let mut offset = 0usize;
        for (base, length) in vectors {
            if offset >= data.len() {
                break;
            }
            let end = data.len().min(offset + length as usize);
            if copy_out(memory, base, &data[offset..end]).is_err() {
                self.restore(fd, saved);
                return Err(EFAULT);
            }
            offset = end;
        }
        Ok(data.len() as u64)
    }

    fn sys_writev(
        &mut self,
        memory: &mut AddressSpace,
        fd: i32,
        iov: u64,
        count: u64,
    ) -> SysResult {
        self.check_writable_descriptor(fd)?;
        let vectors = read_iovecs(memory, iov, count)?;
        let mut data = Vec::new();
        for (base, length) in vectors {
            let remaining = MAX_RW_COUNT - data.len() as u64;
            data.extend(copy_in(memory, base, length.min(remaining))?);
        }
        self.write_descriptor(fd, &data)
    }

    fn snapshot(&self, fd: i32) -> (usize, Option<Descriptor>) {
        (self.input_position, self.descriptors.get(&fd).cloned())
    }

    fn restore(&mut self, fd: i32, saved: (usize, Option<Descriptor>)) {
        self.input_position = saved.0;
        if let Some(descriptor) = saved.1 {
            self.descriptors.insert(fd, descriptor);
        }
    }

    fn read_descriptor(&mut self, fd: i32, count: u64) -> Result<Vec<u8>, u64> {
        let count = count.min(MAX_RW_COUNT) as usize;
        match self.descriptors.get_mut(&fd) {
            Some(Descriptor::Input) => {
                let start = self.input_position.min(self.input.len());
                let end = start.saturating_add(count).min(self.input.len());
                self.input_position = end;
                Ok(self.input[start..end].to_vec())
            }
            Some(Descriptor::File {
                path,
                position,
                readable: true,
                ..
            }) => {
                let data = self.files.get(path.as_str()).map_or(&[][..], Vec::as_slice);
                let start = (*position).min(data.len() as u64) as usize;
                let end = start.saturating_add(count).min(data.len());
                *position += (end - start) as u64;
                Ok(data[start..end].to_vec())
            }
            Some(Descriptor::Directory { .. }) => Err(EISDIR),
            Some(_) | None => Err(EBADF),
        }
    }

    fn check_writable_descriptor(&self, fd: i32) -> Result<(), u64> {
        match self.descriptors.get(&fd) {
            Some(Descriptor::Output | Descriptor::Error) => Ok(()),
            Some(Descriptor::File { writable: true, .. }) => Ok(()),
            Some(_) | None => Err(EBADF),
        }
    }

    fn write_descriptor(&mut self, fd: i32, bytes: &[u8]) -> SysResult {
        match self.descriptors.get_mut(&fd) {
            Some(Descriptor::Output) => self.stdout.extend_from_slice(bytes),
            Some(Descriptor::Error) => self.stderr.extend_from_slice(bytes),
            Some(Descriptor::File {
                path,
                position,
                writable: true,
                append,
                ..
            }) => {
                let data = self.files.entry(path.clone()).or_default();
                if *append {
                    *position = data.len() as u64;
                }
                let end = position.checked_add(bytes.len() as u64).ok_or(EFBIG)?;
                if end > self.max_mapping {
                    return Err(EFBIG);
                }
                let start = *position as usize;
                let end = end as usize;
                if data.len() < end {
                    data.resize(end, 0);
                }
                data[start..end].copy_from_slice(bytes);
                *position = end as u64;
            }
            Some(_) | None => return Err(EBADF),
        }
        Ok(bytes.len() as u64)
    }

    fn sys_brk(&mut self, memory: &mut AddressSpace, requested: u64) -> u64 {
        if requested < self.brk_start {
            return self.brk_current;
        }
        let (Some(old_top), Some(new_top)) = (page_up(self.brk_current), page_up(requested)) else {
            return self.brk_current;
        };
        if new_top > old_top {
            if !range_is_free(memory, old_top, new_top) {
                return self.brk_current;
            }
            if memory
                .map(
                    old_top,
                    new_top - old_top,
                    Permissions::READ_WRITE,
                    "[heap]",
                )
                .is_err()
            {
                return self.brk_current;
            }
        } else if new_top < old_top {
            unmap_range(memory, new_top, old_top);
        }
        self.brk_current = requested;
        requested
    }

    fn sys_mmap(&mut self, memory: &mut AddressSpace, a: [u64; 6]) -> SysResult {
        let [address, length, prot, flags, fd, offset] = a;
        if length == 0 || offset % PAGE_SIZE != 0 {
            return Err(EINVAL);
        }
        let kind = flags & MAP_TYPE;
        if kind != MAP_SHARED && kind != MAP_PRIVATE && kind != MAP_SHARED_VALIDATE {
            return Err(EINVAL);
        }
        let size = page_up(length).ok_or(ENOMEM)?;
        if size > self.max_mapping {
            return missing(
                SYS_MMAP,
                &format!(
                    "mapping of {size:#x} bytes exceeds the backed limit {:#x}",
                    self.max_mapping
                ),
            );
        }
        let permissions = Permissions::from_flags(prot as u32);
        let contents = if flags & MAP_ANONYMOUS != 0 {
            None
        } else {
            Some(self.file_mapping_contents(fd_arg(fd), kind, prot, offset, size)?)
        };
        let fixed = flags & (MAP_FIXED | MAP_FIXED_NOREPLACE) != 0;
        let base = if fixed {
            if address % PAGE_SIZE != 0 {
                return Err(EINVAL);
            }
            let end = address.checked_add(size).ok_or(ENOMEM)?;
            if flags & MAP_FIXED_NOREPLACE != 0 && !range_is_free(memory, address, end) {
                return Err(EEXIST);
            }
            unmap_range(memory, address, end);
            address
        } else if self.hint_is_usable(memory, address, size) {
            address
        } else {
            self.find_gap(memory, size).ok_or(ENOMEM)?
        };
        let placed = match contents {
            Some((data, name)) => install(memory, base, &data, permissions, &name),
            None => memory.map(base, size, permissions, "[anon]").is_ok(),
        };
        if !placed {
            return Err(ENOMEM);
        }
        Ok(base)
    }

    fn file_mapping_contents(
        &self,
        fd: i32,
        kind: u64,
        prot: u64,
        offset: u64,
        size: u64,
    ) -> Result<(Vec<u8>, String), u64> {
        match self.descriptors.get(&fd) {
            Some(Descriptor::File {
                path,
                readable,
                writable,
                ..
            }) => {
                if !readable {
                    return Err(EACCES);
                }
                if kind != MAP_PRIVATE && prot & PROT_WRITE != 0 {
                    if !writable {
                        return Err(EACCES);
                    }
                    missing(
                        SYS_MMAP,
                        "writable MAP_SHARED file mapping has no write back",
                    )?;
                }
                let data = self.files.get(path.as_str()).map_or(&[][..], Vec::as_slice);
                let mut contents = vec![0u8; size as usize];
                let start = offset.min(data.len() as u64) as usize;
                let end = data.len().min(start + size as usize);
                contents[..end - start].copy_from_slice(&data[start..end]);
                Ok((contents, path.clone()))
            }
            Some(_) => Err(ENODEV),
            None => Err(EBADF),
        }
    }

    fn hint_is_usable(&self, memory: &AddressSpace, address: u64, size: u64) -> bool {
        if address == 0 || address % PAGE_SIZE != 0 {
            return false;
        }
        match address.checked_add(size) {
            Some(end) => end <= self.mmap_limit && range_is_free(memory, address, end),
            None => false,
        }
    }

    fn find_gap(&self, memory: &AddressSpace, size: u64) -> Option<u64> {
        let mut candidate = self.mmap_base;
        for region in memory.regions() {
            let candidate_end = candidate.checked_add(size)?;
            if region.end() <= candidate {
                continue;
            }
            if region.base >= candidate_end {
                break;
            }
            candidate = page_up(region.end())?;
        }
        let end = candidate.checked_add(size)?;
        if end <= self.mmap_limit {
            Some(candidate)
        } else {
            None
        }
    }

    fn sys_mremap(&mut self, memory: &mut AddressSpace, a: [u64; 6]) -> SysResult {
        let [old, old_length, new_length, flags, _, _] = a;
        if old % PAGE_SIZE != 0 || flags & !(MREMAP_MAYMOVE | MREMAP_FIXED) != 0 {
            return Err(EINVAL);
        }
        if flags & MREMAP_FIXED != 0 && flags & MREMAP_MAYMOVE == 0 {
            return Err(EINVAL);
        }
        if flags & MREMAP_FIXED != 0 {
            return missing(SYS_MREMAP, "MREMAP_FIXED is not implemented");
        }
        if old_length == 0 {
            return missing(
                SYS_MREMAP,
                "duplicating a mapping with old_size 0 is not implemented",
            );
        }
        let old_size = page_up(old_length).ok_or(EINVAL)?;
        let new_size = page_up(new_length).ok_or(EINVAL)?;
        if new_size == 0 {
            return Err(EINVAL);
        }
        let old_end = old.checked_add(old_size).ok_or(EINVAL)?;
        if !range_is_mapped(memory, old, old_end) {
            return Err(EFAULT);
        }
        if new_size <= old_size {
            unmap_range(memory, old + new_size, old_end);
            return Ok(old);
        }
        if new_size > self.max_mapping {
            return missing(
                SYS_MREMAP,
                &format!(
                    "mapping of {new_size:#x} bytes exceeds the backed limit {:#x}",
                    self.max_mapping
                ),
            );
        }
        let Some(first) = memory.find(old).cloned() else {
            return Err(EFAULT);
        };
        let Some(last) = memory.find(old_end - 1).cloned() else {
            return Err(EFAULT);
        };
        let grown_end = old.checked_add(new_size).ok_or(ENOMEM)?;
        if grown_end <= self.mmap_limit && range_is_free(memory, old_end, grown_end) {
            let tail = vec![0u8; (grown_end - old_end) as usize];
            if install(memory, old_end, &tail, last.permissions, &last.name) {
                return Ok(old);
            }
            return Err(ENOMEM);
        }
        if flags & MREMAP_MAYMOVE == 0 {
            return Err(ENOMEM);
        }
        let target = self.find_gap(memory, new_size).ok_or(ENOMEM)?;
        let mut data = range_bytes(memory, old, old_end);
        data.resize(new_size as usize, 0);
        if !install(memory, target, &data, first.permissions, &first.name) {
            return Err(ENOMEM);
        }
        unmap_range(memory, old, old_end);
        Ok(target)
    }

    fn clock_value(&self, clock: u64) -> Result<u64, u64> {
        match clock {
            CLOCK_REALTIME | CLOCK_REALTIME_COARSE | CLOCK_TAI => {
                Ok(self.realtime_base_ns.saturating_add(self.elapsed_ns))
            }
            CLOCK_MONOTONIC | CLOCK_MONOTONIC_RAW | CLOCK_MONOTONIC_COARSE | CLOCK_BOOTTIME => {
                Ok(self.monotonic_base_ns.saturating_add(self.elapsed_ns))
            }
            CLOCK_PROCESS_CPUTIME_ID | CLOCK_THREAD_CPUTIME_ID => Ok(self.elapsed_ns),
            _ if (clock as u32 as i32) < 0 => {
                missing(SYS_CLOCK_GETTIME, &format!("dynamic cpu clock {clock:#x}"))
            }
            _ => Err(EINVAL),
        }
    }

    fn advance_clock(&mut self) {
        self.elapsed_ns = self.elapsed_ns.saturating_add(self.clock_tick_ns);
    }

    fn sys_clock_gettime(
        &mut self,
        memory: &mut AddressSpace,
        clock: u64,
        timespec: u64,
    ) -> SysResult {
        self.clock_value(clock)?;
        self.advance_clock();
        let now = self.clock_value(clock)?;
        write_timespec(memory, timespec, now)?;
        Ok(0)
    }

    fn sys_gettimeofday(
        &mut self,
        memory: &mut AddressSpace,
        timeval: u64,
        timezone: u64,
    ) -> SysResult {
        self.advance_clock();
        let now = self.clock_value(CLOCK_REALTIME)?;
        if timeval != 0 {
            write_u64(memory, timeval, now / NANOS_PER_SECOND)?;
            write_u64(memory, timeval + 8, (now % NANOS_PER_SECOND) / 1000)?;
        }
        if timezone != 0 {
            copy_out(memory, timezone, &[0u8; 8])?;
        }
        Ok(0)
    }

    fn sys_clock_nanosleep(
        &mut self,
        memory: &mut AddressSpace,
        clock: u64,
        flags: u64,
        request: u64,
    ) -> SysResult {
        if clock == CLOCK_THREAD_CPUTIME_ID {
            return Err(EINVAL);
        }
        let current = self.clock_value(clock)?;
        let duration = read_timespec(memory, request)?;
        if flags & TIMER_ABSTIME != 0 {
            let wait = duration.saturating_sub(current);
            self.elapsed_ns = self.elapsed_ns.saturating_add(wait);
        } else {
            self.elapsed_ns = self.elapsed_ns.saturating_add(duration);
        }
        Ok(0)
    }

    fn sys_nanosleep(&mut self, memory: &mut AddressSpace, request: u64) -> SysResult {
        let duration = read_timespec(memory, request)?;
        self.elapsed_ns = self.elapsed_ns.saturating_add(duration);
        Ok(0)
    }

    fn sys_getrandom(
        &mut self,
        memory: &mut AddressSpace,
        buffer: u64,
        length: u64,
        flags: u64,
    ) -> SysResult {
        if flags & !GRND_FLAGS != 0 {
            return Err(EINVAL);
        }
        let length = length.min(MAX_GETRANDOM);
        let mut bytes = Vec::with_capacity(length as usize);
        let mut counter = self.random_counter;
        for _ in 0..length {
            bytes.push(counter as u8);
            counter = counter.wrapping_add(1);
        }
        copy_out(memory, buffer, &bytes)?;
        self.random_counter = counter;
        Ok(length)
    }

    fn sys_rt_sigaction(
        &mut self,
        memory: &mut AddressSpace,
        signal: u64,
        action: u64,
        old_action: u64,
        set_size: u64,
    ) -> SysResult {
        if set_size != SIGSET_SIZE || signal == 0 || signal > SIGNAL_COUNT {
            return Err(EINVAL);
        }
        if action != 0 && (signal == SIGKILL || signal == SIGSTOP) {
            return Err(EINVAL);
        }
        let previous = self.signal_actions.get(&signal).copied().unwrap_or([0; 4]);
        let next = if action != 0 {
            let bytes = copy_in(memory, action, SIGACTION_SIZE)?;
            let mut fields = [0u64; 4];
            for (index, field) in fields.iter_mut().enumerate() {
                *field = le_u64(&bytes[index * 8..index * 8 + 8]);
            }
            Some(fields)
        } else {
            None
        };
        if old_action != 0 {
            let bytes: Vec<u8> = previous
                .iter()
                .flat_map(|field| field.to_le_bytes())
                .collect();
            copy_out(memory, old_action, &bytes)?;
        }
        if let Some(fields) = next {
            self.signal_actions.insert(signal, fields);
        }
        Ok(0)
    }

    fn sys_rt_sigprocmask(
        &mut self,
        memory: &mut AddressSpace,
        how: u64,
        set: u64,
        old_set: u64,
        set_size: u64,
    ) -> SysResult {
        if set_size != SIGSET_SIZE {
            return Err(EINVAL);
        }
        let previous = self.signal_mask;
        let next = if set != 0 {
            let requested = read_u64(memory, set)?;
            let mask = match how {
                SIG_BLOCK => previous | requested,
                SIG_UNBLOCK => previous & !requested,
                SIG_SETMASK => requested,
                _ => return Err(EINVAL),
            };
            Some(mask & !(signal_bit(SIGKILL) | signal_bit(SIGSTOP)))
        } else {
            None
        };
        if old_set != 0 {
            write_u64(memory, old_set, previous)?;
        }
        if let Some(mask) = next {
            self.signal_mask = mask;
        }
        Ok(0)
    }

    fn sys_sigaltstack(
        &mut self,
        memory: &mut AddressSpace,
        stack: u64,
        old_stack: u64,
    ) -> SysResult {
        let previous = self.alt_stack.unwrap_or(AltStack {
            base: 0,
            flags: SS_DISABLE,
            size: 0,
        });
        let next = if stack != 0 {
            let bytes = copy_in(memory, stack, 24)?;
            let base = le_u64(&bytes[0..8]);
            let flags = le_u64(&bytes[8..16]) as u32;
            let size = le_u64(&bytes[16..24]);
            let mode = flags & !SS_AUTODISARM;
            if mode == SS_DISABLE {
                Some(None)
            } else if mode == 0 || mode == SS_ONSTACK {
                if size < MINSIGSTKSZ {
                    return Err(ENOMEM);
                }
                Some(Some(AltStack {
                    base,
                    flags: flags & SS_AUTODISARM,
                    size,
                }))
            } else {
                return Err(EINVAL);
            }
        } else {
            None
        };
        if old_stack != 0 {
            let mut bytes = Vec::with_capacity(24);
            bytes.extend_from_slice(&previous.base.to_le_bytes());
            bytes.extend_from_slice(&u64::from(previous.flags).to_le_bytes());
            bytes.extend_from_slice(&previous.size.to_le_bytes());
            copy_out(memory, old_stack, &bytes)?;
        }
        if let Some(stack) = next {
            self.alt_stack = stack;
        }
        Ok(0)
    }

    fn sys_set_robust_list(&mut self, head: u64, length: u64) -> SysResult {
        if length != ROBUST_LIST_HEAD_SIZE {
            return Err(EINVAL);
        }
        self.robust_list = Some(head);
        Ok(0)
    }

    fn sys_prctl(&mut self, memory: &mut AddressSpace, a: [u64; 6]) -> SysResult {
        let [option, arg2, arg3, arg4, arg5, _] = a;
        match option {
            PR_GET_DUMPABLE => Ok(self.dumpable),
            PR_SET_DUMPABLE => {
                if arg2 > 1 {
                    return Err(EINVAL);
                }
                self.dumpable = arg2;
                Ok(0)
            }
            PR_SET_NAME => {
                let name = memory
                    .read_c_string(arg2, TASK_COMM_LEN - 1)
                    .map_err(|_| EFAULT)?;
                self.thread_name = [0; TASK_COMM_LEN];
                self.thread_name[..name.len()].copy_from_slice(&name);
                Ok(0)
            }
            PR_GET_NAME => {
                copy_out(memory, arg2, &self.thread_name)?;
                Ok(0)
            }
            PR_SET_NO_NEW_PRIVS => {
                if arg2 != 1 || arg3 != 0 || arg4 != 0 || arg5 != 0 {
                    return Err(EINVAL);
                }
                self.no_new_privs = 1;
                Ok(0)
            }
            PR_GET_NO_NEW_PRIVS => Ok(self.no_new_privs),
            PR_SET_VMA => {
                if arg2 != PR_SET_VMA_ANON_NAME {
                    return Err(EINVAL);
                }
                name_anonymous_range(memory, arg3, arg4, arg5)
            }
            _ => missing(SYS_PRCTL, &format!("option {option:#x}")),
        }
    }

    fn sys_sched_getaffinity(
        &mut self,
        memory: &mut AddressSpace,
        pid: u64,
        length: u64,
        mask: u64,
    ) -> SysResult {
        let pid = pid as u32;
        if pid != 0 && pid != self.pid && pid != self.tid {
            return Err(ESRCH);
        }
        if length < 8 || length % 8 != 0 {
            return Err(EINVAL);
        }
        let cpus = self.cpu_count.clamp(1, 64);
        let bits = if cpus == 64 {
            u64::MAX
        } else {
            (1u64 << cpus) - 1
        };
        write_u64(memory, mask, bits)?;
        Ok(8)
    }

    fn sys_getrusage(&mut self, memory: &mut AddressSpace, who: u64, usage: u64) -> SysResult {
        let who = who as u32 as i32;
        let cpu_ns = match who {
            RUSAGE_SELF | RUSAGE_THREAD => self.elapsed_ns,
            RUSAGE_CHILDREN => 0,
            _ => return Err(EINVAL),
        };
        let mut bytes = [0u8; RUSAGE_SIZE];
        bytes[0..8].copy_from_slice(&(cpu_ns / NANOS_PER_SECOND).to_le_bytes());
        bytes[8..16].copy_from_slice(&((cpu_ns % NANOS_PER_SECOND) / 1000).to_le_bytes());
        if who != RUSAGE_CHILDREN {
            bytes[32..40].copy_from_slice(&(memory.total_size() / 1024).to_le_bytes());
        }
        copy_out(memory, usage, &bytes)?;
        Ok(0)
    }

    fn sys_uname(&mut self, memory: &mut AddressSpace, buffer: u64) -> SysResult {
        let fields = [
            "Linux",
            self.nodename.as_str(),
            self.release.as_str(),
            self.version.as_str(),
            "aarch64",
            "(none)",
        ];
        let mut bytes = vec![0u8; UTS_FIELD * fields.len()];
        for (index, field) in fields.iter().enumerate() {
            let length = field.len().min(UTS_FIELD - 1);
            let start = index * UTS_FIELD;
            bytes[start..start + length].copy_from_slice(&field.as_bytes()[..length]);
        }
        copy_out(memory, buffer, &bytes)?;
        Ok(0)
    }

    fn sys_sysinfo(&mut self, memory: &mut AddressSpace, buffer: u64) -> SysResult {
        let uptime = self.clock_value(CLOCK_BOOTTIME)? / NANOS_PER_SECOND;
        let free = self.total_ram.saturating_sub(memory.total_size());
        let mut bytes = [0u8; SYSINFO_SIZE];
        bytes[0..8].copy_from_slice(&uptime.to_le_bytes());
        bytes[32..40].copy_from_slice(&self.total_ram.to_le_bytes());
        bytes[40..48].copy_from_slice(&free.to_le_bytes());
        bytes[80..82].copy_from_slice(&1u16.to_le_bytes());
        bytes[104..108].copy_from_slice(&1u32.to_le_bytes());
        copy_out(memory, buffer, &bytes)?;
        Ok(0)
    }

    fn sys_membarrier(&mut self, command: u64, flags: u64) -> SysResult {
        if flags != 0 {
            return Err(EINVAL);
        }
        match command {
            MEMBARRIER_CMD_QUERY => Ok(MEMBARRIER_CMD_GLOBAL
                | MEMBARRIER_CMD_PRIVATE_EXPEDITED
                | MEMBARRIER_CMD_REGISTER_PRIVATE_EXPEDITED),
            MEMBARRIER_CMD_GLOBAL => Ok(0),
            MEMBARRIER_CMD_REGISTER_PRIVATE_EXPEDITED => {
                self.membarrier_registered = true;
                Ok(0)
            }
            MEMBARRIER_CMD_PRIVATE_EXPEDITED => {
                if self.membarrier_registered {
                    Ok(0)
                } else {
                    Err(EPERM)
                }
            }
            _ => missing(SYS_MEMBARRIER, &format!("command {command:#x}")),
        }
    }

    fn sys_rseq(
        &mut self,
        memory: &mut AddressSpace,
        address: u64,
        length: u64,
        flags: u64,
        signature: u64,
    ) -> SysResult {
        let length = length as u32;
        let signature = signature as u32;
        if flags == RSEQ_FLAG_UNREGISTER {
            let Some(current) = self.rseq else {
                return Err(EINVAL);
            };
            if current.address != address || current.length != length {
                return Err(EINVAL);
            }
            if current.signature != signature {
                return Err(EPERM);
            }
            self.rseq = None;
            return Ok(0);
        }
        if flags != 0 {
            return Err(EINVAL);
        }
        if let Some(current) = self.rseq {
            if current.address != address || current.length != length {
                return Err(EINVAL);
            }
            if current.signature != signature {
                return Err(EPERM);
            }
            return Err(EBUSY);
        }
        if address % RSEQ_MIN_SIZE != 0 || u64::from(length) < RSEQ_MIN_SIZE {
            return Err(EINVAL);
        }
        copy_out(memory, address, &[0u8; 8])?;
        self.rseq = Some(RseqRegistration {
            address,
            length,
            signature,
        });
        Ok(0)
    }

    fn lookup(&self, path: &str) -> Option<Node> {
        if let Some(target) = self.links.get(path) {
            return Some(Node::Link(target.clone()));
        }
        if self.files.contains_key(path) {
            return Some(Node::File);
        }
        if path == "/" || self.directories.contains(path) {
            return Some(Node::Directory);
        }
        let prefix = format!("{path}/");
        let has_children = self
            .files
            .keys()
            .chain(self.links.keys())
            .chain(self.directories.iter())
            .any(|key| key.starts_with(&prefix));
        if has_children {
            Some(Node::Directory)
        } else {
            None
        }
    }

    fn resolve(&self, path: &str, follow: bool) -> Result<(String, Node), u64> {
        let mut current = path.to_owned();
        for _ in 0..=SYMLINK_LIMIT {
            match self.lookup(&current).ok_or(ENOENT)? {
                Node::Link(target) if follow => current = normalize(parent(&current), &target),
                node => return Ok((current, node)),
            }
        }
        Err(ELOOP)
    }

    fn guest_path(&self, memory: &AddressSpace, dirfd: i32, address: u64) -> Result<String, u64> {
        let path = read_path(memory, address)?;
        self.join_dirfd(dirfd, &path)
    }

    fn join_dirfd(&self, dirfd: i32, path: &str) -> Result<String, u64> {
        if path.is_empty() {
            return Err(ENOENT);
        }
        if path.starts_with('/') {
            return Ok(normalize("/", path));
        }
        if dirfd == AT_FDCWD {
            return Ok(normalize(&self.cwd, path));
        }
        match self.descriptors.get(&dirfd) {
            Some(Descriptor::Directory { path: base }) => Ok(normalize(base, path)),
            Some(_) => Err(ENOTDIR),
            None => Err(EBADF),
        }
    }

    fn lowest_free_descriptor(&self) -> i32 {
        let mut fd = 0;
        while self.descriptors.contains_key(&fd) {
            fd += 1;
        }
        fd
    }

    fn sys_openat(
        &mut self,
        memory: &mut AddressSpace,
        dirfd: i32,
        address: u64,
        flags: u64,
    ) -> SysResult {
        let path = self.guest_path(memory, dirfd, address)?;
        let access = flags & O_ACCMODE;
        let writable = access == O_WRONLY || access == O_RDWR;
        let descriptor = match self.resolve(&path, true) {
            Ok((resolved, Node::Directory)) => {
                if access != O_RDONLY || flags & O_CREAT != 0 {
                    return Err(EISDIR);
                }
                Descriptor::Directory { path: resolved }
            }
            Ok((resolved, _)) => {
                if flags & O_CREAT != 0 && flags & O_EXCL != 0 {
                    return Err(EEXIST);
                }
                if flags & O_DIRECTORY != 0 {
                    return Err(ENOTDIR);
                }
                if writable && flags & O_TRUNC != 0 {
                    self.files.insert(resolved.clone(), Vec::new());
                }
                file_descriptor(resolved, access, flags)
            }
            Err(ENOENT) if flags & O_CREAT != 0 => {
                if flags & O_DIRECTORY != 0 {
                    return Err(EINVAL);
                }
                match self.lookup(parent(&path)) {
                    Some(Node::Directory) => {}
                    Some(_) => return Err(ENOTDIR),
                    None => return Err(ENOENT),
                }
                self.files.insert(path.clone(), Vec::new());
                file_descriptor(path, access, flags)
            }
            Err(errno) => return Err(errno),
        };
        let fd = self.lowest_free_descriptor();
        self.descriptors.insert(fd, descriptor);
        Ok(fd as u64)
    }

    fn sys_close(&mut self, fd: i32) -> SysResult {
        match self.descriptors.remove(&fd) {
            Some(_) => Ok(0),
            None => Err(EBADF),
        }
    }

    fn descriptor_stat(&self, fd: i32) -> Result<[u8; STAT_SIZE], u64> {
        match self.descriptors.get(&fd) {
            Some(Descriptor::Input | Descriptor::Output | Descriptor::Error) => {
                Ok(self.stat_bytes(S_IFIFO | 0o600, 1, 0, fd as u64 + 1))
            }
            Some(Descriptor::File { path, .. }) => Ok(self.node_stat(path, &Node::File)),
            Some(Descriptor::Directory { path }) => Ok(self.node_stat(path, &Node::Directory)),
            None => Err(EBADF),
        }
    }

    fn node_stat(&self, path: &str, node: &Node) -> [u8; STAT_SIZE] {
        let inode = path_inode(path);
        match node {
            Node::File => {
                let size = self.files.get(path).map_or(0, Vec::len) as u64;
                self.stat_bytes(S_IFREG | 0o644, 1, size, inode)
            }
            Node::Directory => self.stat_bytes(S_IFDIR | 0o755, 2, PAGE_SIZE, inode),
            Node::Link(target) => self.stat_bytes(S_IFLNK | 0o777, 1, target.len() as u64, inode),
        }
    }

    fn stat_bytes(&self, mode: u32, links: u32, size: u64, inode: u64) -> [u8; STAT_SIZE] {
        let seconds = self.realtime_base_ns / NANOS_PER_SECOND;
        let nanos = self.realtime_base_ns % NANOS_PER_SECOND;
        let mut bytes = [0u8; STAT_SIZE];
        bytes[0..8].copy_from_slice(&STAT_DEVICE.to_le_bytes());
        bytes[8..16].copy_from_slice(&inode.to_le_bytes());
        bytes[16..20].copy_from_slice(&mode.to_le_bytes());
        bytes[20..24].copy_from_slice(&links.to_le_bytes());
        bytes[24..28].copy_from_slice(&self.uid.to_le_bytes());
        bytes[28..32].copy_from_slice(&self.gid.to_le_bytes());
        bytes[48..56].copy_from_slice(&size.to_le_bytes());
        bytes[56..60].copy_from_slice(&(PAGE_SIZE as u32).to_le_bytes());
        bytes[64..72].copy_from_slice(&size.div_ceil(512).to_le_bytes());
        for time_offset in [72, 88, 104] {
            bytes[time_offset..time_offset + 8].copy_from_slice(&seconds.to_le_bytes());
            bytes[time_offset + 8..time_offset + 16].copy_from_slice(&nanos.to_le_bytes());
        }
        bytes
    }

    fn sys_fstat(&mut self, memory: &mut AddressSpace, fd: i32, buffer: u64) -> SysResult {
        let bytes = self.descriptor_stat(fd)?;
        copy_out(memory, buffer, &bytes)?;
        Ok(0)
    }

    fn sys_newfstatat(
        &mut self,
        memory: &mut AddressSpace,
        dirfd: i32,
        address: u64,
        buffer: u64,
        flags: u64,
    ) -> SysResult {
        if flags & !(AT_SYMLINK_NOFOLLOW | AT_NO_AUTOMOUNT | AT_EMPTY_PATH) != 0 {
            return Err(EINVAL);
        }
        let path = if address == 0 && flags & AT_EMPTY_PATH != 0 {
            String::new()
        } else {
            read_path(memory, address)?
        };
        let bytes = if path.is_empty() && flags & AT_EMPTY_PATH != 0 {
            if dirfd == AT_FDCWD {
                let (resolved, node) = self.resolve(&self.cwd, true)?;
                self.node_stat(&resolved, &node)
            } else {
                self.descriptor_stat(dirfd)?
            }
        } else {
            let joined = self.join_dirfd(dirfd, &path)?;
            let (resolved, node) = self.resolve(&joined, flags & AT_SYMLINK_NOFOLLOW == 0)?;
            self.node_stat(&resolved, &node)
        };
        copy_out(memory, buffer, &bytes)?;
        Ok(0)
    }

    fn sys_lseek(&mut self, fd: i32, offset: u64, whence: u64) -> SysResult {
        let file_length = |files: &BTreeMap<String, Vec<u8>>, path: &str| {
            files.get(path).map_or(0, Vec::len) as i64
        };
        match self.descriptors.get_mut(&fd) {
            Some(Descriptor::File { path, position, .. }) => {
                let origin = match whence {
                    SEEK_SET => 0,
                    SEEK_CUR => *position as i64,
                    SEEK_END => file_length(&self.files, path),
                    _ => return missing(SYS_LSEEK, &format!("whence {whence}")),
                };
                let target = origin.checked_add(offset as i64).ok_or(EINVAL)?;
                if target < 0 {
                    return Err(EINVAL);
                }
                *position = target as u64;
                Ok(target as u64)
            }
            Some(Descriptor::Directory { .. }) => {
                if whence == SEEK_SET && offset == 0 {
                    Ok(0)
                } else {
                    Err(EINVAL)
                }
            }
            Some(_) => Err(ESPIPE),
            None => Err(EBADF),
        }
    }

    fn sys_readlinkat(
        &mut self,
        memory: &mut AddressSpace,
        dirfd: i32,
        address: u64,
        buffer: u64,
        size: u64,
    ) -> SysResult {
        if (size as u32 as i32) <= 0 {
            return Err(EINVAL);
        }
        let path = self.guest_path(memory, dirfd, address)?;
        match self.resolve(&path, false)? {
            (_, Node::Link(target)) => {
                let length = target.len().min(size as usize);
                copy_out(memory, buffer, &target.as_bytes()[..length])?;
                Ok(length as u64)
            }
            _ => Err(EINVAL),
        }
    }

    fn sys_faccessat(
        &mut self,
        memory: &mut AddressSpace,
        dirfd: i32,
        address: u64,
        mode: u64,
    ) -> SysResult {
        if mode & !7 != 0 {
            return Err(EINVAL);
        }
        let path = self.guest_path(memory, dirfd, address)?;
        let (_, node) = self.resolve(&path, true)?;
        let granted = match node {
            Node::Directory => 7,
            _ => 6,
        };
        if mode & !granted != 0 {
            return Err(EACCES);
        }
        Ok(0)
    }

    fn sys_ioctl(
        &mut self,
        memory: &mut AddressSpace,
        fd: i32,
        request: u64,
        argument: u64,
    ) -> SysResult {
        let request = request & 0xffff_ffff;
        let remaining = match self.descriptors.get(&fd) {
            None => return Err(EBADF),
            Some(Descriptor::Input) => self.input.len().saturating_sub(self.input_position) as u64,
            Some(Descriptor::File { path, position, .. }) => {
                let length = self.files.get(path.as_str()).map_or(0, Vec::len) as u64;
                length.saturating_sub(*position)
            }
            Some(_) => 0,
        };
        match request {
            FIONREAD => {
                copy_out(
                    memory,
                    argument,
                    &(remaining.min(i32::MAX as u64) as u32).to_le_bytes(),
                )?;
                Ok(0)
            }
            FIONBIO => {
                copy_in(memory, argument, 4)?;
                Ok(0)
            }
            FIOCLEX | FIONCLEX => Ok(0),
            _ if request & TTY_IOCTL_MASK == TTY_IOCTL_BASE => Err(ENOTTY),
            _ => missing(SYS_IOCTL, &format!("request {request:#x} on fd {fd}")),
        }
    }

    fn sys_getcwd(&mut self, memory: &mut AddressSpace, buffer: u64, size: u64) -> SysResult {
        let mut bytes = self.cwd.as_bytes().to_vec();
        bytes.push(0);
        if size < bytes.len() as u64 {
            return Err(ERANGE);
        }
        copy_out(memory, buffer, &bytes)?;
        Ok(bytes.len() as u64)
    }
}

fn missing(number: u64, detail: &str) -> SysResult {
    crate::missing::record(MISSING_PRIMITIVE, &format!("syscall {number} {detail}"));
    Err(ENOSYS)
}

fn fd_arg(value: u64) -> i32 {
    value as u32 as i32
}

fn signal_bit(signal: u64) -> u64 {
    1u64 << (signal - 1)
}

fn le_u64(bytes: &[u8]) -> u64 {
    let mut buffer = [0u8; 8];
    buffer.copy_from_slice(&bytes[..8]);
    u64::from_le_bytes(buffer)
}

fn page_up(value: u64) -> Option<u64> {
    value
        .checked_add(PAGE_SIZE - 1)
        .map(|rounded| rounded & !(PAGE_SIZE - 1))
}

fn file_descriptor(path: String, access: u64, flags: u64) -> Descriptor {
    Descriptor::File {
        path,
        position: 0,
        readable: access == O_RDONLY || access == O_RDWR,
        writable: access == O_WRONLY || access == O_RDWR,
        append: flags & O_APPEND != 0,
    }
}

fn path_inode(path: &str) -> u64 {
    path.bytes().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn normalize(base: &str, path: &str) -> String {
    let joined = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("{base}/{path}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

fn parent(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some(("", _)) | None => "/",
        Some((head, _)) => head,
    }
}

fn read_path(memory: &AddressSpace, address: u64) -> Result<String, u64> {
    let bytes = memory
        .read_c_string(address, PATH_MAX)
        .map_err(|_| EFAULT)?;
    if bytes.len() >= PATH_MAX {
        return Err(ENAMETOOLONG);
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn copy_in(memory: &AddressSpace, address: u64, length: u64) -> Result<Vec<u8>, u64> {
    let end = address.checked_add(length).ok_or(EFAULT)?;
    let mut bytes = Vec::new();
    let mut cursor = address;
    while cursor < end {
        let region_end = memory.find(cursor).ok_or(EFAULT)?.end();
        let chunk = (region_end.min(end) - cursor) as usize;
        let start = bytes.len();
        bytes.resize(start + chunk, 0);
        memory
            .read_bytes(cursor, &mut bytes[start..])
            .map_err(|_| EFAULT)?;
        cursor += chunk as u64;
    }
    Ok(bytes)
}

fn copy_out(memory: &mut AddressSpace, address: u64, bytes: &[u8]) -> Result<(), u64> {
    let end = address.checked_add(bytes.len() as u64).ok_or(EFAULT)?;
    let mut cursor = address;
    while cursor < end {
        let region_end = memory.find(cursor).ok_or(EFAULT)?.end();
        let chunk_end = region_end.min(end);
        let offset = (cursor - address) as usize;
        let length = (chunk_end - cursor) as usize;
        memory
            .write_bytes(cursor, &bytes[offset..offset + length])
            .map_err(|_| EFAULT)?;
        cursor = chunk_end;
    }
    Ok(())
}

fn read_u64(memory: &AddressSpace, address: u64) -> Result<u64, u64> {
    copy_in(memory, address, 8).map(|bytes| le_u64(&bytes))
}

fn write_u64(memory: &mut AddressSpace, address: u64, value: u64) -> Result<(), u64> {
    copy_out(memory, address, &value.to_le_bytes())
}

fn read_timespec(memory: &AddressSpace, address: u64) -> Result<u64, u64> {
    let seconds = read_u64(memory, address)? as i64;
    let nanos = read_u64(memory, address + 8)? as i64;
    if seconds < 0 || !(0..NANOS_PER_SECOND as i64).contains(&nanos) {
        return Err(EINVAL);
    }
    Ok((seconds as u64)
        .saturating_mul(NANOS_PER_SECOND)
        .saturating_add(nanos as u64))
}

fn write_timespec(memory: &mut AddressSpace, address: u64, nanos: u64) -> Result<(), u64> {
    let mut bytes = [0u8; 16];
    bytes[0..8].copy_from_slice(&(nanos / NANOS_PER_SECOND).to_le_bytes());
    bytes[8..16].copy_from_slice(&(nanos % NANOS_PER_SECOND).to_le_bytes());
    copy_out(memory, address, &bytes)
}

fn read_iovecs(memory: &AddressSpace, iov: u64, count: u64) -> Result<Vec<(u64, u64)>, u64> {
    if count > UIO_MAXIOV {
        return Err(EINVAL);
    }
    let bytes = copy_in(memory, iov, count * 16)?;
    let mut vectors = Vec::with_capacity(count as usize);
    for entry in bytes.chunks_exact(16) {
        let length = le_u64(&entry[8..16]);
        if (length as i64) < 0 {
            return Err(EINVAL);
        }
        vectors.push((le_u64(&entry[0..8]), length));
    }
    Ok(vectors)
}

fn sys_futex(memory: &mut AddressSpace, a: [u64; 6]) -> SysResult {
    let [address, operation, value, _, _, bitset] = a;
    let command = operation & !(FUTEX_PRIVATE_FLAG | FUTEX_CLOCK_REALTIME);
    if address % 4 != 0 {
        return Err(EINVAL);
    }
    match command {
        FUTEX_WAIT | FUTEX_WAIT_BITSET => {
            if command == FUTEX_WAIT_BITSET && bitset as u32 == 0 {
                return Err(EINVAL);
            }
            let current = memory.read_u32(address).map_err(|_| EFAULT)?;
            if current != value as u32 {
                return Err(EAGAIN);
            }
            missing(
                SYS_FUTEX,
                "FUTEX_WAIT would block with no other thread to wake it",
            )
        }
        FUTEX_WAKE | FUTEX_WAKE_BITSET => {
            if command == FUTEX_WAKE_BITSET && bitset as u32 == 0 {
                return Err(EINVAL);
            }
            Ok(0)
        }
        _ => missing(SYS_FUTEX, &format!("operation {operation:#x}")),
    }
}

fn range_is_free(memory: &AddressSpace, start: u64, end: u64) -> bool {
    !memory
        .regions()
        .iter()
        .any(|region| region.base < end && start < region.end())
}

fn range_is_mapped(memory: &AddressSpace, start: u64, end: u64) -> bool {
    let mut cursor = start;
    while cursor < end {
        match memory.find(cursor) {
            Some(region) => cursor = region.end(),
            None => return false,
        }
    }
    true
}

fn range_bytes(memory: &AddressSpace, start: u64, end: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    for region in memory.regions() {
        if region.base < end && start < region.end() {
            let from = (start.max(region.base) - region.base) as usize;
            let to = (end.min(region.end()) - region.base) as usize;
            bytes.extend_from_slice(&region.data[from..to]);
        }
    }
    bytes
}

fn install(
    memory: &mut AddressSpace,
    base: u64,
    data: &[u8],
    permissions: Permissions,
    name: &str,
) -> bool {
    if memory
        .map(base, data.len() as u64, Permissions::READ_WRITE, name)
        .is_err()
    {
        return false;
    }
    if memory.write_bytes(base, data).is_err() {
        memory.unmap(base);
        return false;
    }
    memory.protect(base, permissions)
}

fn split_at(memory: &mut AddressSpace, address: u64) {
    let Some(base) = memory.find(address).map(|region| region.base) else {
        return;
    };
    if base == address {
        return;
    }
    let Some(region) = memory.unmap(base) else {
        return;
    };
    let cut = (address - base) as usize;
    let low = install(
        memory,
        base,
        &region.data[..cut],
        region.permissions,
        &region.name,
    );
    let high = install(
        memory,
        address,
        &region.data[cut..],
        region.permissions,
        &region.name,
    );
    debug_assert!(low && high);
}

fn bases_in(memory: &AddressSpace, start: u64, end: u64) -> Vec<u64> {
    memory
        .regions()
        .iter()
        .filter(|region| region.base >= start && region.base < end)
        .map(|region| region.base)
        .collect()
}

fn unmap_range(memory: &mut AddressSpace, start: u64, end: u64) {
    if start >= end {
        return;
    }
    split_at(memory, start);
    split_at(memory, end);
    for base in bases_in(memory, start, end) {
        memory.unmap(base);
    }
}

fn page_range(address: u64, length: u64) -> Result<(u64, u64), u64> {
    if address % PAGE_SIZE != 0 {
        return Err(EINVAL);
    }
    let size = page_up(length).ok_or(EINVAL)?;
    let end = address.checked_add(size).ok_or(EINVAL)?;
    Ok((address, end))
}

fn sys_munmap(memory: &mut AddressSpace, address: u64, length: u64) -> SysResult {
    if length == 0 {
        return Err(EINVAL);
    }
    let (start, end) = page_range(address, length)?;
    unmap_range(memory, start, end);
    Ok(0)
}

fn sys_mprotect(memory: &mut AddressSpace, address: u64, length: u64, prot: u64) -> SysResult {
    if prot & !(0x7 | PROT_BTI | PROT_MTE | PROT_GROWSDOWN | PROT_GROWSUP) != 0 {
        return Err(EINVAL);
    }
    let (start, end) = page_range(address, length)?;
    if start == end {
        return Ok(0);
    }
    if !range_is_mapped(memory, start, end) {
        return Err(ENOMEM);
    }
    split_at(memory, start);
    split_at(memory, end);
    let permissions = Permissions::from_flags(prot as u32);
    for base in bases_in(memory, start, end) {
        memory.protect(base, permissions);
    }
    Ok(0)
}

fn is_anonymous(name: &str) -> bool {
    name.starts_with("[anon") || name == "[heap]"
}

fn sys_madvise(memory: &mut AddressSpace, address: u64, length: u64, advice: u64) -> SysResult {
    let (start, end) = page_range(address, length)?;
    if start == end {
        return Ok(0);
    }
    let releases = advice == MADV_DONTNEED || advice == MADV_FREE;
    if !releases && !MADV_HINTS.contains(&advice) {
        return missing(SYS_MADVISE, &format!("advice {advice}"));
    }
    if !range_is_mapped(memory, start, end) {
        return Err(ENOMEM);
    }
    if !releases {
        return Ok(0);
    }
    let file_backed = memory
        .regions()
        .iter()
        .any(|region| region.base < end && start < region.end() && !is_anonymous(&region.name));
    if file_backed {
        return missing(
            SYS_MADVISE,
            "releasing file backed pages needs a reload from the file",
        );
    }
    let mut cursor = start;
    while cursor < end {
        let Some(region) = memory.find_mut(cursor) else {
            return Err(ENOMEM);
        };
        let region_end = region.end();
        let from = (cursor - region.base) as usize;
        let to = (end.min(region_end) - region.base) as usize;
        region.data[from..to].fill(0);
        cursor = end.min(region_end);
    }
    Ok(0)
}

fn name_anonymous_range(
    memory: &mut AddressSpace,
    address: u64,
    length: u64,
    name: u64,
) -> SysResult {
    let (start, end) = page_range(address, length)?;
    if start == end {
        return Ok(0);
    }
    if !range_is_mapped(memory, start, end) {
        return Err(ENOMEM);
    }
    let label = if name == 0 {
        "[anon]".to_owned()
    } else {
        let bytes = memory.read_c_string(name, 80).map_err(|_| EFAULT)?;
        format!("[anon:{}]", String::from_utf8_lossy(&bytes))
    };
    split_at(memory, start);
    split_at(memory, end);
    for base in bases_in(memory, start, end) {
        if let Some(region) = memory.find_mut(base) {
            region.name = label.clone();
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUFFER: u64 = 0x1000_0000;

    fn setup() -> (BionicSyscalls, Registers, AddressSpace) {
        let mut memory = AddressSpace::new();
        memory
            .map(BUFFER, 0x10000, Permissions::READ_WRITE, "buffers")
            .unwrap();
        (BionicSyscalls::new(), Registers::new(), memory)
    }

    fn call(
        handler: &mut BionicSyscalls,
        registers: &mut Registers,
        memory: &mut AddressSpace,
        number: u64,
        args: &[u64],
    ) -> (SyscallOutcome, u64) {
        for (index, value) in args.iter().enumerate() {
            registers.write(index as u8, *value);
        }
        let outcome = handler.syscall(number, registers, memory);
        (outcome, registers.read(0))
    }

    fn missing_count() -> u64 {
        crate::missing::recorded_entries()
            .iter()
            .find(|entry| entry.primitive == MISSING_PRIMITIVE)
            .map_or(0, |entry| entry.count)
    }

    #[test]
    fn write_to_fd_1_returns_the_length_of_the_bytes_the_test_supplied() {
        let (mut handler, mut registers, mut memory) = setup();
        memory.write_bytes(BUFFER, b"hello").unwrap();
        let (outcome, result) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_WRITE,
            &[1, BUFFER, 5],
        );
        assert_eq!(outcome, SyscallOutcome::Continue);
        assert_eq!(result, 5);
        assert_eq!(handler.stdout, b"hello");
    }

    #[test]
    fn write_to_unknown_fd_returns_ebadf_9_from_bionic_errno_base_h() {
        let (mut handler, mut registers, mut memory) = setup();
        let (_, result) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_WRITE,
            &[77, BUFFER, 1],
        );
        assert_eq!(result, 9u64.wrapping_neg());
    }

    #[test]
    fn unimplemented_tgkill_returns_enosys_38_from_bionic_errno_h_and_records_missing() {
        let (mut handler, mut registers, mut memory) = setup();
        let before = missing_count();
        let (outcome, result) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_TGKILL,
            &[1, 1, 6],
        );
        assert_eq!(outcome, SyscallOutcome::Continue);
        assert_eq!(result, 0xffff_ffff_ffff_ffda);
        assert!(missing_count() > before);
    }

    #[test]
    fn mmap_anonymous_address_accepts_a_write_the_test_reads_back() {
        let (mut handler, mut registers, mut memory) = setup();
        let (_, address) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_MMAP,
            &[0, 0x2000, 3, MAP_PRIVATE | MAP_ANONYMOUS, u64::MAX, 0],
        );
        assert_eq!(address, handler.mmap_base);
        memory
            .write_u64(address + 0x1ff8, 0x1122_3344_5566_7788)
            .unwrap();
        assert_eq!(memory.read_u64(address + 0x1ff8), Ok(0x1122_3344_5566_7788));
    }

    #[test]
    fn munmap_of_the_middle_page_leaves_the_outer_pages_the_test_mapped() {
        let (mut handler, mut registers, mut memory) = setup();
        let (_, address) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_MMAP,
            &[0, 0x3000, 3, MAP_PRIVATE | MAP_ANONYMOUS, u64::MAX, 0],
        );
        memory.write_u8(address, 7).unwrap();
        let (_, result) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_MUNMAP,
            &[address + 0x1000, 0x1000],
        );
        assert_eq!(result, 0);
        assert_eq!(memory.read_u8(address), Ok(7));
        assert!(memory.read_u8(address + 0x1000).is_err());
        assert!(memory.read_u8(address + 0x2000).is_ok());
    }

    #[test]
    fn clock_gettime_realtime_fills_timespec_from_configured_base_plus_one_tick() {
        let (mut handler, mut registers, mut memory) = setup();
        handler.realtime_base_ns = 1_700_000_000_123_456_789;
        handler.clock_tick_ns = 1000;
        let (_, result) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_CLOCK_GETTIME,
            &[CLOCK_REALTIME, BUFFER],
        );
        assert_eq!(result, 0);
        assert_eq!(memory.read_u64(BUFFER), Ok(1_700_000_000));
        assert_eq!(memory.read_u64(BUFFER + 8), Ok(123_457_789));
    }

    #[test]
    fn exit_returns_stop_and_keeps_the_status_the_test_passed() {
        let (mut handler, mut registers, mut memory) = setup();
        let (outcome, _) = call(&mut handler, &mut registers, &mut memory, SYS_EXIT, &[3]);
        assert_eq!(outcome, SyscallOutcome::Stop);
        assert_eq!(handler.exit_status, Some(3));
        let (outcome, _) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_EXIT_GROUP,
            &[0],
        );
        assert_eq!(outcome, SyscallOutcome::Stop);
    }

    #[test]
    fn readv_splits_the_input_the_test_supplied_across_two_iovecs() {
        let (mut handler, mut registers, mut memory) = setup();
        handler.input = b"abcdef".to_vec();
        memory.write_u64(BUFFER, BUFFER + 0x100).unwrap();
        memory.write_u64(BUFFER + 8, 2).unwrap();
        memory.write_u64(BUFFER + 16, BUFFER + 0x200).unwrap();
        memory.write_u64(BUFFER + 24, 10).unwrap();
        let (_, result) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_READV,
            &[0, BUFFER, 2],
        );
        assert_eq!(result, 6);
        assert_eq!(
            memory.read_u16(BUFFER + 0x100),
            Ok(u16::from_le_bytes(*b"ab"))
        );
        assert_eq!(
            memory.read_u32(BUFFER + 0x200),
            Ok(u32::from_le_bytes(*b"cdef"))
        );
    }

    #[test]
    fn openat_read_and_fstat_report_the_file_table_contents_the_test_supplied() {
        let (mut handler, mut registers, mut memory) = setup();
        handler
            .files
            .insert("/data/lib.txt".to_owned(), b"payload".to_vec());
        memory.write_bytes(BUFFER, b"/data/lib.txt\0").unwrap();
        let (_, fd) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_OPENAT,
            &[AT_FDCWD as u32 as u64, BUFFER, 0],
        );
        assert_eq!(fd, 3);
        let (_, read) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_READ,
            &[fd, BUFFER + 0x100, 64],
        );
        assert_eq!(read, 7);
        let (_, result) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_FSTAT,
            &[fd, BUFFER + 0x200],
        );
        assert_eq!(result, 0);
        assert_eq!(memory.read_u32(BUFFER + 0x210), Ok(S_IFREG | 0o644));
        assert_eq!(memory.read_u64(BUFFER + 0x230), Ok(7));
    }

    #[test]
    fn openat_of_a_path_absent_from_the_table_returns_enoent_2_from_bionic_errno_base_h() {
        let (mut handler, mut registers, mut memory) = setup();
        memory.write_bytes(BUFFER, b"/missing\0").unwrap();
        let (_, result) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_OPENAT,
            &[AT_FDCWD as u32 as u64, BUFFER, 0],
        );
        assert_eq!(result, 2u64.wrapping_neg());
    }

    #[test]
    fn futex_wake_returns_zero_woken_and_matching_wait_returns_enosys_38_from_bionic_errno_h() {
        let (mut handler, mut registers, mut memory) = setup();
        let (_, woken) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_FUTEX,
            &[BUFFER, FUTEX_WAKE, 1],
        );
        assert_eq!(woken, 0);
        let before = missing_count();
        let (_, waited) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_FUTEX,
            &[BUFFER, FUTEX_WAIT, 0],
        );
        assert_eq!(waited, 38u64.wrapping_neg());
        assert!(missing_count() > before);
    }

    #[test]
    fn getrandom_fills_bytes_from_the_counter_the_test_seeded() {
        let (mut handler, mut registers, mut memory) = setup();
        handler.random_counter = 0xfe;
        let (_, result) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_GETRANDOM,
            &[BUFFER, 4, 0],
        );
        assert_eq!(result, 4);
        assert_eq!(
            memory.read_u32(BUFFER),
            Ok(u32::from_le_bytes([0xfe, 0xff, 0x00, 0x01]))
        );
    }

    #[test]
    fn brk_grows_by_the_pages_the_test_requested() {
        let (mut handler, mut registers, mut memory) = setup();
        let start = handler.brk_start;
        let (_, current) = call(&mut handler, &mut registers, &mut memory, SYS_BRK, &[0]);
        assert_eq!(current, start);
        let (_, grown) = call(
            &mut handler,
            &mut registers,
            &mut memory,
            SYS_BRK,
            &[start + 0x1800],
        );
        assert_eq!(grown, start + 0x1800);
        assert!(memory.write_u8(start + 0x1fff, 1).is_ok());
    }

    #[test]
    fn nanosleep_number_is_101_from_bionic_asm_generic_unistd_h() {
        assert_eq!(SYS_NANOSLEEP, 101);
    }
}
