use std::fs::File;
use std::io::Read;
use std::path::Path;

use super::execute::{Interpreter, StopReason};
use super::image::{load_image, validate_image_bounds, LoadError, LoadedImage, SymbolResolver};
use super::memory::{AddressSpace, Permissions};
use super::regs::Registers;
use super::syscall::{SyscallHandler, SyscallOutcome};
use crate::error::{Result, WinedroidError};

const IMAGE_START: u64 = 0x1_0000_0000;
const IMAGE_SPAN: u64 = 256 * 1024 * 1024;
const MAPPED_IMAGE_LIMIT: u64 = 512 * 1024 * 1024;
const IMAGE_FILE_LIMIT: u64 = 64 * 1024 * 1024;
const STACK_BASE: u64 = 0x10_0000;
const STACK_SIZE: u64 = 1024 * 1024;
const THREAD_POINTER: u64 = 0x20_0000;
const RETURN_ADDRESS: u64 = 0x2000;
pub const CALLBACK_BASE: u64 = 0x4000;
const CALLBACK_END: u64 = 0x5000;
const LIBC_BASE: u64 = 0x6000;
const STEP_LIMIT: u64 = 1_000_000;
const STRING_LIMIT: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy)]
enum LibcCall {
    Strlen,
    StackCheckFail,
    PthreadCreate,
    PthreadJoin,
}

impl LibcCall {
    const ENTRIES: [(&'static str, Self); 4] = [
        ("strlen", Self::Strlen),
        ("__stack_chk_fail", Self::StackCheckFail),
        ("pthread_create", Self::PthreadCreate),
        ("pthread_join", Self::PthreadJoin),
    ];

    fn invoke(self, name: &str, argument: u64, memory: &AddressSpace) -> Result<u64> {
        match self {
            // cite: bionic strlen.c#strlen
            Self::Strlen => Ok(read_string(memory, argument, STRING_LIMIT)?.len() as u64),
            // cite: bionic __stack_chk_fail.cpp#__stack_chk_fail
            Self::StackCheckFail => Err(WinedroidError::new("guest stack corruption detected")),
            Self::PthreadCreate | Self::PthreadJoin => {
                Err(missing(format_args!("translated Bionic {name}")))
            }
        }
    }
}

struct BionicImports {
    libc_needed: bool,
}

impl SymbolResolver for BionicImports {
    fn resolve(&self, name: &str) -> Option<u64> {
        if !self.libc_needed {
            return None;
        }
        LibcCall::ENTRIES
            .iter()
            .position(|(export, _)| *export == name)
            .map(|index| LIBC_BASE + index as u64 * 4)
    }
}

struct UnsupportedSyscalls;

impl SyscallHandler for UnsupportedSyscalls {
    fn syscall(
        &mut self,
        _number: u64,
        _registers: &mut Registers,
        _memory: &mut AddressSpace,
    ) -> SyscallOutcome {
        SyscallOutcome::Stop
    }
}

pub struct Process {
    pub memory: AddressSpace,
    next_image: u64,
}

impl Process {
    pub fn new() -> Result<Self> {
        let mut memory = AddressSpace::new();
        memory
            .map(STACK_BASE, STACK_SIZE, Permissions::READ_WRITE, "stack")
            .map_err(guest_error)?;
        memory
            .map(THREAD_POINTER, 4096, Permissions::READ_WRITE, "thread TLS")
            .map_err(guest_error)?;
        let mut guard = [0; 8];
        crate::host_system::random_bytes(&mut guard)?;
        // cite: bionic tls_defines.h#TLS_SLOT_STACK_GUARD
        memory
            .write_bytes(THREAD_POINTER + 5 * 8, &guard)
            .map_err(guest_error)?;
        Ok(Self {
            memory,
            next_image: IMAGE_START,
        })
    }

    pub fn load(&mut self, path: &Path, name: &str) -> Result<LoadedImage> {
        let mut data = Vec::new();
        File::open(path)?
            .take(IMAGE_FILE_LIMIT + 1)
            .read_to_end(&mut data)?;
        if data.len() as u64 > IMAGE_FILE_LIMIT {
            return Err(WinedroidError::new(
                "ARM64 library exceeds the file size limit",
            ));
        }
        let remaining = MAPPED_IMAGE_LIMIT.saturating_sub(self.memory.total_size());
        validate_image_bounds(&data, IMAGE_SPAN, remaining).map_err(guest_error)?;
        let inventory = crate::elf::parse_load_inventory(&data)?;
        if inventory.tls_size.is_some_and(|size| size != 0) {
            return Err(missing("translated ELF module TLS"));
        }
        // cite: bionic linker.cpp#find_libraries
        for dependency in &inventory.needed_libraries {
            if dependency != "libc.so" {
                return Err(missing(format_args!(
                    "translated ELF dependency {dependency}"
                )));
            }
        }
        let imports = BionicImports {
            libc_needed: !inventory.needed_libraries.is_empty(),
        };
        let mut staging = AddressSpace::new();
        let base = self.next_image;
        let image =
            load_image(name, &data, base, &mut staging, &imports).map_err(|error| match error {
                LoadError::UnresolvedSymbol(_) | LoadError::UnsupportedRelocation { .. } => {
                    missing(error)
                }
                _ => guest_error(error),
            })?;
        self.next_image = base
            .checked_add(IMAGE_SPAN)
            .ok_or_else(|| WinedroidError::new("ARM64 image address space exhausted"))?;
        self.memory.append_image(staging);
        Ok(image)
    }

    pub fn discard_image(&mut self, image: &LoadedImage) {
        let bases: Vec<_> = self
            .memory
            .regions()
            .iter()
            .map(|region| region.base)
            .filter(|&base| (image.base..image.base + IMAGE_SPAN).contains(&base))
            .collect();
        for base in bases {
            self.memory.unmap(base);
        }
    }

    pub fn invoke(
        &mut self,
        address: u64,
        mut registers: Registers,
        mut callback: impl FnMut(u64, &mut Registers, &mut AddressSpace) -> Result<()>,
    ) -> Result<Registers> {
        if !is_guest_code(&self.memory, address) {
            return Err(guest_error(format_args!(
                "invalid entry address {address:#x}"
            )));
        }
        registers.pc = address;
        registers.sp = STACK_BASE + STACK_SIZE;
        registers.x[30] = RETURN_ADDRESS;
        let mut syscalls = UnsupportedSyscalls;
        let mut cpu = Interpreter::new(registers, &mut self.memory, &mut syscalls, STEP_LIMIT);
        cpu.thread_pointer = THREAD_POINTER;
        for _ in 0..STEP_LIMIT {
            let pc = cpu.registers.pc;
            if pc == RETURN_ADDRESS {
                return Ok(cpu.registers);
            }
            if pc % 4 != 0 {
                return Err(guest_error(format_args!(
                    "unaligned instruction at {pc:#x}"
                )));
            }
            if (CALLBACK_BASE..CALLBACK_END).contains(&pc) {
                callback(pc, &mut cpu.registers, cpu.memory)?;
                cpu.registers.pc = cpu.registers.x[30];
                continue;
            }
            if let Some(index) = pc.checked_sub(LIBC_BASE).map(|offset| offset / 4) {
                if let Some(&(name, call)) = usize::try_from(index)
                    .ok()
                    .and_then(|index| LibcCall::ENTRIES.get(index))
                {
                    cpu.registers.x[0] = call.invoke(name, cpu.registers.x[0], cpu.memory)?;
                    cpu.registers.pc = cpu.registers.x[30];
                    continue;
                }
            }
            if !is_guest_code(cpu.memory, pc) {
                return Err(guest_error(format_args!("non executable address {pc:#x}")));
            }
            if let Some(reason) = cpu.step() {
                return Err(match reason {
                    StopReason::Syscall { number, .. } => {
                        missing(format_args!("translated ARM64 syscall {number} at {pc:#x}"))
                    }
                    StopReason::UnsupportedInstruction { word, .. } => missing(format_args!(
                        "translated ARM64 instruction {word:#x} at {pc:#x}"
                    )),
                    other => guest_error(format_args!("{other:?}")),
                });
            }
        }
        Err(guest_error("instruction budget exhausted"))
    }
}

pub fn is_guest_code(memory: &AddressSpace, address: u64) -> bool {
    address % 4 == 0
        && memory
            .find(address)
            .is_some_and(|region| region.permissions.execute && region.end() - address >= 4)
}

pub fn read_string(memory: &AddressSpace, address: u64, limit: usize) -> Result<Vec<u8>> {
    let bytes = memory.read_c_string(address, limit).map_err(guest_error)?;
    if bytes.len() == limit {
        return Err(guest_error("guest string exceeds the size limit"));
    }
    Ok(bytes)
}

pub fn guest_error(error: impl std::fmt::Display) -> WinedroidError {
    WinedroidError::new(format!("ARM64 guest execution: {error}"))
}

pub fn missing(primitive: impl std::fmt::Display) -> WinedroidError {
    WinedroidError::new(format!("next missing primitive: {primitive}"))
}
