use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Once};
use std::time::Duration;

use super::super::call_assign::CallBuilder;
use super::super::host_log;
use super::super::signal_numbers::{linux_to_darwin, SIGNAL_COUNT};
use super::super::signal_router;
use super::super::signal_state;
use super::abi_types::{EAGAIN, EFAULT, EINVAL};
use super::clocks;
use super::export::in_libc;
use super::fs_result::{finish_int, missing};
use super::guest_mem::{read_value, write_value};

const SIGEV_SIGNAL: i32 = 0;
const SIGEV_NONE: i32 = 1;
const SIGEV_THREAD: i32 = 2;
const SIGEV_THREAD_ID: i32 = 4;
const SIGALRM: i32 = 14;
const TIMER_ABSTIME: i32 = 1;

const SIGEV_VALUE_OFFSET: usize = 0;
const SIGEV_SIGNO_OFFSET: usize = 8;
const SIGEV_NOTIFY_OFFSET: usize = 12;
const SIGEV_FUNCTION_OFFSET: usize = 16;

const ITIMERSPEC_INTERVAL_OFFSET: usize = 0;
const ITIMERSPEC_VALUE_OFFSET: usize = 16;

const CLOCK_REALTIME: i32 = 0;
const CLOCK_MONOTONIC: i32 = 1;
const CLOCK_PROCESS_CPUTIME_ID: i32 = 2;
const CLOCK_THREAD_CPUTIME_ID: i32 = 3;
const CLOCK_BOOTTIME: i32 = 7;
const CLOCK_TAI: i32 = 11;

const NANOS_PER_SECOND: i64 = 1_000_000_000;
const SCHEDULER_STACK: usize = 256 * 1024;
const GUEST_STACK: usize = 1024 * 1024;

#[derive(Default)]
struct Inner {
    interval: i64,
    next: Option<i64>,
    overrun: i32,
    generation: u64,
}

#[derive(Default)]
struct CallbackState {
    pending: bool,
    stopped: bool,
}

#[derive(Default)]
struct Callback {
    state: Mutex<CallbackState>,
    wake: Condvar,
}

struct Event {
    notify: i32,
    signal: i32,
    value: u64,
    callback: usize,
}

pub struct PosixTimer {
    clock: i32,
    notify: i32,
    signal: i32,
    value: u64,
    callback: usize,
    inner: Mutex<Inner>,
    thread: Option<Callback>,
}

struct Scheduler {
    queue: Mutex<BinaryHeap<Reverse<(i64, u64, u64)>>>,
    wake: Condvar,
}

struct Delivery {
    queue: Mutex<Vec<i32>>,
    wake: Condvar,
}

static TIMERS: Mutex<Vec<(u64, Arc<PosixTimer>)>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static SCHEDULER: Scheduler = Scheduler {
    queue: Mutex::new(BinaryHeap::new()),
    wake: Condvar::new(),
};
static DELIVERY: Delivery = Delivery {
    queue: Mutex::new(Vec::new()),
    wake: Condvar::new(),
};
static START: Once = Once::new();

fn error(code: i32) -> i64 {
    -i64::from(code)
}

fn clock_ns(clock: i32) -> i64 {
    clocks::now(clock)
        .map(|stamp| stamp.tv_sec * NANOS_PER_SECOND + stamp.tv_nsec)
        .unwrap_or(0)
}

fn monotonic_ns() -> i64 {
    clock_ns(CLOCK_MONOTONIC)
}

fn lookup(id: u64) -> Option<Arc<PosixTimer>> {
    TIMERS
        .lock()
        .expect("posix timer registry")
        .iter()
        .find(|(candidate, _)| *candidate == id)
        .map(|(_, timer)| Arc::clone(timer))
}

fn take(id: u64) -> Option<Arc<PosixTimer>> {
    let mut timers = TIMERS.lock().expect("posix timer registry");
    let index = timers.iter().position(|(candidate, _)| *candidate == id)?;
    Some(timers.remove(index).1)
}

fn start() {
    START.call_once(|| {
        std::thread::Builder::new()
            .name("winedroid-posix-timer".to_string())
            .stack_size(SCHEDULER_STACK)
            .spawn(run_scheduler)
            .expect("posix timer thread");
        std::thread::Builder::new()
            .name("winedroid-posix-signal".to_string())
            .stack_size(GUEST_STACK)
            .spawn(run_delivery)
            .expect("posix timer signal thread");
    });
}

fn schedule(id: u64, deadline: i64, generation: u64) {
    start();
    SCHEDULER
        .queue
        .lock()
        .expect("posix timer queue")
        .push(Reverse((deadline, generation, id)));
    SCHEDULER.wake.notify_all();
}

fn run_scheduler() {
    let mut queue = SCHEDULER.queue.lock().expect("posix timer queue");
    loop {
        let now = monotonic_ns();
        match queue.peek().copied() {
            Some(Reverse((deadline, generation, id))) if deadline <= now => {
                queue.pop();
                drop(queue);
                fire(id, deadline, generation);
                queue = SCHEDULER.queue.lock().expect("posix timer queue");
            }
            Some(Reverse((deadline, _, _))) => {
                queue = SCHEDULER
                    .wake
                    .wait_timeout(queue, Duration::from_nanos((deadline - now) as u64))
                    .expect("posix timer queue")
                    .0;
            }
            None => queue = SCHEDULER.wake.wait(queue).expect("posix timer queue"),
        }
    }
}

fn fire(id: u64, deadline: i64, generation: u64) {
    let Some(timer) = lookup(id) else { return };
    let next = {
        let mut inner = timer.inner.lock().expect("posix timer state");
        if inner.generation != generation || inner.next != Some(deadline) {
            return;
        }
        if inner.interval > 0 {
            let count = 1 + (monotonic_ns() - deadline).max(0) / inner.interval;
            inner.overrun = (count - 1).min(i64::from(i32::MAX)) as i32;
            let next = deadline.saturating_add(count.saturating_mul(inner.interval));
            inner.next = Some(next);
            Some(next)
        } else {
            inner.overrun = 0;
            inner.next = None;
            None
        }
    };
    if let Some(next) = next {
        schedule(id, next, generation);
    }
    match timer.notify {
        SIGEV_NONE => {}
        SIGEV_THREAD => ring(&timer),
        _ => deliver(timer.signal),
    }
}

fn ring(timer: &PosixTimer) {
    let Some(thread) = timer.thread.as_ref() else {
        return;
    };
    thread.state.lock().expect("posix timer callback").pending = true;
    thread.wake.notify_all();
}

fn stop_callback(timer: &PosixTimer) {
    let Some(thread) = timer.thread.as_ref() else {
        return;
    };
    thread.state.lock().expect("posix timer callback").stopped = true;
    thread.wake.notify_all();
}

fn run_callback(timer: Arc<PosixTimer>) {
    let Some(thread) = timer.thread.as_ref() else {
        return;
    };
    loop {
        let mut state = thread.state.lock().expect("posix timer callback");
        while !state.pending && !state.stopped {
            state = thread.wake.wait(state).expect("posix timer callback");
        }
        if state.stopped {
            return;
        }
        state.pending = false;
        drop(state);
        if let Err(failure) = CallBuilder::new(timer.callback).int(timer.value).invoke() {
            host_log::line(&format!(
                "FIXME: POSIX timer callback failed: {failure}; next missing primitive: POSIX timer callback failure"
            ));
        }
    }
}

fn deliver(signal: i32) {
    start();
    DELIVERY
        .queue
        .lock()
        .expect("posix timer signals")
        .push(signal);
    DELIVERY.wake.notify_all();
}

fn raise(signal: i32) {
    match linux_to_darwin(signal) {
        Some(darwin) => {
            unsafe { libc::kill(libc::getpid(), darwin) };
        }
        None => {
            signal_state::raise_pending(signal);
            signal_router::deliver_pending();
        }
    }
}

fn run_delivery() {
    signal_state::set_mask(0);
    signal_router::apply_darwin_mask(0);
    let mut queue = DELIVERY.queue.lock().expect("posix timer signals");
    loop {
        while queue.is_empty() {
            queue = DELIVERY.wake.wait(queue).expect("posix timer signals");
        }
        let signals = std::mem::take(&mut *queue);
        drop(queue);
        for signal in signals {
            raise(signal);
        }
        queue = DELIVERY.queue.lock().expect("posix timer signals");
    }
}

fn read_timespec(pointer: usize) -> (i64, i64) {
    (read_value::<i64>(pointer), read_value::<i64>(pointer + 8))
}

fn valid_timespec(seconds: i64, nanos: i64) -> bool {
    seconds >= 0 && (0..NANOS_PER_SECOND).contains(&nanos)
}

fn read_spec(pointer: usize) -> Result<(i64, i64), i32> {
    // cite: bionic time.h#itimerspec
    let (interval_seconds, interval_nanos) = read_timespec(pointer + ITIMERSPEC_INTERVAL_OFFSET);
    let (value_seconds, value_nanos) = read_timespec(pointer + ITIMERSPEC_VALUE_OFFSET);
    if !valid_timespec(interval_seconds, interval_nanos)
        || !valid_timespec(value_seconds, value_nanos)
    {
        return Err(EINVAL);
    }
    Ok((
        interval_seconds
            .saturating_mul(NANOS_PER_SECOND)
            .saturating_add(interval_nanos),
        value_seconds
            .saturating_mul(NANOS_PER_SECOND)
            .saturating_add(value_nanos),
    ))
}

fn write_spec(pointer: usize, interval: i64, remaining: i64) {
    for (offset, value) in [
        (ITIMERSPEC_INTERVAL_OFFSET, interval),
        (ITIMERSPEC_VALUE_OFFSET, remaining),
    ] {
        write_value::<i64>(pointer + offset, value / NANOS_PER_SECOND);
        write_value::<i64>(pointer + offset + 8, value % NANOS_PER_SECOND);
    }
}

fn remaining_of(inner: &Inner) -> i64 {
    inner.next.map_or(0, |next| (next - monotonic_ns()).max(0))
}

fn read_event(pointer: usize, id: u64) -> Result<Event, i32> {
    // cite: bionic posix_timers.cpp#timer_create
    if pointer == 0 {
        return Ok(Event {
            notify: SIGEV_SIGNAL,
            signal: SIGALRM,
            value: id,
            callback: 0,
        });
    }
    let notify = read_value::<i32>(pointer + SIGEV_NOTIFY_OFFSET);
    let signal = read_value::<i32>(pointer + SIGEV_SIGNO_OFFSET);
    let value = read_value::<u64>(pointer + SIGEV_VALUE_OFFSET);
    let callback = read_value::<usize>(pointer + SIGEV_FUNCTION_OFFSET);
    match notify {
        SIGEV_NONE => Ok(Event {
            notify,
            signal: 0,
            value,
            callback: 0,
        }),
        SIGEV_SIGNAL | SIGEV_THREAD => {
            // cite: bionic signal.h#SIGRTMAX
            if !(1..=SIGNAL_COUNT).contains(&signal) {
                return Err(EINVAL);
            }
            // cite: bionic posix_timers.cpp#timer_create
            if notify == SIGEV_THREAD && callback == 0 {
                return Err(EINVAL);
            }
            Ok(Event {
                notify,
                signal,
                value,
                callback,
            })
        }
        _ => Err(EINVAL),
    }
}

fn spawn_callback(timer: &Arc<PosixTimer>, id: u64) -> Result<(), i32> {
    let shared = Arc::clone(timer);
    std::thread::Builder::new()
        .name(format!("POSIX timer {id}"))
        .stack_size(GUEST_STACK)
        .spawn(move || run_callback(shared))
        .map(|_| ())
        .map_err(|_| EAGAIN)
}

pub fn create(clock: i32, event: usize, id_pointer: usize) -> i64 {
    // cite: bionic posix_timers.cpp#timer_create
    if id_pointer == 0 {
        return error(EFAULT);
    }
    if matches!(clock, CLOCK_PROCESS_CPUTIME_ID | CLOCK_THREAD_CPUTIME_ID) || clock < 0 {
        missing(
            "POSIX timer on a CPU clock",
            "the host cannot arm a timer on consumed CPU time",
        );
        return error(EINVAL);
    }
    // cite: bionic time.h#CLOCK_REALTIME, CLOCK_MONOTONIC, CLOCK_BOOTTIME, CLOCK_TAI
    if !matches!(
        clock,
        CLOCK_REALTIME | CLOCK_MONOTONIC | CLOCK_BOOTTIME | CLOCK_TAI
    ) {
        return error(EINVAL);
    }
    if event != 0 && read_value::<i32>(event + SIGEV_NOTIFY_OFFSET) == SIGEV_THREAD_ID {
        missing(
            "POSIX timer with SIGEV_THREAD_ID",
            "the runtime cannot direct a timer signal at one guest thread",
        );
        return error(EINVAL);
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let event = match read_event(event, id) {
        Ok(event) => event,
        Err(code) => return error(code),
    };
    let timer = Arc::new(PosixTimer {
        clock,
        notify: event.notify,
        signal: event.signal,
        value: event.value,
        callback: event.callback,
        inner: Mutex::new(Inner::default()),
        thread: (event.notify == SIGEV_THREAD).then(Callback::default),
    });
    if event.notify == SIGEV_THREAD {
        if let Err(code) = spawn_callback(&timer, id) {
            return error(code);
        }
    }
    TIMERS
        .lock()
        .expect("posix timer registry")
        .push((id, timer));
    write_value::<u64>(id_pointer, id);
    0
}

pub fn delete(id: u64) -> i64 {
    // cite: bionic posix_timers.cpp#timer_delete
    let Some(timer) = take(id) else {
        return error(EINVAL);
    };
    timer.inner.lock().expect("posix timer state").generation += 1;
    stop_callback(&timer);
    0
}

pub fn set_time(id: u64, flags: i32, new_pointer: usize, old_pointer: usize) -> i64 {
    // cite: bionic posix_timers.cpp#timer_settime
    if new_pointer == 0 {
        return error(EINVAL);
    }
    let (interval, value) = match read_spec(new_pointer) {
        Ok(spec) => spec,
        Err(code) => return error(code),
    };
    let Some(timer) = lookup(id) else {
        return error(EINVAL);
    };
    let mut inner = timer.inner.lock().expect("posix timer state");
    if old_pointer != 0 {
        write_spec(old_pointer, inner.interval, remaining_of(&inner));
    }
    inner.generation += 1;
    inner.overrun = 0;
    inner.interval = interval;
    inner.next = None;
    if value == 0 {
        return 0;
    }
    // cite: bionic time.h#TIMER_ABSTIME
    let relative = if flags & TIMER_ABSTIME != 0 {
        value.saturating_sub(clock_ns(timer.clock)).max(0)
    } else {
        value
    };
    let deadline = monotonic_ns().saturating_add(relative);
    inner.next = Some(deadline);
    let generation = inner.generation;
    drop(inner);
    schedule(id, deadline, generation);
    0
}

pub fn register() {
    in_libc("timer_create", |context| {
        let result = create(context.arg_i32(0), context.arg_ptr(1), context.arg_ptr(2));
        finish_int(context, result);
    });
    in_libc("timer_delete", |context| {
        let result = delete(context.arg_u64(0));
        finish_int(context, result);
    });
    in_libc("timer_settime", |context| {
        let result = set_time(
            context.arg_u64(0),
            context.arg_i32(1),
            context.arg_ptr(2),
            context.arg_ptr(3),
        );
        finish_int(context, result);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::bridge::handler_address;
    use crate::native::bridge_test_support::register_all;

    const CLOCK_MONOTONIC_RAW: i32 = 4;

    fn event(notify: i32, signal: i32, value: u64, callback: usize) -> [u64; 8] {
        let mut block = [0u64; 8];
        block[0] = value;
        block[1] = u64::from(signal as u32) | (u64::from(notify as u32) << 32);
        block[2] = callback as u64;
        block
    }

    fn spec(interval: (i64, i64), value: (i64, i64)) -> [i64; 4] {
        [interval.0, interval.1, value.0, value.1]
    }

    fn address_of<T>(value: &mut T) -> usize {
        value as *mut T as usize
    }

    fn create_timer(clock: i32, event: &mut [u64; 8]) -> u64 {
        let mut id = 0u64;
        let outcome = create(clock, address_of(event), address_of(&mut id));
        assert_eq!(outcome, 0, "timer_create failed");
        assert_ne!(id, 0, "timer_t must be a non-null handle");
        id
    }

    fn read_back(pointer: usize) -> ((i64, i64), (i64, i64)) {
        (
            read_timespec(pointer + ITIMERSPEC_INTERVAL_OFFSET),
            read_timespec(pointer + ITIMERSPEC_VALUE_OFFSET),
        )
    }

    #[test]
    fn a_null_sigevent_selects_sigev_signal_with_sigalrm_and_the_timer_id_as_value() {
        // cite: bionic posix_timers.cpp#timer_create
        let mut id = 0u64;
        assert_eq!(create(CLOCK_MONOTONIC, 0, address_of(&mut id)), 0);
        let timer = lookup(id).expect("timer is registered");
        assert_eq!(timer.notify, SIGEV_SIGNAL);
        assert_eq!(timer.signal, SIGALRM);
        assert_eq!(timer.value, id);
        assert_eq!(delete(id), 0);
    }

    #[test]
    fn sigev_none_and_sigev_signal_keep_the_sigev_value_and_reject_a_signal_outside_the_realtime_range(
    ) {
        // cite: bionic signal.h#SIGRTMAX
        let mut none = event(SIGEV_NONE, 0, 0xfeed, 0);
        let id = create_timer(CLOCK_REALTIME, &mut none);
        assert_eq!(lookup(id).expect("timer").value, 0xfeed);
        assert_eq!(delete(id), 0);

        let mut valid = event(SIGEV_SIGNAL, SIGNAL_COUNT, 7, 0);
        let id = create_timer(CLOCK_REALTIME, &mut valid);
        assert_eq!(lookup(id).expect("timer").signal, SIGNAL_COUNT);
        assert_eq!(delete(id), 0);

        for signal in [0, -1, SIGNAL_COUNT + 1] {
            let mut invalid = event(SIGEV_SIGNAL, signal, 0, 0);
            let mut id = 0u64;
            assert_eq!(
                create(
                    CLOCK_REALTIME,
                    address_of(&mut invalid),
                    address_of(&mut id)
                ),
                error(EINVAL),
                "signal {signal}"
            );
        }
    }

    #[test]
    fn sigev_thread_requires_a_callback_and_an_unknown_notify_mode_is_rejected() {
        // cite: bionic posix_timers.cpp#timer_create
        let mut missing_callback = event(SIGEV_THREAD, SIGALRM, 0, 0);
        let mut id = 0u64;
        assert_eq!(
            create(
                CLOCK_REALTIME,
                address_of(&mut missing_callback),
                address_of(&mut id)
            ),
            error(EINVAL)
        );

        let mut unknown = event(3, SIGALRM, 0, 0);
        assert_eq!(
            create(
                CLOCK_REALTIME,
                address_of(&mut unknown),
                address_of(&mut id)
            ),
            error(EINVAL)
        );

        let mut thread_directed = event(SIGEV_THREAD_ID, SIGALRM, 0, 0);
        assert_eq!(
            create(
                CLOCK_REALTIME,
                address_of(&mut thread_directed),
                address_of(&mut id)
            ),
            error(EINVAL)
        );
    }

    #[test]
    fn only_the_clocks_that_carry_a_posix_timer_are_accepted() {
        // cite: bionic time.h#CLOCK_REALTIME, CLOCK_MONOTONIC, CLOCK_BOOTTIME, CLOCK_TAI
        for clock in [CLOCK_REALTIME, CLOCK_MONOTONIC, CLOCK_BOOTTIME, CLOCK_TAI] {
            let mut none = event(SIGEV_NONE, 0, 0, 0);
            let id = create_timer(clock, &mut none);
            assert_eq!(delete(id), 0, "clock {clock}");
        }
        for clock in [CLOCK_MONOTONIC_RAW, 5, 6, 8, 9, 12, -6] {
            let mut none = event(SIGEV_NONE, 0, 0, 0);
            let mut id = 0u64;
            assert_eq!(
                create(clock, address_of(&mut none), address_of(&mut id)),
                error(EINVAL),
                "clock {clock}"
            );
        }
        let mut none = event(SIGEV_NONE, 0, 0, 0);
        assert_eq!(
            create(CLOCK_MONOTONIC, address_of(&mut none), 0),
            error(EFAULT)
        );
    }

    #[test]
    fn timer_settime_rejects_a_missing_or_malformed_itimerspec() {
        // cite: bionic time.h#itimerspec
        let mut none = event(SIGEV_NONE, 0, 0, 0);
        let id = create_timer(CLOCK_MONOTONIC, &mut none);
        assert_eq!(set_time(id, 0, 0, 0), error(EINVAL));
        for malformed in [
            spec((0, 0), (-1, 0)),
            spec((0, 0), (0, NANOS_PER_SECOND)),
            spec((0, 0), (0, -1)),
            spec((-1, 0), (0, 0)),
            spec((0, NANOS_PER_SECOND), (0, 0)),
        ] {
            let mut block = malformed;
            assert_eq!(
                set_time(id, 0, address_of(&mut block), 0),
                error(EINVAL),
                "{malformed:?}"
            );
        }
        assert_eq!(delete(id), 0);
        let mut block = spec((0, 0), (0, 0));
        assert_eq!(set_time(id, 0, address_of(&mut block), 0), error(EINVAL));
    }

    #[test]
    fn timer_settime_reports_the_previous_interval_and_remaining_time_before_rearming() {
        // cite: bionic time.h#itimerspec
        let mut none = event(SIGEV_NONE, 0, 0, 0);
        let id = create_timer(CLOCK_MONOTONIC, &mut none);
        let mut armed = spec((0, 20_000_000), (0, 20_000_000));
        assert_eq!(set_time(id, 0, address_of(&mut armed), 0), 0);
        std::thread::sleep(Duration::from_millis(70));
        let mut previous = spec((0, 0), (0, 0));
        let mut disarmed = spec((0, 0), (0, 0));
        assert_eq!(
            set_time(id, 0, address_of(&mut disarmed), address_of(&mut previous)),
            0
        );
        let (interval, value) = read_back(address_of(&mut previous));
        assert_eq!(interval, (0, 20_000_000));
        assert!(
            value.0 == 0 && value.1 > 0 && value.1 <= 20_000_000,
            "{value:?}"
        );
        assert_eq!(delete(id), 0);
    }

    #[test]
    fn a_one_shot_timer_reports_no_remaining_time_once_it_has_fired() {
        // cite: bionic time.h#itimerspec
        let mut none = event(SIGEV_NONE, 0, 0, 0);
        let id = create_timer(CLOCK_MONOTONIC, &mut none);
        let mut armed = spec((0, 0), (0, 20_000_000));
        assert_eq!(set_time(id, 0, address_of(&mut armed), 0), 0);
        std::thread::sleep(Duration::from_millis(70));
        let mut previous = spec((0, 0), (0, 0));
        let mut disarmed = spec((0, 0), (0, 0));
        assert_eq!(
            set_time(id, 0, address_of(&mut disarmed), address_of(&mut previous)),
            0
        );
        assert_eq!(read_back(address_of(&mut previous)), ((0, 0), (0, 0)));
        assert_eq!(delete(id), 0);
    }

    #[test]
    fn timer_settime_arms_relative_and_absolute_deadlines_on_the_timer_clock() {
        // cite: bionic time.h#TIMER_ABSTIME
        let mut none = event(SIGEV_NONE, 0, 0, 0);
        let id = create_timer(CLOCK_MONOTONIC, &mut none);
        let mut relative = spec((0, 0), (0, 500_000_000));
        assert_eq!(set_time(id, 0, address_of(&mut relative), 0), 0);
        let remaining = remaining_of(&lookup(id).expect("timer").inner.lock().expect("state"));
        assert!(
            remaining > 400_000_000 && remaining <= 500_000_000,
            "{remaining}"
        );

        let now = clocks::now(CLOCK_MONOTONIC).expect("monotonic clock");
        let mut absolute = spec((0, 0), (now.tv_sec + 1, now.tv_nsec));
        assert_eq!(set_time(id, TIMER_ABSTIME, address_of(&mut absolute), 0), 0);
        let remaining = remaining_of(&lookup(id).expect("timer").inner.lock().expect("state"));
        assert!(
            remaining > 900_000_000 && remaining <= 1_000_000_000,
            "{remaining}"
        );

        let mut past = spec((0, 0), (now.tv_sec - 60, 0));
        assert_eq!(set_time(id, TIMER_ABSTIME, address_of(&mut past), 0), 0);
        let remaining = remaining_of(&lookup(id).expect("timer").inner.lock().expect("state"));
        assert!(remaining <= 1_000_000, "{remaining}");
        assert_eq!(delete(id), 0);
    }

    #[test]
    fn timer_delete_releases_the_id_and_rejects_an_unknown_one() {
        // cite: bionic posix_timers.cpp#timer_delete
        let mut none = event(SIGEV_NONE, 0, 0, 0);
        let id = create_timer(CLOCK_MONOTONIC, &mut none);
        assert!(lookup(id).is_some());
        assert_eq!(delete(id), 0);
        assert!(lookup(id).is_none());
        assert_eq!(delete(id), error(EINVAL));
        let mut block = spec((0, 0), (0, 0));
        assert_eq!(set_time(id, 0, address_of(&mut block), 0), error(EINVAL));
    }

    #[test]
    fn a_thread_timer_wakes_its_callback_thread_and_stops_it_on_delete() {
        // cite: bionic posix_timers.cpp#timer_create, timer_delete
        let timer = PosixTimer {
            clock: CLOCK_MONOTONIC,
            notify: SIGEV_THREAD,
            signal: SIGALRM,
            value: 0,
            callback: 0,
            inner: Mutex::new(Inner::default()),
            thread: Some(Callback::default()),
        };
        let state = || {
            timer
                .thread
                .as_ref()
                .expect("callback")
                .state
                .lock()
                .expect("state")
        };
        assert!(!state().pending);
        ring(&timer);
        assert!(state().pending);
        stop_callback(&timer);
        assert!(state().stopped);
    }

    #[test]
    fn timer_create_and_timer_delete_report_errno_through_the_registered_handlers() {
        // cite: bionic posix_timers.cpp#timer_create, timer_delete
        register_all();
        let mut id = 0u64;
        let created = CallBuilder::new(handler_address("timer_create").expect("timer_create"))
            .i32(CLOCK_MONOTONIC_RAW)
            .ptr(0)
            .ptr(address_of(&mut id))
            .invoke()
            .expect("timer_create")
            .i32();
        assert_eq!(created, -1);
        assert_eq!(unsafe { *libc::__error() }, EINVAL);

        let deleted = CallBuilder::new(handler_address("timer_delete").expect("timer_delete"))
            .ptr(0)
            .invoke()
            .expect("timer_delete")
            .i32();
        assert_eq!(deleted, -1);
        assert_eq!(unsafe { *libc::__error() }, EINVAL);
    }
}
