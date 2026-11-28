use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{Thread, ThreadId};

use super::env::{self, Frame, JNI_EDETACHED, JNI_ERR, JNI_EVERSION, JNI_OK};
use super::*;
use crate::native::bionic::current_thread;
use crate::native::bionic::guest_mem::{cstr_bytes_bounded, read_value, write_value};
use crate::native::bridge::{register_handler, register_missing, CallContext};
use crate::native::futex::{self, Doorbell, ParkService};
use crate::native::guest_call::GuestResult;
use crate::native::{host_log, thread_list};

const MAX_THREAD_NAME_BYTES: usize = 4096;
const NATIVE_NAME_BYTES: usize = 15;
const JNI_VERSION_1_1: i32 = 0x10001;

type Job = dyn FnMut(&DexProgram, usize);

struct Request {
    job: *mut Job,
    done: AtomicBool,
    worker: Thread,
    attachment: bool,
}

struct Pending(*const Request);

unsafe impl Send for Pending {}

pub(super) struct Mailbox {
    owner: ThreadId,
    requests: Mutex<Option<VecDeque<Pending>>>,
    arrived: Condvar,
    waker: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    doorbell: Arc<Doorbell>,
}

impl Mailbox {
    fn requests(&self) -> MutexGuard<'_, Option<VecDeque<Pending>>> {
        self.requests.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn waker(&self) -> MutexGuard<'_, Option<Arc<dyn Fn() + Send + Sync>>> {
        self.waker.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next(&self, stop: &dyn Fn() -> bool) -> Option<Pending> {
        let mut requests = self.requests();
        if stop() {
            return None;
        }
        requests.as_mut()?.pop_front()
    }

    fn next_attachment(&self) -> Option<Pending> {
        let mut requests = self.requests();
        let queue = requests.as_mut()?;
        let index = queue
            .iter()
            .position(|Pending(request)| unsafe { (**request).attachment })?;

        queue.remove(index)
    }

    fn wait(&self, ready: &dyn Fn() -> bool) {
        let mut requests = self.requests();
        while requests.as_ref().is_some_and(VecDeque::is_empty) && !ready() {
            requests = self
                .arrived
                .wait(requests)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn notify(&self) {
        let _requests = self.requests();
        self.arrived.notify_all();
    }

    fn submit<'a>(
        &self,
        hand: Option<&Hand>,
        attachment: bool,
        job: &'a mut (dyn FnMut(&DexProgram, usize) + 'a),
    ) -> std::result::Result<(), String> {
        let job: *mut (dyn FnMut(&DexProgram, usize) + 'a) = job;
        let request = Request {
            job: unsafe {
                std::mem::transmute::<*mut (dyn FnMut(&DexProgram, usize) + 'a), *mut Job>(job)
            },
            done: AtomicBool::new(false),
            worker: std::thread::current(),
            attachment,
        };
        match self.requests().as_mut() {
            Some(queue) => queue.push_back(Pending(&request)),
            None => return Err("the Java VM was destroyed".to_owned()),
        }
        self.arrived.notify_all();
        self.doorbell.ring();
        let waker = self.waker().clone();
        if let Some(waker) = waker {
            waker();
        }
        while !request.done.load(Ordering::Acquire) {
            if hand.is_some_and(|hand| hand.run_pending(self)) {
                continue;
            }
            std::thread::park();
        }
        Ok(())
    }

    fn close(&self) {
        let pending = self.requests().take().unwrap_or_default();
        self.arrived.notify_all();
        for Pending(request) in pending {
            let request = unsafe { &*request };
            let worker = request.worker.clone();
            request.done.store(true, Ordering::Release);
            worker.unpark();
        }
    }
}

enum NativeCall {
    Idle,
    Pending(CallBuilder, usize),
    Running,
    Done(Result<GuestResult>),
}

pub(super) struct Hand {
    worker: Thread,
    env: usize,
    native: Mutex<NativeCall>,
}

impl Hand {
    fn new() -> Self {
        Self {
            worker: std::thread::current(),
            env: env::env_pointer(),
            native: Mutex::new(NativeCall::Idle),
        }
    }

    pub(super) fn env(&self) -> usize {
        self.env
    }

    fn native(&self) -> MutexGuard<'_, NativeCall> {
        self.native.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_done(&self) -> bool {
        matches!(*self.native(), NativeCall::Done(_))
    }

    fn run_pending(&self, mailbox: &Mailbox) -> bool {
        let (call, frame) = {
            let mut native = self.native();
            match std::mem::replace(&mut *native, NativeCall::Running) {
                NativeCall::Pending(call, frame) => (call, frame),
                other => {
                    *native = other;
                    return false;
                }
            }
        };
        NATIVE_FRAMES.with(|frames| frames.borrow_mut().push(frame));
        let result = call.invoke();
        NATIVE_FRAMES.with(|frames| frames.borrow_mut().pop());
        *self.native() = NativeCall::Done(result);
        mailbox.notify();
        true
    }
}

pub(super) struct Vm {
    functions: Box<usize>,
    mailbox: Arc<Mailbox>,
}

impl Vm {
    fn new() -> Self {
        let functions = Box::new(invoke_table());
        let mailbox = Arc::new(Mailbox {
            owner: std::thread::current().id(),
            requests: Mutex::new(Some(VecDeque::new())),
            arrived: Condvar::new(),
            waker: Mutex::new(None),
            doorbell: Arc::new(Doorbell::default()),
        });
        vms().insert(std::ptr::from_ref(&*functions) as usize, mailbox.clone());
        futex::install_park_service(&PARKED_RUNTIME);
        Self { functions, mailbox }
    }

    fn address(&self) -> usize {
        std::ptr::from_ref(&*self.functions) as usize
    }
}

impl Drop for Vm {
    fn drop(&mut self) {
        vms().remove(&self.address());
        self.mailbox.close();
    }
}

fn vms() -> MutexGuard<'static, HashMap<usize, Arc<Mailbox>>> {
    static VMS: OnceLock<Mutex<HashMap<usize, Arc<Mailbox>>>> = OnceLock::new();
    VMS.get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn mailbox_of(vm: usize) -> Option<Arc<Mailbox>> {
    vms().get(&vm).cloned()
}

pub(super) struct Attachment {
    thread: DexValue,
    hand: Arc<Hand>,
    refs: HashMap<usize, DexValue>,
    exception: Option<DexValue>,
}

#[derive(Clone)]
struct Attached {
    mailbox: Arc<Mailbox>,
    hand: Arc<Hand>,
    id: u64,
}

struct AttachedSlot(RefCell<Option<Attached>>);

impl Drop for AttachedSlot {
    fn drop(&mut self) {
        if self.0.get_mut().is_some() {
            // cite: art thread.cc#ThreadExitCallback
            host_log::line("FIXME: Native thread exited without calling DetachCurrentThread");
            if crate::missing::strict_enabled() {
                std::process::abort();
            }
        }
    }
}

thread_local! {
    static ATTACHED: AttachedSlot = const { AttachedSlot(RefCell::new(None)) };
    static NATIVE_FRAMES: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

fn in_native_call() -> bool {
    NATIVE_FRAMES.with(|frames| !frames.borrow().is_empty())
}

fn current() -> Option<Attached> {
    ATTACHED.with(|slot| slot.0.borrow().clone())
}

pub(super) fn is_attached() -> bool {
    current().is_some()
}

struct ParkedRuntime;

impl ParkService for ParkedRuntime {
    fn doorbell(&self) -> Option<Arc<Doorbell>> {
        env::with_active_frame(|frame| {
            let vm = frame.program.jni.vm.get()?;
            Some(vm.mailbox.doorbell.clone())
        })
        .flatten()
    }

    fn serve(&self, stop: &dyn Fn() -> bool) {
        env::with_active_frame(|frame| frame.program.serve_attached_threads(frame.depth + 1, stop));
    }
}

static PARKED_RUNTIME: ParkedRuntime = ParkedRuntime;

fn invoke_table() -> usize {
    static TABLE: OnceLock<usize> = OnceLock::new();
    *TABLE.get_or_init(|| {
        // cite: art java_vm_ext.cc#gJniInvokeInterface
        let mut table = [0; 8];
        for (index, name) in [(3, "DestroyJavaVM"), (7, "AttachCurrentThreadAsDaemon")] {
            table[index] = register_missing("JavaVM", name);
        }
        table[4] = register_handler("JavaVM.AttachCurrentThread", attach_current_thread);
        table[5] = register_handler("JavaVM.DetachCurrentThread", detach_current_thread);
        table[6] = register_handler("JavaVM.GetEnv", get_env);
        Box::leak(Box::new(table)).as_ptr() as usize
    })
}

pub(super) fn call(
    operation: &mut dyn FnMut(&Frame<'_>) -> Result<()>,
) -> Option<std::result::Result<(), String>> {
    let attached = current()?;
    let native_frame = NATIVE_FRAMES.with(|frames| frames.borrow().last().copied());
    let mut outcome = None;
    let submitted = attached
        .mailbox
        .submit(Some(&attached.hand), false, &mut |program, depth| {
            let result = match native_frame {
                Some(frame) => program.run_in_native_frame(&attached.hand, frame, operation),
                None => program.run_attached(attached.id, depth, operation),
            };
            outcome = Some(result.map_err(|error| error.to_string()));
        });
    Some(submitted.and_then(|()| outcome.unwrap_or_else(|| Err(destroyed()))))
}

pub(super) fn call_native(
    frame: &Frame<'_>,
    hand: &Hand,
    call: CallBuilder,
) -> Result<GuestResult> {
    // cite: art quick_jni_entrypoints.cc#artJniMethodStart
    let Some(vm) = frame.program.jni.vm.get() else {
        return Err(WinedroidError::new(
            "an attached thread ran a native method without a Java VM",
        ));
    };
    *hand.native() = NativeCall::Pending(call, std::ptr::from_ref(frame) as usize);
    hand.worker.unpark();
    loop {
        frame
            .program
            .serve_attached_threads(frame.depth + 1, &|| hand.is_done());
        {
            let mut native = hand.native();
            if matches!(*native, NativeCall::Done(_)) {
                if let NativeCall::Done(result) = std::mem::replace(&mut *native, NativeCall::Idle)
                {
                    return result;
                }
            }
        }
        vm.mailbox.wait(&|| hand.is_done());
    }
}

fn destroyed() -> String {
    "the Java VM was destroyed before it ran the call".to_owned()
}

fn get_env(context: &mut CallContext) {
    // cite: art java_vm_ext.cc#GetEnv, HandleGetEnv
    // cite: art jni_env_ext.cc#GetEnvHandler
    let output = context.arg_ptr(1);
    if output == 0 || mailbox_of(context.arg_ptr(0)).is_none() {
        context.ret_i32(JNI_ERR);
        return;
    }
    let version = context.arg_i32(2);
    if !env::frame_is_active() && !is_attached() {
        write_value(output, 0usize);
        context.ret_i32(JNI_EDETACHED);
    } else if !env::valid_version(version) && version != JNI_VERSION_1_1 {
        context.ret_i32(JNI_EVERSION);
    } else {
        write_value(output, env::env_pointer());
        context.ret_i32(JNI_OK);
    }
}

fn attach_current_thread(context: &mut CallContext) {
    // cite: art java_vm_ext.cc#AttachCurrentThread, AttachCurrentThreadInternal, IsBadJniVersion
    let output = context.arg_ptr(1);
    let Some(mailbox) = mailbox_of(context.arg_ptr(0)) else {
        context.ret_i32(JNI_ERR);
        return;
    };
    if output == 0 {
        context.ret_i32(JNI_ERR);
        return;
    }
    if env::frame_is_active() || is_attached() {
        write_value(output, env::env_pointer());
        context.ret_i32(JNI_OK);
        return;
    }
    if mailbox.owner == std::thread::current().id() {
        context.fail(
            "next missing primitive: AttachCurrentThread on the runtime thread outside a JNI call",
        );
        return;
    }
    let arguments = context.arg_ptr(2);
    let (name, group) = if arguments == 0 {
        (None, 0)
    } else {
        if !env::valid_version(read_value::<i32>(arguments)) {
            context.ret_i32(JNI_EVERSION);
            return;
        }
        let name = match thread_name(read_value::<usize>(arguments + 8)) {
            Ok(name) => name,
            Err(error) => {
                context.fail(format!("AttachCurrentThread: {error}"));
                return;
            }
        };
        (name, read_value::<usize>(arguments + 16))
    };
    let mut name = name;
    let hand = Arc::new(Hand::new());
    let mut outcome = None;
    let submitted = mailbox.submit(None, true, &mut |program, _| {
        outcome = Some(
            program
                .attach_thread(name.take(), group, hand.clone())
                .map_err(|error| error.to_string()),
        );
    });
    match submitted.and_then(|()| outcome.unwrap_or_else(|| Err(destroyed()))) {
        Ok((id, name)) => {
            // cite: art thread.cc#CreatePeer
            thread_list::set_name(current_thread::record(), native_thread_name(&name));
            ATTACHED.with(|slot| *slot.0.borrow_mut() = Some(Attached { mailbox, hand, id }));
            write_value(output, env::env_pointer());
            context.ret_i32(JNI_OK);
        }
        Err(error) => context.fail(format!("AttachCurrentThread: {error}")),
    }
}

fn detach_current_thread(context: &mut CallContext) {
    // cite: art java_vm_ext.cc#DetachCurrentThread
    // cite: art runtime.cc#DetachCurrentThread
    if mailbox_of(context.arg_ptr(0)).is_none() {
        context.ret_i32(JNI_ERR);
        return;
    }
    if env::frame_is_active() || in_native_call() {
        context.fail("DetachCurrentThread: attempting to detach while still running code");
        return;
    }
    let Some(attached) = current() else {
        context.ret_i32(JNI_ERR);
        return;
    };
    let mut outcome = None;
    let submitted = attached
        .mailbox
        .submit(Some(&attached.hand), false, &mut |program, _| {
            outcome = Some(
                program
                    .detach_thread(attached.id)
                    .map_err(|error| error.to_string()),
            );
        });
    ATTACHED.with(|slot| slot.0.borrow_mut().take());
    match submitted.and_then(|()| outcome.unwrap_or_else(|| Err(destroyed()))) {
        Ok(()) => context.ret_i32(JNI_OK),
        Err(error) => context.fail(format!("DetachCurrentThread: {error}")),
    }
}

fn thread_name(address: usize) -> Result<Option<String>> {
    if address == 0 {
        return Ok(None);
    }
    let bytes = cstr_bytes_bounded(address, MAX_THREAD_NAME_BYTES);
    if bytes.len() == MAX_THREAD_NAME_BYTES {
        return Err(WinedroidError::new("unterminated thread name"));
    }
    env::decode_new_string_utf(&bytes).map(Some)
}

fn native_thread_name(name: &str) -> &[u8] {
    // cite: art utils.cc#SetThreadName
    let bytes = name.as_bytes();
    let start =
        if bytes.len() < NATIVE_NAME_BYTES || bytes.contains(&b'@') || !bytes.contains(&b'.') {
            0
        } else {
            bytes.len() - NATIVE_NAME_BYTES
        };
    &bytes[start..bytes.len().min(start + NATIVE_NAME_BYTES)]
}

impl DexProgram {
    pub(in crate::dex_run) fn vm_pointer(&self) -> usize {
        self.jni.vm.get_or_init(Vm::new).address()
    }

    pub(in crate::dex_run) fn set_attached_thread_waker(&self, waker: Arc<dyn Fn() + Send + Sync>) {
        *self.jni.vm.get_or_init(Vm::new).mailbox.waker() = Some(waker);
    }

    pub(in crate::dex_run) fn serve_attachment_requests(&self) -> usize {
        let Some(vm) = self.jni.vm.get() else {
            return 0;
        };
        let mut served = 0;
        while let Some(Pending(request)) = vm.mailbox.next_attachment() {
            let request = unsafe { &*request };
            let worker = request.worker.clone();
            unsafe { (*request.job)(self, 0) };
            request.done.store(true, Ordering::Release);
            worker.unpark();
            served += 1;
        }
        served
    }

    pub(in crate::dex_run) fn serve_attached_threads(
        &self,
        depth: usize,
        stop: &dyn Fn() -> bool,
    ) -> usize {
        let Some(vm) = self.jni.vm.get() else {
            return 0;
        };
        let mut served = 0;
        while let Some(Pending(request)) = vm.mailbox.next(stop) {
            let request = unsafe { &*request };
            let worker = request.worker.clone();
            unsafe { (*request.job)(self, depth) };
            request.done.store(true, Ordering::Release);
            worker.unpark();
            served += 1;
        }
        served
    }

    pub(in crate::dex_run) fn wait_for_attached_thread(&self, depth: usize) -> usize {
        // cite: art monitor.cc#Wait
        let Some(vm) = self.jni.vm.get() else {
            return 0;
        };
        if self.jni.attached.borrow().is_empty() {
            return 0;
        }
        vm.mailbox.wait(&|| false);
        self.serve_attached_threads(depth, &|| false)
    }

    pub(in crate::dex_run) fn is_attached_peer(&self, thread: &str) -> bool {
        self.jni
            .attached
            .borrow()
            .values()
            .any(|attachment| map_identity_key(&attachment.thread) == thread)
            || self
                .jni
                .running
                .borrow()
                .iter()
                .any(|(peer, _)| map_identity_key(peer) == thread)
    }

    pub(super) fn attached_hand(&self) -> Option<Arc<Hand>> {
        let running = self.jni.running.borrow();
        if running.is_empty() {
            return None;
        }
        let current = map_identity_key(&self.runtime.borrow().current_guest_thread);
        running
            .iter()
            .rev()
            .find(|(peer, _)| map_identity_key(peer) == current)
            .map(|(_, hand)| hand.clone())
    }

    fn run_in_native_frame(
        &self,
        hand: &Arc<Hand>,
        frame: usize,
        operation: &mut dyn FnMut(&Frame<'_>) -> Result<()>,
    ) -> Result<()> {
        let peer = self
            .jni
            .running
            .borrow()
            .iter()
            .rev()
            .find(|(_, running)| Arc::ptr_eq(running, hand))
            .map(|(peer, _)| peer.clone())
            .ok_or_else(|| {
                WinedroidError::new("the attached thread has no native method in progress")
            })?;
        let frame = unsafe { &*(frame as *const Frame<'_>) };
        self.with_current_guest_thread(peer, || operation(frame))
    }

    fn attach_thread(
        &self,
        name: Option<String>,
        group: usize,
        hand: Arc<Hand>,
    ) -> Result<(u64, String)> {
        // cite: art thread.cc#Attach, CreatePeer
        let group =
            match group {
                0 => None,
                handle => Some(self.jni.globals.borrow().get(&handle).cloned().ok_or_else(
                    || {
                        WinedroidError::new(format!(
                            "thread group {handle:#x} is not a JNI global reference"
                        ))
                    },
                )?),
            };
        let (thread, name) = self.attached_thread_peer(name, group);
        let id = {
            let mut next = self.jni.next_attachment.borrow_mut();
            *next += 1;
            *next
        };
        self.jni.attached.borrow_mut().insert(
            id,
            Attachment {
                thread,
                hand,
                refs: HashMap::new(),
                exception: None,
            },
        );
        Ok((id, name))
    }

    fn run_attached(
        &self,
        id: u64,
        depth: usize,
        operation: &mut dyn FnMut(&Frame<'_>) -> Result<()>,
    ) -> Result<()> {
        let attachment = self.attached(id)?;
        let thread = attachment.thread.clone();
        let hand = attachment.hand;
        let frame = Frame::resume(self, depth, attachment.refs, attachment.exception);
        self.jni
            .running
            .borrow_mut()
            .push((thread.clone(), hand.clone()));
        let result = self.with_current_guest_thread(thread.clone(), || operation(&frame));
        self.jni.running.borrow_mut().pop();
        self.jni.bindings.borrow_mut().extend(frame.take_bindings());
        let (refs, exception) = frame.suspend();
        self.jni.attached.borrow_mut().insert(
            id,
            Attachment {
                thread,
                hand,
                refs,
                exception,
            },
        );
        result
    }

    fn detach_thread(&self, id: u64) -> Result<()> {
        // cite: art thread.cc#Destroy, HandleUncaughtExceptions
        let attachment = self.attached(id)?;
        self.thread_mark_terminated(&attachment.thread);
        match attachment.exception {
            Some(exception) => Err(WinedroidError::new(format!(
                "next missing primitive: uncaught exception {exception} dispatched at DetachCurrentThread"
            ))),
            None => Ok(()),
        }
    }

    fn attached(&self, id: u64) -> Result<Attachment> {
        self.jni.attached.borrow_mut().remove(&id).ok_or_else(|| {
            WinedroidError::new("the current thread is not attached to this Java VM")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[repr(C)]
    struct AttachArgs {
        version: i32,
        name: usize,
        group: usize,
    }

    fn invoke_slot(vm: usize, slot: usize) -> CallBuilder {
        let table: usize = read_value(vm);
        CallBuilder::new(read_value::<usize>(table + 8 * slot)).ptr(vm)
    }

    fn native_program() -> DexProgram {
        let dex = dex::parse_dex_file(
            "jni_static_long.dex",
            include_bytes!("../tests/fixtures/jni_static_long.dex").to_vec(),
        )
        .unwrap();
        let program = DexProgram::new(vec![dex]);
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/native_fixtures/bin/16k");
        let runtime = NativeRuntime::initialize(vec![dir.clone()]).unwrap();
        program
            .load_native_image(runtime.loader(), &dir.join("libfx_jni.so"))
            .unwrap();
        program
    }

    fn static_value(program: &DexProgram, name: &str, signature: &str) -> Option<DexValue> {
        program.read_stored_static_field(&DexFieldId {
            class_descriptor: "Lfx/Native;".to_owned(),
            type_descriptor: signature.to_owned(),
            name: name.to_owned(),
        })
    }

    #[test]
    fn art_attached_native_thread_runs_jni_as_its_own_peer_thread_and_detaches() {
        // cite: art java_vm_ext.cc#AttachCurrentThreadInternal, DetachCurrentThread, GetEnv
        // cite: art thread.cc#CreatePeer
        // cite: libcore Thread.java#Thread, nextThreadNum
        let program = native_program();
        let call = |name: &str, arguments: &[DexValue]| {
            let method = program.resolve_named_method("Lfx/Native;", name).unwrap();
            program.execute_method(None, &method, Some(arguments), 0)
        };
        let statuses = DexExecutionResult::Value(DexValue::Int(20002));
        let worker = DexValue::String(Rc::from("fx-worker"));

        assert_eq!(
            call("startAttached", &[worker.clone()]).unwrap(),
            DexExecutionResult::Value(DexValue::Int(0))
        );
        assert_eq!(
            call("joinAttached", &[worker]).unwrap(),
            statuses,
            "GetEnv before attach JNI_EDETACHED, AttachCurrentThread JNI_OK, GetEnv attached JNI_OK, DetachCurrentThread JNI_OK, GetEnv after detach JNI_EDETACHED, GetFieldID found the instance field, GetEnv returned the attach JNIEnv"
        );
        assert_eq!(
            static_value(&program, "threadName", "Ljava/lang/String;"),
            Some(DexValue::String(Rc::from("fx-worker"))),
            "Thread.currentThread() in the upcall is the peer named by JavaVMAttachArgs"
        );
        let peer = static_value(&program, "thread", "Ljava/lang/Thread;").unwrap();
        assert_ne!(peer, main_guest_thread_reference());
        assert!(
            !program.thread_is_alive(&peer),
            "Thread::Destroy clears nativePeer at DetachCurrentThread"
        );
        assert_eq!(
            program.read_stored_instance_field(
                &peer,
                &DexFieldId {
                    class_descriptor: "Ljava/lang/Thread;".to_owned(),
                    type_descriptor: "Z".to_owned(),
                    name: "terminated".to_owned(),
                }
            ),
            Some(DexValue::Int(1)),
            "DetachCurrentThread ends the peer"
        );
        assert!(program.jni.attached.borrow().is_empty());

        let (wake, woken) = mpsc::channel();
        program.set_attached_thread_waker(Arc::new(move || {
            let _ = wake.send(());
        }));
        assert_eq!(
            call("startAttached", &[DexValue::Null]).unwrap(),
            DexExecutionResult::Value(DexValue::Int(0))
        );
        while static_value(&program, "threadName", "Ljava/lang/String;")
            != Some(DexValue::String(Rc::from("Thread-0")))
            || !program.jni.attached.borrow().is_empty()
        {
            woken
                .recv_timeout(Duration::from_secs(10))
                .expect("an attached thread request wakes the idle runtime");
            program.serve_attached_threads(0, &|| false);
        }
        assert_eq!(
            call("joinAttached", &[DexValue::Null]).unwrap(),
            statuses,
            "a thread attached with null JavaVMAttachArgs gets the libcore Thread-0 name"
        );

        assert_eq!(
            call("attachInsideNative", &[]).unwrap(),
            DexExecutionResult::Value(DexValue::Int(1)),
            "AttachCurrentThreadInternal returns the JNIEnv of an already attached thread"
        );
        let error = call("detachInsideNative", &[]).unwrap_err().to_string();
        assert!(
            error.contains("attempting to detach while still running code"),
            "runtime.cc DetachCurrentThread refuses a thread with managed frames: {error}"
        );
    }

    fn fixture_program() -> DexProgram {
        let dex = dex::parse_dex_file(
            "jni_static_long.dex",
            include_bytes!("../tests/fixtures/jni_static_long.dex").to_vec(),
        )
        .unwrap();
        let program = DexProgram::new(vec![dex]);
        program
            .ensure_class_initialized_synchronously("Lfx/Native;", 0)
            .unwrap();
        program
    }

    fn set_static(program: &DexProgram, name: &str, signature: &str, value: DexValue) {
        program.write_stored_static_field(
            &DexFieldId {
                class_descriptor: "Lfx/Native;".to_owned(),
                type_descriptor: signature.to_owned(),
                name: name.to_owned(),
            },
            value,
        );
    }

    fn env_slot(env: usize, slot: usize) -> CallBuilder {
        let table: usize = read_value(env);
        CallBuilder::new(read_value::<usize>(table + 8 * slot)).ptr(env)
    }

    fn attach_worker(vm: usize) -> usize {
        let mut env = 0usize;
        let output = std::ptr::from_mut(&mut env) as usize;
        assert_eq!(
            invoke_slot(vm, 4)
                .ptr(output)
                .ptr(0)
                .invoke()
                .unwrap()
                .i32(),
            JNI_OK
        );
        env
    }

    fn static_method(env: usize, name: &str, signature: &str) -> (usize, usize) {
        let class_name = std::ffi::CString::new("fx/Native").unwrap();
        let name = std::ffi::CString::new(name).unwrap();
        let signature = std::ffi::CString::new(signature).unwrap();
        let class = env_slot(env, 6)
            .ptr(class_name.as_ptr() as usize)
            .invoke()
            .unwrap()
            .u64() as usize;
        let method = env_slot(env, 113)
            .ptr(class)
            .ptr(name.as_ptr() as usize)
            .ptr(signature.as_ptr() as usize)
            .invoke()
            .unwrap()
            .u64() as usize;
        assert_ne!(method, 0, "GetStaticMethodID found the fixture method");
        (class, method)
    }

    fn call_static_void(env: usize, class: usize, method: usize, arguments: &[u64]) {
        let raw = crate::native::va_list::GuestVaListRaw {
            stack: arguments.as_ptr() as u64,
            gr_top: 0,
            vr_top: 0,
            gr_offs: 0,
            vr_offs: 0,
        };
        env_slot(env, 142)
            .ptr(class)
            .ptr(method)
            .ptr(std::ptr::from_ref(&raw) as usize)
            .invoke()
            .unwrap();
    }

    fn serve_until(program: &DexProgram, woken: &mpsc::Receiver<()>, done: impl Fn() -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while !done() {
            assert!(
                std::time::Instant::now() < deadline,
                "the attached worker finished"
            );
            let _ = woken.recv_timeout(Duration::from_millis(20));
            program.serve_attached_threads(0, &|| false);
        }
    }

    fn woken_program() -> (DexProgram, mpsc::Receiver<()>) {
        let program = fixture_program();
        let (wake, woken) = mpsc::channel();
        program.set_attached_thread_waker(Arc::new(move || {
            let _ = wake.send(());
        }));
        (program, woken)
    }

    fn recorded(program: &DexProgram) -> Option<DexValue> {
        static_value(program, "recorded", "I")
    }

    #[test]
    fn art_attached_upcall_refuses_a_monitor_the_runtime_thread_holds_and_enters_it_once_free() {
        // cite: art monitor.cc#MonitorEnter, MonitorExit
        // cite: art interpreter_switch_impl-inl.h#MONITOR_ENTER, MONITOR_EXIT
        let program = fixture_program();
        let lock = program.allocate_object("Ljava/lang/Object;".to_owned());
        set_static(&program, "lock", "Ljava/lang/Object;", lock.clone());
        let contend = program
            .resolve_named_method("Lfx/Native;", "contend")
            .unwrap();
        let (id, _) = program
            .attach_thread(Some("fx-contender".to_owned()), 0, Arc::new(Hand::new()))
            .unwrap();
        let run = |value: i32| {
            program.run_attached(id, 0, &mut |frame| {
                frame
                    .program
                    .execute_method(None, &contend, Some(&[DexValue::Int(value)]), 1)
                    .map(|_| ())
            })
        };

        program.monitor_enter(&lock).unwrap();
        let error = run(5).unwrap_err().to_string();
        assert!(
            error.contains("monitor-enter that blocks"),
            "a second thread blocks in MonitorEnter while the runtime thread owns the lock: {error}"
        );
        assert_ne!(recorded(&program), Some(DexValue::Int(5)));
        program.monitor_exit(&lock);
        run(6).unwrap();
        assert_eq!(recorded(&program), Some(DexValue::Int(6)));
        assert!(
            program.runtime.borrow().monitors.is_empty(),
            "monitor-exit released what the upcall entered"
        );
    }

    #[test]
    fn art_attached_thread_refuses_a_class_the_runtime_thread_is_still_initializing() {
        // cite: art class_linker.cc#ClassLinker::InitializeClass, ClassLinker::WaitForInitializeClass
        let program = DexProgram::new(vec![dex::parse_dex_file(
            "jni_static_long.dex",
            include_bytes!("../tests/fixtures/jni_static_long.dex").to_vec(),
        )
        .unwrap()]);
        assert!(matches!(
            program.begin_class_initialization("Lfx/Native;"),
            ClassInitializationStart::Started
        ));
        let (id, _) = program
            .attach_thread(None, 0, Arc::new(Hand::new()))
            .unwrap();

        let error = program
            .run_attached(id, 0, &mut |frame| {
                frame
                    .program
                    .ensure_class_initialized_synchronously("Lfx/Native;", 1)
            })
            .unwrap_err()
            .to_string();

        assert!(
            error.contains("class initialization parked"),
            "WaitForInitializeClass blocks a second thread, so it never sees partly initialized statics: {error}"
        );
    }

    fn held_probe(context: &mut CallContext) {
        let class = DexValue::Reference(Rc::from("Ljava/lang/Class;:Lfx/Native;"));
        let held = env::with_active_frame(|frame| frame.program.monitor_holds(&class));
        context.ret_i32(held.map_or(-1, |held| held as i32));
    }

    #[test]
    fn art_static_synchronized_native_method_holds_its_class_monitor_during_the_call() {
        // cite: art jni_compiler.cc#is_synchronized
        // cite: art modifiers.h#kAccSynchronized
        let program = fixture_program();
        let method = program
            .resolve_named_method("Lfx/Native;", "heldProbe")
            .unwrap();
        program.jni.bindings.borrow_mut().insert(
            NativeMethod::from(&method.method),
            register_handler("test.Native.heldProbe", held_probe),
        );

        assert_eq!(
            program.execute_method(None, &method, Some(&[]), 0).unwrap(),
            DexExecutionResult::Value(DexValue::Int(1)),
            "the JNI stub locks the declaring class around a static synchronized native"
        );
        assert!(program.runtime.borrow().monitors.is_empty());
    }

    static PROBE_THREAD: Mutex<Option<ThreadId>> = Mutex::new(None);

    fn self_probe(context: &mut CallContext) {
        *PROBE_THREAD.lock().unwrap() = Some(std::thread::current().id());
        let env = context.arg_ptr(0);
        if env != env::env_pointer() {
            context.ret_ptr(0);
            return;
        }
        let text = std::ffi::CString::new("from the worker").unwrap();
        let handle = env_slot(env, 167)
            .ptr(text.as_ptr() as usize)
            .invoke()
            .map_or(0, |result| result.u64() as usize);
        context.ret_ptr(handle);
    }

    #[test]
    fn art_native_method_called_from_an_attached_upcall_runs_on_the_attached_thread() {
        // cite: art quick_jni_entrypoints.cc#artJniMethodStart
        // cite: art java_vm_ext.cc#AttachCurrentThreadInternal
        let (program, woken) = woken_program();
        let method = program
            .resolve_named_method("Lfx/Native;", "selfProbe")
            .unwrap();
        program.jni.bindings.borrow_mut().insert(
            NativeMethod::from(&method.method),
            register_handler("test.Native.selfProbe", self_probe),
        );
        let vm = program.vm_pointer();
        let worker = std::thread::spawn(move || {
            let env = attach_worker(vm);
            let (class, call_self) = static_method(env, "callSelf", "()V");
            call_static_void(env, class, call_self, &[]);
            assert_eq!(invoke_slot(vm, 5).invoke().unwrap().i32(), JNI_OK);
            std::thread::current().id()
        });
        serve_until(&program, &woken, || worker.is_finished());
        let worker = worker.join().unwrap();

        assert_eq!(
            *PROBE_THREAD.lock().unwrap(),
            Some(worker),
            "the native method runs on the thread whose Thread::Current() made the upcall"
        );
        assert_eq!(
            static_value(&program, "probe", "Ljava/lang/String;"),
            Some(DexValue::String(Rc::from("from the worker"))),
            "the native got its own JNIEnv and its NewStringUTF local reference returned through the calling frame"
        );
    }

    #[test]
    fn libcore_object_wait_serves_attached_thread_upcalls_and_releases_its_monitor() {
        // cite: libcore Object.java#wait
        // cite: art monitor.cc#Wait
        let (program, woken) = woken_program();
        let lock = program.allocate_object("Ljava/lang/Object;".to_owned());
        set_static(&program, "lock", "Ljava/lang/Object;", lock);
        let vm = program.vm_pointer();
        let (ready, readied) = mpsc::channel();
        let (go, going) = mpsc::channel::<()>();
        let worker = std::thread::spawn(move || {
            let env = attach_worker(vm);
            let (class, contend) = static_method(env, "contend", "(I)V");
            for value in [5, 6] {
                ready.send(()).unwrap();
                going.recv().unwrap();
                if value == 5 {
                    std::thread::sleep(Duration::from_millis(100));
                }
                call_static_void(env, class, contend, &[value]);
            }
            assert_eq!(invoke_slot(vm, 5).invoke().unwrap().i32(), JNI_OK);
        });
        serve_until(&program, &woken, || readied.try_recv().is_ok());
        let call = |name: &str, arguments: &[DexValue]| {
            let method = program.resolve_named_method("Lfx/Native;", name).unwrap();
            program.execute_method(None, &method, Some(arguments), 0)
        };

        go.send(()).unwrap();
        assert_eq!(
            call("await", &[]).unwrap(),
            DexExecutionResult::Void,
            "an untimed wait blocks until the attached thread's upcall runs"
        );
        assert_eq!(recorded(&program), Some(DexValue::Int(5)));

        readied.recv_timeout(Duration::from_secs(20)).unwrap();
        go.send(()).unwrap();
        let mailbox = program.jni.vm.get().unwrap().mailbox.clone();
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while mailbox.requests().as_ref().is_some_and(VecDeque::is_empty) {
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        let uptime = program.runtime.borrow().main_thread_uptime_millis;
        assert_eq!(
            call("awaitFor", &[DexValue::Long(100), DexValue::Long(100)]).unwrap(),
            DexExecutionResult::Void
        );
        assert_eq!(
            recorded(&program),
            Some(DexValue::Int(6)),
            "a timed wait runs the queued upcall before its timeout elapses"
        );
        assert_eq!(program.runtime.borrow().main_thread_uptime_millis, uptime);
        serve_until(&program, &woken, || worker.is_finished());
        worker.join().unwrap();
        assert!(program.runtime.borrow().monitors.is_empty());
    }

    #[test]
    fn mailbox_stops_serving_once_the_parked_runtime_thread_is_woken() {
        // cite: bionic bionic_futex.cpp#FutexWithTimeout
        let (program, woken) = woken_program();
        let vm = program.vm_pointer();
        let workers: Vec<_> = (0..2)
            .map(|_| {
                std::thread::spawn(move || {
                    let env = attach_worker(vm);
                    assert_eq!(invoke_slot(vm, 5).invoke().unwrap().i32(), JNI_OK);
                    env
                })
            })
            .collect();
        let mailbox = program.jni.vm.get().unwrap().mailbox.clone();
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while mailbox.requests().as_ref().map_or(0, VecDeque::len) < 2 {
            assert!(std::time::Instant::now() < deadline);
            let _ = woken.recv_timeout(Duration::from_millis(20));
        }
        let served = std::cell::Cell::new(false);

        assert_eq!(
            program.serve_attached_threads(0, &|| served.replace(true)),
            1,
            "a stop that turns true after the first request leaves the second queued"
        );
        assert!(mailbox.requests().as_ref().map_or(0, VecDeque::len) >= 1);
        serve_until(&program, &woken, || {
            workers.iter().all(|worker| worker.is_finished())
        });
        for worker in workers {
            let env = worker.join().unwrap();
            assert_ne!(env, 0);
        }
    }

    #[test]
    fn libcore_attached_peer_is_alive_until_detach_and_named_thread_n_without_a_name() {
        // cite: libcore Thread.java#isAlive, nativePeer, nextThreadNum
        // cite: art thread.cc#CreatePeer, Destroy
        let program = DexProgram::new(Vec::new());
        let (id, name) = program
            .attach_thread(None, 0, Arc::new(Hand::new()))
            .unwrap();
        let peer = program.jni.attached.borrow()[&id].thread.clone();

        assert_eq!(name, "Thread-0");
        assert!(
            program.thread_is_alive(&peer),
            "CreatePeer sets nativePeer, so isAlive() is true while attached"
        );
        program.detach_thread(id).unwrap();
        assert!(!program.thread_is_alive(&peer));
        assert!(
            program.detach_thread(id).is_err(),
            "a detached id is no longer attached"
        );
    }

    #[test]
    fn art_attach_current_thread_refuses_bad_arguments_unknown_vms_and_the_runtime_thread() {
        // cite: art java_vm_ext.cc#AttachCurrentThreadInternal, IsBadJniVersion, DetachCurrentThread, GetEnv
        let program = DexProgram::new(Vec::new());
        let vm = program.vm_pointer();
        let mut env = 0usize;
        let output = std::ptr::from_mut(&mut env) as usize;

        assert!(
            invoke_slot(vm, 4).ptr(output).ptr(0).invoke().is_err(),
            "the runtime thread cannot attach outside a JNI call"
        );
        env = usize::MAX;
        let frame = Frame::new(&program, 0);
        assert_eq!(
            frame
                .call(invoke_slot(vm, 6).ptr(output).i32(0x10003))
                .unwrap()
                .i32(),
            JNI_EVERSION,
            "HandleGetEnv rejects 0x10003 for a thread with a JNIEnv"
        );
        assert_eq!(
            env,
            usize::MAX,
            "HandleGetEnv leaves *env alone on JNI_EVERSION"
        );
        assert_eq!(
            frame
                .call(invoke_slot(vm, 6).ptr(output).i32(0x10001))
                .unwrap()
                .i32(),
            JNI_OK,
            "GetEnvHandler accepts JNI_VERSION_1_1 although AttachCurrentThread does not"
        );
        assert_eq!(env, env::env_pointer());
        drop(frame);
        let unknown = output;
        let table: usize = read_value(vm);
        let attach = read_value::<usize>(table + 32);
        assert_eq!(
            CallBuilder::new(attach)
                .ptr(unknown)
                .ptr(output)
                .ptr(0)
                .invoke()
                .unwrap()
                .i32(),
            JNI_ERR
        );

        let (submitted, waiting) = mpsc::channel();
        program.set_attached_thread_waker(Arc::new(move || {
            let _ = submitted.send(());
        }));
        let worker = std::thread::spawn(move || {
            let mut env = usize::MAX;
            let output = std::ptr::from_mut(&mut env) as usize;
            let bad = AttachArgs {
                version: 0x10003,
                name: 0,
                group: 0,
            };
            let bad_version = invoke_slot(vm, 4)
                .ptr(output)
                .ptr(std::ptr::from_ref(&bad) as usize)
                .invoke()
                .unwrap()
                .i32();
            let null_output = invoke_slot(vm, 4).ptr(0).ptr(0).invoke().unwrap().i32();
            let detach = invoke_slot(vm, 5).invoke().unwrap().i32();
            let get_env = invoke_slot(vm, 6)
                .ptr(output)
                .i32(0x10006)
                .invoke()
                .unwrap()
                .i32();
            let destroyed = invoke_slot(vm, 4)
                .ptr(output)
                .ptr(0)
                .invoke()
                .unwrap_err()
                .to_string();
            (bad_version, null_output, detach, get_env, env, destroyed)
        });
        waiting
            .recv_timeout(Duration::from_secs(10))
            .expect("the worker submits its attach request");
        drop(program);
        let (bad_version, null_output, detach, get_env, env, destroyed) = worker.join().unwrap();

        assert_eq!(bad_version, JNI_EVERSION, "IsBadJniVersion rejects 0x10003");
        assert_eq!(null_output, JNI_ERR, "p_env == nullptr");
        assert_eq!(
            detach, JNI_ERR,
            "DetachCurrentThread without Thread::Current()"
        );
        assert_eq!(get_env, JNI_EDETACHED, "GetEnv on an unattached thread");
        assert_eq!(env, 0, "GetEnv clears *env on JNI_EDETACHED");
        assert!(
            destroyed.contains("destroyed"),
            "a pending attach fails when its runtime goes away: {destroyed}"
        );
    }
}
