use super::super::*;

impl DexProgram {
    pub(super) fn invoke_java_concurrency_atomic_builtin(
        &self,
        method: &DexMethodId,
        invocation: Option<&DexInvocation>,
    ) -> Option<DexExecutionResult> {
        if method.matches_builtin_signature(
            "Ljava/util/concurrent/Executors;",
            "newFixedThreadPool",
            "(ILjava/util/concurrent/ThreadFactory;)Ljava/util/concurrent/ExecutorService;",
        ) {
            let invocation = invocation?;
            let value = fixed_thread_pool_reference(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.matches_any_builtin_signature(
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            "<init>",
            &[
                "(IIJLjava/util/concurrent/TimeUnit;Ljava/util/concurrent/BlockingQueue;Ljava/util/concurrent/ThreadFactory;)V",
                "(IIJLjava/util/concurrent/TimeUnit;Ljava/util/concurrent/BlockingQueue;Ljava/util/concurrent/ThreadFactory;Ljava/util/concurrent/RejectedExecutionHandler;)V",
            ],
        ) {
            let invocation = invocation?;

            return self.thread_pool_executor_init(invocation);
        }

        // cite: libcore ScheduledThreadPoolExecutor.java#ScheduledThreadPoolExecutor, DEFAULT_KEEPALIVE_MILLIS, DelayedWorkQueue
        if method.matches_builtin_signature(
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            "<init>",
            "(ILjava/util/concurrent/ThreadFactory;)V",
        ) {
            let invocation = invocation?;

            return self.scheduled_thread_pool_executor_init(invocation);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            "allowCoreThreadTimeOut",
            "(Z)V",
        ) {
            let invocation = invocation?;

            return self.thread_pool_executor_allow_core_thread_time_out(invocation);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            "submit",
            "(Ljava/lang/Runnable;)Ljava/util/concurrent/Future;",
        ) {
            // cite: libcore AbstractExecutorService.java#submit
            let invocation = invocation?;

            return self.thread_pool_executor_submit_runnable(invocation);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            "submit",
            "(Ljava/util/concurrent/Callable;)Ljava/util/concurrent/Future;",
        ) {
            // cite: libcore AbstractExecutorService.java#submit
            let invocation = invocation?;

            return self.thread_pool_executor_submit_callable(invocation);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            "submit",
            "(Ljava/lang/Runnable;)Ljava/util/concurrent/Future;",
        ) {
            // cite: libcore ScheduledThreadPoolExecutor.java#submit
            let invocation = invocation?;
            let [executor, runnable] = invocation.arguments.as_slice() else {
                return None;
            };
            let scheduled = DexInvocation {
                arguments: smallvec::smallvec![
                    executor.clone(),
                    runnable.clone(),
                    DexValue::Long(0),
                    DexValue::Long(0),
                    DexValue::Reference(Rc::from("Ljava/util/concurrent/TimeUnit;.NANOSECONDS")),
                ],
                ..invocation.clone()
            };
            return self.scheduled_thread_pool_executor_schedule_runnable(&scheduled);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            "schedule",
            "(Ljava/lang/Runnable;JLjava/util/concurrent/TimeUnit;)Ljava/util/concurrent/ScheduledFuture;",
        ) || method.matches_builtin_signature(
            "Ljava/util/concurrent/ScheduledExecutorService;",
            "schedule",
            "(Ljava/lang/Runnable;JLjava/util/concurrent/TimeUnit;)Ljava/util/concurrent/ScheduledFuture;",
        ) {
            let invocation = invocation?;

            return self.scheduled_thread_pool_executor_schedule_runnable(invocation);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            "scheduleWithFixedDelay",
            "(Ljava/lang/Runnable;JJLjava/util/concurrent/TimeUnit;)Ljava/util/concurrent/ScheduledFuture;",
        ) || method.matches_builtin_signature(
            "Ljava/util/concurrent/ScheduledExecutorService;",
            "scheduleWithFixedDelay",
            "(Ljava/lang/Runnable;JJLjava/util/concurrent/TimeUnit;)Ljava/util/concurrent/ScheduledFuture;",
        ) {
            // cite: libcore ScheduledThreadPoolExecutor.java#scheduleWithFixedDelay
            let invocation = invocation?;

            return self.scheduled_thread_pool_executor_schedule_with_fixed_delay(invocation);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/ScheduledThreadPoolExecutor;",
            "scheduleAtFixedRate",
            "(Ljava/lang/Runnable;JJLjava/util/concurrent/TimeUnit;)Ljava/util/concurrent/ScheduledFuture;",
        ) || method.matches_builtin_signature(
            "Ljava/util/concurrent/ScheduledExecutorService;",
            "scheduleAtFixedRate",
            "(Ljava/lang/Runnable;JJLjava/util/concurrent/TimeUnit;)Ljava/util/concurrent/ScheduledFuture;",
        ) {
            // cite: libcore ScheduledThreadPoolExecutor.java#scheduleAtFixedRate
            let invocation = invocation?;

            return self.scheduled_thread_pool_executor_schedule_at_fixed_rate(invocation);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/ThreadPoolExecutor;",
            "setKeepAliveTime",
            "(JLjava/util/concurrent/TimeUnit;)V",
        ) {
            let invocation = invocation?;

            return self.thread_pool_executor_set_keep_alive_time(invocation);
        }

        if method.class_descriptor == "Ljava/util/concurrent/FutureTask;"
            && method.name == "<init>"
            && method
                .proto
                .descriptor_is("(Ljava/util/concurrent/Callable;)V")
        {
            let invocation = invocation?;
            self.future_task_init(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.class_descriptor == "Ljava/util/concurrent/FutureTask;"
            && method.name == "<init>"
            && method
                .proto
                .descriptor_is("(Ljava/lang/Runnable;Ljava/lang/Object;)V")
        {
            let invocation = invocation?;
            self.future_task_init_runnable(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.class_descriptor == "Ljava/util/concurrent/FutureTask;"
            && method.name == "cancel"
            && method.proto.descriptor_is("(Z)Z")
        {
            let invocation = invocation?;
            let value = self.future_task_cancel(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/util/concurrent/FutureTask;"
            && method.name == "isCancelled"
            && method.proto.descriptor_is("()Z")
        {
            let invocation = invocation?;
            let value = self.future_task_is_cancelled(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/util/concurrent/FutureTask;"
            && method.name == "isDone"
            && method.proto.descriptor_is("()Z")
        {
            let invocation = invocation?;
            let value = self.future_task_is_done(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/util/concurrent/Executors;"
            && method.name == "newCachedThreadPool"
            && matches!(
                method.proto.descriptor().as_str(),
                "()Ljava/util/concurrent/ExecutorService;"
                    | "(Ljava/util/concurrent/ThreadFactory;)Ljava/util/concurrent/ExecutorService;"
            )
        {
            // cite: libcore Executors.java#newCachedThreadPool
            return Some(DexExecutionResult::Value(DexValue::Reference(
                std::rc::Rc::from("Ljava/util/concurrent/ExecutorService;.cached"),
            )));
        }

        if method.class_descriptor == "Ljava/util/concurrent/Executors;"
            && method.name == "newSingleThreadExecutor"
            && matches!(
                method.proto.descriptor().as_str(),
                "()Ljava/util/concurrent/ExecutorService;"
                    | "(Ljava/util/concurrent/ThreadFactory;)Ljava/util/concurrent/ExecutorService;"
            )
        {
            return Some(DexExecutionResult::Value(DexValue::Reference(
                std::rc::Rc::from("Ljava/util/concurrent/ExecutorService;.single"),
            )));
        }

        if method.class_descriptor == "Ljava/util/concurrent/Executors;"
            && method.name == "newSingleThreadScheduledExecutor"
            && matches!(
                method.proto.descriptor().as_str(),
                "()Ljava/util/concurrent/ScheduledExecutorService;"
                    | "(Ljava/util/concurrent/ThreadFactory;)Ljava/util/concurrent/ScheduledExecutorService;"
            )
        {
            return Some(DexExecutionResult::Value(DexValue::Reference(
                std::rc::Rc::from("Ljava/util/concurrent/ScheduledExecutorService;.single"),
            )));
        }

        if method.class_descriptor == "Ljava/util/concurrent/Executors;"
            && method.name == "newScheduledThreadPool"
            && matches!(
                method.proto.descriptor().as_str(),
                "(I)Ljava/util/concurrent/ScheduledExecutorService;"
                    | "(ILjava/util/concurrent/ThreadFactory;)Ljava/util/concurrent/ScheduledExecutorService;"
            )
        {
            // cite: libcore Executors.java#newScheduledThreadPool
            return Some(DexExecutionResult::Value(DexValue::Reference(
                std::rc::Rc::from("Ljava/util/concurrent/ScheduledExecutorService;.pool"),
            )));
        }

        if matches!(
            method.class_descriptor.as_str(),
            "Ljava/util/concurrent/Executor;"
                | "Ljava/util/concurrent/ExecutorService;"
                | "Ljava/util/concurrent/ScheduledExecutorService;"
                | "Ljava/util/concurrent/ThreadPoolExecutor;"
        ) && method.name == "execute"
            && method.proto.descriptor_is("(Ljava/lang/Runnable;)V")
        {
            let invocation = invocation?;
            if self.is_thread_pool_executor(invocation.arguments.first()?)
                && invocation.arguments.get(1) == Some(&DexValue::Null)
            {
                // cite: libcore ThreadPoolExecutor.java#execute
                return Some(DexExecutionResult::Throw(
                    self.allocate_object("Ljava/lang/NullPointerException;".to_owned()),
                ));
            }
            self.executor_execute(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if matches!(
            method.class_descriptor.as_str(),
            "Ljava/util/concurrent/ExecutorService;"
                | "Ljava/util/concurrent/ScheduledExecutorService;"
                | "Ljava/util/concurrent/ThreadPoolExecutor;"
        ) && method.name == "isShutdown"
            && method.proto.descriptor_is("()Z")
        {
            let invocation = invocation?;
            let value = self.executor_service_is_shutdown(invocation)?;

            return Some(DexExecutionResult::Int(i32::from(value)));
        }

        if matches!(
            method.class_descriptor.as_str(),
            "Ljava/util/concurrent/ExecutorService;"
                | "Ljava/util/concurrent/ScheduledExecutorService;"
                | "Ljava/util/concurrent/ThreadPoolExecutor;"
        ) && method.name == "shutdown"
            && method.proto.descriptor_is("()V")
        {
            let invocation = invocation?;
            self.executor_service_shutdown(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if matches!(
            method.class_descriptor.as_str(),
            "Ljava/util/concurrent/ExecutorService;"
                | "Ljava/util/concurrent/ScheduledExecutorService;"
                | "Ljava/util/concurrent/ThreadPoolExecutor;"
        ) && method.name == "shutdownNow"
            && method.proto.descriptor_is("()Ljava/util/List;")
        {
            let invocation = invocation?;
            self.executor_service_shutdown(invocation)?;

            return Some(DexExecutionResult::Value(self.collections_empty_list()));
        }

        if matches!(
            method.class_descriptor.as_str(),
            "Ljava/util/concurrent/ExecutorService;"
                | "Ljava/util/concurrent/ScheduledExecutorService;"
                | "Ljava/util/concurrent/ThreadPoolExecutor;"
        ) && method.name == "isTerminated"
            && method.proto.descriptor_is("()Z")
        {
            let invocation = invocation?;
            let value = self.executor_service_is_terminated(invocation)?;

            return Some(DexExecutionResult::Int(i32::from(value)));
        }

        if matches!(
            method.class_descriptor.as_str(),
            "Ljava/util/concurrent/ExecutorService;"
                | "Ljava/util/concurrent/ScheduledExecutorService;"
                | "Ljava/util/concurrent/ThreadPoolExecutor;"
        ) && method.name == "awaitTermination"
            && method
                .proto
                .descriptor_is("(JLjava/util/concurrent/TimeUnit;)Z")
        {
            let invocation = invocation?;
            let value = self.executor_service_is_terminated(invocation)?;

            return Some(DexExecutionResult::Int(i32::from(value)));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/locks/LockSupport;",
            "parkNanos",
            "(J)V",
        ) {
            let invocation = invocation?;
            let should_park = lock_support_park_nanos(invocation)?;

            if !should_park {
                return Some(DexExecutionResult::Void);
            }

            let DexValue::Long(nanos) = invocation.arguments[0] else {
                return None;
            };

            return Some(DexExecutionResult::Parked(
                DexParkedExecution::with_park_timeout(nanos),
            ));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/locks/LockSupport;",
            "parkNanos",
            "(Ljava/lang/Object;J)V",
        ) {
            let invocation = invocation?;
            let should_park = lock_support_park_nanos_with_blocker(invocation)?;

            if !should_park {
                return Some(DexExecutionResult::Void);
            }

            let DexValue::Long(nanos) = invocation.arguments[1] else {
                return None;
            };

            return Some(DexExecutionResult::Parked(
                DexParkedExecution::with_park_timeout(nanos),
            ));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/locks/LockSupport;",
            "unpark",
            "(Ljava/lang/Thread;)V",
        ) {
            let invocation = invocation?;
            self.lock_support_unpark(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        // cite: libcore AbstractExecutorService.java#AbstractExecutorService
        if method.matches_builtin_signature(
            "Ljava/util/concurrent/AbstractExecutorService;",
            "<init>",
            "()V",
        ) {
            return Some(DexExecutionResult::Void);
        }

        // cite: libcore AbstractExecutorService.java#submit, newTaskFor
        if method.matches_builtin_signature(
            "Ljava/util/concurrent/AbstractExecutorService;",
            "submit",
            "(Ljava/util/concurrent/Callable;)Ljava/util/concurrent/Future;",
        ) {
            let invocation = invocation?;

            return self.abstract_executor_service_submit_callable(invocation);
        }

        if method.class_descriptor == "Ljava/util/concurrent/locks/ReentrantLock;"
            && method.name == "<init>"
            && matches!(method.proto.descriptor().as_str(), "()V" | "(Z)V")
        {
            return Some(DexExecutionResult::Void);
        }

        if method.class_descriptor == "Ljava/util/concurrent/locks/ReentrantReadWriteLock;"
            && method.name == "<init>"
            && matches!(method.proto.descriptor().as_str(), "()V" | "(Z)V")
        {
            let invocation = invocation?;
            self.reentrant_read_write_lock_init(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if matches!(
            method.class_descriptor.as_str(),
            "Ljava/util/concurrent/locks/ReentrantReadWriteLock;"
                | "Ljava/util/concurrent/locks/ReadWriteLock;"
        ) && matches!(method.name.as_str(), "readLock" | "writeLock")
        {
            let invocation = invocation?;
            let [lock] = invocation.arguments.as_slice() else {
                return None;
            };
            let (field, return_type) = reentrant_read_write_lock_accessor(&method.name)?;
            if !method.proto.descriptor_is(&format!("(){return_type}"))
                && !method
                    .proto
                    .descriptor_is("()Ljava/util/concurrent/locks/Lock;")
            {
                return None;
            }

            return Some(DexExecutionResult::Value(
                self.read_stored_instance_field(lock, &field)?,
            ));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/ThreadPoolExecutor$AbortPolicy;",
            "<init>",
            "()V",
        ) {
            // cite: libcore ThreadPoolExecutor.java#AbortPolicy
            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/ThreadPoolExecutor$DiscardOldestPolicy;",
            "<init>",
            "()V",
        ) {
            // cite: libcore ThreadPoolExecutor.java#DiscardOldestPolicy
            return Some(DexExecutionResult::Void);
        }

        if matches!(
            method.class_descriptor.as_str(),
            "Ljava/util/concurrent/locks/Condition;"
                | "Ljava/util/concurrent/locks/ReentrantLock$ConditionObject;"
        ) && matches!(method.name.as_str(), "await" | "awaitUninterruptibly")
            && method.proto.descriptor_is("()V")
        {
            // cite: libcore Condition.java#await
            let invocation = invocation?;
            if !dex_value_is_object_like(&invocation.arguments[0]) {
                return None;
            }
            let thread = self.runtime.borrow().current_guest_thread.clone();
            if let Some(lock) =
                self.read_stored_instance_field(&invocation.arguments[0], &condition_lock_field())
            {
                // cite: libcore AbstractQueuedSynchronizer.java#await, enableWait
                let (sync, _) = self.lock_sync(&lock)?;
                let thread_key = map_identity_key(&thread);
                let holds = {
                    let mut runtime = self.runtime.borrow_mut();
                    let state = runtime.lock_states.entry(sync.clone()).or_default();
                    if state.owner.as_deref() != Some(thread_key.as_str()) {
                        drop(runtime);
                        return Some(self.illegal_monitor_state());
                    }
                    let holds = state.holds;
                    state.owner = None;
                    state.holds = 0;
                    runtime
                        .condition_saved_holds
                        .insert(thread_key, (sync.clone(), holds));
                    holds
                };
                let _ = holds;
                self.runtime.borrow_mut().block_thread_on_lock(&thread);
                self.lock_grant(&sync);
            }
            self.runtime
                .borrow_mut()
                .condition_waiters
                .entry(map_identity_key(&invocation.arguments[0]))
                .or_default()
                .push(thread);

            return Some(DexExecutionResult::Parked(DexParkedExecution::empty()));
        }

        if matches!(
            method.class_descriptor.as_str(),
            "Ljava/util/concurrent/locks/Condition;"
                | "Ljava/util/concurrent/locks/ReentrantLock$ConditionObject;"
        ) && matches!(method.name.as_str(), "signal" | "signalAll")
            && method.proto.descriptor_is("()V")
        {
            // cite: libcore Condition.java#signal, signalAll
            // cite: libcore AbstractQueuedSynchronizer.java#isHeldExclusively
            let invocation = invocation?;
            if let Some(lock) = self
                .read_stored_instance_field(invocation.arguments.first()?, &condition_lock_field())
            {
                if !self.lock_held_by_current_thread(&lock)? {
                    return Some(self.illegal_monitor_state());
                }
            }
            self.condition_signal(invocation, method.name == "signalAll")?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/locks/ReentrantLock;",
            "newCondition",
            "()Ljava/util/concurrent/locks/Condition;",
        ) {
            // cite: libcore ReentrantLock.java#newCondition, ConditionObject
            let invocation = invocation?;
            if !dex_value_is_object_like(&invocation.arguments[0]) {
                return None;
            }
            let condition = self.allocate_object(
                "Ljava/util/concurrent/locks/ReentrantLock$ConditionObject;".to_owned(),
            );
            self.write_stored_instance_field(
                &condition,
                &condition_lock_field(),
                invocation.arguments[0].clone(),
            );

            return Some(DexExecutionResult::Value(condition));
        }

        if is_builtin_lock_class(&method.class_descriptor)
            && matches!(method.name.as_str(), "lock" | "unlock" | "tryLock")
            && (method.proto.descriptor_is("()V") || method.proto.descriptor_is("()Z"))
            && !self.guest_overrides(method, invocation)
        {
            let lock = invocation?.arguments.first()?;
            let (sync, shared) = self.lock_sync(lock)?;
            return Some(
                match (method.name.as_str(), method.proto.return_type.as_str()) {
                    ("lock", "V") => self.lock_acquire(&sync, shared, true),
                    ("tryLock", "Z") => self.lock_acquire(&sync, shared, false),
                    ("unlock", "V") => self.lock_release(&sync, shared),
                    _ => return None,
                },
            );
        }

        // cite: libcore ReentrantReadWriteLock.java#getWriteHoldCount, getReadHoldCount
        if method.class_descriptor == "Ljava/util/concurrent/locks/ReentrantReadWriteLock;"
            && matches!(
                method.name.as_str(),
                "getWriteHoldCount" | "getReadHoldCount"
            )
            && method.proto.descriptor_is("()I")
            && !self.guest_overrides(method, invocation)
        {
            let lock = invocation?.arguments.first()?;
            if !dex_value_is_object_like(lock) {
                return None;
            }
            let thread = map_identity_key(&self.runtime.borrow().current_guest_thread);
            let runtime = self.runtime.borrow();
            let state = runtime.lock_states.get(&map_identity_key(lock));
            let holds = if method.name == "getWriteHoldCount" {
                state
                    .filter(|state| state.owner.as_deref() == Some(thread.as_str()))
                    .map_or(0, |state| state.holds)
            } else {
                state
                    .and_then(|state| state.readers.get(&thread).copied())
                    .unwrap_or(0)
            };
            return Some(DexExecutionResult::Int(i32::try_from(holds).ok()?));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicBoolean;",
            "<init>",
            "()V",
        ) {
            let invocation = invocation?;
            self.initialize_atomic_boolean(invocation, 0)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicBoolean;",
            "<init>",
            "(Z)V",
        ) {
            let invocation = invocation?;
            let DexValue::Int(initial_value) = invocation.arguments.get(1)? else {
                return None;
            };
            self.initialize_atomic_boolean(invocation, *initial_value)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicBoolean;",
            "get",
            "()Z",
        ) {
            let invocation = invocation?;
            let value = self.atomic_boolean_get(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicBoolean;"
            && matches!(method.name.as_str(), "set" | "lazySet")
            && method.proto.descriptor_is("(Z)V")
        {
            let invocation = invocation?;
            self.atomic_boolean_set(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicBoolean;",
            "getAndSet",
            "(Z)Z",
        ) {
            let invocation = invocation?;
            let value = self.atomic_boolean_get_and_set(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicBoolean;"
            && matches!(method.name.as_str(), "compareAndSet" | "weakCompareAndSet")
            && method.proto.descriptor_is("(ZZ)Z")
        {
            let invocation = invocation?;
            let value = self.atomic_boolean_compare_and_set(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicInteger;",
            "<init>",
            "()V",
        ) {
            let invocation = invocation?;
            self.initialize_atomic_integer(invocation, 0)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicInteger;",
            "<init>",
            "(I)V",
        ) {
            let invocation = invocation?;
            let DexValue::Int(initial_value) = invocation.arguments.get(1)? else {
                return None;
            };
            self.initialize_atomic_integer(invocation, *initial_value)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/CountDownLatch;",
            "<init>",
            "(I)V",
        ) {
            // cite: libcore CountDownLatch.java#CountDownLatch, Sync, setState
            let invocation = invocation?;
            let DexValue::Int(count) = invocation.arguments.get(1)? else {
                return None;
            };
            if *count < 0 {
                return Some(DexExecutionResult::Throw(
                    self.allocate_object("Ljava/lang/IllegalArgumentException;".to_owned()),
                ));
            }
            self.initialize_atomic_integer(invocation, *count)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/CountDownLatch;",
            "getCount",
            "()J",
        ) {
            // cite: libcore CountDownLatch.java#getCount, getState
            let invocation = invocation?;
            let count = self.atomic_integer_get(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::Long(i64::from(count))));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/CountDownLatch;",
            "countDown",
            "()V",
        ) {
            // cite: libcore CountDownLatch.java#countDown, tryReleaseShared
            let invocation = invocation?;
            self.count_down_latch(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicInteger;" {
            let int_argument = |index: usize| match invocation?.arguments.get(index)? {
                DexValue::Int(value) => Some(*value),
                _ => None,
            };
            let result = match (method.name.as_str(), method.proto.descriptor().as_str()) {
                ("set" | "lazySet", "(I)V") => {
                    let next = int_argument(1)?;
                    self.atomic_integer_update(invocation?, |_| (next, 0))?;
                    Some(DexExecutionResult::Void)
                }
                ("getAndSet", "(I)I") => {
                    let next = int_argument(1)?;
                    let previous =
                        self.atomic_integer_update(invocation?, |current| (next, current))?;
                    Some(DexExecutionResult::Int(previous))
                }
                ("compareAndSet" | "weakCompareAndSet", "(II)Z") => {
                    let (expected, next) = (int_argument(1)?, int_argument(2)?);
                    let swapped = self.atomic_integer_update(invocation?, |current| {
                        if current == expected {
                            (next, 1)
                        } else {
                            (current, 0)
                        }
                    })?;
                    Some(DexExecutionResult::Int(swapped))
                }
                ("getAndDecrement", "()I") => {
                    let previous = self.atomic_integer_update(invocation?, |current| {
                        (current.wrapping_sub(1), current)
                    })?;
                    Some(DexExecutionResult::Int(previous))
                }
                // cite: libcore AtomicInteger.java#intValue, longValue
                ("intValue", "()I") => Some(DexExecutionResult::Int(
                    self.atomic_integer_update(invocation?, |current| (current, current))?,
                )),
                ("longValue", "()J") => Some(DexExecutionResult::Value(DexValue::Long(i64::from(
                    self.atomic_integer_update(invocation?, |current| (current, current))?,
                )))),
                _ => None,
            };
            if result.is_some() {
                return result;
            }
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicInteger;",
            "incrementAndGet",
            "()I",
        ) {
            let invocation = invocation?;
            let value = self.increment_atomic_integer(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicInteger;",
            "getAndIncrement",
            "()I",
        ) {
            let invocation = invocation?;
            let value = self.get_and_increment_atomic_integer(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicInteger;",
            "decrementAndGet",
            "()I",
        ) {
            let invocation = invocation?;
            let value = self.decrement_atomic_integer(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicInteger;",
            "get",
            "()I",
        ) {
            let invocation = invocation?;
            let value = self.atomic_integer_get(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicInteger;"
            && matches!(method.name.as_str(), "set" | "lazySet")
            && method.proto.descriptor_is("(I)V")
        {
            let invocation = invocation?;
            self.atomic_integer_set(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicInteger;",
            "addAndGet",
            "(I)I",
        ) {
            let invocation = invocation?;
            let (_previous, current) = self.atomic_integer_add(invocation)?;

            return Some(DexExecutionResult::Int(current));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicInteger;",
            "getAndAdd",
            "(I)I",
        ) {
            let invocation = invocation?;
            let (previous, _current) = self.atomic_integer_add(invocation)?;

            return Some(DexExecutionResult::Int(previous));
        }

        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicInteger;"
            && matches!(method.name.as_str(), "compareAndSet" | "weakCompareAndSet")
            && method.proto.descriptor_is("(II)Z")
        {
            let invocation = invocation?;
            let value = self.atomic_integer_compare_and_set(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        // cite: libcore AtomicIntegerArray.java#AtomicIntegerArray
        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicIntegerArray;",
            "<init>",
            "(I)V",
        ) {
            let invocation = invocation?;
            let [array, DexValue::Int(length)] = invocation.arguments.as_slice() else {
                return None;
            };
            if !dex_value_is_object_like(array) {
                return None;
            }
            if *length < 0 {
                return Some(DexExecutionResult::Throw(self.allocate_object(
                    "Ljava/lang/NegativeArraySizeException;".to_owned(),
                )));
            }
            self.initialize_atomic_integer_array(array, *length)?;

            return Some(DexExecutionResult::Void);
        }

        // cite: libcore AtomicIntegerArray.java#length, get, set, lazySet, getAndSet, compareAndSet, getAndIncrement, getAndDecrement, getAndAdd, incrementAndGet, decrementAndGet, addAndGet
        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicIntegerArray;"
            && !self.guest_overrides(method, invocation)
        {
            let invocation = invocation?;
            let array = invocation.arguments.first()?;
            let int_at = |position: usize| match invocation.arguments.get(position) {
                Some(DexValue::Int(value)) => Some(*value),
                _ => None,
            };
            let result = match (method.name.as_str(), method.proto.descriptor().as_str()) {
                ("length", "()I") => Some(DexExecutionResult::Int(
                    self.atomic_integer_array_length(array)?,
                )),
                ("get", "(I)I") => Some(DexExecutionResult::Int(
                    self.atomic_integer_array_get(array, int_at(1)?)?,
                )),
                ("set" | "lazySet", "(II)V") => {
                    self.atomic_integer_array_set(array, int_at(1)?, int_at(2)?)?;
                    Some(DexExecutionResult::Void)
                }
                ("getAndSet", "(II)I") => {
                    let next = int_at(2)?;
                    Some(DexExecutionResult::Int(self.atomic_integer_array_update(
                        array,
                        int_at(1)?,
                        |current| (next, current),
                    )?))
                }
                ("compareAndSet", "(III)Z") => {
                    let (index, expected, next) = (int_at(1)?, int_at(2)?, int_at(3)?);
                    Some(DexExecutionResult::Int(self.atomic_integer_array_update(
                        array,
                        index,
                        |current| {
                            if current == expected {
                                (next, 1)
                            } else {
                                (current, 0)
                            }
                        },
                    )?))
                }
                ("getAndIncrement", "(I)I") => Some(DexExecutionResult::Int(
                    self.atomic_integer_array_update(array, int_at(1)?, |current| {
                        (current.wrapping_add(1), current)
                    })?,
                )),
                ("getAndDecrement", "(I)I") => Some(DexExecutionResult::Int(
                    self.atomic_integer_array_update(array, int_at(1)?, |current| {
                        (current.wrapping_sub(1), current)
                    })?,
                )),
                ("getAndAdd", "(II)I") => {
                    let delta = int_at(2)?;
                    Some(DexExecutionResult::Int(self.atomic_integer_array_update(
                        array,
                        int_at(1)?,
                        |current| (current.wrapping_add(delta), current),
                    )?))
                }
                ("incrementAndGet", "(I)I") => Some(DexExecutionResult::Int(
                    self.atomic_integer_array_update(array, int_at(1)?, |current| {
                        let next = current.wrapping_add(1);
                        (next, next)
                    })?,
                )),
                ("decrementAndGet", "(I)I") => Some(DexExecutionResult::Int(
                    self.atomic_integer_array_update(array, int_at(1)?, |current| {
                        let next = current.wrapping_sub(1);
                        (next, next)
                    })?,
                )),
                ("addAndGet", "(II)I") => {
                    let delta = int_at(2)?;
                    Some(DexExecutionResult::Int(self.atomic_integer_array_update(
                        array,
                        int_at(1)?,
                        |current| {
                            let next = current.wrapping_add(delta);
                            (next, next)
                        },
                    )?))
                }
                _ => None,
            };
            if result.is_some() {
                return result;
            }
        }

        if method.class_descriptor == "Ljava/util/concurrent/Semaphore;"
            && method.name == "<init>"
            && matches!(method.proto.descriptor().as_str(), "(I)V" | "(IZ)V")
        {
            // cite: libcore Semaphore.java#Semaphore
            let invocation = invocation?;
            let DexValue::Int(permits) = invocation.arguments.get(1)? else {
                return None;
            };
            if *permits < 0 {
                return Some(DexExecutionResult::Throw(
                    self.allocate_object("Ljava/lang/IllegalArgumentException;".to_owned()),
                ));
            }
            self.runtime
                .borrow_mut()
                .semaphore_permits
                .insert(map_identity_key(&invocation.arguments[0]), *permits);

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicLong;",
            "<init>",
            "()V",
        ) {
            // cite: libcore AtomicLong.java#AtomicLong
            let invocation = invocation?;
            self.initialize_atomic_long(invocation, 0)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicLong;",
            "<init>",
            "(J)V",
        ) {
            // cite: libcore AtomicLong.java#AtomicLong
            let invocation = invocation?;
            let [object, DexValue::Long(initial_value), DexValue::Long(high_slot_value)] =
                invocation.arguments.as_slice()
            else {
                return None;
            };
            let _ = object;
            if initial_value != high_slot_value {
                return None;
            }
            self.initialize_atomic_long(invocation, *initial_value)?;

            return Some(DexExecutionResult::Void);
        }

        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicLong;"
            && !self.guest_overrides(method, invocation)
        {
            let wide = |index: usize| match invocation?.arguments.get(index)? {
                DexValue::Long(value) => Some(*value),
                _ => None,
            };
            let long = |value: i64| DexExecutionResult::Value(DexValue::Long(value));
            let result = match (method.name.as_str(), method.proto.descriptor().as_str()) {
                ("get" | "longValue", "()J") => {
                    Some(long(self.atomic_long_update(invocation?, |current| {
                        (current, current)
                    })?))
                }
                ("intValue", "()I") => Some(DexExecutionResult::Int(
                    self.atomic_long_update(invocation?, |current| (current, current))? as i32,
                )),
                ("set" | "lazySet", "(J)V") => {
                    let next = wide(1)?;
                    self.atomic_long_update(invocation?, |_| (next, 0))?;
                    Some(DexExecutionResult::Void)
                }
                ("getAndSet", "(J)J") => {
                    let next = wide(1)?;
                    Some(long(self.atomic_long_update(invocation?, |current| {
                        (next, current)
                    })?))
                }
                ("compareAndSet" | "weakCompareAndSet", "(JJ)Z") => {
                    let (expected, next) = (wide(1)?, wide(3)?);
                    Some(DexExecutionResult::Int(self.atomic_long_update(
                        invocation?,
                        |current| {
                            if current == expected {
                                (next, 1)
                            } else {
                                (current, 0)
                            }
                        },
                    )? as i32))
                }
                (
                    "incrementAndGet" | "decrementAndGet" | "getAndIncrement" | "getAndDecrement",
                    "()J",
                ) => {
                    let delta = if method.name.contains("ncrement") {
                        1
                    } else {
                        -1
                    };
                    let returns_previous = method.name.starts_with("getAnd");
                    Some(long(self.atomic_long_update(invocation?, |current| {
                        let next = current.wrapping_add(delta);
                        (next, if returns_previous { current } else { next })
                    })?))
                }
                ("addAndGet", "(J)J") => {
                    let delta = wide(1)?;
                    Some(long(self.atomic_long_update(invocation?, |current| {
                        let next = current.wrapping_add(delta);
                        (next, next)
                    })?))
                }
                _ => None,
            };
            if result.is_some() {
                return result;
            }
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicLong;",
            "getAndAdd",
            "(J)J",
        ) {
            // cite: libcore AtomicLong.java#getAndAdd
            let invocation = invocation?;
            let value = self.atomic_long_get_and_add(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReference;",
            "<init>",
            "()V",
        ) {
            let invocation = invocation?;
            self.initialize_empty_atomic_reference(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReference;",
            "<init>",
            "(Ljava/lang/Object;)V",
        ) {
            let invocation = invocation?;
            self.initialize_atomic_reference(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReference;",
            "get",
            "()Ljava/lang/Object;",
        ) {
            let invocation = invocation?;
            let value = self.atomic_reference_get(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReference;",
            "set",
            "(Ljava/lang/Object;)V",
        ) {
            let invocation = invocation?;
            self.atomic_reference_set(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReference;",
            "lazySet",
            "(Ljava/lang/Object;)V",
        ) {
            // cite: libcore AtomicReference.java#lazySet
            let invocation = invocation?;
            self.atomic_reference_set(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReference;",
            "getAndSet",
            "(Ljava/lang/Object;)Ljava/lang/Object;",
        ) {
            let invocation = invocation?;
            let value = self.atomic_reference_get_and_set(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReference;",
            "compareAndSet",
            "(Ljava/lang/Object;Ljava/lang/Object;)Z",
        ) {
            let invocation = invocation?;
            let value = self.atomic_reference_compare_and_set(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReferenceArray;",
            "<init>",
            "(I)V",
        ) {
            let invocation = invocation?;
            self.initialize_atomic_reference_array(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReferenceArray;",
            "length",
            "()I",
        ) {
            let invocation = invocation?;
            let value = self.atomic_reference_array_length(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReferenceArray;",
            "get",
            "(I)Ljava/lang/Object;",
        ) {
            let invocation = invocation?;
            let value = self.atomic_reference_array_get(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicReferenceArray;"
            && matches!(method.name.as_str(), "set" | "lazySet")
            && method.proto.descriptor_is("(ILjava/lang/Object;)V")
        {
            let invocation = invocation?;
            self.atomic_reference_array_set(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReferenceArray;",
            "getAndSet",
            "(ILjava/lang/Object;)Ljava/lang/Object;",
        ) {
            let invocation = invocation?;
            let value = self.atomic_reference_array_get_and_set(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReferenceArray;",
            "compareAndSet",
            "(ILjava/lang/Object;Ljava/lang/Object;)Z",
        ) {
            let invocation = invocation?;
            let value = self.atomic_reference_array_compare_and_set(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReferenceFieldUpdater;",
            "newUpdater",
            "(Ljava/lang/Class;Ljava/lang/Class;Ljava/lang/String;)Ljava/util/concurrent/atomic/AtomicReferenceFieldUpdater;",
        )
        {
            let invocation = invocation?;
            let value = atomic_reference_field_updater_new(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReferenceFieldUpdater;",
            "get",
            "(Ljava/lang/Object;)Ljava/lang/Object;",
        ) {
            let invocation = invocation?;
            let value = self.atomic_reference_field_updater_get(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        // cite: libcore AtomicReferenceFieldUpdater.java#lazySet
        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicReferenceFieldUpdater;"
            && matches!(method.name.as_str(), "set" | "lazySet")
            && method
                .proto
                .descriptor_is("(Ljava/lang/Object;Ljava/lang/Object;)V")
        {
            let invocation = invocation?;
            self.atomic_reference_field_updater_set(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicReferenceFieldUpdater;",
            "getAndSet",
            "(Ljava/lang/Object;Ljava/lang/Object;)Ljava/lang/Object;",
        ) {
            let invocation = invocation?;
            let value = self.atomic_reference_field_updater_get_and_set(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicReferenceFieldUpdater;"
            && matches!(method.name.as_str(), "compareAndSet" | "weakCompareAndSet")
            && method.proto.descriptor()
                == "(Ljava/lang/Object;Ljava/lang/Object;Ljava/lang/Object;)Z"
        {
            let invocation = invocation?;
            let value = self.atomic_reference_field_updater_compare_and_set(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;",
            "newUpdater",
            "(Ljava/lang/Class;Ljava/lang/String;)Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;",
        ) {
            let invocation = invocation?;
            let value = atomic_integer_field_updater_new(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;",
            "get",
            "(Ljava/lang/Object;)I",
        ) {
            let invocation = invocation?;
            let value = self.atomic_integer_field_updater_get(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;"
            && matches!(method.name.as_str(), "set" | "lazySet")
            && method.proto.descriptor_is("(Ljava/lang/Object;I)V")
        {
            let invocation = invocation?;
            self.atomic_integer_field_updater_set(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;"
            && matches!(method.name.as_str(), "compareAndSet" | "weakCompareAndSet")
            && method.proto.descriptor_is("(Ljava/lang/Object;II)Z")
        {
            let invocation = invocation?;
            let value = self.atomic_integer_field_updater_compare_and_set(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;",
            "incrementAndGet",
            "(Ljava/lang/Object;)I",
        ) {
            let invocation = invocation?;
            let value = self.atomic_integer_field_updater_increment_and_get(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;",
            "getAndIncrement",
            "(Ljava/lang/Object;)I",
        ) {
            let invocation = invocation?;
            let value = self.atomic_integer_field_updater_get_and_increment(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;",
            "getAndDecrement",
            "(Ljava/lang/Object;)I",
        ) {
            let invocation = invocation?;
            let value = self.atomic_integer_field_updater_get_and_decrement(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;",
            "addAndGet",
            "(Ljava/lang/Object;I)I",
        ) {
            let invocation = invocation?;
            let value = self.atomic_integer_field_updater_add_and_get(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicIntegerFieldUpdater;",
            "decrementAndGet",
            "(Ljava/lang/Object;)I",
        ) {
            let invocation = invocation?;
            let value = self.atomic_integer_field_updater_decrement_and_get(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;",
            "newUpdater",
            "(Ljava/lang/Class;Ljava/lang/String;)Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;",
        ) {
            let invocation = invocation?;
            let value = atomic_long_field_updater_new(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;",
            "get",
            "(Ljava/lang/Object;)J",
        ) {
            let invocation = invocation?;
            let value = self.atomic_long_field_updater_get(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;",
            "getAndIncrement",
            "(Ljava/lang/Object;)J",
        ) {
            let invocation = invocation?;
            let value = self.atomic_long_field_updater_get_and_increment(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;",
            "incrementAndGet",
            "(Ljava/lang/Object;)J",
        ) {
            let invocation = invocation?;
            let value = self.atomic_long_field_updater_increment_and_get(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;",
            "getAndDecrement",
            "(Ljava/lang/Object;)J",
        ) {
            let invocation = invocation?;
            let value = self.atomic_long_field_updater_get_and_decrement(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;",
            "decrementAndGet",
            "(Ljava/lang/Object;)J",
        ) {
            let invocation = invocation?;
            let value = self.atomic_long_field_updater_decrement_and_get(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        if method.matches_builtin_signature(
            "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;",
            "addAndGet",
            "(Ljava/lang/Object;J)J",
        ) {
            let invocation = invocation?;
            let value = self.atomic_long_field_updater_add_and_get(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;"
            && matches!(method.name.as_str(), "set" | "lazySet")
            && method.proto.descriptor_is("(Ljava/lang/Object;J)V")
        {
            let invocation = invocation?;
            self.atomic_long_field_updater_set(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.class_descriptor == "Ljava/util/concurrent/atomic/AtomicLongFieldUpdater;"
            && matches!(method.name.as_str(), "compareAndSet" | "weakCompareAndSet")
            && method.proto.descriptor_is("(Ljava/lang/Object;JJ)Z")
        {
            let invocation = invocation?;
            let value = self.atomic_long_field_updater_compare_and_set(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Lsun/misc/Unsafe;",
            "objectFieldOffset",
            "(Ljava/lang/reflect/Field;)J",
        ) {
            let invocation = invocation?;
            let value = self.unsafe_object_field_offset(invocation)?;

            return Some(DexExecutionResult::Value(DexValue::Long(value)));
        }

        if method.matches_builtin_signature(
            "Lsun/misc/Unsafe;",
            "compareAndSwapObject",
            "(Ljava/lang/Object;JLjava/lang/Object;Ljava/lang/Object;)Z",
        ) {
            let invocation = invocation?;
            let value = self.unsafe_compare_and_swap_object(invocation)?;

            return Some(DexExecutionResult::Int(value));
        }

        if method.matches_builtin_signature(
            "Lsun/misc/Unsafe;",
            "putObjectVolatile",
            "(Ljava/lang/Object;JLjava/lang/Object;)V",
        ) {
            let invocation = invocation?;
            self.unsafe_put_object_volatile(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Lsun/misc/Unsafe;",
            "getObjectVolatile",
            "(Ljava/lang/Object;J)Ljava/lang/Object;",
        ) {
            let invocation = invocation?;
            let value = self.unsafe_get_object_volatile(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.matches_builtin_signature(
            "Lsun/misc/Unsafe;",
            "getAndSetObject",
            "(Ljava/lang/Object;JLjava/lang/Object;)Ljava/lang/Object;",
        ) {
            let invocation = invocation?;
            let value = self.unsafe_get_and_set_object(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.matches_builtin_signature("Ljava/lang/ref/ReferenceQueue;", "<init>", "()V") {
            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/lang/ref/ReferenceQueue;",
            "poll",
            "()Ljava/lang/ref/Reference;",
        ) {
            return Some(DexExecutionResult::Value(DexValue::Null));
        }

        if matches!(
            method.class_descriptor.as_str(),
            "Ljava/lang/ref/WeakReference;" | "Ljava/lang/ref/SoftReference;"
        ) && method.name == "<init>"
            && method.proto.descriptor_is("(Ljava/lang/Object;)V")
        {
            let invocation = invocation?;
            self.initialize_weak_reference(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if matches!(
            method.class_descriptor.as_str(),
            "Ljava/lang/ref/WeakReference;" | "Ljava/lang/ref/SoftReference;"
        ) && method.name == "<init>"
            && method
                .proto
                .descriptor_is("(Ljava/lang/Object;Ljava/lang/ref/ReferenceQueue;)V")
        {
            let invocation = invocation?;
            self.initialize_weak_reference_with_queue(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        // cite: libcore Reference.java#clear
        if matches!(
            method.class_descriptor.as_str(),
            "Ljava/lang/ref/Reference;"
                | "Ljava/lang/ref/WeakReference;"
                | "Ljava/lang/ref/SoftReference;"
        ) && method.name == "clear"
            && method.proto.descriptor_is("()V")
        {
            let invocation = invocation?;
            self.weak_reference_clear(invocation)?;

            return Some(DexExecutionResult::Void);
        }

        if method.matches_builtin_signature(
            "Ljava/lang/ref/WeakReference;",
            "get",
            "()Ljava/lang/Object;",
        ) {
            let value = self.weak_reference_get(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        if method.matches_builtin_signature(
            "Ljava/lang/ref/Reference;",
            "get",
            "()Ljava/lang/Object;",
        ) {
            let value = self.weak_reference_get(invocation)?;

            return Some(DexExecutionResult::Value(value));
        }

        None
    }
}

fn lock_support_park_nanos(invocation: &DexInvocation) -> Option<bool> {
    if invocation.arguments.len() != 2 {
        return None;
    }

    let DexValue::Long(nanos) = invocation.arguments[0] else {
        return None;
    };
    let DexValue::Long(high_slot_nanos) = invocation.arguments[1] else {
        return None;
    };
    if nanos != high_slot_nanos {
        return None;
    }

    Some(nanos > 0)
}

fn lock_support_park_nanos_with_blocker(invocation: &DexInvocation) -> Option<bool> {
    if invocation.arguments.len() != 3 {
        return None;
    }

    if !dex_value_is_nullable_object_like(&invocation.arguments[0]) {
        return None;
    }

    let DexValue::Long(nanos) = invocation.arguments[1] else {
        return None;
    };
    let DexValue::Long(high_slot_nanos) = invocation.arguments[2] else {
        return None;
    };
    if nanos != high_slot_nanos {
        return None;
    }

    Some(nanos > 0)
}

impl DexProgram {
    fn lock_support_unpark(&self, invocation: &DexInvocation) -> Option<()> {
        if invocation.arguments.len() != 1 {
            return None;
        }

        match &invocation.arguments[0] {
            DexValue::Null | DexValue::Int(0) => Some(()),
            value if dex_value_is_object_like(value) => {
                self.runtime.borrow_mut().unpark_thread(value)?;
                Some(())
            }
            _ => None,
        }
    }
}

fn is_builtin_lock_class(class_descriptor: &str) -> bool {
    matches!(
        class_descriptor,
        "Ljava/util/concurrent/locks/Lock;"
            | "Ljava/util/concurrent/locks/ReentrantLock;"
            | "Ljava/util/concurrent/locks/ReentrantReadWriteLock$ReadLock;"
            | "Ljava/util/concurrent/locks/ReentrantReadWriteLock$WriteLock;"
    )
}

fn reentrant_read_write_lock_accessor(name: &str) -> Option<(DexFieldId, &'static str)> {
    let (field_name, class_descriptor) = match name {
        "readLock" => (
            "readerLock",
            "Ljava/util/concurrent/locks/ReentrantReadWriteLock$ReadLock;",
        ),
        "writeLock" => (
            "writerLock",
            "Ljava/util/concurrent/locks/ReentrantReadWriteLock$WriteLock;",
        ),
        _ => return None,
    };

    Some((
        DexFieldId {
            class_descriptor: "Ljava/util/concurrent/locks/ReentrantReadWriteLock;".to_owned(),
            type_descriptor: class_descriptor.to_owned(),
            name: field_name.to_owned(),
        },
        class_descriptor,
    ))
}

impl DexProgram {
    // cite: libcore ReentrantReadWriteLock.java#ReentrantReadWriteLock, readerLock, writerLock
    fn reentrant_read_write_lock_init(&self, invocation: &DexInvocation) -> Option<()> {
        let lock = invocation.arguments.first()?;
        if !dex_value_is_object_like(lock) {
            return None;
        }
        for name in ["readLock", "writeLock"] {
            let (field, class_descriptor) = reentrant_read_write_lock_accessor(name)?;
            let child = self.allocate_object(class_descriptor.to_owned());
            self.write_stored_instance_field(&child, &read_write_lock_owner_field(), lock.clone());
            if !self.write_stored_instance_field(lock, &field, child) {
                return None;
            }
        }

        Some(())
    }
}

impl DexProgram {
    fn condition_signal(&self, invocation: &DexInvocation, all: bool) -> Option<()> {
        if invocation.arguments.len() != 1 {
            return None;
        }
        let condition_key = map_identity_key(&invocation.arguments[0]);
        if let Some(lock) =
            self.read_stored_instance_field(&invocation.arguments[0], &condition_lock_field())
        {
            // cite: libcore AbstractQueuedSynchronizer.java#signal, signalAll, doSignal
            if !self.lock_held_by_current_thread(&lock)? {
                return None;
            }
        }
        let mut runtime = self.runtime.borrow_mut();
        let mut waiters = runtime
            .condition_waiters
            .remove(&condition_key)
            .unwrap_or_default();
        let wake = if all {
            std::mem::take(&mut waiters)
        } else if waiters.is_empty() {
            Vec::new()
        } else {
            vec![waiters.remove(0)]
        };
        if !waiters.is_empty() {
            runtime.condition_waiters.insert(condition_key, waiters);
        }
        for thread in wake {
            match runtime
                .condition_saved_holds
                .remove(&map_identity_key(&thread))
            {
                Some((sync, holds)) => runtime
                    .lock_states
                    .entry(sync)
                    .or_default()
                    .waiters
                    .push_back(LockWaiter {
                        thread,
                        shared: false,
                        holds,
                    }),
                None => {
                    runtime.unpark_thread(&thread);
                }
            }
        }

        Some(())
    }

    // cite: libcore ReentrantReadWriteLock.java#ReadLock, WriteLock, sync
    // cite: libcore ReentrantLock.java#sync
    fn lock_sync(&self, lock: &DexValue) -> Option<(String, bool)> {
        if !dex_value_is_object_like(lock) {
            return None;
        }
        let shared = value_class_descriptor(lock)
            == Some("Ljava/util/concurrent/locks/ReentrantReadWriteLock$ReadLock;");
        let owner = self
            .read_stored_instance_field(lock, &read_write_lock_owner_field())
            .filter(dex_value_is_object_like);
        Some((map_identity_key(owner.as_ref().unwrap_or(lock)), shared))
    }

    // cite: libcore ReentrantLock.java#lock, tryLock
    // cite: libcore ReentrantReadWriteLock.java#tryAcquire, tryAcquireShared, readerShouldBlock
    fn lock_acquire(&self, sync: &str, shared: bool, wait: bool) -> DexExecutionResult {
        let thread = self.runtime.borrow().current_guest_thread.clone();
        let thread_key = map_identity_key(&thread);
        let mut runtime = self.runtime.borrow_mut();
        let state = runtime.lock_states.entry(sync.to_owned()).or_default();
        let owned_by_me = state.owner.as_deref() == Some(thread_key.as_str());
        let acquired = if shared {
            let writer_free = state.owner.is_none() || owned_by_me;
            let writer_queued = state.waiters.front().is_some_and(|waiter| !waiter.shared);
            let reentrant_read = state.readers.contains_key(&thread_key);
            // cite: libcore ReentrantReadWriteLock.java#tryReadLock, readerShouldBlock
            if writer_free && (!wait || owned_by_me || reentrant_read || !writer_queued) {
                *state.readers.entry(thread_key).or_default() += 1;
                true
            } else {
                false
            }
        } else if owned_by_me {
            state.holds += 1;
            true
        } else if state.owner.is_none() && state.readers.is_empty() {
            state.owner = Some(thread_key);
            state.holds = 1;
            true
        } else {
            false
        };
        if acquired {
            return if wait {
                DexExecutionResult::Void
            } else {
                DexExecutionResult::Int(1)
            };
        }
        if !wait {
            return DexExecutionResult::Int(0);
        }
        state.waiters.push_back(LockWaiter {
            thread: thread.clone(),
            shared,
            holds: 1,
        });
        runtime.block_thread_on_lock(&thread);
        DexExecutionResult::Parked(DexParkedExecution::empty())
    }

    // cite: libcore ReentrantLock.java#unlock
    // cite: libcore ReentrantReadWriteLock.java#tryRelease, tryReleaseShared
    fn lock_release(&self, sync: &str, shared: bool) -> DexExecutionResult {
        let thread_key = map_identity_key(&self.runtime.borrow().current_guest_thread);
        let released = {
            let mut runtime = self.runtime.borrow_mut();
            let state = runtime.lock_states.entry(sync.to_owned()).or_default();
            if shared {
                match state.readers.get_mut(&thread_key) {
                    Some(count) => {
                        *count -= 1;
                        if *count == 0 {
                            state.readers.remove(&thread_key);
                        }
                        Some(state.readers.is_empty())
                    }
                    None => None,
                }
            } else if state.owner.as_deref() == Some(thread_key.as_str()) {
                state.holds -= 1;
                if state.holds == 0 {
                    state.owner = None;
                }
                Some(state.holds == 0)
            } else {
                None
            }
        };
        match released {
            None => self.illegal_monitor_state(),
            Some(free) => {
                if free {
                    self.lock_grant(sync);
                }
                DexExecutionResult::Void
            }
        }
    }

    // cite: libcore AbstractQueuedSynchronizer.java#release, releaseShared, signalNext
    fn lock_grant(&self, sync: &str) {
        let mut runtime = self.runtime.borrow_mut();
        let mut wake = Vec::new();
        if let Some(state) = runtime.lock_states.get_mut(sync) {
            while let Some(waiter) = state.waiters.front() {
                if waiter.shared {
                    if state.owner.is_some() {
                        break;
                    }
                    let waiter = state.waiters.pop_front().expect("front waiter exists");
                    *state
                        .readers
                        .entry(map_identity_key(&waiter.thread))
                        .or_default() += 1;
                    wake.push(waiter.thread);
                    continue;
                }
                if state.owner.is_some() || !state.readers.is_empty() {
                    break;
                }
                let waiter = state.waiters.pop_front().expect("front waiter exists");
                state.owner = Some(map_identity_key(&waiter.thread));
                state.holds = waiter.holds;
                wake.push(waiter.thread);
                break;
            }
        }
        for thread in wake {
            runtime.resume_lock_waiter(&thread);
        }
    }

    fn lock_held_by_current_thread(&self, lock: &DexValue) -> Option<bool> {
        let (sync, _) = self.lock_sync(lock)?;
        let thread = map_identity_key(&self.runtime.borrow().current_guest_thread);
        Some(
            self.runtime
                .borrow()
                .lock_states
                .get(&sync)
                .and_then(|state| state.owner.as_deref())
                == Some(thread.as_str()),
        )
    }

    fn illegal_monitor_state(&self) -> DexExecutionResult {
        DexExecutionResult::Throw(self.allocate_generated_exception(DexGeneratedException {
            class_descriptor: "Ljava/lang/IllegalMonitorStateException;".to_owned(),
            detail_message: None,
        }))
    }
}

impl DexProgram {
    // cite: libcore AbstractExecutorService.java#submit, newTaskFor
    // cite: libcore FutureTask.java#FutureTask
    fn abstract_executor_service_submit_callable(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexExecutionResult> {
        let [executor, callable] = invocation.arguments.as_slice() else {
            return None;
        };
        if !dex_value_is_object_like(executor) {
            return None;
        }
        if is_android_null_value(callable) {
            return Some(DexExecutionResult::Throw(
                self.allocate_object("Ljava/lang/NullPointerException;".to_owned()),
            ));
        }
        if !dex_value_is_object_like(callable) {
            return None;
        }
        let task = self.allocate_object("Ljava/util/concurrent/FutureTask;".to_owned());
        if !self.write_stored_instance_field(&task, &future_task_callable_field(), callable.clone())
        {
            return None;
        }
        let execute = DexInvocation {
            arguments: smallvec::smallvec![executor.clone(), task.clone()],
            ..invocation.clone()
        };
        self.executor_execute(&execute)?;

        Some(DexExecutionResult::Value(task))
    }
}

impl DexProgram {
    // cite: libcore AtomicIntegerArray.java#AtomicIntegerArray
    fn initialize_atomic_integer_array(&self, array: &DexValue, length: i32) -> Option<()> {
        let length = usize::try_from(length).ok()?;

        self.runtime
            .borrow_mut()
            .array_entries
            .insert(map_identity_key(array), vec![DexValue::Int(0); length]);

        Some(())
    }

    // cite: libcore AtomicIntegerArray.java#length
    fn atomic_integer_array_length(&self, array: &DexValue) -> Option<i32> {
        self.array_length(array)
    }

    // cite: libcore AtomicIntegerArray.java#get
    fn atomic_integer_array_get(&self, array: &DexValue, index: i32) -> Option<i32> {
        match self.read_array_value(array, index)? {
            DexValue::Int(value) => Some(value),
            _ => None,
        }
    }

    // cite: libcore AtomicIntegerArray.java#set, lazySet
    fn atomic_integer_array_set(&self, array: &DexValue, index: i32, value: i32) -> Option<()> {
        self.write_array_value(array, index, DexValue::Int(value))
    }

    // cite: libcore AtomicIntegerArray.java#getAndSet, compareAndSet, getAndIncrement, getAndDecrement, getAndAdd, incrementAndGet, decrementAndGet, addAndGet
    fn atomic_integer_array_update(
        &self,
        array: &DexValue,
        index: i32,
        update: impl FnOnce(i32) -> (i32, i32),
    ) -> Option<i32> {
        let index = usize::try_from(index).ok()?;
        let array_key = map_identity_key(array);
        let mut runtime = self.runtime.borrow_mut();
        let slot = runtime.array_entries.get_mut(&array_key)?.get_mut(index)?;
        let DexValue::Int(current) = *slot else {
            return None;
        };
        let (next, result) = update(current);
        *slot = DexValue::Int(next);

        Some(result)
    }
}

fn condition_lock_field() -> DexFieldId {
    DexFieldId {
        class_descriptor: "Ljava/util/concurrent/locks/ReentrantLock$ConditionObject;".to_owned(),
        type_descriptor: "Ljava/util/concurrent/locks/Lock;".to_owned(),
        name: "lock".to_owned(),
    }
}

fn read_write_lock_owner_field() -> DexFieldId {
    DexFieldId {
        class_descriptor: "Ljava/util/concurrent/locks/Lock;".to_owned(),
        type_descriptor: "Ljava/util/concurrent/locks/ReentrantReadWriteLock;".to_owned(),
        name: "sync".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dex_interpreter::DexInvokeKind;

    fn invocation(arguments: Vec<DexValue>) -> DexInvocation {
        DexInvocation {
            kind: DexInvokeKind::Virtual,
            range: false,
            method_index: 0,
            argument_registers: Default::default(),
            arguments: arguments.into_iter().collect(),
        }
    }

    fn atomic_integer_array_method(
        name: &str,
        return_type: &str,
        parameters: &[&str],
    ) -> DexMethodId {
        DexMethodId {
            class_descriptor: "Ljava/util/concurrent/atomic/AtomicIntegerArray;".to_owned(),
            name: name.to_owned(),
            proto: crate::dex::DexProto {
                shorty: String::new(),
                return_type: return_type.to_owned(),
                parameters: parameters
                    .iter()
                    .map(|parameter| (*parameter).to_owned())
                    .collect(),
            },
        }
    }

    fn construct_atomic_integer_array(program: &DexProgram, length: i32) -> DexValue {
        let array =
            program.allocate_object("Ljava/util/concurrent/atomic/AtomicIntegerArray;".to_owned());
        assert_eq!(
            program.invoke_builtin_method(
                &atomic_integer_array_method("<init>", "V", &["I"]),
                Some(&invocation(vec![array.clone(), DexValue::Int(length)]))
            ),
            Some(DexExecutionResult::Void)
        );

        array
    }

    fn call(
        program: &DexProgram,
        array: &DexValue,
        name: &str,
        return_type: &str,
        parameters: &[&str],
        arguments: Vec<DexValue>,
    ) -> Option<DexExecutionResult> {
        let mut all = vec![array.clone()];
        all.extend(arguments);

        program.invoke_builtin_method(
            &atomic_integer_array_method(name, return_type, parameters),
            Some(&invocation(all)),
        )
    }

    fn int_call(
        program: &DexProgram,
        array: &DexValue,
        name: &str,
        parameters: &[&str],
        arguments: Vec<DexValue>,
    ) -> Option<DexExecutionResult> {
        call(program, array, name, "I", parameters, arguments)
    }

    fn future_contract_static(
        program: &DexProgram,
        method: &str,
        return_type: &str,
    ) -> DexExecutionResult {
        let method = DexMethodId {
            class_descriptor: "Lwinedroid/tests/FutureContract;".to_owned(),
            name: method.to_owned(),
            proto: crate::dex::DexProto {
                shorty: String::new(),
                return_type: return_type.to_owned(),
                parameters: Vec::new(),
            },
        };
        let resolved = program
            .resolve_exact_method(&method)
            .expect("FutureTask contract method should resolve")
            .expect("FutureTask contract method should exist");

        program
            .execute_method(None, &resolved, None, 0)
            .expect("FutureTask contract method should execute")
    }

    // cite: libcore AbstractExecutorService.java#submit, newTaskFor
    // cite: libcore FutureTask.java#get, report
    #[test]
    fn libcore_abstract_executor_service_submit_callable_returns_a_future_whose_get_yields_the_callable_value(
    ) {
        let dex_file = crate::dex::parse_dex_file(
            "future_task_contract.dex",
            include_bytes!("../tests/fixtures/future_task_contract.dex").to_vec(),
        )
        .expect("FutureTask contract DEX should parse");
        let program = DexProgram::new(vec![dex_file]);
        let DexExecutionResult::Value(plain_task) = future_contract_static(
            &program,
            "plainTask",
            "Lwinedroid/tests/FutureContract$Plain;",
        ) else {
            panic!("plainTask should return a task");
        };
        let callable = program
            .read_stored_instance_field(&plain_task, &future_task_callable_field())
            .expect("plainTask should carry its callable");
        let executor =
            program.allocate_object("Ljava/util/concurrent/ThreadPoolExecutor;".to_owned());
        let submit = DexMethodId {
            class_descriptor: "Ljava/util/concurrent/AbstractExecutorService;".to_owned(),
            name: "submit".to_owned(),
            proto: crate::dex::DexProto {
                shorty: String::new(),
                return_type: "Ljava/util/concurrent/Future;".to_owned(),
                parameters: vec!["Ljava/util/concurrent/Callable;".to_owned()],
            },
        };

        let Some(DexExecutionResult::Value(task)) = program
            .invoke_builtin_method(&submit, Some(&invocation(vec![executor, callable.clone()])))
        else {
            panic!("submit should return a future");
        };
        assert_eq!(
            program.read_stored_instance_field(&task, &future_task_callable_field()),
            Some(callable)
        );
        assert!(program
            .runtime
            .borrow()
            .handler_posts
            .iter()
            .any(|post| post.runnable == task));
        assert_eq!(
            program.future_task_get(&invocation(vec![task]), 0).unwrap(),
            DexExecutionResult::Value(DexValue::String("v".into()))
        );
        assert_eq!(
            future_contract_static(&program, "log", "Ljava/lang/String;"),
            DexExecutionResult::Value(DexValue::String("call;".into()))
        );
    }

    // cite: libcore AbstractExecutorService.java#submit
    #[test]
    fn libcore_abstract_executor_service_submit_callable_rejects_a_null_callable() {
        let program = DexProgram::new(Vec::new());
        let executor =
            program.allocate_object("Ljava/util/concurrent/ThreadPoolExecutor;".to_owned());
        let submit = DexMethodId {
            class_descriptor: "Ljava/util/concurrent/AbstractExecutorService;".to_owned(),
            name: "submit".to_owned(),
            proto: crate::dex::DexProto {
                shorty: String::new(),
                return_type: "Ljava/util/concurrent/Future;".to_owned(),
                parameters: vec!["Ljava/util/concurrent/Callable;".to_owned()],
            },
        };

        for null in [DexValue::Null, DexValue::Int(0)] {
            let result = program
                .invoke_builtin_method(&submit, Some(&invocation(vec![executor.clone(), null])));
            let Some(DexExecutionResult::Throw(exception)) = result else {
                panic!("a null callable should throw");
            };
            assert_eq!(
                value_class_descriptor(&exception),
                Some("Ljava/lang/NullPointerException;")
            );
        }
    }

    // cite: libcore AtomicIntegerArray.java#AtomicIntegerArray
    #[test]
    fn libcore_atomic_integer_array_constructor_rejects_a_negative_length() {
        let program = DexProgram::new(Vec::new());
        let array =
            program.allocate_object("Ljava/util/concurrent/atomic/AtomicIntegerArray;".to_owned());
        let result = program.invoke_builtin_method(
            &atomic_integer_array_method("<init>", "V", &["I"]),
            Some(&invocation(vec![array.clone(), DexValue::Int(-1)])),
        );
        let Some(DexExecutionResult::Throw(exception)) = result else {
            panic!("a negative length should throw");
        };
        assert_eq!(
            value_class_descriptor(&exception),
            Some("Ljava/lang/NegativeArraySizeException;")
        );
        assert_eq!(program.array_length(&array), None);
    }

    // cite: libcore AtomicIntegerArray.java#AtomicIntegerArray, length, get, set, lazySet
    #[test]
    fn libcore_atomic_integer_array_constructor_zero_fills_and_length_reports_the_size() {
        let program = DexProgram::new(Vec::new());
        let array = construct_atomic_integer_array(&program, 3);

        assert_eq!(
            int_call(&program, &array, "length", &[], vec![]),
            Some(DexExecutionResult::Int(3))
        );
        assert_eq!(
            int_call(&program, &array, "get", &["I"], vec![DexValue::Int(2)]),
            Some(DexExecutionResult::Int(0))
        );
        assert_eq!(
            call(
                &program,
                &array,
                "set",
                "V",
                &["I", "I"],
                vec![DexValue::Int(0), DexValue::Int(7)]
            ),
            Some(DexExecutionResult::Void)
        );
        assert_eq!(
            call(
                &program,
                &array,
                "lazySet",
                "V",
                &["I", "I"],
                vec![DexValue::Int(1), DexValue::Int(9)]
            ),
            Some(DexExecutionResult::Void)
        );
        assert_eq!(
            int_call(&program, &array, "get", &["I"], vec![DexValue::Int(0)]),
            Some(DexExecutionResult::Int(7))
        );
        assert_eq!(
            int_call(&program, &array, "get", &["I"], vec![DexValue::Int(1)]),
            Some(DexExecutionResult::Int(9))
        );
    }

    // cite: libcore AtomicIntegerArray.java#getAndSet
    #[test]
    fn libcore_atomic_integer_array_get_and_set_returns_the_previous_value() {
        let program = DexProgram::new(Vec::new());
        let array = construct_atomic_integer_array(&program, 1);

        assert_eq!(
            int_call(
                &program,
                &array,
                "getAndSet",
                &["I", "I"],
                vec![DexValue::Int(0), DexValue::Int(5)]
            ),
            Some(DexExecutionResult::Int(0))
        );
        assert_eq!(
            int_call(&program, &array, "get", &["I"], vec![DexValue::Int(0)]),
            Some(DexExecutionResult::Int(5))
        );
        assert_eq!(
            int_call(
                &program,
                &array,
                "getAndSet",
                &["I", "I"],
                vec![DexValue::Int(0), DexValue::Int(6)]
            ),
            Some(DexExecutionResult::Int(5))
        );
    }

    // cite: libcore AtomicIntegerArray.java#getAndIncrement, getAndDecrement, getAndAdd
    #[test]
    fn libcore_atomic_integer_array_get_and_add_returns_the_previous_value() {
        let program = DexProgram::new(Vec::new());
        let array = construct_atomic_integer_array(&program, 1);

        assert_eq!(
            int_call(
                &program,
                &array,
                "getAndIncrement",
                &["I"],
                vec![DexValue::Int(0)]
            ),
            Some(DexExecutionResult::Int(0))
        );
        assert_eq!(
            int_call(
                &program,
                &array,
                "getAndDecrement",
                &["I"],
                vec![DexValue::Int(0)]
            ),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            int_call(
                &program,
                &array,
                "getAndAdd",
                &["I", "I"],
                vec![DexValue::Int(0), DexValue::Int(7)]
            ),
            Some(DexExecutionResult::Int(0))
        );
        assert_eq!(
            int_call(&program, &array, "get", &["I"], vec![DexValue::Int(0)]),
            Some(DexExecutionResult::Int(7))
        );
    }

    // cite: libcore AtomicIntegerArray.java#incrementAndGet, decrementAndGet, addAndGet
    #[test]
    fn libcore_atomic_integer_array_add_and_get_returns_the_updated_value() {
        let program = DexProgram::new(Vec::new());
        let array = construct_atomic_integer_array(&program, 1);

        assert_eq!(
            int_call(
                &program,
                &array,
                "incrementAndGet",
                &["I"],
                vec![DexValue::Int(0)]
            ),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            int_call(
                &program,
                &array,
                "decrementAndGet",
                &["I"],
                vec![DexValue::Int(0)]
            ),
            Some(DexExecutionResult::Int(0))
        );
        assert_eq!(
            int_call(
                &program,
                &array,
                "addAndGet",
                &["I", "I"],
                vec![DexValue::Int(0), DexValue::Int(7)]
            ),
            Some(DexExecutionResult::Int(7))
        );
    }

    // cite: libcore AtomicIntegerArray.java#compareAndSet
    #[test]
    fn libcore_atomic_integer_array_compare_and_set_reports_whether_it_swapped() {
        let program = DexProgram::new(Vec::new());
        let array = construct_atomic_integer_array(&program, 1);

        assert_eq!(
            call(
                &program,
                &array,
                "compareAndSet",
                "Z",
                &["I", "I", "I"],
                vec![DexValue::Int(0), DexValue::Int(0), DexValue::Int(4)]
            ),
            Some(DexExecutionResult::Int(1))
        );
        assert_eq!(
            call(
                &program,
                &array,
                "compareAndSet",
                "Z",
                &["I", "I", "I"],
                vec![DexValue::Int(0), DexValue::Int(0), DexValue::Int(5)]
            ),
            Some(DexExecutionResult::Int(0))
        );
        assert_eq!(
            int_call(&program, &array, "get", &["I"], vec![DexValue::Int(0)]),
            Some(DexExecutionResult::Int(4))
        );
    }
}
