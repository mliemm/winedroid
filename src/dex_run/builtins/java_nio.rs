use super::super::*;
use crate::external_storage::ExternalStorageAccess;
use std::io::{Read, Seek, SeekFrom};

const BUFFER: &str = "Ljava/nio/Buffer;";
const BYTE_BUFFER: &str = "Ljava/nio/ByteBuffer;";
const BYTE_ORDER: &str = "Ljava/nio/ByteOrder;";
const FILE_CHANNEL: &str = "Ljava/nio/channels/FileChannel;";
const FILE_CHANNEL_IMPL: &str = "Lsun/nio/ch/FileChannelImpl;";
const FILE_LOCK: &str = "Ljava/nio/channels/FileLock;";
const FILE_LOCK_IMPL: &str = "Lsun/nio/ch/FileLockImpl;";
const HEAP_BYTE_BUFFER: &str = "Ljava/nio/HeapByteBuffer;";

struct ByteBufferState {
    hb: DexValue,
    offset: i32,
    position: i32,
    limit: i32,
    capacity: i32,
    big_endian: bool,
    read_only: bool,
}

struct FileChannelState {
    path: String,
    position: Option<i64>,
    open: bool,
}

impl DexProgram {
    pub(super) fn invoke_java_nio_builtin(
        &self,
        method: &DexMethodId,
        invocation: Option<&DexInvocation>,
    ) -> Option<DexExecutionResult> {
        let class = method.class_descriptor.as_str();
        if class == "Ljava/nio/charset/Charset;" {
            return self.charset_builtin(method, invocation);
        }
        if matches!(class, FILE_CHANNEL | "Lsun/nio/ch/FileChannelImpl;")
            && method.name == "close"
            && method.proto.descriptor_is("()V")
        {
            // cite: libcore FileChannelImpl.java#close
            let invocation = invocation?;
            self.close_file_channel(invocation.arguments.first()?);

            return Some(DexExecutionResult::Void);
        }
        if class == FILE_LOCK {
            let invocation = invocation?;
            return match (method.name.as_str(), method.proto.descriptor().as_str()) {
                ("release" | "close", "()V") => self.file_lock_release(invocation),
                ("isValid", "()Z") => self.file_lock_is_valid(invocation),
                _ => None,
            };
        }
        if !matches!(class, BUFFER | BYTE_BUFFER | FILE_CHANNEL) {
            return None;
        }
        let invocation = invocation?;
        let name = method.name.as_str();
        let proto = method.proto.descriptor();

        if class == FILE_CHANNEL {
            return match (name, proto.as_str()) {
                ("size", "()J") => self.file_channel_size(invocation),
                ("position", "()J") => self.file_channel_position(invocation),
                ("position", "(J)Ljava/nio/channels/FileChannel;") => {
                    self.file_channel_set_position(invocation)
                }
                ("read", "(Ljava/nio/ByteBuffer;)I") => self.file_channel_read(invocation),
                ("lock", "()Ljava/nio/channels/FileLock;") => self.file_channel_lock(invocation),
                ("read", "(Ljava/nio/ByteBuffer;J)I") => self.file_channel_read_at(invocation),
                _ => None,
            };
        }

        match (class, name, proto.as_str()) {
            (BYTE_BUFFER, "allocate", "(I)Ljava/nio/ByteBuffer;") => {
                self.byte_buffer_allocate(invocation)
            }
            (BYTE_BUFFER, "order", "()Ljava/nio/ByteOrder;") => self.byte_buffer_order(invocation),
            (BYTE_BUFFER, "order", "(Ljava/nio/ByteOrder;)Ljava/nio/ByteBuffer;") => {
                self.byte_buffer_set_order(invocation)
            }
            (BYTE_BUFFER, "get", "()B") => self.byte_buffer_get(invocation, 1, None),
            (BYTE_BUFFER, "get", "(I)B") => self.byte_buffer_get(invocation, 1, Some(1)),
            (BYTE_BUFFER, "getShort", "()S") => self.byte_buffer_get(invocation, 2, None),
            (BYTE_BUFFER, "getShort", "(I)S") => self.byte_buffer_get(invocation, 2, Some(1)),
            (BYTE_BUFFER, "getInt", "()I") => self.byte_buffer_get(invocation, 4, None),
            (BYTE_BUFFER, "getInt", "(I)I") => self.byte_buffer_get(invocation, 4, Some(1)),
            (BYTE_BUFFER, "getLong", "()J") => self.byte_buffer_get(invocation, 8, None),
            (BYTE_BUFFER, "getLong", "(I)J") => self.byte_buffer_get(invocation, 8, Some(1)),
            (BYTE_BUFFER, "slice", "()Ljava/nio/ByteBuffer;") => self.byte_buffer_slice(invocation),
            (BYTE_BUFFER, "array", "()[B") => self.byte_buffer_array(invocation),
            (BYTE_BUFFER, "arrayOffset", "()I") => self.byte_buffer_array_offset(invocation),
            (_, "capacity", "()I") => self.buffer_int(invocation, "capacity"),
            (_, "position", "()I") => self.buffer_int(invocation, "position"),
            (_, "limit", "()I") => self.buffer_int(invocation, "limit"),
            (_, "remaining", "()I") => {
                let state = self.byte_buffer_state(invocation.arguments.first()?)?;
                Some(DexExecutionResult::Int(state.limit - state.position))
            }
            (_, "hasRemaining", "()Z") => {
                let state = self.byte_buffer_state(invocation.arguments.first()?)?;
                Some(DexExecutionResult::Int(i32::from(
                    state.position < state.limit,
                )))
            }
            (_, "position", "(I)Ljava/nio/Buffer;" | "(I)Ljava/nio/ByteBuffer;") => {
                self.buffer_set_position(invocation)
            }
            (_, "limit", "(I)Ljava/nio/Buffer;" | "(I)Ljava/nio/ByteBuffer;") => {
                self.buffer_set_limit(invocation)
            }
            _ => None,
        }
    }

    // cite: libcore FileChannelImpl.java#open, FileChannelImpl, parent, readable
    pub(in crate::dex_run) fn new_file_channel(
        &self,
        path: String,
        parent: &DexValue,
        readable: bool,
    ) -> DexValue {
        let channel = self.allocate_object(FILE_CHANNEL_IMPL.to_owned());
        self.write_stored_instance_field(
            &channel,
            &nio_field(FILE_CHANNEL_IMPL, "Ljava/lang/String;", "path"),
            DexValue::String(std::rc::Rc::from(path)),
        );
        self.write_stored_instance_field(&channel, &file_channel_parent_field(), parent.clone());
        if readable {
            self.write_stored_instance_field(
                &channel,
                &nio_field(FILE_CHANNEL_IMPL, "J", "position"),
                DexValue::Long(0),
            );
            self.write_stored_instance_field(
                &channel,
                &nio_field(FILE_CHANNEL_IMPL, "Z", "readable"),
                DexValue::Int(1),
            );
        }
        self.write_stored_instance_field(
            &channel,
            &nio_field(FILE_CHANNEL_IMPL, "Z", "open"),
            DexValue::Int(1),
        );
        channel
    }

    // cite: libcore AbstractInterruptibleChannel.java#close, closed
    // cite: libcore FileChannelImpl.java#implCloseChannel, parent
    pub(in crate::dex_run) fn abstract_interruptible_channel_close(
        &self,
        invocation: &DexInvocation,
    ) -> Option<DexExecutionResult> {
        let [channel] = invocation.arguments.as_slice() else {
            return None;
        };
        if !self.file_channel_is_open(channel)? {
            return Some(DexExecutionResult::Void);
        }
        let parent = self.read_stored_instance_field(channel, &file_channel_parent_field())?;
        let close = DexMethodId {
            class_descriptor: "Ljava/io/Closeable;".to_owned(),
            name: "close".to_owned(),
            proto: crate::dex::DexProto {
                shorty: "V".to_owned(),
                return_type: "V".to_owned(),
                parameters: Vec::new(),
            },
        };
        let parent_invocation = DexInvocation {
            arguments: smallvec::smallvec![parent],
            ..invocation.clone()
        };
        self.close_file_channel(channel);
        self.invoke_builtin_method(&close, Some(&parent_invocation))
    }

    // cite: libcore FileInputStream.java#getChannel
    // cite: libcore FileChannelImpl.java#open, position
    pub(in crate::dex_run) fn share_file_channel_position(
        &self,
        channel: &DexValue,
        stream: &DexValue,
    ) {
        self.write_stored_instance_field(
            channel,
            &nio_field(
                FILE_CHANNEL_IMPL,
                "Ljava/io/FileInputStream;",
                "positionOwner",
            ),
            stream.clone(),
        );
    }

    fn file_channel_position_owner(&self, channel: &DexValue) -> (DexValue, DexFieldId) {
        match self.read_stored_instance_field(
            channel,
            &nio_field(
                FILE_CHANNEL_IMPL,
                "Ljava/io/FileInputStream;",
                "positionOwner",
            ),
        ) {
            Some(stream @ DexValue::Object(_)) => (
                stream,
                nio_field("Ljava/io/FileInputStream;", "J", "winedroidPosition"),
            ),
            _ => (
                channel.clone(),
                nio_field(FILE_CHANNEL_IMPL, "J", "position"),
            ),
        }
    }

    fn set_file_channel_position(&self, channel: &DexValue, position: i64) {
        let (owner, field) = self.file_channel_position_owner(channel);
        self.write_stored_instance_field(&owner, &field, DexValue::Long(position));
    }

    pub(in crate::dex_run) fn mark_file_channel_writable(&self, channel: &DexValue) {
        self.write_stored_instance_field(
            channel,
            &nio_field(FILE_CHANNEL_IMPL, "Z", "writable"),
            DexValue::Int(1),
        );
    }

    // cite: libcore FileChannelImpl.java#lock, ensureOpen, writable
    // cite: libcore FileLockTable.java#add, checkList
    fn file_channel_lock(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let [channel] = invocation.arguments.as_slice() else {
            return None;
        };
        let state = match self.open_file_channel_state(channel)? {
            Ok(state) => state,
            Err(exception) => return Some(exception),
        };
        let writable = self
            .read_stored_instance_field(channel, &nio_field(FILE_CHANNEL_IMPL, "Z", "writable"));
        if writable != Some(DexValue::Int(1)) {
            return Some(self.nio_throw("Ljava/nio/channels/NonWritableChannelException;", None));
        }
        let held = self
            .runtime
            .borrow()
            .file_locks
            .get(&state.path)
            .is_some_and(|locks| !locks.is_empty());
        if held {
            return Some(self.nio_throw("Ljava/nio/channels/OverlappingFileLockException;", None));
        }
        let lock = self.allocate_object(FILE_LOCK_IMPL.to_owned());
        self.write_stored_instance_field(
            &lock,
            &nio_field(FILE_LOCK, FILE_CHANNEL, "channel"),
            channel.clone(),
        );
        self.runtime
            .borrow_mut()
            .file_locks
            .entry(state.path)
            .or_default()
            .push(lock.clone());

        Some(DexExecutionResult::Value(lock))
    }

    // cite: libcore FileLockImpl.java#invalidate
    // cite: libcore FileLockTable.java#remove
    fn invalidate_file_lock(&self, lock: &DexValue) {
        self.write_stored_instance_field(
            lock,
            &nio_field(FILE_LOCK_IMPL, "Z", "invalid"),
            DexValue::Int(1),
        );
        let key = map_identity_key(lock);
        for locks in self.runtime.borrow_mut().file_locks.values_mut() {
            locks.retain(|held| map_identity_key(held) != key);
        }
    }

    // cite: libcore FileLockImpl.java#release, isValid, invalidate
    fn file_lock_release(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let [lock] = invocation.arguments.as_slice() else {
            return None;
        };
        let channel =
            self.read_stored_instance_field(lock, &nio_field(FILE_LOCK, FILE_CHANNEL, "channel"))?;
        if !self.file_channel_is_open(&channel)? {
            return Some(self.nio_throw("Ljava/nio/channels/ClosedChannelException;", None));
        }
        self.invalidate_file_lock(lock);

        Some(DexExecutionResult::Void)
    }

    // cite: libcore FileLockImpl.java#isValid
    fn file_lock_is_valid(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let [lock] = invocation.arguments.as_slice() else {
            return None;
        };
        self.read_stored_instance_field(lock, &nio_field(FILE_LOCK, FILE_CHANNEL, "channel"))?;
        let invalid =
            self.read_stored_instance_field(lock, &nio_field(FILE_LOCK_IMPL, "Z", "invalid"));

        Some(DexExecutionResult::Int(i32::from(
            invalid != Some(DexValue::Int(1)),
        )))
    }

    // cite: libcore FileChannelImpl.java#implCloseChannel
    // cite: libcore FileLockTable.java#removeAll
    pub(in crate::dex_run) fn close_file_channel(&self, channel: &DexValue) {
        self.write_stored_instance_field(
            channel,
            &nio_field(FILE_CHANNEL_IMPL, "Z", "open"),
            DexValue::Int(0),
        );
        let channel_key = map_identity_key(channel);
        let held: Vec<DexValue> = self
            .runtime
            .borrow()
            .file_locks
            .values()
            .flatten()
            .filter(|lock| {
                self.read_stored_instance_field(
                    lock,
                    &nio_field(FILE_LOCK, FILE_CHANNEL, "channel"),
                )
                .is_some_and(|owner| map_identity_key(&owner) == channel_key)
            })
            .cloned()
            .collect();
        for lock in held {
            self.invalidate_file_lock(&lock);
        }
    }

    pub(in crate::dex_run) fn file_channel_is_open(&self, channel: &DexValue) -> Option<bool> {
        Some(self.file_channel_state(channel)?.open)
    }

    fn nio_throw(
        &self,
        class_descriptor: &str,
        detail_message: Option<String>,
    ) -> DexExecutionResult {
        DexExecutionResult::Throw(self.allocate_generated_exception(DexGeneratedException {
            class_descriptor: class_descriptor.to_owned(),
            detail_message,
        }))
    }

    fn new_heap_byte_buffer(
        &self,
        hb: DexValue,
        offset: i32,
        limit: i32,
        capacity: i32,
        read_only: bool,
    ) -> DexValue {
        let buffer = self.allocate_object(HEAP_BYTE_BUFFER.to_owned());
        let fields = [
            (nio_field(BUFFER, "I", "position"), DexValue::Int(0)),
            (nio_field(BUFFER, "I", "limit"), DexValue::Int(limit)),
            (nio_field(BUFFER, "I", "capacity"), DexValue::Int(capacity)),
            (nio_field(BYTE_BUFFER, "[B", "hb"), hb),
            (nio_field(BYTE_BUFFER, "I", "offset"), DexValue::Int(offset)),
            (nio_field(BYTE_BUFFER, "Z", "bigEndian"), DexValue::Int(1)),
            (
                nio_field(BYTE_BUFFER, "Z", "isReadOnly"),
                DexValue::Int(i32::from(read_only)),
            ),
        ];
        for (field, value) in fields {
            self.write_stored_instance_field(&buffer, &field, value);
        }
        buffer
    }

    fn byte_buffer_state(&self, buffer: &DexValue) -> Option<ByteBufferState> {
        if !matches!(buffer, DexValue::Object(object) if object.class_descriptor.as_ref() == HEAP_BYTE_BUFFER)
        {
            return None;
        }
        let int = |class: &str, name: &str| match self
            .read_stored_instance_field(buffer, &nio_field(class, "I", name))?
        {
            DexValue::Int(value) => Some(value),
            _ => None,
        };
        let flag = |name: &str| match self
            .read_stored_instance_field(buffer, &nio_field(BYTE_BUFFER, "Z", name))?
        {
            DexValue::Int(value) => Some(value != 0),
            _ => None,
        };

        Some(ByteBufferState {
            hb: self.read_stored_instance_field(buffer, &nio_field(BYTE_BUFFER, "[B", "hb"))?,
            offset: int(BYTE_BUFFER, "offset")?,
            position: int(BUFFER, "position")?,
            limit: int(BUFFER, "limit")?,
            capacity: int(BUFFER, "capacity")?,
            big_endian: flag("bigEndian")?,
            read_only: flag("isReadOnly")?,
        })
    }

    fn set_buffer_int(&self, buffer: &DexValue, name: &str, value: i32) {
        self.write_stored_instance_field(
            buffer,
            &nio_field(BUFFER, "I", name),
            DexValue::Int(value),
        );
    }

    // cite: libcore ByteBuffer.java#allocate
    // cite: libcore HeapByteBuffer.java#HeapByteBuffer
    // cite: libcore Buffer.java#createCapacityException
    fn byte_buffer_allocate(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let DexValue::Int(capacity) = *invocation.arguments.first()? else {
            return None;
        };
        if capacity < 0 {
            return Some(self.nio_throw(
                "Ljava/lang/IllegalArgumentException;",
                Some(format!("capacity < 0: ({capacity} < 0)")),
            ));
        }
        let hb = self.allocate_array("[B".to_owned(), capacity)?;

        Some(DexExecutionResult::Value(
            self.new_heap_byte_buffer(hb, 0, capacity, capacity, false),
        ))
    }

    // cite: libcore ByteBuffer.java#order
    fn byte_buffer_order(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let state = self.byte_buffer_state(invocation.arguments.first()?)?;
        let name = if state.big_endian {
            "BIG_ENDIAN"
        } else {
            "LITTLE_ENDIAN"
        };

        Some(DexExecutionResult::Value(byte_order_value(name)))
    }

    // cite: libcore ByteBuffer.java#order
    fn byte_buffer_set_order(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let buffer = invocation.arguments.first()?;
        self.byte_buffer_state(buffer)?;
        let big_endian = match invocation.arguments.get(1)? {
            DexValue::Reference(order) => match order.strip_prefix("Ljava/nio/ByteOrder;:")? {
                "BIG_ENDIAN" => true,
                "LITTLE_ENDIAN" => false,
                _ => return None,
            },
            DexValue::Null | DexValue::Int(0) => false,
            _ => return None,
        };
        self.write_stored_instance_field(
            buffer,
            &nio_field(BYTE_BUFFER, "Z", "bigEndian"),
            DexValue::Int(i32::from(big_endian)),
        );

        Some(DexExecutionResult::Value(buffer.clone()))
    }

    fn buffer_int(&self, invocation: &DexInvocation, name: &str) -> Option<DexExecutionResult> {
        let state = self.byte_buffer_state(invocation.arguments.first()?)?;
        let value = match name {
            "capacity" => state.capacity,
            "position" => state.position,
            "limit" => state.limit,
            _ => return None,
        };

        Some(DexExecutionResult::Int(value))
    }

    // cite: libcore Buffer.java#position
    fn buffer_set_position(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let buffer = invocation.arguments.first()?;
        let state = self.byte_buffer_state(buffer)?;
        let DexValue::Int(new_position) = *invocation.arguments.get(1)? else {
            return None;
        };
        if new_position > state.limit || new_position < 0 {
            return Some(self.nio_throw(
                "Ljava/lang/IllegalArgumentException;",
                Some(format!("Bad position {new_position}/{}", state.limit)),
            ));
        }
        self.set_buffer_int(buffer, "position", new_position);

        Some(DexExecutionResult::Value(buffer.clone()))
    }

    // cite: libcore Buffer.java#limit, createLimitException
    fn buffer_set_limit(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let buffer = invocation.arguments.first()?;
        let state = self.byte_buffer_state(buffer)?;
        let DexValue::Int(new_limit) = *invocation.arguments.get(1)? else {
            return None;
        };
        if new_limit > state.capacity {
            return Some(self.nio_throw(
                "Ljava/lang/IllegalArgumentException;",
                Some(format!(
                    "newLimit > capacity: ({new_limit} > {})",
                    state.capacity
                )),
            ));
        }
        if new_limit < 0 {
            return Some(self.nio_throw(
                "Ljava/lang/IllegalArgumentException;",
                Some(format!("newLimit < 0: ({new_limit} < 0)")),
            ));
        }
        self.set_buffer_int(buffer, "limit", new_limit);
        if state.position > new_limit {
            self.set_buffer_int(buffer, "position", new_limit);
        }

        Some(DexExecutionResult::Value(buffer.clone()))
    }

    // cite: libcore HeapByteBuffer.java#get, getShort, getInt, getLong
    // cite: libcore Bits.java#getShort, getInt, getLong, getShortB, getShortL, getIntB, getIntL, getLongB, getLongL
    // cite: libcore Buffer.java#nextGetIndex, checkIndex
    fn byte_buffer_get(
        &self,
        invocation: &DexInvocation,
        width: i32,
        absolute_index_argument: Option<usize>,
    ) -> Option<DexExecutionResult> {
        let buffer = invocation.arguments.first()?;
        let state = self.byte_buffer_state(buffer)?;
        let start = match absolute_index_argument {
            Some(argument) => {
                let DexValue::Int(index) = *invocation.arguments.get(argument)? else {
                    return None;
                };
                if index < 0 || width > state.limit - index {
                    let detail = if width == 1 {
                        format!("index={index} out of bounds (limit={})", state.limit)
                    } else {
                        format!(
                            "index={index} out of bounds (limit={}, nb={width})",
                            state.limit
                        )
                    };
                    return Some(
                        self.nio_throw("Ljava/lang/IndexOutOfBoundsException;", Some(detail)),
                    );
                }
                index
            }
            None => {
                if state.limit - state.position < width {
                    return Some(self.nio_throw("Ljava/nio/BufferUnderflowException;", None));
                }
                self.set_buffer_int(buffer, "position", state.position + width);
                state.position
            }
        };

        let mut bytes = Vec::with_capacity(width as usize);
        for index in 0..width {
            let DexValue::Int(byte) = self.read_array_value(
                &state.hb,
                start.checked_add(index)?.checked_add(state.offset)?,
            )?
            else {
                return None;
            };
            bytes.push(byte as u8);
        }
        if !state.big_endian {
            bytes.reverse();
        }
        let bits = bytes
            .iter()
            .fold(0u64, |value, byte| (value << 8) | u64::from(*byte));

        Some(match width {
            1 => DexExecutionResult::Int(i32::from(bits as u8 as i8)),
            2 => DexExecutionResult::Int(i32::from(bits as u16 as i16)),
            4 => DexExecutionResult::Int(bits as u32 as i32),
            _ => DexExecutionResult::Value(DexValue::Long(bits as i64)),
        })
    }

    // cite: libcore HeapByteBuffer.java#slice
    fn byte_buffer_slice(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let state = self.byte_buffer_state(invocation.arguments.first()?)?;
        let remaining = state.limit - state.position;

        Some(DexExecutionResult::Value(self.new_heap_byte_buffer(
            state.hb,
            state.position + state.offset,
            remaining,
            remaining,
            state.read_only,
        )))
    }

    // cite: libcore ByteBuffer.java#array
    fn byte_buffer_array(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let state = self.byte_buffer_state(invocation.arguments.first()?)?;
        if state.read_only {
            return Some(self.nio_throw("Ljava/nio/ReadOnlyBufferException;", None));
        }

        Some(DexExecutionResult::Value(state.hb))
    }

    // cite: libcore ByteBuffer.java#arrayOffset
    fn byte_buffer_array_offset(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let state = self.byte_buffer_state(invocation.arguments.first()?)?;
        if state.read_only {
            return Some(self.nio_throw("Ljava/nio/ReadOnlyBufferException;", None));
        }

        Some(DexExecutionResult::Int(state.offset))
    }

    fn file_channel_state(&self, channel: &DexValue) -> Option<FileChannelState> {
        if !matches!(channel, DexValue::Object(object) if object.class_descriptor.as_ref() == FILE_CHANNEL_IMPL)
        {
            return None;
        }
        let DexValue::String(path) = self.read_stored_instance_field(
            channel,
            &nio_field(FILE_CHANNEL_IMPL, "Ljava/lang/String;", "path"),
        )?
        else {
            return None;
        };
        let (owner, position_field) = self.file_channel_position_owner(channel);
        let position = match self.read_stored_instance_field(&owner, &position_field) {
            Some(DexValue::Long(position)) => Some(position),
            None if owner != *channel => Some(0),
            None => None,
            _ => return None,
        };
        let DexValue::Int(open) =
            self.read_stored_instance_field(channel, &nio_field(FILE_CHANNEL_IMPL, "Z", "open"))?
        else {
            return None;
        };

        Some(FileChannelState {
            path: path.to_string(),
            position,
            open: open != 0,
        })
    }

    // cite: libcore FileChannelImpl.java#ensureOpen
    fn open_file_channel_state(
        &self,
        channel: &DexValue,
    ) -> Option<std::result::Result<FileChannelState, DexExecutionResult>> {
        let state = self.file_channel_state(channel)?;
        if !state.open {
            return Some(Err(
                self.nio_throw("Ljava/nio/channels/ClosedChannelException;", None)
            ));
        }

        Some(Ok(state))
    }

    // cite: libcore FileChannelImpl.java#size
    fn file_channel_size(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let state = match self.open_file_channel_state(invocation.arguments.first()?)? {
            Ok(state) => state,
            Err(exception) => return Some(exception),
        };
        let path = self.resolved_guest_path_for_channel(&state.path).ok()?;
        let length = path.metadata().ok()?.len;

        Some(DexExecutionResult::Value(DexValue::Long(
            i64::try_from(length).ok()?,
        )))
    }

    // cite: libcore FileChannelImpl.java#position
    fn file_channel_position(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let state = match self.open_file_channel_state(invocation.arguments.first()?)? {
            Ok(state) => state,
            Err(exception) => return Some(exception),
        };

        Some(DexExecutionResult::Value(DexValue::Long(state.position?)))
    }

    // cite: libcore FileChannelImpl.java#position
    fn file_channel_set_position(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let channel = invocation.arguments.first()?;
        match self.open_file_channel_state(channel)? {
            Ok(state) => state.position?,
            Err(exception) => return Some(exception),
        };
        let DexValue::Long(new_position) = *invocation.arguments.get(1)? else {
            return None;
        };
        if new_position < 0 {
            return Some(self.nio_throw("Ljava/lang/IllegalArgumentException;", None));
        }
        self.set_file_channel_position(channel, new_position);

        Some(DexExecutionResult::Value(channel.clone()))
    }

    // cite: libcore FileChannelImpl.java#read
    fn file_channel_read(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let [channel, destination] = invocation.arguments.as_slice() else {
            return None;
        };
        self.file_channel_read_into(channel, destination, None)
    }

    // cite: libcore FileChannelImpl.java#read, readInternal
    fn file_channel_read_at(&self, invocation: &DexInvocation) -> Option<DexExecutionResult> {
        let [channel, destination, DexValue::Long(position), DexValue::Long(_)] =
            invocation.arguments.as_slice()
        else {
            return None;
        };
        if *position < 0 {
            return Some(self.nio_throw(
                "Ljava/lang/IllegalArgumentException;",
                Some("Negative position".to_owned()),
            ));
        }
        self.file_channel_read_into(channel, destination, Some(*position))
    }

    // cite: libcore IOUtil.java#read, readIntoNativeBuffer
    fn file_channel_read_into(
        &self,
        channel: &DexValue,
        destination: &DexValue,
        absolute_position: Option<i64>,
    ) -> Option<DexExecutionResult> {
        let state = match self.open_file_channel_state(channel)? {
            Ok(state) => state,
            Err(exception) => return Some(exception),
        };
        let readable = self
            .read_stored_instance_field(channel, &nio_field(FILE_CHANNEL_IMPL, "Z", "readable"));
        if readable != Some(DexValue::Int(1)) {
            return Some(self.nio_throw("Ljava/nio/channels/NonReadableChannelException;", None));
        }
        let position = state.position?;
        let start = absolute_position.unwrap_or(position);
        let buffer = self.byte_buffer_state(destination)?;
        if buffer.read_only {
            return Some(self.nio_throw(
                "Ljava/lang/IllegalArgumentException;",
                Some("Read-only buffer".to_owned()),
            ));
        }
        let remaining = usize::try_from(buffer.limit - buffer.position).ok()?;
        if remaining == 0 {
            return Some(DexExecutionResult::Int(0));
        }

        let path = self.resolved_guest_path_for_channel(&state.path).ok()?;
        let mut file = path.open_read().ok()?;
        file.seek(SeekFrom::Start(u64::try_from(start).ok()?))
            .ok()?;
        let mut bytes = vec![0u8; remaining];
        let mut read = 0;
        while read < remaining {
            match file.read(&mut bytes[read..]) {
                Ok(0) => break,
                Ok(count) => read += count,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return None,
            }
        }
        if read == 0 {
            return Some(DexExecutionResult::Int(-1));
        }

        let first = buffer.offset.checked_add(buffer.position)?;
        for (index, byte) in bytes[..read].iter().enumerate() {
            self.write_array_value(
                &buffer.hb,
                first.checked_add(i32::try_from(index).ok()?)?,
                DexValue::Int(i32::from(*byte as i8)),
            )?;
        }
        let read = i32::try_from(read).ok()?;
        self.set_buffer_int(destination, "position", buffer.position + read);
        if absolute_position.is_none() {
            self.set_file_channel_position(channel, position + i64::from(read));
        }

        Some(DexExecutionResult::Int(read))
    }

    fn resolved_guest_path_for_channel(
        &self,
        guest_path: &str,
    ) -> std::result::Result<crate::guest_filesystem::ResolvedGuestPath, String> {
        self.guest_filesystem
            .as_ref()
            .ok_or_else(|| "guest filesystem is unavailable".to_owned())?
            .resolve(
                guest_path,
                ExternalStorageAccess::Read,
                &self.external_storage_policy,
            )
            .map_err(|error| error.to_string())
    }
}

pub(in crate::dex_run) fn file_channel_parent_field() -> DexFieldId {
    nio_field(FILE_CHANNEL_IMPL, "Ljava/lang/Object;", "parent")
}

fn nio_field(class_descriptor: &str, type_descriptor: &str, name: &str) -> DexFieldId {
    DexFieldId {
        class_descriptor: class_descriptor.to_owned(),
        type_descriptor: type_descriptor.to_owned(),
        name: name.to_owned(),
    }
}

fn byte_order_value(name: &str) -> DexValue {
    DexValue::Reference(std::rc::Rc::from(format!("{BYTE_ORDER}:{name}")))
}

pub(in crate::dex_run) fn byte_order_static_field(field: &DexFieldId) -> Option<DexValue> {
    if field.class_descriptor != BYTE_ORDER || field.type_descriptor != BYTE_ORDER {
        return None;
    }

    // cite: libcore ByteOrder.java#BIG_ENDIAN, LITTLE_ENDIAN
    matches!(field.name.as_str(), "BIG_ENDIAN" | "LITTLE_ENDIAN")
        .then(|| byte_order_value(&field.name))
}

// cite: libcore Charset.java#forName, defaultCharset, name, equals
impl DexProgram {
    fn charset_builtin(
        &self,
        method: &DexMethodId,
        invocation: Option<&DexInvocation>,
    ) -> Option<DexExecutionResult> {
        let invocation = invocation?;
        match (method.name.as_str(), method.proto.descriptor().as_str()) {
            ("forName", "(Ljava/lang/String;)Ljava/nio/charset/Charset;") => {
                let DexValue::String(name) = invocation.arguments.first()? else {
                    return Some(DexExecutionResult::Throw(
                        self.allocate_object("Ljava/lang/NullPointerException;".to_owned()),
                    ));
                };
                let name = canonical_charset_name(name)?;

                Some(DexExecutionResult::Value(DexValue::Reference(
                    std::rc::Rc::from(format!("Ljava/nio/charset/Charset;:{name}")),
                )))
            }
            ("defaultCharset", "()Ljava/nio/charset/Charset;") => Some(DexExecutionResult::Value(
                DexValue::Reference(std::rc::Rc::from("Ljava/nio/charset/Charset;:UTF-8")),
            )),
            ("name", "()Ljava/lang/String;") | ("toString", "()Ljava/lang/String;") => {
                let name = charset_reference_name(&invocation.arguments[0])?;

                Some(DexExecutionResult::Value(DexValue::String(
                    std::rc::Rc::from(name),
                )))
            }
            ("equals", "(Ljava/lang/Object;)Z") => {
                let left = charset_reference_name(&invocation.arguments[0]);
                let right = charset_reference_name(&invocation.arguments[1]);

                Some(DexExecutionResult::Int(i32::from(
                    left.is_some() && left == right,
                )))
            }
            ("isSupported", "(Ljava/lang/String;)Z") => {
                let DexValue::String(name) = invocation.arguments.first()? else {
                    return Some(DexExecutionResult::Int(0));
                };
                Some(DexExecutionResult::Int(i32::from(
                    canonical_charset_name(name).is_some(),
                )))
            }
            _ => None,
        }
    }
}

fn canonical_charset_name(name: &str) -> Option<String> {
    let canonical = match name.to_ascii_lowercase().as_str() {
        "utf-8" | "utf8" | "unicode-1-1-utf-8" => "UTF-8",
        "us-ascii" | "ascii" | "ansi_x3.4-1968" | "iso646-us" => "US-ASCII",
        "iso-8859-1" | "iso8859-1" | "latin1" | "l1" | "cp819" | "8859_1" => "ISO-8859-1",
        "utf-16" | "utf16" => "UTF-16",
        "utf-16be" | "unicodebig" => "UTF-16BE",
        "utf-16le" | "unicodelittle" => "UTF-16LE",
        _ => return None,
    };

    Some(canonical.to_owned())
}

fn charset_reference_name(value: &DexValue) -> Option<String> {
    let DexValue::Reference(reference) = value else {
        return None;
    };

    Some(
        reference
            .strip_prefix("Ljava/nio/charset/Charset;:")?
            .to_owned(),
    )
}
