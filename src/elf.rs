use std::collections::BTreeMap;
use std::fmt;

use crate::error::{Result, WinedroidError};

const ELF_MAGIC: &[u8; 4] = b"\x7fELF";

pub(crate) fn has_magic(data: &[u8]) -> bool {
    data.starts_with(ELF_MAGIC)
}

const EI_CLASS: usize = 4;
const EI_DATA: usize = 5;
const ELFCLASS32: u8 = 1;
const ELFCLASS64: u8 = 2;
const ELFDATA2LSB: u8 = 1;
const ELFDATA2MSB: u8 = 2;

// cite: bionic elf_common.h#PT_LOAD, PT_DYNAMIC, PT_TLS, PF_X
const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_TLS: u32 = 7;
const PF_X: u32 = 1;

// cite: bionic elf_common.h#DT_NULL, DT_NEEDED, DT_PLTRELSZ, DT_HASH, DT_STRTAB, DT_SYMTAB, DT_RELA, DT_RELASZ, DT_RELAENT, DT_STRSZ, DT_SYMENT
const DT_NULL: i64 = 0;
const DT_NEEDED: i64 = 1;
const DT_PLTRELSZ: i64 = 2;
const DT_HASH: i64 = 4;
const DT_STRTAB: i64 = 5;
const DT_SYMTAB: i64 = 6;
const DT_RELA: i64 = 7;
const DT_RELASZ: i64 = 8;
const DT_RELAENT: i64 = 9;
const DT_STRSZ: i64 = 10;
const DT_SYMENT: i64 = 11;
// cite: bionic elf_common.h#DT_INIT, DT_FINI, DT_SONAME, DT_REL, DT_RELSZ, DT_RELENT, DT_PLTREL, DT_TEXTREL, DT_JMPREL, DT_BIND_NOW
const DT_INIT: i64 = 12;
const DT_FINI: i64 = 13;
const DT_SONAME: i64 = 14;
const DT_REL: i64 = 17;
const DT_RELSZ: i64 = 18;
const DT_RELENT: i64 = 19;
const DT_PLTREL: i64 = 20;
const DT_TEXTREL: i64 = 22;
const DT_JMPREL: i64 = 23;
const DT_BIND_NOW: i64 = 24;
// cite: bionic elf_common.h#DT_INIT_ARRAY, DT_FINI_ARRAY, DT_INIT_ARRAYSZ, DT_FINI_ARRAYSZ, DT_FLAGS, DT_RELRSZ, DT_RELR
const DT_INIT_ARRAY: i64 = 25;
const DT_FINI_ARRAY: i64 = 26;
const DT_INIT_ARRAYSZ: i64 = 27;
const DT_FINI_ARRAYSZ: i64 = 28;
const DT_FLAGS: i64 = 30;
const DT_RELRSZ: i64 = 35;
const DT_RELR: i64 = 36;
// cite: bionic elf_common.h#DT_GNU_HASH, DT_FLAGS_1
// cite: bionic elf.h#DT_ANDROID_RELA, DT_ANDROID_RELASZ
const DT_GNU_HASH: i64 = 0x6fff_fef5;
const DT_FLAGS_1: i64 = 0x6fff_fffb;
const DT_ANDROID_RELA: i64 = 0x6000_0011;
const DT_ANDROID_RELASZ: i64 = 0x6000_0012;

// cite: bionic elf_common.h#DF_TEXTREL, DF_BIND_NOW
// cite: bionic elf.h#DF_1_NOW
const DF_TEXTREL: u64 = 0x4;
const DF_BIND_NOW: u64 = 0x8;
const DF_1_NOW: u64 = 0x1;

// cite: bionic elf_common.h#SHN_UNDEF
const SHN_UNDEF: u16 = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElfSummary {
    pub class: ElfClass,
    pub endian: ElfEndian,
    pub machine: ElfMachine,
    pub needed_libraries: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElfClass {
    Elf32,
    Elf64,
}

impl fmt::Display for ElfClass {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Elf32 => write!(formatter, "ELF32"),
            Self::Elf64 => write!(formatter, "ELF64"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElfEndian {
    Little,
    Big,
}

impl fmt::Display for ElfEndian {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Little => write!(formatter, "little-endian"),
            Self::Big => write!(formatter, "big-endian"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElfMachine {
    Arm,
    Aarch64,
    X86,
    X86_64,
    Other(u16),
}

impl fmt::Display for ElfMachine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Arm => write!(formatter, "ARM"),
            Self::Aarch64 => write!(formatter, "AArch64"),
            Self::X86 => write!(formatter, "x86"),
            Self::X86_64 => write!(formatter, "x86_64"),
            Self::Other(value) => write!(formatter, "machine-{value}"),
        }
    }
}

pub fn parse_elf(data: &[u8]) -> Result<ElfSummary> {
    let header = ElfHeader::parse(data)?;
    let program_headers = read_program_headers(data, &header)?;
    let needed_libraries = read_needed_libraries(data, &header, &program_headers)?;

    Ok(ElfSummary {
        class: header.class,
        endian: header.endian,
        machine: header.machine,
        needed_libraries,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElfLoadInventory {
    pub class: ElfClass,
    pub endian: ElfEndian,
    pub machine: ElfMachine,
    pub needed_libraries: Vec<String>,
    pub soname: Option<String>,
    pub init: Option<u64>,
    pub fini: Option<u64>,
    pub init_array: Option<u64>,
    pub fini_array: Option<u64>,
    pub init_array_size: Option<u64>,
    pub fini_array_size: Option<u64>,
    pub flags: Option<u64>,
    pub flags_1: Option<u64>,
    pub textrel: bool,
    pub bind_now: bool,
    pub relocations: ElfRelocationInventory,
    pub symbols: ElfSymbolInventory,
    pub tls_size: Option<u64>,
    pub tls_alignment: Option<u64>,
    pub executable_size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElfRelocationInventory {
    pub rela: ElfRelocationTable,
    pub rel: ElfRelocationTable,
    pub plt: ElfRelocationTable,
    pub counts: Vec<ElfRelocationTypeCount>,
    pub total: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElfRelocationTable {
    pub address: Option<u64>,
    pub size: Option<u64>,
    pub entry_size: Option<u64>,
    pub count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElfRelocationTypeCount {
    pub relocation_type: u32,
    pub name: Option<&'static str>,
    pub count: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElfSymbolInventory {
    pub symtab_address: Option<u64>,
    pub strtab_address: Option<u64>,
    pub strtab_size: Option<u64>,
    pub symtab_entry_size: Option<u64>,
    pub hash_address: Option<u64>,
    pub gnu_hash_address: Option<u64>,
    pub symbol_count: Option<u64>,
    pub undefined_symbols: Option<u64>,
    pub defined_symbols: Option<u64>,
}

pub fn parse_load_inventory(data: &[u8]) -> Result<ElfLoadInventory> {
    let header = ElfHeader::parse(data)?;
    let program_headers = read_program_headers(data, &header)?;
    let needed_libraries = read_needed_libraries(data, &header, &program_headers)?;
    let section = dynamic_section(data, &header, &program_headers)?;
    let entries: &[DynamicEntry] = section
        .as_ref()
        .map_or(&[], |section| section.entries.as_slice());
    let value = |tag: i64| dynamic_value(entries, tag);
    let present = |tag: i64| entries.iter().any(|entry| entry.tag == tag);

    reject_uninventoried_relocations(entries)?;

    let soname = match value(DT_SONAME) {
        Some(offset) => Some(dynamic_string(
            data,
            section.as_ref(),
            offset,
            "DT_SONAME",
            data.len(),
        )?),
        None => None,
    };

    let flags = value(DT_FLAGS);
    let flags_1 = value(DT_FLAGS_1);
    let textrel = present(DT_TEXTREL) || flags.is_some_and(|value| value & DF_TEXTREL != 0);
    let bind_now = present(DT_BIND_NOW)
        || flags.is_some_and(|value| value & DF_BIND_NOW != 0)
        || flags_1.is_some_and(|value| value & DF_1_NOW != 0);

    let mut counts = BTreeMap::new();
    let rela = read_relocation_table(
        data,
        &header,
        &program_headers,
        entries,
        RelocationTableSpec {
            address_tag: DT_RELA,
            size_tag: DT_RELASZ,
            entry_size_tag: Some(DT_RELAENT),
            kind: RelocationTableKind::Rela,
            label: "DT_RELA",
        },
        &mut counts,
    )?;
    let rel = read_relocation_table(
        data,
        &header,
        &program_headers,
        entries,
        RelocationTableSpec {
            address_tag: DT_REL,
            size_tag: DT_RELSZ,
            entry_size_tag: Some(DT_RELENT),
            kind: RelocationTableKind::Rel,
            label: "DT_REL",
        },
        &mut counts,
    )?;
    let plt = read_relocation_table(
        data,
        &header,
        &program_headers,
        entries,
        RelocationTableSpec {
            address_tag: DT_JMPREL,
            size_tag: DT_PLTRELSZ,
            entry_size_tag: None,
            kind: RelocationTableKind::Plt,
            label: "DT_JMPREL",
        },
        &mut counts,
    )?;

    let counts: Vec<ElfRelocationTypeCount> = counts
        .into_iter()
        .map(|(relocation_type, count)| ElfRelocationTypeCount {
            relocation_type,
            name: relocation_type_name(relocation_type),
            count,
        })
        .collect();
    let total = counts.iter().map(|entry| entry.count).sum();

    let (tls_size, tls_alignment) = read_tls(&program_headers);
    let symbols = read_symbol_inventory(data, &header, &program_headers, entries)?;

    Ok(ElfLoadInventory {
        class: header.class,
        endian: header.endian,
        machine: header.machine,
        needed_libraries,
        soname,
        init: value(DT_INIT),
        fini: value(DT_FINI),
        init_array: value(DT_INIT_ARRAY),
        fini_array: value(DT_FINI_ARRAY),
        init_array_size: value(DT_INIT_ARRAYSZ),
        fini_array_size: value(DT_FINI_ARRAYSZ),
        flags,
        flags_1,
        textrel,
        bind_now,
        relocations: ElfRelocationInventory {
            rela,
            rel,
            plt,
            counts,
            total,
        },
        symbols,
        tls_size,
        tls_alignment,
        executable_size: executable_size(&program_headers),
    })
}

#[derive(Debug, Clone)]
struct ElfHeader {
    class: ElfClass,
    endian: ElfEndian,
    machine: ElfMachine,
    program_header_offset: u64,
    program_header_entry_size: u16,
    program_header_count: u16,
}

impl ElfHeader {
    fn parse(data: &[u8]) -> Result<Self> {
        require_range(data, 0, 16, "ELF ident")?;

        if !has_magic(data) {
            return Err(WinedroidError::new(
                "file does not start with an ELF magic header",
            ));
        }

        let class = parse_class(data[EI_CLASS])?;
        let endian = parse_endian(data[EI_DATA])?;

        match class {
            ElfClass::Elf32 => Self::parse_32(data, endian),
            ElfClass::Elf64 => Self::parse_64(data, endian),
        }
    }

    fn parse_32(data: &[u8], endian: ElfEndian) -> Result<Self> {
        require_range(data, 0, 52, "ELF32 header")?;

        Ok(Self {
            class: ElfClass::Elf32,
            endian,
            machine: parse_machine(read_u16(data, 18, endian)?),
            program_header_offset: u64::from(read_u32(data, 28, endian)?),
            program_header_entry_size: read_u16(data, 42, endian)?,
            program_header_count: read_u16(data, 44, endian)?,
        })
    }

    fn parse_64(data: &[u8], endian: ElfEndian) -> Result<Self> {
        require_range(data, 0, 64, "ELF64 header")?;

        Ok(Self {
            class: ElfClass::Elf64,
            endian,
            machine: parse_machine(read_u16(data, 18, endian)?),
            program_header_offset: read_u64(data, 32, endian)?,
            program_header_entry_size: read_u16(data, 54, endian)?,
            program_header_count: read_u16(data, 56, endian)?,
        })
    }
}

fn parse_class(value: u8) -> Result<ElfClass> {
    match value {
        ELFCLASS32 => Ok(ElfClass::Elf32),
        ELFCLASS64 => Ok(ElfClass::Elf64),
        _ => Err(WinedroidError::new(format!(
            "unsupported ELF class value {value}"
        ))),
    }
}

fn parse_endian(value: u8) -> Result<ElfEndian> {
    match value {
        ELFDATA2LSB => Ok(ElfEndian::Little),
        ELFDATA2MSB => Ok(ElfEndian::Big),
        _ => Err(WinedroidError::new(format!(
            "unsupported ELF endian value {value}"
        ))),
    }
}

fn parse_machine(value: u16) -> ElfMachine {
    match value {
        3 => ElfMachine::X86,
        40 => ElfMachine::Arm,
        62 => ElfMachine::X86_64,
        183 => ElfMachine::Aarch64,
        other => ElfMachine::Other(other),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProgramHeader {
    program_type: u32,
    flags: u32,
    offset: u64,
    virtual_address: u64,
    file_size: u64,
    memory_size: u64,
    alignment: u64,
}

fn read_program_headers(data: &[u8], header: &ElfHeader) -> Result<Vec<ProgramHeader>> {
    if header.program_header_count == 0 {
        return Ok(Vec::new());
    }

    let table_offset = usize_from_u64(header.program_header_offset, "program header offset")?;
    let entry_size = usize::from(header.program_header_entry_size);
    let table_size = entry_size
        .checked_mul(usize::from(header.program_header_count))
        .ok_or_else(|| WinedroidError::new("program header table size overflow"))?;
    require_range(data, table_offset, table_size, "program header table")?;

    let mut headers = Vec::with_capacity(usize::from(header.program_header_count));

    for index in 0..header.program_header_count {
        let offset = table_offset + usize::from(index) * entry_size;
        headers.push(read_program_header(data, header, offset)?);
    }

    Ok(headers)
}

fn read_program_header(data: &[u8], header: &ElfHeader, offset: usize) -> Result<ProgramHeader> {
    match header.class {
        ElfClass::Elf32 => read_program_header_32(data, header.endian, offset),
        ElfClass::Elf64 => read_program_header_64(data, header.endian, offset),
    }
}

fn read_program_header_32(data: &[u8], endian: ElfEndian, offset: usize) -> Result<ProgramHeader> {
    require_range(data, offset, 32, "ELF32 program header")?;

    Ok(ProgramHeader {
        program_type: read_u32(data, offset, endian)?,
        flags: read_u32(data, offset + 24, endian)?,
        offset: u64::from(read_u32(data, offset + 4, endian)?),
        virtual_address: u64::from(read_u32(data, offset + 8, endian)?),
        file_size: u64::from(read_u32(data, offset + 16, endian)?),
        memory_size: u64::from(read_u32(data, offset + 20, endian)?),
        alignment: u64::from(read_u32(data, offset + 28, endian)?),
    })
}

fn read_program_header_64(data: &[u8], endian: ElfEndian, offset: usize) -> Result<ProgramHeader> {
    require_range(data, offset, 56, "ELF64 program header")?;

    Ok(ProgramHeader {
        program_type: read_u32(data, offset, endian)?,
        flags: read_u32(data, offset + 4, endian)?,
        offset: read_u64(data, offset + 8, endian)?,
        virtual_address: read_u64(data, offset + 16, endian)?,
        file_size: read_u64(data, offset + 32, endian)?,
        memory_size: read_u64(data, offset + 40, endian)?,
        alignment: read_u64(data, offset + 48, endian)?,
    })
}

fn read_needed_libraries(
    data: &[u8],
    header: &ElfHeader,
    program_headers: &[ProgramHeader],
) -> Result<Vec<String>> {
    let Some(section) = dynamic_section(data, header, program_headers)? else {
        return Ok(Vec::new());
    };

    if section.strtab.is_none() {
        return Ok(Vec::new());
    }

    let mut libraries = Vec::new();
    let mut remaining_name_bytes = data.len();

    for entry in &section.entries {
        if entry.tag != DT_NEEDED {
            continue;
        }

        let name = dynamic_string(
            data,
            Some(&section),
            entry.value,
            "DT_NEEDED",
            remaining_name_bytes,
        )?;
        remaining_name_bytes -= name.len() + 1;
        libraries.push(name);
    }

    libraries.sort();
    libraries.dedup();
    Ok(libraries)
}

struct DynamicSection {
    entries: Vec<DynamicEntry>,
    strtab: Option<DynamicStringTable>,
}

struct DynamicStringTable {
    offset: usize,
    size: usize,
}

fn dynamic_section(
    data: &[u8],
    header: &ElfHeader,
    program_headers: &[ProgramHeader],
) -> Result<Option<DynamicSection>> {
    let Some(dynamic_header) = program_headers
        .iter()
        .find(|program_header| program_header.program_type == PT_DYNAMIC)
    else {
        return Ok(None);
    };

    let entries = read_dynamic_entries(data, header, dynamic_header)?;
    let strtab = match (
        dynamic_value(&entries, DT_STRTAB),
        dynamic_value(&entries, DT_STRSZ),
    ) {
        (None, None) => None,
        (Some(address), Some(size)) => {
            let offset = virtual_address_to_file_offset(program_headers, address)?;
            let offset = usize_from_u64(offset, "dynamic string table offset")?;
            let size = usize_from_u64(size, "dynamic string table size")?;
            require_range(data, offset, size, "dynamic string table")?;
            Some(DynamicStringTable { offset, size })
        }
        _ => {
            return Err(WinedroidError::new(
                "dynamic string table is missing its address or size",
            ))
        }
    };

    Ok(Some(DynamicSection { entries, strtab }))
}

fn dynamic_string(
    data: &[u8],
    section: Option<&DynamicSection>,
    offset: u64,
    label: &str,
    budget: usize,
) -> Result<String> {
    let Some(strtab) = section.and_then(|section| section.strtab.as_ref()) else {
        return Err(WinedroidError::new(format!(
            "{label} is present without a dynamic string table"
        )));
    };
    let offset = usize_from_u64(offset, label)?;

    if offset >= strtab.size {
        return Err(WinedroidError::new(format!(
            "{label} string offset points outside the dynamic string table"
        )));
    }

    let start = strtab
        .offset
        .checked_add(offset)
        .ok_or_else(|| WinedroidError::new(format!("{label} string offset overflow")))?;
    let end = strtab
        .offset
        .checked_add(strtab.size)
        .ok_or_else(|| WinedroidError::new("dynamic string table range overflow"))?;
    let bytes = data.get(start..end).ok_or_else(|| {
        WinedroidError::new(format!(
            "{label} string range is outside the dynamic string table"
        ))
    })?;
    let length = bytes
        .iter()
        .take(budget)
        .position(|&byte| byte == 0)
        .ok_or_else(|| {
            WinedroidError::new(format!(
                "{label} string is unterminated or exceeds the dynamic name budget"
            ))
        })?;

    std::str::from_utf8(&bytes[..length])
        .map(str::to_owned)
        .map_err(|error| WinedroidError::with_source("ELF string is not valid UTF-8", error))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DynamicEntry {
    tag: i64,
    value: u64,
}

fn read_dynamic_entries(
    data: &[u8],
    header: &ElfHeader,
    dynamic_header: &ProgramHeader,
) -> Result<Vec<DynamicEntry>> {
    let entry_size = match header.class {
        ElfClass::Elf32 => 8usize,
        ElfClass::Elf64 => 16usize,
    };
    let dynamic_offset = usize_from_u64(dynamic_header.offset, "dynamic segment offset")?;
    let dynamic_size = usize_from_u64(dynamic_header.file_size, "dynamic segment size")?;
    require_range(data, dynamic_offset, dynamic_size, "dynamic segment")?;

    if dynamic_size % entry_size != 0 {
        return Err(WinedroidError::new(
            "dynamic segment size is not aligned to dynamic entry size",
        ));
    }

    let mut entries = Vec::new();
    let entry_count = dynamic_size / entry_size;

    for index in 0..entry_count {
        let offset = dynamic_offset + index * entry_size;
        let entry = read_dynamic_entry(data, header, offset)?;

        if entry.tag == DT_NULL {
            return Ok(entries);
        }

        entries.push(entry);
    }

    Err(WinedroidError::new(
        "dynamic segment does not contain a DT_NULL terminator",
    ))
}

fn read_dynamic_entry(data: &[u8], header: &ElfHeader, offset: usize) -> Result<DynamicEntry> {
    match header.class {
        ElfClass::Elf32 => Ok(DynamicEntry {
            tag: i64::from(read_i32(data, offset, header.endian)?),
            value: u64::from(read_u32(data, offset + 4, header.endian)?),
        }),
        ElfClass::Elf64 => Ok(DynamicEntry {
            tag: read_i64(data, offset, header.endian)?,
            value: read_u64(data, offset + 8, header.endian)?,
        }),
    }
}

fn dynamic_value(entries: &[DynamicEntry], tag: i64) -> Option<u64> {
    entries
        .iter()
        .find(|entry| entry.tag == tag)
        .map(|entry| entry.value)
}

fn virtual_address_to_file_offset(
    program_headers: &[ProgramHeader],
    virtual_address: u64,
) -> Result<u64> {
    for header in program_headers {
        if header.program_type != PT_LOAD {
            continue;
        }

        let Some(memory_end) = header.virtual_address.checked_add(header.memory_size) else {
            return Err(WinedroidError::new(
                "PT_LOAD virtual address range overflow",
            ));
        };

        if virtual_address < header.virtual_address || virtual_address >= memory_end {
            continue;
        }

        let relative_offset = virtual_address - header.virtual_address;

        if relative_offset >= header.file_size {
            return Err(WinedroidError::new(
                "virtual address maps outside PT_LOAD file contents",
            ));
        }

        return header
            .offset
            .checked_add(relative_offset)
            .ok_or_else(|| WinedroidError::new("mapped file offset overflow"));
    }

    Err(WinedroidError::new(format!(
        "virtual address 0x{virtual_address:x} is not covered by a PT_LOAD segment"
    )))
}

fn reject_uninventoried_relocations(entries: &[DynamicEntry]) -> Result<()> {
    for (tag, label) in [
        (DT_RELR, "DT_RELR"),
        (DT_RELRSZ, "DT_RELRSZ"),
        (DT_ANDROID_RELA, "DT_ANDROID_RELA"),
        (DT_ANDROID_RELASZ, "DT_ANDROID_RELASZ"),
    ] {
        if !entries.iter().any(|entry| entry.tag == tag) {
            continue;
        }

        crate::missing::record(
            "packed relative relocation inventory",
            &format!(
                "FIXME: elf::parse_load_inventory cannot inventory {label} packed relative relocations, so the relocation counts would be incomplete\nnext missing primitive: packed relative relocation inventory"
            ),
        );

        return Err(WinedroidError::new(format!(
            "{label} packed relative relocations are not inventoried"
        )));
    }

    Ok(())
}

fn relocation_entry_size(header: &ElfHeader, rela: bool) -> u64 {
    match (header.class, rela) {
        (ElfClass::Elf32, true) => 12,
        (ElfClass::Elf32, false) => 8,
        (ElfClass::Elf64, true) => 24,
        (ElfClass::Elf64, false) => 16,
    }
}

fn plt_entry_size(header: &ElfHeader, entries: &[DynamicEntry]) -> Result<u64> {
    match dynamic_value(entries, DT_PLTREL) {
        Some(value) if value == DT_RELA as u64 => Ok(relocation_entry_size(header, true)),
        Some(value) if value == DT_REL as u64 => Ok(relocation_entry_size(header, false)),
        Some(value) => Err(WinedroidError::new(format!(
            "DT_PLTREL value {value} is neither DT_REL nor DT_RELA"
        ))),
        None => Ok(relocation_entry_size(
            header,
            matches!(header.class, ElfClass::Elf64),
        )),
    }
}

struct RelocationTableSpec {
    address_tag: i64,
    size_tag: i64,
    entry_size_tag: Option<i64>,
    kind: RelocationTableKind,
    label: &'static str,
}

#[derive(Clone, Copy)]
enum RelocationTableKind {
    Rela,
    Rel,
    Plt,
}

fn read_relocation_table(
    data: &[u8],
    header: &ElfHeader,
    program_headers: &[ProgramHeader],
    entries: &[DynamicEntry],
    spec: RelocationTableSpec,
    counts: &mut BTreeMap<u32, u64>,
) -> Result<ElfRelocationTable> {
    let address = dynamic_value(entries, spec.address_tag);
    let size = dynamic_value(entries, spec.size_tag);
    let declared_entry_size = spec
        .entry_size_tag
        .and_then(|tag| dynamic_value(entries, tag));

    let (Some(address), Some(size)) = (address, size) else {
        if address.is_some() || size.is_some() {
            return Err(WinedroidError::new(format!(
                "{} table is missing its address or size",
                spec.label
            )));
        }

        return Ok(ElfRelocationTable {
            address: None,
            size: None,
            entry_size: declared_entry_size,
            count: None,
        });
    };

    let default_entry_size = match spec.kind {
        RelocationTableKind::Rela => relocation_entry_size(header, true),
        RelocationTableKind::Rel => relocation_entry_size(header, false),
        RelocationTableKind::Plt => plt_entry_size(header, entries)?,
    };
    let entry_size = declared_entry_size.unwrap_or(default_entry_size);

    if entry_size < default_entry_size {
        return Err(WinedroidError::new(format!(
            "{} entry size {entry_size} is smaller than the {default_entry_size}-byte entry",
            spec.label
        )));
    }

    if size % entry_size != 0 {
        return Err(WinedroidError::new(format!(
            "{} table size {size} is not a multiple of its {entry_size}-byte entry",
            spec.label
        )));
    }

    let count = size / entry_size;
    let table_offset = virtual_address_to_file_offset(program_headers, address)?;
    let table_offset = usize_from_u64(table_offset, spec.label)?;
    let table_size = usize_from_u64(size, spec.label)?;
    let entry_size = usize_from_u64(entry_size, spec.label)?;
    let count = usize_from_u64(count, spec.label)?;
    require_range(data, table_offset, table_size, spec.label)?;

    for index in 0..count {
        let offset = table_offset + index * entry_size;
        let relocation_type = read_relocation_type(data, header, offset)?;
        *counts.entry(relocation_type).or_insert(0) += 1;
    }

    Ok(ElfRelocationTable {
        address: Some(address),
        size: Some(size),
        entry_size: Some(entry_size as u64),
        count: Some(count as u64),
    })
}

fn read_relocation_type(data: &[u8], header: &ElfHeader, offset: usize) -> Result<u32> {
    match header.class {
        ElfClass::Elf32 => Ok(read_u32(data, offset + 4, header.endian)? & 0xff),
        ElfClass::Elf64 => Ok(read_u64(data, offset + 8, header.endian)? as u32),
    }
}

fn read_symbol_inventory(
    data: &[u8],
    header: &ElfHeader,
    program_headers: &[ProgramHeader],
    entries: &[DynamicEntry],
) -> Result<ElfSymbolInventory> {
    let mut inventory = ElfSymbolInventory {
        symtab_address: dynamic_value(entries, DT_SYMTAB),
        strtab_address: dynamic_value(entries, DT_STRTAB),
        strtab_size: dynamic_value(entries, DT_STRSZ),
        symtab_entry_size: dynamic_value(entries, DT_SYMENT),
        hash_address: dynamic_value(entries, DT_HASH),
        gnu_hash_address: dynamic_value(entries, DT_GNU_HASH),
        symbol_count: None,
        undefined_symbols: None,
        defined_symbols: None,
    };

    let Some(symtab_address) = inventory.symtab_address else {
        return Ok(inventory);
    };
    let Some(symtab_entry_size) = inventory.symtab_entry_size else {
        return Err(WinedroidError::new(
            "DT_SYMTAB is present without DT_SYMENT",
        ));
    };

    let minimum_entry_size = match header.class {
        ElfClass::Elf32 => 16,
        ElfClass::Elf64 => 24,
    };

    if symtab_entry_size < minimum_entry_size {
        return Err(WinedroidError::new(format!(
            "DT_SYMENT value {symtab_entry_size} is smaller than the {minimum_entry_size}-byte symbol entry"
        )));
    }

    let symbol_count = match (inventory.hash_address, inventory.gnu_hash_address) {
        (Some(address), _) => Some(read_hash_symbol_count(
            data,
            header,
            program_headers,
            address,
        )?),
        (None, Some(address)) => Some(read_gnu_hash_symbol_count(
            data,
            header,
            program_headers,
            address,
        )?),
        (None, None) => None,
    };
    inventory.symbol_count = symbol_count;

    let Some(symbol_count) = symbol_count else {
        return Ok(inventory);
    };

    let symtab_offset = virtual_address_to_file_offset(program_headers, symtab_address)?;
    let symtab_offset = usize_from_u64(symtab_offset, "dynamic symbol table offset")?;
    let symtab_entry_size = usize_from_u64(symtab_entry_size, "DT_SYMENT")?;
    let symbol_count = usize_from_u64(symbol_count, "dynamic symbol count")?;
    let table_size = symtab_entry_size
        .checked_mul(symbol_count)
        .ok_or_else(|| WinedroidError::new("dynamic symbol table size overflow"))?;
    require_range(data, symtab_offset, table_size, "dynamic symbol table")?;

    let mut undefined = 0u64;
    let mut defined = 0u64;

    for index in 1..symbol_count {
        let offset = symtab_offset + index * symtab_entry_size;
        let section_index = match header.class {
            ElfClass::Elf32 => read_u16(data, offset + 14, header.endian)?,
            ElfClass::Elf64 => read_u16(data, offset + 6, header.endian)?,
        };

        if section_index == SHN_UNDEF {
            undefined += 1;
        } else {
            defined += 1;
        }
    }

    inventory.undefined_symbols = Some(undefined);
    inventory.defined_symbols = Some(defined);
    Ok(inventory)
}

fn read_hash_symbol_count(
    data: &[u8],
    header: &ElfHeader,
    program_headers: &[ProgramHeader],
    address: u64,
) -> Result<u64> {
    let offset = virtual_address_to_file_offset(program_headers, address)?;
    let offset = usize_from_u64(offset, "DT_HASH offset")?;
    require_range(data, offset, 8, "DT_HASH header")?;

    let bucket_count = read_u32(data, offset, header.endian)?;
    let chain_count = read_u32(data, offset + 4, header.endian)?;
    let bucket_count = usize::try_from(bucket_count)
        .map_err(|_| WinedroidError::new("DT_HASH bucket count does not fit in usize"))?;
    let chain_count = usize::try_from(chain_count)
        .map_err(|_| WinedroidError::new("DT_HASH chain count does not fit in usize"))?;
    let table_size = bucket_count
        .checked_add(chain_count)
        .and_then(|entries| entries.checked_mul(4))
        .and_then(|bytes| bytes.checked_add(8))
        .ok_or_else(|| WinedroidError::new("DT_HASH table size overflow"))?;
    require_range(data, offset, table_size, "DT_HASH table")?;

    Ok(chain_count as u64)
}

fn read_gnu_hash_symbol_count(
    data: &[u8],
    header: &ElfHeader,
    program_headers: &[ProgramHeader],
    address: u64,
) -> Result<u64> {
    let offset = virtual_address_to_file_offset(program_headers, address)?;
    let offset = usize_from_u64(offset, "DT_GNU_HASH offset")?;
    require_range(data, offset, 16, "DT_GNU_HASH header")?;

    let bucket_count = read_u32(data, offset, header.endian)?;
    let symbol_offset = read_u32(data, offset + 4, header.endian)?;
    let bloom_size = read_u32(data, offset + 8, header.endian)?;
    let bloom_word_size = match header.class {
        ElfClass::Elf32 => 4usize,
        ElfClass::Elf64 => 8usize,
    };
    let bloom_bytes = usize::try_from(bloom_size)
        .ok()
        .and_then(|words| words.checked_mul(bloom_word_size))
        .ok_or_else(|| WinedroidError::new("DT_GNU_HASH bloom filter size overflow"))?;
    let buckets_offset = offset
        .checked_add(16)
        .and_then(|start| start.checked_add(bloom_bytes))
        .ok_or_else(|| WinedroidError::new("DT_GNU_HASH bucket offset overflow"))?;
    let bucket_count = usize::try_from(bucket_count)
        .map_err(|_| WinedroidError::new("DT_GNU_HASH bucket count does not fit in usize"))?;
    let bucket_bytes = bucket_count
        .checked_mul(4)
        .ok_or_else(|| WinedroidError::new("DT_GNU_HASH bucket table size overflow"))?;
    require_range(data, buckets_offset, bucket_bytes, "DT_GNU_HASH buckets")?;
    let chain_offset = buckets_offset + bucket_bytes;
    let mut last_bucket = None;

    for index in 0..bucket_count {
        let bucket = read_u32(data, buckets_offset + index * 4, header.endian)?;

        if bucket == 0 {
            continue;
        }

        if bucket < symbol_offset {
            return Err(WinedroidError::new(
                "DT_GNU_HASH bucket points below the symbol offset",
            ));
        }

        last_bucket = Some(last_bucket.map_or(bucket, |last: u32| last.max(bucket)));
    }

    let Some(last_bucket) = last_bucket else {
        return Ok(u64::from(symbol_offset));
    };
    let mut symbol = u64::from(last_bucket);
    // cite: bionic linker_soinfo.cpp#gnu_lookup
    loop {
        let chain_index = symbol - u64::from(symbol_offset);
        let chain_index = usize_from_u64(chain_index, "DT_GNU_HASH chain index")?;
        let entry_offset = chain_index
            .checked_mul(4)
            .and_then(|bytes| chain_offset.checked_add(bytes))
            .ok_or_else(|| WinedroidError::new("DT_GNU_HASH chain offset overflow"))?;
        let hash = read_u32(data, entry_offset, header.endian)?;
        if hash & 1 != 0 {
            return Ok(symbol + 1);
        }
        symbol += 1;
    }
}

fn read_tls(program_headers: &[ProgramHeader]) -> (Option<u64>, Option<u64>) {
    match program_headers
        .iter()
        .find(|program_header| program_header.program_type == PT_TLS)
    {
        Some(program_header) => (
            Some(program_header.memory_size),
            Some(program_header.alignment),
        ),
        None => (None, None),
    }
}

fn executable_size(program_headers: &[ProgramHeader]) -> u64 {
    program_headers
        .iter()
        .filter(|program_header| program_header.program_type == PT_LOAD)
        .filter(|program_header| program_header.flags & PF_X != 0)
        .map(|program_header| program_header.file_size)
        .sum()
}

fn relocation_type_name(relocation_type: u32) -> Option<&'static str> {
    let name = match relocation_type {
        0 => "R_AARCH64_NONE",
        257 => "R_AARCH64_ABS64",
        258 => "R_AARCH64_ABS32",
        259 => "R_AARCH64_ABS16",
        260 => "R_AARCH64_PREL64",
        261 => "R_AARCH64_PREL32",
        262 => "R_AARCH64_PREL16",
        263 => "R_AARCH64_MOVW_UABS_G0",
        264 => "R_AARCH64_MOVW_UABS_G0_NC",
        265 => "R_AARCH64_MOVW_UABS_G1",
        266 => "R_AARCH64_MOVW_UABS_G1_NC",
        267 => "R_AARCH64_MOVW_UABS_G2",
        268 => "R_AARCH64_MOVW_UABS_G2_NC",
        269 => "R_AARCH64_MOVW_UABS_G3",
        270 => "R_AARCH64_MOVW_SABS_G0",
        271 => "R_AARCH64_MOVW_SABS_G1",
        272 => "R_AARCH64_MOVW_SABS_G2",
        273 => "R_AARCH64_LD_PREL_LO19",
        274 => "R_AARCH64_ADR_PREL_LO21",
        275 => "R_AARCH64_ADR_PREL_PG_HI21",
        276 => "R_AARCH64_ADR_PREL_PG_HI21_NC",
        277 => "R_AARCH64_ADD_ABS_LO12_NC",
        278 => "R_AARCH64_LDST8_ABS_LO12_NC",
        279 => "R_AARCH64_TSTBR14",
        280 => "R_AARCH64_CONDBR19",
        282 => "R_AARCH64_JUMP26",
        283 => "R_AARCH64_CALL26",
        284 => "R_AARCH64_LDST16_ABS_LO12_NC",
        285 => "R_AARCH64_LDST32_ABS_LO12_NC",
        286 => "R_AARCH64_LDST64_ABS_LO12_NC",
        287 => "R_AARCH64_MOVW_PREL_G0",
        288 => "R_AARCH64_MOVW_PREL_G0_NC",
        289 => "R_AARCH64_MOVW_PREL_G1",
        290 => "R_AARCH64_MOVW_PREL_G1_NC",
        291 => "R_AARCH64_MOVW_PREL_G2",
        292 => "R_AARCH64_MOVW_PREL_G2_NC",
        293 => "R_AARCH64_MOVW_PREL_G3",
        299 => "R_AARCH64_LDST128_ABS_LO12_NC",
        300 => "R_AARCH64_MOVW_GOTOFF_G0",
        301 => "R_AARCH64_MOVW_GOTOFF_G0_NC",
        302 => "R_AARCH64_MOVW_GOTOFF_G1",
        303 => "R_AARCH64_MOVW_GOTOFF_G1_NC",
        304 => "R_AARCH64_MOVW_GOTOFF_G2",
        305 => "R_AARCH64_MOVW_GOTOFF_G2_NC",
        306 => "R_AARCH64_MOVW_GOTOFF_G3",
        307 => "R_AARCH64_GOTREL64",
        308 => "R_AARCH64_GOTREL32",
        309 => "R_AARCH64_GOT_LD_PREL19",
        310 => "R_AARCH64_LD64_GOTOFF_LO15",
        311 => "R_AARCH64_ADR_GOT_PAGE",
        312 => "R_AARCH64_LD64_GOT_LO12_NC",
        313 => "R_AARCH64_LD64_GOTPAGE_LO15",
        512 => "R_AARCH64_TLSGD_ADR_PREL21",
        513 => "R_AARCH64_TLSGD_ADR_PAGE21",
        514 => "R_AARCH64_TLSGD_ADD_LO12_NC",
        515 => "R_AARCH64_TLSGD_MOVW_G1",
        516 => "R_AARCH64_TLSGD_MOVW_G0_NC",
        517 => "R_AARCH64_TLSLD_ADR_PREL21",
        518 => "R_AARCH64_TLSLD_ADR_PAGE21",
        519 => "R_AARCH64_TLSLD_ADD_LO12_NC",
        520 => "R_AARCH64_TLSLD_MOVW_G1",
        521 => "R_AARCH64_TLSLD_MOVW_G0_NC",
        522 => "R_AARCH64_TLSLD_LD_PREL19",
        523 => "R_AARCH64_TLSLD_MOVW_DTPREL_G2",
        524 => "R_AARCH64_TLSLD_MOVW_DTPREL_G1",
        525 => "R_AARCH64_TLSLD_MOVW_DTPREL_G1_NC",
        526 => "R_AARCH64_TLSLD_MOVW_DTPREL_G0",
        527 => "R_AARCH64_TLSLD_MOVW_DTPREL_G0_NC",
        528 => "R_AARCH64_TLSLD_ADD_DTPREL_HI12",
        529 => "R_AARCH64_TLSLD_ADD_DTPREL_LO12",
        530 => "R_AARCH64_TLSLD_ADD_DTPREL_LO12_NC",
        531 => "R_AARCH64_TLSLD_LDST8_DTPREL_LO12",
        532 => "R_AARCH64_TLSLD_LDST8_DTPREL_LO12_NC",
        533 => "R_AARCH64_TLSLD_LDST16_DTPREL_LO12",
        534 => "R_AARCH64_TLSLD_LDST16_DTPREL_LO12_NC",
        535 => "R_AARCH64_TLSLD_LDST32_DTPREL_LO12",
        536 => "R_AARCH64_TLSLD_LDST32_DTPREL_LO12_NC",
        537 => "R_AARCH64_TLSLD_LDST64_DTPREL_LO12",
        538 => "R_AARCH64_TLSLD_LDST64_DTPREL_LO12_NC",
        539 => "R_AARCH64_TLSIE_MOVW_GOTTPREL_G1",
        540 => "R_AARCH64_TLSIE_MOVW_GOTTPREL_G0_NC",
        541 => "R_AARCH64_TLSIE_ADR_GOTTPREL_PAGE21",
        542 => "R_AARCH64_TLSIE_LD64_GOTTPREL_LO12_NC",
        543 => "R_AARCH64_TLSIE_LD_GOTTPREL_PREL19",
        544 => "R_AARCH64_TLSLE_MOVW_TPREL_G2",
        545 => "R_AARCH64_TLSLE_MOVW_TPREL_G1",
        546 => "R_AARCH64_TLSLE_MOVW_TPREL_G1_NC",
        547 => "R_AARCH64_TLSLE_MOVW_TPREL_G0",
        548 => "R_AARCH64_TLSLE_MOVW_TPREL_G0_NC",
        549 => "R_AARCH64_TLSLE_ADD_TPREL_HI12",
        550 => "R_AARCH64_TLSLE_ADD_TPREL_LO12",
        551 => "R_AARCH64_TLSLE_ADD_TPREL_LO12_NC",
        552 => "R_AARCH64_TLSLE_LDST8_TPREL_LO12",
        553 => "R_AARCH64_TLSLE_LDST8_TPREL_LO12_NC",
        554 => "R_AARCH64_TLSLE_LDST16_TPREL_LO12",
        555 => "R_AARCH64_TLSLE_LDST16_TPREL_LO12_NC",
        556 => "R_AARCH64_TLSLE_LDST32_TPREL_LO12",
        557 => "R_AARCH64_TLSLE_LDST32_TPREL_LO12_NC",
        558 => "R_AARCH64_TLSLE_LDST64_TPREL_LO12",
        559 => "R_AARCH64_TLSLE_LDST64_TPREL_LO12_NC",
        560 => "R_AARCH64_TLSDESC_ADR_PREL21",
        561 => "R_AARCH64_TLSDESC_ADR_PAGE21",
        562 => "R_AARCH64_TLSDESC_LD64_LO12",
        563 => "R_AARCH64_TLSDESC_ADD_LO12",
        564 => "R_AARCH64_TLSDESC_OFF_G1",
        565 => "R_AARCH64_TLSDESC_OFF_G0_NC",
        566 => "R_AARCH64_TLSDESC_LDR",
        567 => "R_AARCH64_TLSDESC_ADD",
        568 => "R_AARCH64_TLSDESC_CALL",
        569 => "R_AARCH64_TLSLE_LDST128_TPREL_LO12",
        570 => "R_AARCH64_TLSLE_LDST128_TPREL_LO12_NC",
        571 => "R_AARCH64_TLSLD_LDST128_DTPREL_LO12",
        572 => "R_AARCH64_TLSLD_LDST128_DTPREL_LO12_NC",
        1024 => "R_AARCH64_COPY",
        1025 => "R_AARCH64_GLOB_DAT",
        1026 => "R_AARCH64_JUMP_SLOT",
        1027 => "R_AARCH64_RELATIVE",
        1028 => "R_AARCH64_TLS_DTPMOD64",
        1029 => "R_AARCH64_TLS_DTPREL64",
        1030 => "R_AARCH64_TLS_TPREL64",
        1031 => "R_AARCH64_TLSDESC",
        1032 => "R_AARCH64_IRELATIVE",
        _ => return None,
    };

    Some(name)
}

fn read_u16(data: &[u8], offset: usize, endian: ElfEndian) -> Result<u16> {
    require_range(data, offset, 2, "u16")?;
    let bytes = [data[offset], data[offset + 1]];

    Ok(match endian {
        ElfEndian::Little => u16::from_le_bytes(bytes),
        ElfEndian::Big => u16::from_be_bytes(bytes),
    })
}

fn read_u32(data: &[u8], offset: usize, endian: ElfEndian) -> Result<u32> {
    require_range(data, offset, 4, "u32")?;
    let bytes = [
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ];

    Ok(match endian {
        ElfEndian::Little => u32::from_le_bytes(bytes),
        ElfEndian::Big => u32::from_be_bytes(bytes),
    })
}

fn read_i32(data: &[u8], offset: usize, endian: ElfEndian) -> Result<i32> {
    require_range(data, offset, 4, "i32")?;
    let bytes = [
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ];

    Ok(match endian {
        ElfEndian::Little => i32::from_le_bytes(bytes),
        ElfEndian::Big => i32::from_be_bytes(bytes),
    })
}

fn read_u64(data: &[u8], offset: usize, endian: ElfEndian) -> Result<u64> {
    require_range(data, offset, 8, "u64")?;
    let bytes = [
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
        data[offset + 4],
        data[offset + 5],
        data[offset + 6],
        data[offset + 7],
    ];

    Ok(match endian {
        ElfEndian::Little => u64::from_le_bytes(bytes),
        ElfEndian::Big => u64::from_be_bytes(bytes),
    })
}

fn read_i64(data: &[u8], offset: usize, endian: ElfEndian) -> Result<i64> {
    require_range(data, offset, 8, "i64")?;
    let bytes = [
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
        data[offset + 4],
        data[offset + 5],
        data[offset + 6],
        data[offset + 7],
    ];

    Ok(match endian {
        ElfEndian::Little => i64::from_le_bytes(bytes),
        ElfEndian::Big => i64::from_be_bytes(bytes),
    })
}

fn usize_from_u64(value: u64, label: &str) -> Result<usize> {
    usize::try_from(value)
        .map_err(|_| WinedroidError::new(format!("{label} does not fit in usize")))
}

fn require_range(data: &[u8], offset: usize, length: usize, label: &str) -> Result<()> {
    let end = offset
        .checked_add(length)
        .ok_or_else(|| WinedroidError::new(format!("{label} range overflow")))?;

    if end > data.len() {
        return Err(WinedroidError::new(format!(
            "{label} at offset {offset} extends past the end of the file"
        )));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_elf64_with_needed_library() {
        let elf = minimal_elf64();
        let summary = parse_elf(&elf).expect("ELF should parse");

        assert_eq!(summary.class, ElfClass::Elf64);
        assert_eq!(summary.endian, ElfEndian::Little);
        assert_eq!(summary.machine, ElfMachine::Aarch64);
        assert_eq!(summary.needed_libraries, vec!["libc.so".to_owned()]);
    }

    #[test]
    fn rejects_invalid_magic() {
        let mut elf = minimal_elf64();
        elf[0] = 0;

        let error = parse_elf(&elf).expect_err("invalid magic should fail");

        assert!(
            error.to_string().contains("ELF magic"),
            "unexpected error: {error}"
        );
    }

    fn minimal_elf64() -> Vec<u8> {
        let mut data = vec![0u8; 0x280];
        let phoff = 0x40usize;
        let dynamic_offset = 0x180usize;
        let strtab_offset = 0x240usize;
        let strtab_address = 0x400240u64;

        data[0..4].copy_from_slice(ELF_MAGIC);
        data[EI_CLASS] = ELFCLASS64;
        data[EI_DATA] = ELFDATA2LSB;
        data[6] = 1;

        write_u16(&mut data, 16, 3);
        write_u16(&mut data, 18, 183);
        write_u32(&mut data, 20, 1);
        write_u64(&mut data, 32, phoff as u64);
        write_u16(&mut data, 52, 64);
        write_u16(&mut data, 54, 56);
        write_u16(&mut data, 56, 2);

        let data_len = data.len() as u64;
        write_program_header_64(
            &mut data,
            phoff,
            &ProgramHeaderSpec {
                program_type: PT_LOAD,
                flags: 0x5,
                offset: 0,
                virtual_address: 0x400000,
                file_size: data_len,
                memory_size: data_len,
                alignment: 0x1000,
            },
        );
        write_program_header_64(
            &mut data,
            phoff + 56,
            &ProgramHeaderSpec {
                program_type: PT_DYNAMIC,
                flags: 0x6,
                offset: dynamic_offset as u64,
                virtual_address: 0x400180,
                file_size: 64,
                memory_size: 64,
                alignment: 8,
            },
        );

        write_dynamic_64(&mut data, dynamic_offset, DT_STRTAB, strtab_address);
        write_dynamic_64(&mut data, dynamic_offset + 16, DT_STRSZ, 16);
        write_dynamic_64(&mut data, dynamic_offset + 32, DT_NEEDED, 1);
        write_dynamic_64(&mut data, dynamic_offset + 48, DT_NULL, 0);

        data[strtab_offset] = 0;
        data[strtab_offset + 1..strtab_offset + 8].copy_from_slice(b"libc.so");

        data
    }

    struct ProgramHeaderSpec {
        program_type: u32,
        flags: u32,
        offset: u64,
        virtual_address: u64,
        file_size: u64,
        memory_size: u64,
        alignment: u64,
    }

    fn write_program_header_64(data: &mut [u8], offset: usize, spec: &ProgramHeaderSpec) {
        write_u32(data, offset, spec.program_type);
        write_u32(data, offset + 4, spec.flags);
        write_u64(data, offset + 8, spec.offset);
        write_u64(data, offset + 16, spec.virtual_address);
        write_u64(data, offset + 32, spec.file_size);
        write_u64(data, offset + 40, spec.memory_size);
        write_u64(data, offset + 48, spec.alignment);
    }

    fn write_dynamic_64(data: &mut [u8], offset: usize, tag: i64, value: u64) {
        data[offset..offset + 8].copy_from_slice(&tag.to_le_bytes());
        write_u64(data, offset + 8, value);
    }

    fn write_u16(data: &mut [u8], offset: usize, value: u16) {
        data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn write_u32(data: &mut [u8], offset: usize, value: u32) {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn write_u64(data: &mut [u8], offset: usize, value: u64) {
        data[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }

    const IMAGE_SIZE: usize = 0x1000;
    const IMAGE_TOTAL: usize = 0x1200;
    const DYNAMIC_OFFSET: usize = 0x100;
    const STRTAB_OFFSET: usize = 0x400;
    const SYMTAB_OFFSET: usize = 0x500;
    const RELA_OFFSET: usize = 0x600;
    const REL_OFFSET: usize = 0x700;
    const PLT_OFFSET: usize = 0x800;
    const HASH_OFFSET: usize = 0x900;
    const GNU_HASH_OFFSET: usize = 0xa00;
    const TLS_OFFSET: usize = 0xb00;
    const DATA_LOAD_OFFSET: usize = 0x1000;
    const DATA_LOAD_SIZE: usize = 0x200;

    struct ImageBuilder {
        strings: Vec<u8>,
        symbols: Vec<(u16, u32)>,
        rela: Vec<u32>,
        rel: Vec<u32>,
        plt: Vec<u32>,
        hash: Option<(u32, u32)>,
        gnu_hash: Option<(u32, u32, Vec<u32>, Vec<u32>)>,
        tls: Option<(u64, u64)>,
        load_flags: u32,
        data_load: bool,
        dynamic: bool,
        extra: Vec<(i64, u64)>,
        removed: Vec<i64>,
    }

    impl ImageBuilder {
        fn new() -> Self {
            Self {
                strings: vec![0],
                symbols: vec![(0, 0)],
                rela: Vec::new(),
                rel: Vec::new(),
                plt: Vec::new(),
                hash: None,
                gnu_hash: None,
                tls: None,
                load_flags: 0x5,
                data_load: false,
                dynamic: true,
                extra: Vec::new(),
                removed: Vec::new(),
            }
        }

        fn string(&mut self, value: &str) -> u64 {
            let offset = self.strings.len() as u64;
            self.strings.extend_from_slice(value.as_bytes());
            self.strings.push(0);
            offset
        }

        fn without_tag(mut self, tag: i64) -> Self {
            self.removed.push(tag);
            self
        }

        fn build(&self) -> Vec<u8> {
            let mut data = vec![0u8; IMAGE_TOTAL];

            data[0..4].copy_from_slice(ELF_MAGIC);
            data[EI_CLASS] = ELFCLASS64;
            data[EI_DATA] = ELFDATA2LSB;
            data[6] = 1;
            write_u16(&mut data, 16, 3);
            write_u16(&mut data, 18, 183);
            write_u32(&mut data, 20, 1);
            write_u64(&mut data, 32, 0x40);
            write_u16(&mut data, 52, 64);
            write_u16(&mut data, 54, 56);

            let mut entries: Vec<(i64, u64)> = vec![
                (DT_STRTAB, STRTAB_OFFSET as u64),
                (DT_STRSZ, self.strings.len() as u64),
                (DT_SYMTAB, SYMTAB_OFFSET as u64),
                (DT_SYMENT, 24),
            ];

            if !self.rela.is_empty() {
                entries.push((DT_RELA, RELA_OFFSET as u64));
                entries.push((DT_RELASZ, (self.rela.len() * 24) as u64));
                entries.push((DT_RELAENT, 24));
            }

            if !self.rel.is_empty() {
                entries.push((DT_REL, REL_OFFSET as u64));
                entries.push((DT_RELSZ, (self.rel.len() * 16) as u64));
                entries.push((DT_RELENT, 16));
            }

            if !self.plt.is_empty() {
                entries.push((DT_JMPREL, PLT_OFFSET as u64));
                entries.push((DT_PLTRELSZ, (self.plt.len() * 24) as u64));
                entries.push((DT_PLTREL, DT_RELA as u64));
            }

            if self.hash.is_some() {
                entries.push((DT_HASH, HASH_OFFSET as u64));
            }

            if self.gnu_hash.is_some() {
                entries.push((DT_GNU_HASH, GNU_HASH_OFFSET as u64));
            }

            for (tag, value) in &self.extra {
                match entries.iter_mut().find(|(existing, _)| existing == tag) {
                    Some(slot) => slot.1 = *value,
                    None => entries.push((*tag, *value)),
                }
            }

            entries.retain(|(tag, _)| !self.removed.contains(tag));
            entries.push((DT_NULL, 0));

            let dynamic_size = entries.len() * 16;
            assert!(
                DYNAMIC_OFFSET + dynamic_size <= STRTAB_OFFSET,
                "the dynamic segment would overlap the string table"
            );

            for (index, (tag, value)) in entries.iter().enumerate() {
                write_dynamic_64(&mut data, DYNAMIC_OFFSET + index * 16, *tag, *value);
            }

            data[STRTAB_OFFSET..STRTAB_OFFSET + self.strings.len()].copy_from_slice(&self.strings);

            for (index, (section_index, name)) in self.symbols.iter().enumerate() {
                let offset = SYMTAB_OFFSET + index * 24;
                write_u32(&mut data, offset, *name);
                write_u16(&mut data, offset + 6, *section_index);
            }

            for (index, relocation_type) in self.rela.iter().enumerate() {
                write_u64(
                    &mut data,
                    RELA_OFFSET + index * 24 + 8,
                    u64::from(*relocation_type),
                );
            }

            for (index, relocation_type) in self.rel.iter().enumerate() {
                write_u64(
                    &mut data,
                    REL_OFFSET + index * 16 + 8,
                    u64::from(*relocation_type),
                );
            }

            for (index, relocation_type) in self.plt.iter().enumerate() {
                write_u64(
                    &mut data,
                    PLT_OFFSET + index * 24 + 8,
                    u64::from(*relocation_type),
                );
            }

            if let Some((bucket_count, chain_count)) = self.hash {
                write_u32(&mut data, HASH_OFFSET, bucket_count);
                write_u32(&mut data, HASH_OFFSET + 4, chain_count);
            }

            if let Some((bucket_count, symbol_offset, buckets, chains)) = &self.gnu_hash {
                write_u32(&mut data, GNU_HASH_OFFSET, *bucket_count);
                write_u32(&mut data, GNU_HASH_OFFSET + 4, *symbol_offset);
                write_u32(&mut data, GNU_HASH_OFFSET + 8, 1);
                write_u32(&mut data, GNU_HASH_OFFSET + 12, 0);
                let buckets_offset = GNU_HASH_OFFSET + 24;

                for (index, bucket) in buckets.iter().enumerate() {
                    write_u32(&mut data, buckets_offset + index * 4, *bucket);
                }

                let chains_offset = buckets_offset + buckets.len() * 4;

                for (index, chain) in chains.iter().enumerate() {
                    write_u32(&mut data, chains_offset + index * 4, *chain);
                }
            }

            let mut program_headers = vec![ProgramHeaderSpec {
                program_type: PT_LOAD,
                flags: self.load_flags,
                offset: 0,
                virtual_address: 0,
                file_size: IMAGE_SIZE as u64,
                memory_size: IMAGE_SIZE as u64,
                alignment: 0x1000,
            }];

            if self.data_load {
                program_headers.push(ProgramHeaderSpec {
                    program_type: PT_LOAD,
                    flags: 0x6,
                    offset: DATA_LOAD_OFFSET as u64,
                    virtual_address: DATA_LOAD_OFFSET as u64,
                    file_size: DATA_LOAD_SIZE as u64,
                    memory_size: DATA_LOAD_SIZE as u64,
                    alignment: 0x1000,
                });
            }

            if self.dynamic {
                program_headers.push(ProgramHeaderSpec {
                    program_type: PT_DYNAMIC,
                    flags: 0x6,
                    offset: DYNAMIC_OFFSET as u64,
                    virtual_address: DYNAMIC_OFFSET as u64,
                    file_size: dynamic_size as u64,
                    memory_size: dynamic_size as u64,
                    alignment: 8,
                });
            }

            if let Some((memory_size, alignment)) = self.tls {
                program_headers.push(ProgramHeaderSpec {
                    program_type: PT_TLS,
                    flags: 0x4,
                    offset: TLS_OFFSET as u64,
                    virtual_address: TLS_OFFSET as u64,
                    file_size: memory_size,
                    memory_size,
                    alignment,
                });
            }

            write_u16(&mut data, 56, program_headers.len() as u16);

            for (index, spec) in program_headers.iter().enumerate() {
                write_program_header_64(&mut data, 0x40 + index * 56, spec);
            }

            data
        }
    }

    #[test]
    fn inventory_reports_the_dynamic_entries_a_translator_needs() {
        let mut builder = ImageBuilder::new();
        let soname = builder.string("libprobe.so");
        builder.extra.push((DT_SONAME, soname));
        builder.extra.push((DT_INIT, 0x1234));
        builder.extra.push((DT_FINI, 0x2345));
        builder.extra.push((DT_INIT_ARRAY, 0x3456));
        builder.extra.push((DT_FINI_ARRAY, 0x4567));
        builder.extra.push((DT_INIT_ARRAYSZ, 0x10));
        builder.extra.push((DT_FINI_ARRAYSZ, 0x18));
        builder.extra.push((DT_FLAGS_1, 0x1));
        builder.extra.push((DT_TEXTREL, 0));
        builder.extra.push((DT_BIND_NOW, 0));

        let inventory = parse_load_inventory(&builder.build()).expect("inventory should parse");

        assert_eq!(inventory.soname.as_deref(), Some("libprobe.so"));
        assert_eq!(inventory.init, Some(0x1234));
        assert_eq!(inventory.fini, Some(0x2345));
        assert_eq!(inventory.init_array, Some(0x3456));
        assert_eq!(inventory.fini_array, Some(0x4567));
        assert_eq!(inventory.init_array_size, Some(0x10));
        assert_eq!(inventory.fini_array_size, Some(0x18));
        assert_eq!(inventory.flags_1, Some(0x1));
        assert!(inventory.textrel);
        assert!(inventory.bind_now);
    }

    #[test]
    fn inventory_reports_absent_dynamic_entries_as_none() {
        let inventory =
            parse_load_inventory(&ImageBuilder::new().build()).expect("inventory should parse");

        assert_eq!(inventory.soname, None);
        assert_eq!(inventory.init, None);
        assert_eq!(inventory.fini, None);
        assert_eq!(inventory.init_array, None);
        assert_eq!(inventory.fini_array, None);
        assert_eq!(inventory.init_array_size, None);
        assert_eq!(inventory.fini_array_size, None);
        assert_eq!(inventory.flags, None);
        assert_eq!(inventory.flags_1, None);
        assert!(!inventory.textrel);
        assert!(!inventory.bind_now);
    }

    #[test]
    fn inventory_counts_every_relocation_type_across_the_three_tables() {
        let mut builder = ImageBuilder::new();
        builder.rela = vec![257, 257, 1027, 1027, 1027];
        builder.rel = vec![1025];
        builder.plt = vec![1026, 1026];

        let inventory = parse_load_inventory(&builder.build()).expect("inventory should parse");

        assert_eq!(inventory.relocations.rela.address, Some(RELA_OFFSET as u64));
        assert_eq!(inventory.relocations.rela.entry_size, Some(24));
        assert_eq!(inventory.relocations.rela.count, Some(5));
        assert_eq!(inventory.relocations.rel.address, Some(REL_OFFSET as u64));
        assert_eq!(inventory.relocations.rel.entry_size, Some(16));
        assert_eq!(inventory.relocations.rel.count, Some(1));
        assert_eq!(inventory.relocations.plt.address, Some(PLT_OFFSET as u64));
        assert_eq!(inventory.relocations.plt.count, Some(2));
        assert_eq!(inventory.relocations.total, 8);
        assert_eq!(
            inventory.relocations.counts,
            vec![
                ElfRelocationTypeCount {
                    relocation_type: 257,
                    name: Some("R_AARCH64_ABS64"),
                    count: 2,
                },
                ElfRelocationTypeCount {
                    relocation_type: 1025,
                    name: Some("R_AARCH64_GLOB_DAT"),
                    count: 1,
                },
                ElfRelocationTypeCount {
                    relocation_type: 1026,
                    name: Some("R_AARCH64_JUMP_SLOT"),
                    count: 2,
                },
                ElfRelocationTypeCount {
                    relocation_type: 1027,
                    name: Some("R_AARCH64_RELATIVE"),
                    count: 3,
                },
            ]
        );
    }

    #[test]
    fn inventory_reports_absent_relocation_tables_as_none() {
        let inventory =
            parse_load_inventory(&ImageBuilder::new().build()).expect("inventory should parse");

        assert_eq!(inventory.relocations, ElfRelocationInventory::default());
        assert_eq!(inventory.relocations.total, 0);
    }

    #[test]
    fn inventory_counts_defined_and_undefined_symbols_from_the_hash_table() {
        let mut builder = ImageBuilder::new();
        builder.symbols = vec![(0, 0), (0, 0), (1, 0), (1, 0)];
        builder.hash = Some((1, 4));

        let inventory = parse_load_inventory(&builder.build()).expect("inventory should parse");

        assert_eq!(inventory.symbols.symtab_address, Some(SYMTAB_OFFSET as u64));
        assert_eq!(inventory.symbols.strtab_address, Some(STRTAB_OFFSET as u64));
        assert_eq!(inventory.symbols.symtab_entry_size, Some(24));
        assert_eq!(inventory.symbols.hash_address, Some(HASH_OFFSET as u64));
        assert_eq!(inventory.symbols.gnu_hash_address, None);
        assert_eq!(inventory.symbols.symbol_count, Some(4));
        assert_eq!(inventory.symbols.undefined_symbols, Some(1));
        assert_eq!(inventory.symbols.defined_symbols, Some(2));
    }

    #[test]
    fn inventory_derives_the_symbol_count_from_the_gnu_hash_table() {
        let mut builder = ImageBuilder::new();
        builder.symbols = vec![(0, 0), (1, 0), (1, 0), (0, 0), (1, 0)];
        builder.gnu_hash = Some((2, 2, vec![2, 3], vec![1, 2, 3]));

        let inventory = parse_load_inventory(&builder.build()).expect("inventory should parse");

        assert_eq!(
            inventory.symbols.gnu_hash_address,
            Some(GNU_HASH_OFFSET as u64)
        );
        assert_eq!(inventory.symbols.hash_address, None);
        assert_eq!(inventory.symbols.symbol_count, Some(5));
        assert_eq!(inventory.symbols.undefined_symbols, Some(1));
        assert_eq!(inventory.symbols.defined_symbols, Some(3));
    }

    #[test]
    fn inventory_reports_thread_local_storage_size_and_alignment() {
        let mut builder = ImageBuilder::new();
        builder.tls = Some((0x30, 0x10));

        let inventory = parse_load_inventory(&builder.build()).expect("inventory should parse");

        assert_eq!(inventory.tls_size, Some(0x30));
        assert_eq!(inventory.tls_alignment, Some(0x10));
    }

    #[test]
    fn inventory_reports_absent_thread_local_storage_as_none() {
        let inventory =
            parse_load_inventory(&ImageBuilder::new().build()).expect("inventory should parse");

        assert_eq!(inventory.tls_size, None);
        assert_eq!(inventory.tls_alignment, None);
    }

    #[test]
    fn inventory_reports_the_executable_segment_size() {
        let mut builder = ImageBuilder::new();
        builder.data_load = true;

        let inventory = parse_load_inventory(&builder.build()).expect("inventory should parse");

        assert_eq!(inventory.executable_size, IMAGE_SIZE as u64);
    }

    #[test]
    fn inventory_reports_zero_executable_size_without_an_executable_segment() {
        let mut builder = ImageBuilder::new();
        builder.load_flags = 0x4;

        let inventory = parse_load_inventory(&builder.build()).expect("inventory should parse");

        assert_eq!(inventory.executable_size, 0);
    }

    #[test]
    fn inventory_rejects_a_relocation_table_that_is_not_entry_aligned() {
        let mut builder = ImageBuilder::new();
        builder.rela = vec![1027];
        builder.extra.push((DT_RELASZ, 25));

        let error =
            parse_load_inventory(&builder.build()).expect_err("misaligned table should fail");

        assert!(
            error.to_string().contains("DT_RELA"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn inventory_rejects_a_relocation_table_outside_the_loadable_segments() {
        let mut builder = ImageBuilder::new();
        builder.rela = vec![1027];
        builder.extra.push((DT_RELA, 0x9000));

        let error = parse_load_inventory(&builder.build()).expect_err("unmapped table should fail");

        assert!(
            error.to_string().contains("PT_LOAD"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn inventory_rejects_a_symbol_table_without_an_entry_size() {
        let builder = ImageBuilder::new().without_tag(DT_SYMENT);

        let error =
            parse_load_inventory(&builder.build()).expect_err("missing DT_SYMENT should fail");

        assert!(
            error.to_string().contains("DT_SYMENT"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn inventory_rejects_packed_relative_relocations_and_records_the_gap() {
        let mut builder = ImageBuilder::new();
        builder.extra.push((DT_RELR, RELA_OFFSET as u64));
        builder.extra.push((DT_RELRSZ, 24));

        let error = parse_load_inventory(&builder.build()).expect_err("DT_RELR should fail");

        assert!(
            error.to_string().contains("DT_RELR"),
            "unexpected error: {error}"
        );
        assert!(crate::missing::recorded_entries()
            .iter()
            .any(|entry| entry.primitive == "packed relative relocation inventory"));
    }

    #[test]
    fn inventory_reports_absent_dynamic_tables_as_none() {
        let mut builder = ImageBuilder::new();
        builder.dynamic = false;

        let inventory = parse_load_inventory(&builder.build()).expect("inventory should parse");

        assert!(inventory.needed_libraries.is_empty());
        assert_eq!(inventory.relocations, ElfRelocationInventory::default());
        assert_eq!(inventory.symbols, ElfSymbolInventory::default());
        assert_eq!(inventory.executable_size, IMAGE_SIZE as u64);
    }

    #[test]
    fn inventory_of_the_repository_fixture_matches_its_dynamic_section() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/native_fixtures/bin/16k/libfx_reloc.so");
        let data = std::fs::read(&path).expect("fixture should be readable");
        let inventory = parse_load_inventory(&data).expect("fixture should parse");
        let count_of = |relocation_type: u32| {
            inventory
                .relocations
                .counts
                .iter()
                .find(|entry| entry.relocation_type == relocation_type)
                .map(|entry| entry.count)
        };

        assert_eq!(inventory.machine, ElfMachine::Aarch64);
        assert_eq!(inventory.soname.as_deref(), Some("libfx_reloc.so"));
        assert_eq!(
            inventory.needed_libraries,
            vec!["libc.so".to_owned(), "liblog.so".to_owned()]
        );
        assert_eq!(inventory.relocations.rela.count, Some(12));
        assert_eq!(inventory.relocations.plt.count, Some(10));
        assert_eq!(inventory.relocations.total, 22);
        assert_eq!(count_of(257), Some(3));
        assert_eq!(count_of(1025), Some(3));
        assert_eq!(count_of(1026), Some(10));
        assert_eq!(count_of(1027), Some(4));
        assert_eq!(count_of(1031), Some(2));
        assert_eq!(inventory.symbols.symbol_count, Some(28));
        assert_eq!(inventory.symbols.undefined_symbols, Some(10));
        assert_eq!(inventory.symbols.defined_symbols, Some(17));
        assert_eq!(inventory.tls_size, Some(8));
        assert_eq!(inventory.tls_alignment, Some(4));
        assert_eq!(inventory.executable_size, 772);
        assert_eq!(inventory.init_array_size, Some(8));
        assert_eq!(inventory.fini_array_size, Some(8));
    }
}
