use super::jni_common::*;
use super::*;
use crate::arm64::image::{run_init_array, LoadedImage};
use crate::arm64::memory::{AddressSpace, Permissions};
use crate::arm64::process::{
    guest_error, is_guest_code, missing, read_string, Process, CALLBACK_BASE,
};
use crate::arm64::regs::Registers;

const VM: u64 = 0x8000;
const ENV: u64 = 0x8008;
const VM_TABLE: u64 = 0x8100;
const ENV_TABLE: u64 = 0x8200;
const VM_CALLBACK_BASE: u64 = CALLBACK_BASE;
const ENV_CALLBACK_BASE: u64 = CALLBACK_BASE + 0x100;
const JNI_NAME_LIMIT: usize = 4096;
const JNI_METHOD_LIMIT: i32 = 4096;

#[derive(Default)]
pub(super) struct JniState {
    process: Option<Process>,
    images: Vec<(PathBuf, LoadedImage)>,
    failures: HashMap<PathBuf, String>,
    bindings: HashMap<NativeMethod, u64>,
    next_reference: u64,
}

impl JniState {
    fn process(&mut self) -> Result<&mut Process> {
        if self.process.is_none() {
            let mut process = Process::new()?;
            let memory = &mut process.memory;
            memory
                .map(VM, 4096, Permissions::READ_WRITE, "JNI tables")
                .map_err(guest_error)?;
            memory.write_u64(VM, VM_TABLE).map_err(guest_error)?;
            memory.write_u64(ENV, ENV_TABLE).map_err(guest_error)?;
            // cite: art java_vm_ext.cc#gJniInvokeInterface
            // cite: art jni_internal.cc#gJniNativeInterface
            for (table, callbacks, first, count) in [
                (VM_TABLE, VM_CALLBACK_BASE, 3, 8),
                (ENV_TABLE, ENV_CALLBACK_BASE, 4, 233),
            ] {
                for index in first..count {
                    memory
                        .write_u64(table + index * 8, callbacks + index * 4)
                        .map_err(guest_error)?;
                }
            }
            memory.protect(VM, Permissions::READ);
            self.process = Some(process);
        }
        Ok(self.process.as_mut().expect("JNI process initialized"))
    }
}

impl DexProgram {
    pub(super) fn load_jni_library(&self, soname: &str) -> Option<Result<()>> {
        if soname.contains(['/', '\\', ':', '\0']) || !soname.ends_with(".so") {
            return Some(Err(WinedroidError::new("invalid native library name")));
        }
        let app = self.apk_path.as_ref()?.parent()?;
        if !self.apk_path.as_ref()?.ends_with("source.apk") {
            return None;
        }
        let path = app.join("native/arm64-v8a").join(soname);
        match path.metadata() {
            Ok(metadata) if metadata.is_file() => Some(self.load_translated_image(&path, soname)),
            Ok(_) => Some(Err(WinedroidError::new(
                "native library is not a regular file",
            ))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => Some(Err(error.into())),
        }
    }

    fn load_translated_image(&self, path: &Path, name: &str) -> Result<()> {
        // cite: art java_vm_ext.cc#LoadNativeLibrary, CheckOnLoadResult
        let mut state = self.jni.borrow_mut();
        if state.images.iter().any(|(loaded, _)| loaded == path) {
            return Ok(());
        }
        if let Some(message) = state.failures.get(path) {
            return Err(WinedroidError::new(message.clone()));
        }

        let mut next_reference = state.next_reference;
        let process = state.process()?;
        let image = process.load(path, name)?;
        let mut frame = JniFrame::new(self, &mut next_reference);
        let initialized = (|| {
            run_init_array(&image, |_, function| {
                process
                    .invoke(function, Registers::new(), |pc, registers, memory| {
                        frame.dispatch(pc, registers, memory)
                    })
                    .map(|_| ())
            })
            .map_err(|failure| failure.error)?;
            if let Some(address) = exported(&image, "JNI_OnLoad") {
                let mut registers = Registers::new();
                registers.x[0] = VM;
                let result = process.invoke(address, registers, |pc, registers, memory| {
                    frame.dispatch(pc, registers, memory)
                })?;
                let version = result.x[0] as i32;
                if let Some(exception) = &frame.exception {
                    return Err(WinedroidError::new(format!(
                        "JNI_OnLoad in {name} raised {}",
                        guest_throwable_detail(self, exception)
                    )));
                }
                if !valid_version(version) {
                    return Err(WinedroidError::new(format!(
                        "JNI_OnLoad in {name} failed with version {version:#x}"
                    )));
                }
            }
            Ok(())
        })();
        if initialized.is_err() {
            process.discard_image(&image);
        }
        let bindings = frame.bindings;
        state.next_reference = next_reference;
        match initialized {
            Ok(()) => {
                state.images.push((path.to_owned(), image));
                state.bindings.extend(bindings);
                Ok(())
            }
            Err(error) => {
                state.failures.insert(path.to_owned(), error.to_string());
                Err(error)
            }
        }
    }

    pub(super) fn execute_registered_native(
        &self,
        resolved: &ResolvedMethod,
        arguments: &[DexValue],
        _depth: usize,
    ) -> Result<DexExecutionResult> {
        if self.jni.borrow().images.is_empty() {
            return self.missing_code_method(&resolved.method);
        }
        let is_static = resolved.encoded_method.access_flags & DEX_ACC_STATIC != 0;
        let (receiver, arguments) = if is_static {
            (
                class_reference(&resolved.method.class_descriptor),
                arguments,
            )
        } else {
            let (receiver, arguments) = arguments
                .split_first()
                .ok_or_else(|| WinedroidError::new("missing JNI receiver"))?;
            (receiver.clone(), arguments)
        };
        if resolved.encoded_method.access_flags & DEX_ACC_SYNCHRONIZED == 0 {
            return self.invoke_translated(&resolved.method, &receiver, arguments);
        }
        // cite: art jni_compiler.cc#is_synchronized
        self.monitor_enter(&receiver)?;
        let result = self.invoke_translated(&resolved.method, &receiver, arguments);
        self.monitor_exit(&receiver);
        result
    }

    fn invoke_translated(
        &self,
        method: &DexMethodId,
        receiver: &DexValue,
        arguments: &[DexValue],
    ) -> Result<DexExecutionResult> {
        let mut state = self.jni.borrow_mut();
        let mut next_reference = state.next_reference;
        let mut frame = JniFrame::new(self, &mut next_reference);
        let short = jni_short_name(&method.class_descriptor, &method.name);
        let long = jni_long_name(&short, &method.proto.parameters);
        // cite: art java_vm_ext.cc#FindNativeMethod
        let address = state.bindings.get(&method.into()).copied().or_else(|| {
            state
                .images
                .iter()
                .find_map(|(_, image)| exported(image, &short).or_else(|| exported(image, &long)))
        });
        let Some(address) = address else {
            return Ok(DexExecutionResult::Throw(
                self.allocate_generated_exception(DexGeneratedException {
                    class_descriptor: "Ljava/lang/UnsatisfiedLinkError;".to_owned(),
                    detail_message: Some(format!("No implementation found for {short} or {long}")),
                }),
            ));
        };
        let registers = frame.arguments(method, receiver, arguments)?;
        let result = state
            .process()?
            .invoke(address, registers, |pc, registers, memory| {
                frame.dispatch(pc, registers, memory)
            });
        let result = result.and_then(|registers| frame.result(method, &registers));
        if result.is_ok() {
            state.bindings.extend(frame.bindings);
        }
        state.next_reference = next_reference;
        result
    }
}

fn exported(image: &LoadedImage, symbol: &str) -> Option<u64> {
    image
        .symbols
        .iter()
        .find(|(name, _)| name == symbol)
        .map(|(_, address)| *address)
}

fn class_reference(descriptor: &str) -> DexValue {
    DexValue::Reference(Rc::from(format!("Ljava/lang/Class;:{descriptor}")))
}

struct JniFrame<'a> {
    program: &'a DexProgram,
    next_reference: &'a mut u64,
    references: HashMap<u64, DexValue>,
    bindings: HashMap<NativeMethod, u64>,
    exception: Option<DexValue>,
}

impl<'a> JniFrame<'a> {
    fn new(program: &'a DexProgram, next_reference: &'a mut u64) -> Self {
        Self {
            program,
            next_reference,
            references: HashMap::new(),
            bindings: HashMap::new(),
            exception: None,
        }
    }

    fn reference(&mut self, value: DexValue) -> Result<u64> {
        if is_android_null_value(&value) {
            return Ok(0);
        }
        let handle = self
            .next_reference
            .checked_add(1)
            .ok_or_else(|| guest_error("JNI references exhausted"))?;
        *self.next_reference = handle;
        self.references.insert(handle, value);
        Ok(handle)
    }

    fn value(&self, handle: u64) -> Result<DexValue> {
        if handle == 0 {
            return Ok(DexValue::Null);
        }
        self.references
            .get(&handle)
            .cloned()
            .ok_or_else(|| guest_error(format_args!("invalid JNI reference {handle:#x}")))
    }

    fn throw(&mut self, class: &str, message: String) {
        self.exception = Some(
            self.program
                .allocate_generated_exception(DexGeneratedException {
                    class_descriptor: class.to_owned(),
                    detail_message: Some(message),
                }),
        );
    }

    fn dispatch(
        &mut self,
        address: u64,
        registers: &mut Registers,
        memory: &mut AddressSpace,
    ) -> Result<()> {
        let [env, first, second, third, ..] = registers.x;
        let result = match address {
            // cite: art java_vm_ext.cc#GetEnv, HandleGetEnv
            address if address == VM_CALLBACK_BASE + 6 * 4 && env == VM => {
                if first == 0 {
                    u64::MAX
                } else if valid_version(second as i32) || second as i32 == 0x10001 {
                    memory.write_u64(first, ENV).map_err(guest_error)?;
                    0
                } else {
                    (-3i64) as u64
                }
            }
            // cite: art jni_internal.cc#FindClass
            address if address == ENV_CALLBACK_BASE + 6 * 4 && env == ENV => {
                let name = jni_name(memory, first)?;
                let descriptor = if name.starts_with('[') {
                    name
                } else {
                    format!("L{name};")
                };
                if self.program.load_class(&descriptor).is_some()
                    || super::bootstrap::is_bootstrap_class_descriptor(&descriptor)
                {
                    self.reference(class_reference(&descriptor))?
                } else {
                    self.throw("Ljava/lang/NoClassDefFoundError;", descriptor);
                    0
                }
            }
            // cite: art jni_internal.cc#RegisterNatives
            address if address == ENV_CALLBACK_BASE + 215 * 4 && env == ENV => {
                self.register_natives(memory, first, second, third as i32)? as u64
            }
            _ => {
                return Err(missing(format_args!(
                    "translated JNI callback at {address:#x}"
                )))
            }
        };
        registers.x[0] = result;
        Ok(())
    }

    fn register_natives(
        &mut self,
        memory: &AddressSpace,
        class: u64,
        methods: u64,
        count: i32,
    ) -> Result<i64> {
        let DexValue::Reference(class) = self.value(class)? else {
            return Err(guest_error("RegisterNatives requires a class reference"));
        };
        let class = class
            .strip_prefix("Ljava/lang/Class;:")
            .ok_or_else(|| guest_error("RegisterNatives requires a class reference"))?;
        if !(0..=JNI_METHOD_LIMIT).contains(&count) {
            return Err(guest_error("RegisterNatives method count is out of range"));
        }
        for index in 0..count as u64 {
            let entry = methods
                .checked_add(index * 24)
                .filter(|entry| *entry <= u64::MAX - 24)
                .ok_or_else(|| guest_error("RegisterNatives method table overflows"))?;
            let name = jni_name(memory, memory.read_u64(entry).map_err(guest_error)?)?;
            let signature = jni_name(memory, memory.read_u64(entry + 8).map_err(guest_error)?)?;
            let function = memory.read_u64(entry + 16).map_err(guest_error)?;
            if !is_guest_code(memory, function) {
                return Err(guest_error(
                    "RegisterNatives function is not executable guest code",
                ));
            }
            let sig = signature.strip_prefix('!').unwrap_or(&signature);
            let native = self
                .program
                .find_jni_method(class, &name, sig, None)?
                .filter(|(_, flags)| flags & DEX_ACC_NATIVE != 0);
            let Some((method, _)) = native else {
                self.throw(
                    "Ljava/lang/NoSuchMethodError;",
                    format!("{class}.{name}{sig}"),
                );
                return Ok(-1);
            };
            self.bindings.insert((&method).into(), function);
        }
        Ok(0)
    }

    fn arguments(
        &mut self,
        method: &DexMethodId,
        receiver: &DexValue,
        arguments: &[DexValue],
    ) -> Result<Registers> {
        let mut registers = Registers::new();
        registers.x[0] = ENV;
        registers.x[1] = self.reference(receiver.clone())?;
        let mut general = 2;
        let mut vector = 0;
        let mut word = 0;
        // cite: armarm aapcs64.rst#parameter_passing_rules
        for parameter in &method.proto.parameters {
            let invalid = || guest_error(format_args!("invalid JNI argument for {parameter}"));
            let argument = arguments.get(word).ok_or_else(invalid)?;
            let value = match (parameter.as_str(), argument) {
                ("Z", DexValue::Int(value)) => u64::from(*value != 0),
                ("B", DexValue::Int(value)) => *value as i8 as i64 as u64,
                ("S", DexValue::Int(value)) => *value as i16 as i64 as u64,
                ("C", DexValue::Int(value)) => *value as u16 as u64,
                ("I", DexValue::Int(value)) => *value as u32 as u64,
                ("J", DexValue::Long(value)) => *value as u64,
                ("F" | "D", argument) => {
                    if vector == 8 {
                        return Err(missing("translated JNI stack arguments"));
                    }
                    let bits = match argument {
                        DexValue::Long(bits) if parameter == "D" => *bits as u64,
                        _ if parameter == "F" => {
                            u64::from(read_float_argument(argument).ok_or_else(invalid)?.to_bits())
                        }
                        _ => return Err(invalid()),
                    };
                    registers.write_vector(vector, u128::from(bits));
                    vector += 1;
                    word += if parameter == "D" { 2 } else { 1 };
                    continue;
                }
                (descriptor, value)
                    if descriptor.starts_with(['L', '['])
                        && (matches!(
                            value,
                            DexValue::String(_) | DexValue::Object(_) | DexValue::Reference(_)
                        ) || is_android_null_value(value)) =>
                {
                    self.reference(value.clone())?
                }
                _ => return Err(invalid()),
            };
            if general == 8 {
                return Err(missing("translated JNI stack arguments"));
            }
            registers.x[general] = value;
            general += 1;
            word += if parameter == "J" { 2 } else { 1 };
        }
        if word != arguments.len() {
            return Err(guest_error("JNI argument count mismatch"));
        }
        Ok(registers)
    }

    fn result(&self, method: &DexMethodId, registers: &Registers) -> Result<DexExecutionResult> {
        if let Some(exception) = &self.exception {
            return Ok(DexExecutionResult::Throw(exception.clone()));
        }
        let general = registers.x[0];
        // cite: armarm aapcs64.rst#result_return
        let value = match method.proto.return_type.as_str() {
            "V" => return Ok(DexExecutionResult::Void),
            "Z" => DexValue::Int((general as u8 != 0) as i32),
            "B" => DexValue::Int(general as i8 as i32),
            "S" => DexValue::Int(general as i16 as i32),
            "C" => DexValue::Int(general as u16 as i32),
            "I" => DexValue::Int(general as i32),
            "J" => DexValue::Long(general as i64),
            "F" => DexValue::Float(f32::from_bits(registers.read_vector(0) as u32)),
            "D" => DexValue::Long(registers.read_vector(0) as i64),
            descriptor if descriptor.starts_with(['L', '[']) => self.value(general)?,
            _ => return Err(guest_error("invalid JNI return descriptor")),
        };
        Ok(DexExecutionResult::Value(value))
    }
}

fn jni_name(memory: &AddressSpace, address: u64) -> Result<String> {
    let bytes = read_string(memory, address, JNI_NAME_LIMIT)?;
    super::java_serialization::decode_modified_utf8(&bytes)
        .ok_or_else(|| guest_error("invalid JNI modified UTF-8"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn art_load_library_runs_arm64_jni_on_load_and_dispatches_the_registered_method() {
        // cite: libcore Runtime.java#loadLibrary0
        // cite: art java_vm_ext.cc#LoadNativeLibrary, CheckOnLoadResult
        // cite: art jni_internal.cc#RegisterNatives
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/native_fixtures/bin");
        for page_size in ["4k", "16k"] {
            let apk = std::env::temp_dir()
                .join(format!("winedroid-arm64-jni-{}", std::process::id()))
                .join(page_size)
                .join("source.apk");
            let lib = apk.parent().unwrap().join("native/arm64-v8a");
            std::fs::create_dir_all(&lib).unwrap();
            let fixture = "libfx_jni.so";
            std::fs::copy(fixtures.join(page_size).join(fixture), lib.join(fixture)).unwrap();

            let dex = dex::parse_dex_file(
                "jni_static_long.dex",
                include_bytes!("tests/fixtures/jni_static_long.dex").to_vec(),
            )
            .unwrap();
            let mut program = DexProgram::new(vec![dex]);
            program.apk_path = Some(apk.clone());
            let mut empty = DexProgram::new(Vec::new());
            empty.apk_path = Some(apk);
            let invocation = DexInvocation {
                kind: DexInvokeKind::Static,
                range: false,
                method_index: 0,
                argument_registers: Default::default(),
                arguments: [DexValue::String(Rc::from("fx_jni"))].into_iter().collect(),
            };
            for _ in 0..2 {
                assert_eq!(
                    program.system_load_library_result(&invocation).unwrap(),
                    Some(DexExecutionResult::Void)
                );
                assert!(matches!(
                    empty.system_load_library_result(&invocation).unwrap(),
                    Some(DexExecutionResult::Throw(_))
                ));
            }
            assert_eq!(program.jni.borrow().images.len(), 1);
            assert!(empty.jni.borrow().bindings.is_empty());
            assert!(empty.jni.borrow().images.is_empty());
            assert_eq!(empty.jni.borrow().failures.len(), 1);
            let method = program
                .resolve_named_method("Lfx/Native;", "registeredAdd")
                .unwrap();
            assert_eq!(
                program
                    .execute_method(
                        None,
                        &method,
                        Some(&[DexValue::Int(19), DexValue::Int(23)]),
                        0
                    )
                    .unwrap(),
                DexExecutionResult::Value(DexValue::Int(42))
            );
            std::fs::remove_file(lib.join(fixture)).unwrap();
        }
    }
}
