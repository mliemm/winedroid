use std::collections::BTreeMap;
use std::sync::Mutex;

use super::super::bridge::CallContext;
use super::super::guest_thread;
use super::super::host_log;
use super::abi_types::{EFAULT, EINVAL};
use super::current_thread;
use super::errno_map::linux_from_darwin;
use super::export::in_libc;
use super::fs_result::missing;
use super::guest_mem::{read_value, write_bytes, write_value};
use super::host_stats;

const SCHED_OTHER: i32 = 0;
const SCHED_FIFO: i32 = 1;
const SCHED_RR: i32 = 2;
const SCHED_BATCH: i32 = 3;
const SCHED_IDLE: i32 = 5;
const LINUX_PRIORITY_MAX: i32 = 99;
const ESRCH: i32 = 3;
const CPU_SETSIZE: usize = 1024;
const CPU_BITS: usize = 64;
const CPU_WORD_BYTES: usize = 8;
const CPU_WORDS: usize = CPU_SETSIZE / CPU_BITS;
const CPU_SET_BYTES: usize = CPU_WORDS * CPU_WORD_BYTES;

static MASKS: Mutex<BTreeMap<usize, [u64; CPU_WORDS]>> = Mutex::new(BTreeMap::new());

fn host_policy(linux: i32) -> Option<i32> {
    match linux {
        SCHED_FIFO => Some(libc::SCHED_FIFO),
        SCHED_RR => Some(libc::SCHED_RR),
        _ => None,
    }
}

pub fn set_host(host: libc::pthread_t, policy: i32, priority: i32) -> Result<(), i32> {
    // cite: bionic pthread_setschedparam.cpp#pthread_setschedparam
    match policy {
        SCHED_OTHER => {
            if priority == 0 {
                Ok(())
            } else {
                Err(EINVAL)
            }
        }
        SCHED_BATCH | SCHED_IDLE => {
            host_log::line(&format!("FIXME: scheduling policy {policy} has no host equivalent; next missing primitive: SCHED_BATCH and SCHED_IDLE thread policies"));
            Err(EINVAL)
        }
        SCHED_FIFO | SCHED_RR => {
            if !(1..=LINUX_PRIORITY_MAX).contains(&priority) {
                return Err(EINVAL);
            }
            let darwin = host_policy(policy).ok_or(EINVAL)?;
            let (low, high) = unsafe {
                (
                    libc::sched_get_priority_min(darwin),
                    libc::sched_get_priority_max(darwin),
                )
            };
            let scaled = low + (priority - 1) * (high - low) / (LINUX_PRIORITY_MAX - 1);
            let mut parameter: libc::sched_param = unsafe { std::mem::zeroed() };
            parameter.sched_priority = scaled;
            match unsafe { libc::pthread_setschedparam(host, darwin, &parameter) } {
                0 => Ok(()),
                code => Err(linux_from_darwin(code).unwrap_or(EINVAL)),
            }
        }
        _ => Err(EINVAL),
    }
}

pub fn get_host(host: libc::pthread_t) -> Result<(i32, i32), i32> {
    // cite: bionic pthread_getschedparam.cpp#pthread_getschedparam
    let mut darwin = 0;
    let mut parameter: libc::sched_param = unsafe { std::mem::zeroed() };
    match unsafe { libc::pthread_getschedparam(host, &mut darwin, &mut parameter) } {
        0 => {}
        code => return Err(linux_from_darwin(code).unwrap_or(EINVAL)),
    }
    let (low, high) = unsafe {
        (
            libc::sched_get_priority_min(darwin),
            libc::sched_get_priority_max(darwin),
        )
    };
    Ok(match darwin {
        libc::SCHED_FIFO | libc::SCHED_RR if high > low => {
            let policy = if darwin == libc::SCHED_FIFO {
                SCHED_FIFO
            } else {
                SCHED_RR
            };
            (
                policy,
                1 + (parameter.sched_priority - low) * (LINUX_PRIORITY_MAX - 1) / (high - low),
            )
        }
        _ => (SCHED_OTHER, 0),
    })
}

pub fn priority_limit(policy: i32, maximum: bool) -> Option<i32> {
    // cite: bionic SYSCALLS.TXT#sched_get_priority_max, sched_get_priority_min
    match policy {
        SCHED_OTHER | SCHED_BATCH | SCHED_IDLE => Some(0),
        SCHED_FIFO | SCHED_RR => Some(if maximum { LINUX_PRIORITY_MAX } else { 1 }),
        _ => None,
    }
}

fn available() -> [u64; CPU_WORDS] {
    let mut mask = [0u64; CPU_WORDS];
    for cpu in 0..(host_stats::cpu_count() as usize).min(CPU_SETSIZE) {
        mask[cpu / CPU_BITS] |= 1 << (cpu % CPU_BITS);
    }
    mask
}

fn mask_of(record: usize) -> [u64; CPU_WORDS] {
    MASKS
        .lock()
        .expect("thread affinity")
        .get(&record)
        .copied()
        .unwrap_or_else(available)
}

fn store(record: usize, mask: [u64; CPU_WORDS]) {
    let mut table = MASKS.lock().expect("thread affinity");
    table.retain(|address, _| guest_thread::is_live_address(*address));
    table.insert(record, mask);
}

fn target(pid: i32) -> Result<usize, i32> {
    // cite: bionic sched.h#sched_getaffinity, sched_setaffinity
    if pid == 0 {
        return Ok(current_thread::record());
    }
    guest_thread::live_records()
        .into_iter()
        .find(|(_, tid)| *tid == pid)
        .map(|(record, _)| record)
        .ok_or(ESRCH)
}

fn check_set_size(set_size: usize) -> Result<(), i32> {
    // cite: bionic sched.h#sched_getaffinity
    if set_size.saturating_mul(8) < host_stats::cpu_count_max() as usize {
        return Err(EINVAL);
    }
    Ok(())
}

fn read_mask(set: usize, set_size: usize) -> [u64; CPU_WORDS] {
    // cite: bionic sched.h#CPU_SET_S, __CPU_ELT, __CPU_MASK, __CPU_BITTYPE, __CPU_BITS
    let copied = set_size.min(CPU_SET_BYTES);
    let mut bytes = [0u8; CPU_SET_BYTES];
    for offset in 0..copied {
        bytes[offset] = read_value::<u8>(set + offset);
    }
    let mut mask = [0u64; CPU_WORDS];
    for (index, word) in mask.iter_mut().enumerate() {
        let start = index * CPU_WORD_BYTES;
        *word = u64::from_le_bytes(
            bytes[start..start + CPU_WORD_BYTES]
                .try_into()
                .expect("cpu word"),
        );
    }
    mask
}

fn write_mask(set: usize, set_size: usize, mask: &[u64; CPU_WORDS]) {
    // cite: bionic sched_getaffinity.cpp#sched_getaffinity
    let mut bytes = [0u8; CPU_SET_BYTES];
    for (index, word) in mask.iter().enumerate() {
        let start = index * CPU_WORD_BYTES;
        bytes[start..start + CPU_WORD_BYTES].copy_from_slice(&word.to_le_bytes());
    }
    let copied = set_size.min(CPU_SET_BYTES);
    write_bytes(set, &bytes[..copied]);
    for offset in copied..set_size {
        write_value::<u8>(set + offset, 0);
    }
}

pub fn get_affinity(pid: i32, set_size: usize, set: usize) -> Result<(), i32> {
    // cite: bionic sched_getaffinity.cpp#sched_getaffinity
    // cite: bionic sched.h#sched_getaffinity, cpu_set_t, CPU_SETSIZE
    check_set_size(set_size)?;
    let record = target(pid)?;
    if set == 0 {
        return Err(EFAULT);
    }
    write_mask(set, set_size, &mask_of(record));
    Ok(())
}

pub fn set_affinity(pid: i32, set_size: usize, set: usize) -> Result<(), i32> {
    // cite: bionic SYSCALLS.TXT#sched_setaffinity
    if set == 0 {
        return Err(EFAULT);
    }
    let record = target(pid)?;
    let allowed = available();
    let requested = read_mask(set, set_size);
    let mut mask = [0u64; CPU_WORDS];
    for (index, word) in mask.iter_mut().enumerate() {
        *word = requested[index] & allowed[index];
    }
    if mask.iter().all(|word| *word == 0) {
        return Err(EINVAL);
    }
    if mask != allowed {
        missing(
            "sched_setaffinity",
            "Darwin has no per-thread CPU affinity mask; the guest mask is recorded but host placement stays unrestricted",
        );
    }
    store(record, mask);
    Ok(())
}

pub fn cpucount(set_size: usize, set: usize) -> i32 {
    // cite: bionic sched_cpucount.c#__sched_cpucount
    let words = set_size / CPU_WORD_BYTES;
    (0..words)
        .map(|index| read_value::<u64>(set + index * CPU_WORD_BYTES).count_ones() as i32)
        .sum()
}

fn finish(context: &mut CallContext, outcome: Result<(), i32>) {
    match outcome {
        Ok(()) => context.ret_i32(0),
        Err(code) => {
            context.set_errno(code);
            context.ret_i32(-1);
        }
    }
}

pub fn register() {
    in_libc("sched_getaffinity", |context| {
        let outcome = get_affinity(
            context.arg_i32(0),
            context.arg_u64(1) as usize,
            context.arg_ptr(2),
        );
        finish(context, outcome);
    });
    in_libc("sched_setaffinity", |context| {
        let outcome = set_affinity(
            context.arg_i32(0),
            context.arg_u64(1) as usize,
            context.arg_ptr(2),
        );
        finish(context, outcome);
    });
    in_libc("__sched_cpucount", |context| {
        context.ret_i32(cpucount(context.arg_u64(0) as usize, context.arg_ptr(1)))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpu_set(mask: &mut [u8], cpu: usize) {
        // cite: bionic sched.h#CPU_SET_S, __CPU_ELT, __CPU_MASK
        let start = (cpu / CPU_BITS) * CPU_WORD_BYTES;
        let word = u64::from_le_bytes(
            mask[start..start + CPU_WORD_BYTES]
                .try_into()
                .expect("cpu word"),
        );
        let updated = word | (1 << (cpu % CPU_BITS));
        mask[start..start + CPU_WORD_BYTES].copy_from_slice(&updated.to_le_bytes());
    }

    fn cpu_isset(mask: &[u8], cpu: usize) -> bool {
        // cite: bionic sched.h#CPU_ISSET_S, __CPU_ELT, __CPU_MASK
        let start = (cpu / CPU_BITS) * CPU_WORD_BYTES;
        let word = u64::from_le_bytes(
            mask[start..start + CPU_WORD_BYTES]
                .try_into()
                .expect("cpu word"),
        );
        word & (1 << (cpu % CPU_BITS)) != 0
    }

    fn cpu_alloc_size(count: usize) -> usize {
        // cite: bionic sched.h#CPU_ALLOC_SIZE, __CPU_ELT
        (count + CPU_BITS - 1) / CPU_BITS * CPU_WORD_BYTES
    }

    fn empty_set() -> Vec<u8> {
        vec![0u8; CPU_SET_BYTES]
    }

    fn online_set() -> Vec<u8> {
        let mut mask = empty_set();
        for cpu in 0..host_stats::cpu_count() as usize {
            cpu_set(&mut mask, cpu);
        }
        mask
    }

    #[test]
    fn sched_getaffinity_reports_the_online_cpus_and_zeroes_the_bytes_the_kernel_did_not_write() {
        // cite: bionic sched_getaffinity.cpp#sched_getaffinity
        // cite: bionic sched.h#sched_getaffinity, cpu_set_t, CPU_SETSIZE
        let mut set = vec![0xAAu8; CPU_SET_BYTES * 2];
        let address = set.as_mut_ptr() as usize;

        assert_eq!(get_affinity(0, set.len(), address), Ok(()));

        let online = host_stats::cpu_count() as usize;
        for cpu in 0..CPU_SETSIZE {
            assert_eq!(cpu_isset(&set, cpu), cpu < online, "cpu {cpu}");
        }
        assert!(
            set[CPU_SET_BYTES..].iter().all(|byte| *byte == 0),
            "the bytes past the kernel mask are cleared"
        );
    }

    #[test]
    fn sched_getaffinity_rejects_a_set_too_small_for_the_possible_cpus_with_einval() {
        // cite: bionic sched.h#sched_getaffinity
        let mut set = empty_set();
        let address = set.as_mut_ptr() as usize;
        let needed = (host_stats::cpu_count_max() as usize).div_ceil(8);

        assert_eq!(get_affinity(0, needed - 1, address), Err(EINVAL));
        assert_eq!(get_affinity(0, needed, address), Ok(()));
    }

    #[test]
    fn sched_setaffinity_records_the_mask_that_sched_getaffinity_reads_back() {
        // cite: bionic SYSCALLS.TXT#sched_setaffinity
        // cite: bionic sched.h#CPU_SET_S, CPU_ISSET_S
        let mut requested = empty_set();
        cpu_set(&mut requested, 0);
        assert_eq!(
            set_affinity(0, requested.len(), requested.as_ptr() as usize),
            Ok(())
        );

        let mut readback = vec![0xAAu8; CPU_SET_BYTES];
        assert_eq!(
            get_affinity(0, readback.len(), readback.as_mut_ptr() as usize),
            Ok(())
        );
        assert_eq!(readback[0], 0x01, "cpu 0 is the low bit of the first word");
        assert!(readback[1..].iter().all(|byte| *byte == 0));

        let online = online_set();
        assert_eq!(
            set_affinity(0, online.len(), online.as_ptr() as usize),
            Ok(())
        );
        let mut restored = vec![0u8; CPU_SET_BYTES];
        assert_eq!(
            get_affinity(0, restored.len(), restored.as_mut_ptr() as usize),
            Ok(())
        );
        assert_eq!(restored, online);
    }

    #[test]
    fn sched_setaffinity_rejects_an_empty_mask_with_einval() {
        // cite: bionic sched.h#sched_setaffinity
        let empty = empty_set();

        assert_eq!(
            set_affinity(0, empty.len(), empty.as_ptr() as usize),
            Err(EINVAL)
        );
    }

    #[test]
    fn sched_setaffinity_rejects_a_mask_of_cpus_the_host_does_not_have_with_einval() {
        // cite: bionic SYSCALLS.TXT#sched_setaffinity
        let mut absent = empty_set();
        cpu_set(&mut absent, CPU_SETSIZE - 1);

        assert_eq!(
            set_affinity(0, absent.len(), absent.as_ptr() as usize),
            Err(EINVAL)
        );
    }

    #[test]
    fn sched_setaffinity_reads_only_the_first_setsize_bytes_of_the_mask() {
        // cite: bionic SYSCALLS.TXT#sched_setaffinity
        let mut set = empty_set();
        cpu_set(&mut set, CPU_BITS);
        assert_eq!(
            set_affinity(0, CPU_WORD_BYTES, set.as_ptr() as usize),
            Err(EINVAL),
            "a bit past the set size is not part of the mask"
        );

        cpu_set(&mut set, 0);
        assert_eq!(
            set_affinity(0, CPU_WORD_BYTES, set.as_ptr() as usize),
            Ok(())
        );
    }

    #[test]
    fn sched_affinity_reports_esrch_for_a_pid_that_is_not_a_live_guest_thread() {
        // cite: bionic sched.h#sched_getaffinity, sched_setaffinity
        let mut set = empty_set();
        cpu_set(&mut set, 0);
        let address = set.as_mut_ptr() as usize;

        assert_eq!(get_affinity(i32::MAX, set.len(), address), Err(ESRCH));
        assert_eq!(set_affinity(i32::MAX, set.len(), address), Err(ESRCH));
    }

    #[test]
    fn sched_affinity_rejects_a_null_mask_with_efault() {
        // cite: bionic sched.h#sched_getaffinity, sched_setaffinity
        assert_eq!(get_affinity(0, CPU_SET_BYTES, 0), Err(EFAULT));
        assert_eq!(set_affinity(0, CPU_SET_BYTES, 0), Err(EFAULT));
    }

    #[test]
    fn the_cpu_set_layout_is_sixty_four_bit_words_in_little_endian_byte_order() {
        // cite: bionic sched.h#CPU_SET_S, __CPU_ELT, __CPU_MASK, __CPU_BITTYPE, __CPU_BITS
        let mut mask = [0u64; CPU_WORDS];
        mask[0] = 1 << 63;
        mask[1] = 1;
        let mut bytes = vec![0u8; CPU_SET_BYTES];

        write_mask(bytes.as_mut_ptr() as usize, CPU_SET_BYTES, &mask);

        assert_eq!(bytes[7], 0x80, "cpu 63 is the high bit of the first word");
        assert_eq!(bytes[8], 0x01, "cpu 64 is the low bit of the second word");
        assert_eq!(read_mask(bytes.as_ptr() as usize, CPU_SET_BYTES), mask);
    }

    #[test]
    fn sched_cpucount_counts_the_bits_in_the_first_setsize_bytes() {
        // cite: bionic sched_cpucount.c#__sched_cpucount
        // cite: bionic sched.h#CPU_COUNT_S, CPU_ALLOC_SIZE
        let mut set = empty_set();
        for cpu in [0, 1, 63, 64, 1023] {
            cpu_set(&mut set, cpu);
        }
        let address = set.as_ptr() as usize;

        assert_eq!(cpucount(CPU_SET_BYTES, address), 5);
        assert_eq!(cpucount(cpu_alloc_size(65), address), 4);
        assert_eq!(cpucount(CPU_WORD_BYTES, address), 3);
        assert_eq!(cpucount(4, address), 0);
        assert_eq!(cpucount(0, address), 0);
    }
}
