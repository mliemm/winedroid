#![cfg(all(target_arch = "aarch64", target_os = "macos"))]

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use super::bionic::abs_timeout::{Deadline, CLOCK_MONOTONIC};
use super::bionic::doorbell::Doorbell;
use super::bionic::fd_table;
use super::bionic::guest_mem::write_value;
use super::bridge::register_handler_in;
use super::call_assign::CallBuilder;
use super::host_log;

const LIBANDROID: &str = "libandroid.so";

// cite: frameworks-native looper.h#ALOOPER_POLL_WAKE, ALOOPER_POLL_CALLBACK, ALOOPER_POLL_TIMEOUT, ALOOPER_POLL_ERROR
const POLL_WAKE: i32 = -1;
const POLL_CALLBACK: i32 = -2;
const POLL_TIMEOUT: i32 = -3;
const POLL_ERROR: i32 = -4;

// cite: frameworks-native looper.h#ALOOPER_EVENT_INPUT, ALOOPER_EVENT_OUTPUT, ALOOPER_EVENT_ERROR, ALOOPER_EVENT_HANGUP
const EVENT_INPUT: i32 = 1 << 0;
const EVENT_OUTPUT: i32 = 1 << 1;
const EVENT_ERROR: i32 = 1 << 2;
const EVENT_HANGUP: i32 = 1 << 3;

// cite: frameworks-native looper.h#ALOOPER_PREPARE_ALLOW_NON_CALLBACKS
const PREPARE_ALLOW_NON_CALLBACKS: i32 = 1 << 0;

#[derive(Clone)]
struct Request {
    fd: i32,
    ident: i32,
    events: i32,
    callback: usize,
    data: usize,
}

#[derive(Clone)]
struct Response {
    seq: u64,
    events: i32,
    request: Request,
}

struct Looper {
    allow_non_callbacks: bool,
    requests: HashMap<u64, Request>,
    sequence_by_fd: HashMap<i32, u64>,
    next_request_seq: u64,
    responses: Vec<Response>,
    response_index: usize,
    bell: Doorbell,
    strong: usize,
}

static LOOPERS: OnceLock<Mutex<HashMap<u64, Arc<Mutex<Looper>>>>> = OnceLock::new();
static NEXT_LOOPER: AtomicU64 = AtomicU64::new(1);

fn loopers() -> MutexGuard<'static, HashMap<u64, Arc<Mutex<Looper>>>> {
    LOOPERS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn looper_of(id: u64) -> Option<Arc<Mutex<Looper>>> {
    loopers().get(&id).cloned()
}

struct ThreadLooper(u64);

impl Drop for ThreadLooper {
    fn drop(&mut self) {
        release(self.0);
    }
}

thread_local! {
    static THREAD_LOOPER: RefCell<Option<ThreadLooper>> = const { RefCell::new(None) };
}

fn looper_for_thread() -> Option<u64> {
    THREAD_LOOPER.with(|slot| slot.borrow().as_ref().map(|looper| looper.0))
}

fn set_looper_for_thread(id: u64) {
    THREAD_LOOPER.with(|slot| *slot.borrow_mut() = Some(ThreadLooper(id)));
}

// cite: frameworks-base looper.cpp#ALooper_prepare
// cite: frameworks-native looper.h#ALooper_prepare
fn prepare(opts: i32) -> Result<u64, String> {
    let allow_non_callbacks = opts & PREPARE_ALLOW_NON_CALLBACKS != 0;
    if let Some(id) = looper_for_thread() {
        if let Some(looper) = looper_of(id) {
            let state = looper.lock().expect("looper state");
            if state.allow_non_callbacks != allow_non_callbacks {
                host_log::line("Looper already prepared for this thread with a different value for the LOOPER_PREPARE_ALLOW_NON_CALLBACKS option.");
            }
        }
        return Ok(id);
    }
    let bell = Doorbell::new().map_err(|failure| {
        format!(
            "ALooper_prepare could not create the wake event fd: errno {}",
            -failure
        )
    })?;
    let id = NEXT_LOOPER.fetch_add(1, Ordering::Relaxed);
    let looper = Arc::new(Mutex::new(Looper {
        allow_non_callbacks,
        requests: HashMap::new(),
        sequence_by_fd: HashMap::new(),
        next_request_seq: 1,
        responses: Vec::new(),
        response_index: 0,
        bell,
        strong: 1,
    }));
    loopers().insert(id, looper);
    set_looper_for_thread(id);
    Ok(id)
}

// cite: frameworks-base looper.cpp#ALooper_addFd
// cite: frameworks-native looper.h#ALooper_addFd
fn add_fd(id: u64, fd: i32, ident: i32, events: i32, callback: usize, data: usize) -> i32 {
    let Some(looper) = looper_of(id) else {
        return -1;
    };
    let mut state = looper.lock().expect("looper state");
    let ident = if callback != 0 {
        POLL_CALLBACK
    } else {
        if !state.allow_non_callbacks {
            host_log::line("Invalid attempt to set NULL callback but not allowed for this looper.");
            return -1;
        }
        if ident < 0 {
            host_log::line("Invalid attempt to set NULL callback with ident < 0.");
            return -1;
        }
        ident
    };
    if !fd_table::contains(fd) {
        host_log::line(&format!(
            "Error adding epoll events for fd {fd}: Bad file descriptor"
        ));
        return -1;
    }
    let seq = state.next_request_seq;
    state.next_request_seq += 1;
    if let Some(previous) = state.sequence_by_fd.insert(fd, seq) {
        state.requests.remove(&previous);
    }
    state.requests.insert(
        seq,
        Request {
            fd,
            ident,
            events,
            callback,
            data,
        },
    );
    1
}

// cite: frameworks-base looper.cpp#ALooper_removeFd
// cite: frameworks-native looper.h#ALooper_removeFd
fn remove_fd(id: u64, fd: i32) -> i32 {
    let Some(looper) = looper_of(id) else {
        return 0;
    };
    let mut state = looper.lock().expect("looper state");
    let Some(seq) = state.sequence_by_fd.get(&fd).copied() else {
        return 0;
    };
    remove_sequence(&mut state, seq)
}

// cite: frameworks-native looper.h#ALooper_removeFd
fn remove_sequence(state: &mut Looper, seq: u64) -> i32 {
    let Some(request) = state.requests.remove(&seq) else {
        return 0;
    };
    state.sequence_by_fd.remove(&request.fd);
    1
}

// cite: frameworks-base looper.cpp#ALooper_wake
// cite: frameworks-native looper.h#ALooper_wake
fn wake(id: u64) {
    let Some(looper) = looper_of(id) else {
        return;
    };
    looper.lock().expect("looper state").bell.ring();
}

// cite: frameworks-base looper.cpp#ALooper_pollAll
// cite: frameworks-native looper.h#ALooper_pollAll
fn poll_all(
    looper: &Arc<Mutex<Looper>>,
    timeout_millis: i32,
    out_fd: usize,
    out_events: usize,
    out_data: usize,
) -> Result<i32, String> {
    if timeout_millis <= 0 {
        loop {
            let result = poll_once(looper, timeout_millis, out_fd, out_events, out_data)?;
            if result != POLL_CALLBACK {
                return Ok(result);
            }
        }
    }
    let deadline = Deadline::after_ns(CLOCK_MONOTONIC, i64::from(timeout_millis) * 1_000_000);
    let mut timeout = timeout_millis;
    loop {
        let result = poll_once(looper, timeout, out_fd, out_events, out_data)?;
        if result != POLL_CALLBACK {
            return Ok(result);
        }
        timeout = to_millisecond_timeout_delay(deadline.remaining_ns());
        if timeout == 0 {
            return Ok(POLL_TIMEOUT);
        }
    }
}

// cite: frameworks-native looper.h#ALooper_pollAll
fn poll_once(
    looper: &Arc<Mutex<Looper>>,
    timeout_millis: i32,
    out_fd: usize,
    out_events: usize,
    out_data: usize,
) -> Result<i32, String> {
    let mut result = 0;
    loop {
        {
            let mut state = looper.lock().expect("looper state");
            while state.response_index < state.responses.len() {
                let response = state.responses[state.response_index].clone();
                state.response_index += 1;
                if response.request.ident >= 0 {
                    if out_fd != 0 {
                        write_value::<i32>(out_fd, response.request.fd);
                    }
                    if out_events != 0 {
                        write_value::<i32>(out_events, response.events);
                    }
                    if out_data != 0 {
                        write_value::<usize>(out_data, response.request.data);
                    }
                    return Ok(response.request.ident);
                }
            }
        }
        if result != 0 {
            if out_fd != 0 {
                write_value::<i32>(out_fd, 0);
            }
            if out_events != 0 {
                write_value::<i32>(out_events, 0);
            }
            if out_data != 0 {
                write_value::<usize>(out_data, 0);
            }
            return Ok(result);
        }
        result = poll_inner(looper, timeout_millis)?;
    }
}

// cite: frameworks-native looper.h#ALooper_pollAll, ALooper_callbackFunc
fn poll_inner(looper: &Arc<Mutex<Looper>>, timeout_millis: i32) -> Result<i32, String> {
    let (mut pollfds, seqs) = {
        let mut state = looper.lock().expect("looper state");
        state.responses.clear();
        state.response_index = 0;
        let mut pollfds = Vec::with_capacity(state.requests.len() + 1);
        pollfds.push(libc::pollfd {
            fd: state.bell.guest,
            events: libc::POLLIN,
            revents: 0,
        });
        let mut seqs = Vec::with_capacity(state.requests.len());
        for (seq, request) in state.requests.iter() {
            pollfds.push(libc::pollfd {
                fd: request.fd,
                events: epoll_events(request.events),
                revents: 0,
            });
            seqs.push(*seq);
        }
        (pollfds, seqs)
    };
    let count = unsafe {
        libc::poll(
            pollfds.as_mut_ptr(),
            pollfds.len() as libc::nfds_t,
            timeout_millis,
        )
    };
    let mut result = POLL_WAKE;
    if count < 0 {
        let failure = std::io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or_default();
        if failure != libc::EINTR {
            host_log::line(&format!("Poll failed with an unexpected error: {failure}"));
            result = POLL_ERROR;
        }
    } else if count == 0 {
        result = POLL_TIMEOUT;
    } else {
        let mut state = looper.lock().expect("looper state");
        if pollfds[0].revents & libc::POLLIN != 0 {
            state.bell.drain();
        }
        for (index, seq) in seqs.iter().enumerate() {
            let events = alooper_events(pollfds[index + 1].revents);
            if events == 0 {
                continue;
            }
            let Some(request) = state.requests.get(seq).cloned() else {
                continue;
            };
            state.responses.push(Response {
                seq: *seq,
                events,
                request,
            });
        }
    }
    let responses = looper.lock().expect("looper state").responses.clone();
    for response in responses {
        if response.request.ident != POLL_CALLBACK {
            continue;
        }
        let outcome = CallBuilder::new(response.request.callback)
            .i32(response.request.fd)
            .i32(response.events)
            .ptr(response.request.data)
            .invoke()
            .map_err(|error| error.to_string())?;
        if outcome.i32() == 0 {
            let mut state = looper.lock().expect("looper state");
            remove_sequence(&mut state, response.seq);
        }
        result = POLL_CALLBACK;
    }
    Ok(result)
}

// cite: frameworks-native looper.h#ALOOPER_EVENT_INPUT, ALOOPER_EVENT_OUTPUT
fn epoll_events(events: i32) -> i16 {
    let mut requested = 0;
    if events & EVENT_INPUT != 0 {
        requested |= libc::POLLIN;
    }
    if events & EVENT_OUTPUT != 0 {
        requested |= libc::POLLOUT;
    }
    requested
}

// cite: frameworks-native looper.h#ALOOPER_EVENT_ERROR, ALOOPER_EVENT_HANGUP
fn alooper_events(revents: i16) -> i32 {
    let mut events = 0;
    if revents & libc::POLLIN != 0 {
        events |= EVENT_INPUT;
    }
    if revents & libc::POLLOUT != 0 {
        events |= EVENT_OUTPUT;
    }
    if revents & libc::POLLERR != 0 {
        events |= EVENT_ERROR;
    }
    if revents & libc::POLLHUP != 0 {
        events |= EVENT_HANGUP;
    }
    events
}

// cite: frameworks-native looper.h#ALooper_pollAll
fn to_millisecond_timeout_delay(remaining_ns: i64) -> i32 {
    if remaining_ns <= 0 {
        return 0;
    }
    if remaining_ns > i64::from(i32::MAX - 1) * 1_000_000 {
        return -1;
    }
    ((remaining_ns + 999_999) / 1_000_000) as i32
}

// cite: frameworks-base looper.cpp#ALooper_acquire
// cite: frameworks-native looper.h#ALooper_acquire
fn acquire(id: u64) {
    let Some(looper) = looper_of(id) else {
        return;
    };
    let mut state = looper.lock().expect("looper state");
    state.strong = state.strong.saturating_add(1);
}

// cite: frameworks-base looper.cpp#ALooper_release
// cite: frameworks-native looper.h#ALooper_release
fn release(id: u64) {
    let mut table = loopers();
    let Some(looper) = table.get(&id).cloned() else {
        return;
    };
    let mut state = looper.lock().expect("looper state");
    state.strong = state.strong.saturating_sub(1);
    let dead = state.strong == 0;
    drop(state);
    if dead {
        table.remove(&id);
    }
}

pub(super) fn register() {
    // cite: frameworks-base looper.cpp#ALooper_prepare
    register_handler_in(LIBANDROID, "ALooper_prepare", |context| {
        let opts = context.arg_i32(0);
        match prepare(opts) {
            Ok(id) => context.ret_ptr(id as usize),
            Err(message) => {
                context.fail(message);
                context.ret_ptr(0);
            }
        }
    });

    // cite: frameworks-base looper.cpp#ALooper_forThread
    register_handler_in(LIBANDROID, "ALooper_forThread", |context| {
        context.ret_ptr(looper_for_thread().unwrap_or_default() as usize);
    });

    // cite: frameworks-base looper.cpp#ALooper_acquire
    register_handler_in(LIBANDROID, "ALooper_acquire", |context| {
        acquire(context.arg_ptr(0) as u64);
    });

    // cite: frameworks-base looper.cpp#ALooper_release
    register_handler_in(LIBANDROID, "ALooper_release", |context| {
        release(context.arg_ptr(0) as u64);
    });

    // cite: frameworks-base looper.cpp#ALooper_addFd
    register_handler_in(LIBANDROID, "ALooper_addFd", |context| {
        let id = context.arg_ptr(0) as u64;
        let fd = context.arg_i32(1);
        let ident = context.arg_i32(2);
        let events = context.arg_i32(3);
        let callback = context.arg_ptr(4);
        let data = context.arg_ptr(5);
        context.ret_i32(add_fd(id, fd, ident, events, callback, data));
    });

    // cite: frameworks-base looper.cpp#ALooper_removeFd
    register_handler_in(LIBANDROID, "ALooper_removeFd", |context| {
        let id = context.arg_ptr(0) as u64;
        let fd = context.arg_i32(1);
        context.ret_i32(remove_fd(id, fd));
    });

    // cite: frameworks-base looper.cpp#ALooper_wake
    register_handler_in(LIBANDROID, "ALooper_wake", |context| {
        wake(context.arg_ptr(0) as u64);
    });

    // cite: frameworks-base looper.cpp#ALooper_pollAll
    register_handler_in(LIBANDROID, "ALooper_pollAll", |context| {
        let timeout_millis = context.arg_i32(0);
        let out_fd = context.arg_ptr(1);
        let out_events = context.arg_ptr(2);
        let out_data = context.arg_ptr(3);
        let Some(id) = looper_for_thread() else {
            host_log::line("ALooper_pollAll: No looper for this thread!");
            context.ret_i32(POLL_ERROR);
            return;
        };
        let Some(looper) = looper_of(id) else {
            context.ret_i32(POLL_ERROR);
            return;
        };
        match poll_all(&looper, timeout_millis, out_fd, out_events, out_data) {
            Ok(result) => context.ret_i32(result),
            Err(message) => {
                context.fail(message);
                context.ret_i32(POLL_ERROR);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicI32;
    use std::sync::OnceLock;

    use super::super::bionic::fd_table::{FdEntry, FdKind};
    use super::super::bridge::register_handler;
    use super::*;

    static CALLBACK_STUB: OnceLock<usize> = OnceLock::new();
    static CALLBACK_SEEN: Mutex<Vec<(i32, i32, usize)>> = Mutex::new(Vec::new());
    static CALLBACK_RESULT: AtomicI32 = AtomicI32::new(1);

    fn on_own_thread<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::spawn(body).join().expect("looper test thread")
    }

    fn callback_stub() -> usize {
        *CALLBACK_STUB.get_or_init(|| {
            register_handler("fx_alooper_callback", |context| {
                let fd = context.arg_i32(0);
                let events = context.arg_i32(1);
                let data = context.arg_ptr(2);
                CALLBACK_SEEN
                    .lock()
                    .expect("callback log")
                    .push((fd, events, data));
                context.ret_i32(CALLBACK_RESULT.load(Ordering::SeqCst));
            })
        })
    }

    fn pipe_pair() -> (i32, i32) {
        let mut ends = [0i32; 2];
        assert_eq!(unsafe { libc::pipe(ends.as_mut_ptr()) }, 0);
        for fd in ends {
            fd_table::adopt(fd, FdEntry::new(FdKind::Host, "pipe", 0));
        }
        (ends[0], ends[1])
    }

    fn close_pair(read: i32, write: i32) {
        for fd in [read, write] {
            fd_table::take(fd);
            unsafe { libc::close(fd) };
        }
    }

    fn write_byte(fd: i32) {
        assert_eq!(
            unsafe { libc::write(fd, b"x".as_ptr() as *const libc::c_void, 1) },
            1
        );
    }

    #[test]
    fn poll_all_returns_the_ident_of_a_callbackless_fd() {
        // cite: frameworks-native looper.h#ALooper_pollAll
        on_own_thread(|| {
            let id = prepare(PREPARE_ALLOW_NON_CALLBACKS).expect("prepare");
            let (read, write) = pipe_pair();
            assert_eq!(add_fd(id, read, 7, EVENT_INPUT, 0, 0x1234), 1);
            write_byte(write);
            let (mut out_fd, mut out_events, mut out_data) = (0i32, 0i32, 0usize);
            let result = poll_all(
                &looper_of(id).expect("looper"),
                0,
                &mut out_fd as *mut i32 as usize,
                &mut out_events as *mut i32 as usize,
                &mut out_data as *mut usize as usize,
            )
            .expect("poll");
            assert_eq!(result, 7);
            assert_eq!(out_fd, read);
            assert_eq!(out_events, EVENT_INPUT);
            assert_eq!(out_data, 0x1234);
            close_pair(read, write);
        });
    }

    #[test]
    fn poll_all_returns_poll_timeout_when_no_fd_is_ready() {
        // cite: frameworks-native looper.h#ALOOPER_POLL_TIMEOUT
        on_own_thread(|| {
            let id = prepare(0).expect("prepare");
            let result = poll_all(&looper_of(id).expect("looper"), 0, 0, 0, 0).expect("poll");
            assert_eq!(result, POLL_TIMEOUT);
        });
    }

    #[test]
    fn poll_all_returns_poll_wake_after_wake() {
        // cite: frameworks-native looper.h#ALOOPER_POLL_WAKE
        on_own_thread(|| {
            let id = prepare(0).expect("prepare");
            wake(id);
            let result = poll_all(&looper_of(id).expect("looper"), 0, 0, 0, 0).expect("poll");
            assert_eq!(result, POLL_WAKE);
        });
    }

    #[test]
    fn add_fd_rejects_a_null_callback_without_allow_non_callbacks() {
        // cite: frameworks-native looper.h#ALOOPER_PREPARE_ALLOW_NON_CALLBACKS
        on_own_thread(|| {
            let id = prepare(0).expect("prepare");
            let (read, write) = pipe_pair();
            assert_eq!(add_fd(id, read, 3, EVENT_INPUT, 0, 0), -1);
            close_pair(read, write);
        });
    }

    #[test]
    fn add_fd_rejects_a_null_callback_with_a_negative_ident() {
        // cite: frameworks-native looper.h#ALooper_addFd
        on_own_thread(|| {
            let id = prepare(PREPARE_ALLOW_NON_CALLBACKS).expect("prepare");
            let (read, write) = pipe_pair();
            assert_eq!(add_fd(id, read, -1, EVENT_INPUT, 0, 0), -1);
            close_pair(read, write);
        });
    }

    #[test]
    fn add_fd_forces_poll_callback_ident_when_a_callback_is_given() {
        // cite: frameworks-native looper.h#ALooper_addFd
        on_own_thread(|| {
            let id = prepare(0).expect("prepare");
            let (read, write) = pipe_pair();
            assert_eq!(add_fd(id, read, 5, EVENT_INPUT, callback_stub(), 0), 1);
            let looper = looper_of(id).expect("looper");
            let state = looper.lock().expect("looper state");
            let seq = state.sequence_by_fd.get(&read).copied().expect("sequence");
            assert_eq!(
                state.requests.get(&seq).expect("request").ident,
                POLL_CALLBACK
            );
            drop(state);
            close_pair(read, write);
        });
    }

    #[test]
    fn add_fd_replaces_a_previously_added_fd() {
        // cite: frameworks-native looper.h#ALooper_addFd
        on_own_thread(|| {
            let id = prepare(PREPARE_ALLOW_NON_CALLBACKS).expect("prepare");
            let (read, write) = pipe_pair();
            assert_eq!(add_fd(id, read, 1, EVENT_INPUT, 0, 0), 1);
            assert_eq!(add_fd(id, read, 2, EVENT_INPUT, 0, 0), 1);
            let looper = looper_of(id).expect("looper");
            let state = looper.lock().expect("looper state");
            assert_eq!(state.requests.len(), 1);
            let seq = state.sequence_by_fd.get(&read).copied().expect("sequence");
            assert_eq!(state.requests.get(&seq).expect("request").ident, 2);
            drop(state);
            close_pair(read, write);
        });
    }

    #[test]
    fn remove_fd_returns_zero_for_an_unregistered_fd() {
        // cite: frameworks-native looper.h#ALooper_removeFd
        on_own_thread(|| {
            let id = prepare(0).expect("prepare");
            assert_eq!(remove_fd(id, 99), 0);
        });
    }

    #[test]
    fn remove_fd_returns_one_and_unregisters_the_fd() {
        // cite: frameworks-native looper.h#ALooper_removeFd
        on_own_thread(|| {
            let id = prepare(PREPARE_ALLOW_NON_CALLBACKS).expect("prepare");
            let (read, write) = pipe_pair();
            assert_eq!(add_fd(id, read, 1, EVENT_INPUT, 0, 0), 1);
            assert_eq!(remove_fd(id, read), 1);
            assert_eq!(remove_fd(id, read), 0);
            close_pair(read, write);
        });
    }

    #[test]
    fn a_callback_returning_zero_unregisters_the_fd() {
        // cite: frameworks-native looper.h#ALooper_callbackFunc
        on_own_thread(|| {
            let id = prepare(0).expect("prepare");
            let (read, write) = pipe_pair();
            CALLBACK_SEEN.lock().expect("callback log").clear();
            CALLBACK_RESULT.store(0, Ordering::SeqCst);
            assert_eq!(add_fd(id, read, 0, EVENT_INPUT, callback_stub(), 0x99), 1);
            write_byte(write);
            let result = poll_all(&looper_of(id).expect("looper"), 0, 0, 0, 0).expect("poll");
            CALLBACK_RESULT.store(1, Ordering::SeqCst);
            assert_eq!(result, POLL_TIMEOUT);
            assert_eq!(
                *CALLBACK_SEEN.lock().expect("callback log"),
                vec![(read, EVENT_INPUT, 0x99)]
            );
            assert_eq!(remove_fd(id, read), 0);
            close_pair(read, write);
        });
    }

    #[test]
    fn prepare_returns_the_same_looper_for_a_thread() {
        // cite: frameworks-native looper.h#ALooper_prepare
        on_own_thread(|| {
            let first = prepare(0).expect("prepare");
            let second = prepare(PREPARE_ALLOW_NON_CALLBACKS).expect("prepare");
            assert_eq!(first, second);
            assert_eq!(looper_for_thread(), Some(first));
        });
    }

    #[test]
    fn for_thread_is_null_before_prepare() {
        // cite: frameworks-native looper.h#ALooper_forThread
        on_own_thread(|| {
            assert_eq!(looper_for_thread(), None);
        });
    }

    #[test]
    fn release_drops_the_looper_when_the_last_reference_goes() {
        // cite: frameworks-native looper.h#ALooper_acquire, ALooper_release
        on_own_thread(|| {
            let id = prepare(0).expect("prepare");
            acquire(id);
            release(id);
            assert!(looper_of(id).is_some());
            release(id);
            assert!(looper_of(id).is_none());
        });
    }

    #[test]
    fn to_millisecond_timeout_delay_rounds_up() {
        // cite: frameworks-native looper.h#ALooper_pollAll
        assert_eq!(to_millisecond_timeout_delay(0), 0);
        assert_eq!(to_millisecond_timeout_delay(-1), 0);
        assert_eq!(to_millisecond_timeout_delay(1), 1);
        assert_eq!(to_millisecond_timeout_delay(1_000_000), 1);
        assert_eq!(to_millisecond_timeout_delay(1_000_001), 2);
        assert_eq!(
            to_millisecond_timeout_delay(i64::from(i32::MAX - 1) * 1_000_000),
            i32::MAX - 1
        );
        assert_eq!(
            to_millisecond_timeout_delay(i64::from(i32::MAX - 1) * 1_000_000 + 1),
            -1
        );
    }

    #[test]
    fn event_flags_map_between_alooper_and_poll() {
        // cite: frameworks-native looper.h#ALOOPER_EVENT_INPUT, ALOOPER_EVENT_OUTPUT
        assert_eq!(epoll_events(EVENT_INPUT), libc::POLLIN);
        assert_eq!(epoll_events(EVENT_OUTPUT), libc::POLLOUT);
        assert_eq!(
            epoll_events(EVENT_INPUT | EVENT_OUTPUT),
            libc::POLLIN | libc::POLLOUT
        );
        assert_eq!(epoll_events(EVENT_ERROR | EVENT_HANGUP), 0);
        // cite: frameworks-native looper.h#ALOOPER_EVENT_ERROR, ALOOPER_EVENT_HANGUP
        assert_eq!(alooper_events(libc::POLLIN), EVENT_INPUT);
        assert_eq!(alooper_events(libc::POLLOUT), EVENT_OUTPUT);
        assert_eq!(alooper_events(libc::POLLERR), EVENT_ERROR);
        assert_eq!(alooper_events(libc::POLLHUP), EVENT_HANGUP);
        assert_eq!(alooper_events(libc::POLLNVAL), 0);
    }
}
