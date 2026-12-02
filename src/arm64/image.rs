use std::cell::Cell;
use std::fmt;

use crate::arm64::memory::{AddressSpace, MapError, Permissions};
use crate::elf::{ElfClass, ElfEndian, ElfLoadInventory, ElfMachine};

// cite: bionic elf_common.h#EM_AARCH64, ELFCLASS64, PT_LOAD, PT_TLS, SHN_UNDEF, SHN_ABS
const ELF_CLASS_OFFSET: usize = 4;
const ELFCLASS64: u8 = 2;
const PT_LOAD: u32 = 1;
// cite: bionic elf_common.h#PT_DYNAMIC
#[cfg(all(target_arch = "x86_64", windows))]
const PT_DYNAMIC: u32 = 2;
const PT_TLS: u32 = 7;
const SHN_UNDEF: u16 = 0;
const SHN_ABS: u16 = 0xfff1;

// cite: bionic elf_common.h#STB_GLOBAL, STB_WEAK, STT_OBJECT, STT_FUNC, STT_GNU_IFUNC
const STB_GLOBAL: u8 = 1;
const STB_WEAK: u8 = 2;
const STT_OBJECT: u8 = 1;
const STT_FUNC: u8 = 2;
const STT_GNU_IFUNC: u8 = 10;

// cite: bionic elf_common.h#R_AARCH64_NONE, R_AARCH64_ABS64, R_AARCH64_GLOB_DAT, R_AARCH64_JUMP_SLOT, R_AARCH64_RELATIVE, R_AARCH64_TLSDESC
const R_AARCH64_NONE: u32 = 0;
const R_AARCH64_ABS64: u32 = 257;
const R_AARCH64_GLOB_DAT: u32 = 1025;
const R_AARCH64_JUMP_SLOT: u32 = 1026;
const R_AARCH64_RELATIVE: u32 = 1027;
const R_AARCH64_TLSDESC: u32 = 1031;

const SUPPORTED_RELOCATIONS: [u32; 6] = [
    R_AARCH64_NONE,
    R_AARCH64_ABS64,
    R_AARCH64_GLOB_DAT,
    R_AARCH64_JUMP_SLOT,
    R_AARCH64_RELATIVE,
    R_AARCH64_TLSDESC,
];

const PROGRAM_HEADER_SIZE: usize = 56;
const RELA_ENTRY_SIZE: u64 = 24;
const SYMBOL_ENTRY_SIZE: u64 = 24;
const POINTER_SIZE: u64 = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    NotAnElf,
    UnsupportedMachine,
    UnsupportedClass,
    Map(MapError),
    Malformed(&'static str),
    UnresolvedSymbol(String),
    UnsupportedRelocation { relocation_type: u32, count: u64 },
}

impl fmt::Display for LoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnElf => formatter.write_str("not an ELF image"),
            Self::UnsupportedMachine => formatter.write_str("not an AArch64 ELF image"),
            Self::UnsupportedClass => formatter.write_str("not a 64 bit ELF image"),
            Self::Map(error) => write!(formatter, "{error}"),
            Self::Malformed(reason) => write!(formatter, "malformed ELF image: {reason}"),
            Self::UnresolvedSymbol(name) => write!(formatter, "unresolved symbol {name}"),
            Self::UnsupportedRelocation {
                relocation_type,
                count,
            } => write!(
                formatter,
                "unsupported relocation type {relocation_type} ({count} entries)"
            ),
        }
    }
}

impl From<MapError> for LoadError {
    fn from(error: MapError) -> Self {
        Self::Map(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedImage {
    pub name: String,
    pub base: u64,
    pub entry: u64,
    pub init: Option<u64>,
    pub fini: Option<u64>,
    pub init_array: Vec<u64>,
    pub fini_array: Vec<u64>,
    pub tls_base: Option<u64>,
    pub tls_size: u64,
    pub tls_alignment: u64,
    pub relocations_applied: u64,
    pub symbols: Vec<(String, u64)>,
}

impl LoadedImage {
    pub fn contains(&self, address: u64) -> bool {
        address >= self.base
    }
}

pub trait SymbolResolver {
    fn resolve(&self, name: &str) -> Option<u64>;
}

pub struct NoSymbols;

impl SymbolResolver for NoSymbols {
    fn resolve(&self, _name: &str) -> Option<u64> {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ProgramHeader {
    program_type: u32,
    flags: u32,
    offset: u64,
    virtual_address: u64,
    file_size: u64,
    memory_size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rela {
    offset: u64,
    symbol: u32,
    relocation_type: u32,
    addend: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Symbol {
    name: String,
    info: u8,
    section: u16,
    value: u64,
}

impl Symbol {
    fn bind(&self) -> u8 {
        self.info >> 4
    }

    fn kind(&self) -> u8 {
        self.info & 0xf
    }
}

struct SymbolTable<'a> {
    data: &'a [u8],
    headers: &'a [ProgramHeader],
    symtab: Option<u64>,
    strtab: Option<u64>,
    strtab_size: u64,
    entry_size: u64,
    remaining_name_bytes: Cell<usize>,
}

impl SymbolTable<'_> {
    fn symbol(&self, index: u32) -> Result<Symbol, LoadError> {
        let symtab = self
            .symtab
            .ok_or(LoadError::Malformed("symbol relocation without DT_SYMTAB"))?;
        let address = u64::from(index)
            .checked_mul(self.entry_size)
            .and_then(|offset| symtab.checked_add(offset))
            .ok_or(LoadError::Malformed(
                "symbol index overflows the symbol table",
            ))?;
        let offset = file_offset(self.headers, address, SYMBOL_ENTRY_SIZE)?;
        let name_offset = read_u32(self.data, offset)?;
        let info = *self
            .data
            .get(offset + 4)
            .ok_or(LoadError::Malformed("symbol entry is truncated"))?;
        let section = read_u16(self.data, offset + 6)?;
        let value = read_u64(self.data, offset + 8)?;
        Ok(Symbol {
            name: self.name(name_offset)?,
            info,
            section,
            value,
        })
    }

    fn name(&self, name_offset: u32) -> Result<String, LoadError> {
        let strtab = self
            .strtab
            .ok_or(LoadError::Malformed("symbol table without DT_STRTAB"))?;
        if u64::from(name_offset) >= self.strtab_size {
            return Err(LoadError::Malformed("symbol name outside DT_STRTAB"));
        }
        let start = file_offset(self.headers, strtab, self.strtab_size)?;
        let table = &self.data[start..start + self.strtab_size as usize];
        let bytes = &table[name_offset as usize..];
        let length = bytes
            .iter()
            .take(self.remaining_name_bytes.get())
            .position(|&byte| byte == 0)
            .ok_or(LoadError::Malformed(
                "symbol name is unterminated or exceeds the name budget",
            ))?;
        self.remaining_name_bytes
            .set(self.remaining_name_bytes.get() - length - 1);
        std::str::from_utf8(&bytes[..length])
            .map(str::to_owned)
            .map_err(|_| LoadError::Malformed("symbol name is not UTF-8"))
    }
}

#[cfg(all(target_arch = "x86_64", windows))]
pub(super) fn validate_image_bounds(data: &[u8], span: u64, budget: u64) -> Result<(), LoadError> {
    if data.get(4..6) != Some(&[ELFCLASS64, 1]) || !crate::elf::has_magic(data) {
        return Err(LoadError::UnsupportedClass);
    }
    if read_u16(data, 56)? > 128 {
        return Err(LoadError::Malformed("too many program headers"));
    }
    let mut remaining = budget;
    for header in program_headers(data)? {
        if header.program_type == PT_DYNAMIC && header.file_size > 16 * 1024 {
            return Err(LoadError::Malformed("PT_DYNAMIC exceeds the size limit"));
        }
        if header.program_type != PT_LOAD {
            continue;
        }
        file_range(data, header.offset, header.file_size)?;
        if header
            .virtual_address
            .checked_add(header.memory_size)
            .is_none_or(|end| end > span)
        {
            return Err(LoadError::Malformed("PT_LOAD exceeds image address space"));
        }
        remaining = remaining
            .checked_sub(header.memory_size)
            .ok_or(LoadError::Malformed("PT_LOAD exceeds mapped memory budget"))?;
    }
    Ok(())
}

pub fn load_image(
    name: &str,
    data: &[u8],
    base: u64,
    space: &mut AddressSpace,
    resolver: &dyn SymbolResolver,
) -> Result<LoadedImage, LoadError> {
    let inventory = inventory(data)?;
    let headers = program_headers(data)?;
    let entry = base.wrapping_add(read_u64(data, 24)?);

    reject_unsupported_tables(&inventory)?;
    reject_unsupported_relocations(&inventory)?;

    map_segments(name, data, base, &headers, space)?;

    let table = SymbolTable {
        data,
        headers: &headers,
        symtab: inventory.symbols.symtab_address,
        strtab: inventory.symbols.strtab_address,
        strtab_size: inventory.symbols.strtab_size.unwrap_or(0),
        entry_size: inventory
            .symbols
            .symtab_entry_size
            .unwrap_or(SYMBOL_ENTRY_SIZE),
        remaining_name_bytes: Cell::new(data.len().saturating_mul(4)),
    };

    let mut relocations = Vec::new();
    for relocation_table in [&inventory.relocations.rela, &inventory.relocations.plt] {
        if let (Some(address), Some(size)) = (relocation_table.address, relocation_table.size) {
            let entry_size = relocation_table.entry_size.unwrap_or(RELA_ENTRY_SIZE);
            relocations.extend(read_rela_table(data, &headers, address, size, entry_size)?);
        }
    }

    let mut relocations_applied = 0u64;
    for relocation in &relocations {
        if apply_relocation(relocation, base, &table, space, resolver)? {
            relocations_applied += 1;
        }
    }

    let init_array = read_function_array(
        space,
        base,
        inventory.init_array,
        inventory.init_array_size,
        "DT_INIT_ARRAY without DT_INIT_ARRAYSZ",
    )?;
    let fini_array = read_function_array(
        space,
        base,
        inventory.fini_array,
        inventory.fini_array_size,
        "DT_FINI_ARRAY without DT_FINI_ARRAYSZ",
    )?;

    let tls_base = headers
        .iter()
        .find(|header| header.program_type == PT_TLS)
        .map(|header| base.wrapping_add(header.virtual_address));

    Ok(LoadedImage {
        name: name.to_owned(),
        base,
        entry,
        init: inventory.init.map(|init| base.wrapping_add(init)),
        fini: inventory.fini.map(|fini| base.wrapping_add(fini)),
        init_array,
        fini_array,
        tls_base,
        tls_size: inventory.tls_size.unwrap_or(0),
        tls_alignment: inventory.tls_alignment.unwrap_or(0),
        relocations_applied,
        symbols: exported_symbols(&inventory, &table, base)?,
    })
}

fn inventory(data: &[u8]) -> Result<ElfLoadInventory, LoadError> {
    if !crate::elf::has_magic(data) {
        return Err(LoadError::NotAnElf);
    }
    if data.get(ELF_CLASS_OFFSET) != Some(&ELFCLASS64) {
        return Err(LoadError::UnsupportedClass);
    }
    let inventory = crate::elf::parse_load_inventory(data)
        .map_err(|_| LoadError::Malformed("elf::parse_load_inventory rejected the image"))?;
    if inventory.class != ElfClass::Elf64 {
        return Err(LoadError::UnsupportedClass);
    }
    if inventory.machine != ElfMachine::Aarch64 {
        return Err(LoadError::UnsupportedMachine);
    }
    if inventory.endian != ElfEndian::Little {
        return Err(LoadError::Malformed("big endian AArch64 image"));
    }
    Ok(inventory)
}

fn reject_unsupported_tables(inventory: &ElfLoadInventory) -> Result<(), LoadError> {
    if inventory
        .relocations
        .rel
        .count
        .is_some_and(|count| count > 0)
    {
        crate::missing::record(
            "aarch64 DT_REL relocation table",
            "arm64::image::load_image applies DT_RELA and DT_JMPREL tables only",
        );
        return Err(LoadError::Malformed("DT_REL table in an AArch64 image"));
    }
    if inventory
        .relocations
        .plt
        .entry_size
        .is_some_and(|size| size < RELA_ENTRY_SIZE)
        && inventory
            .relocations
            .plt
            .count
            .is_some_and(|count| count > 0)
    {
        crate::missing::record(
            "aarch64 DT_PLTREL DT_REL table",
            "arm64::image::load_image applies DT_JMPREL only in DT_RELA form",
        );
        return Err(LoadError::Malformed("DT_JMPREL table in DT_REL form"));
    }
    Ok(())
}

fn reject_unsupported_relocations(inventory: &ElfLoadInventory) -> Result<(), LoadError> {
    let mut first = None;
    for entry in &inventory.relocations.counts {
        if SUPPORTED_RELOCATIONS.contains(&entry.relocation_type) {
            continue;
        }
        let label = entry
            .name
            .map_or_else(|| format!("type {}", entry.relocation_type), str::to_owned);
        crate::missing::record(
            &format!("aarch64 relocation {label}"),
            &format!(
                "arm64::image::load_image cannot apply {label} ({} entries)",
                entry.count
            ),
        );
        first.get_or_insert(LoadError::UnsupportedRelocation {
            relocation_type: entry.relocation_type,
            count: entry.count,
        });
    }
    match first {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn program_headers(data: &[u8]) -> Result<Vec<ProgramHeader>, LoadError> {
    let table = usize::try_from(read_u64(data, 32)?)
        .map_err(|_| LoadError::Malformed("program header offset overflows"))?;
    let entry_size = usize::from(read_u16(data, 54)?);
    let count = usize::from(read_u16(data, 56)?);
    if count > 0 && entry_size < PROGRAM_HEADER_SIZE {
        return Err(LoadError::Malformed("program header entry is too small"));
    }
    let mut headers = Vec::with_capacity(count);
    for index in 0..count {
        let offset = index
            .checked_mul(entry_size)
            .and_then(|offset| offset.checked_add(table))
            .ok_or(LoadError::Malformed("program header table overflows"))?;
        headers.push(ProgramHeader {
            program_type: read_u32(data, offset)?,
            flags: read_u32(data, offset + 4)?,
            offset: read_u64(data, offset + 8)?,
            virtual_address: read_u64(data, offset + 16)?,
            file_size: read_u64(data, offset + 32)?,
            memory_size: read_u64(data, offset + 40)?,
        });
    }
    Ok(headers)
}

fn map_segments(
    name: &str,
    data: &[u8],
    base: u64,
    headers: &[ProgramHeader],
    space: &mut AddressSpace,
) -> Result<(), LoadError> {
    for (index, header) in headers.iter().enumerate() {
        if header.program_type != PT_LOAD || header.memory_size == 0 {
            continue;
        }
        if header.file_size > header.memory_size {
            return Err(LoadError::Malformed("PT_LOAD p_filesz exceeds p_memsz"));
        }
        let bytes = file_range(data, header.offset, header.file_size)?;
        let address = base
            .checked_add(header.virtual_address)
            .ok_or(LoadError::Malformed("PT_LOAD address overflows"))?;
        let region_name = format!("{name}:PT_LOAD[{index}]");
        space.map(
            address,
            header.memory_size,
            Permissions::from_flags(segment_protection(header.flags)),
            &region_name,
        )?;
        let region = space
            .find_mut(address)
            .ok_or(LoadError::Malformed("mapped PT_LOAD region is missing"))?;
        region.data[..bytes.len()].copy_from_slice(bytes);
    }
    Ok(())
}

// cite: bionic linker_phdr.cpp#PFLAGS_TO_PROT
fn segment_protection(flags: u32) -> u32 {
    let mut protection = 0;
    if flags & 4 != 0 {
        protection |= 1;
    }
    if flags & 2 != 0 {
        protection |= 2;
    }
    if flags & 1 != 0 {
        protection |= 4;
    }
    protection
}

fn read_rela_table(
    data: &[u8],
    headers: &[ProgramHeader],
    address: u64,
    size: u64,
    entry_size: u64,
) -> Result<Vec<Rela>, LoadError> {
    if entry_size < RELA_ENTRY_SIZE || size % entry_size != 0 {
        return Err(LoadError::Malformed(
            "relocation table entry size is invalid",
        ));
    }
    let start = file_offset(headers, address, size)?;
    let mut relocations = Vec::new();
    for index in 0..size / entry_size {
        let offset = start + (index * entry_size) as usize;
        let info = read_u64(data, offset + 8)?;
        relocations.push(Rela {
            offset: read_u64(data, offset)?,
            symbol: (info >> 32) as u32,
            relocation_type: info as u32,
            addend: read_u64(data, offset + 16)? as i64,
        });
    }
    Ok(relocations)
}

// cite: bionic linker_relocate.cpp#process_relocation_impl, lookup_symbol
fn apply_relocation(
    relocation: &Rela,
    base: u64,
    table: &SymbolTable<'_>,
    space: &mut AddressSpace,
    resolver: &dyn SymbolResolver,
) -> Result<bool, LoadError> {
    let target = base.wrapping_add(relocation.offset);
    let value = match relocation.relocation_type {
        R_AARCH64_NONE => return Ok(false),
        R_AARCH64_TLSDESC => {
            crate::missing::record(
                "aarch64 relocation R_AARCH64_TLSDESC",
                &format!(
                    "arm64::image::load_image left the TLS descriptor at {target:#x} unwritten"
                ),
            );
            return Ok(false);
        }
        R_AARCH64_RELATIVE => base.wrapping_add_signed(relocation.addend),
        R_AARCH64_ABS64 | R_AARCH64_GLOB_DAT | R_AARCH64_JUMP_SLOT => {
            symbol_address(relocation.symbol, base, table, resolver)?
                .wrapping_add_signed(relocation.addend)
        }
        relocation_type => {
            return Err(LoadError::UnsupportedRelocation {
                relocation_type,
                count: 1,
            })
        }
    };
    write_image_u64(space, target, value)?;
    Ok(true)
}

fn symbol_address(
    index: u32,
    base: u64,
    table: &SymbolTable<'_>,
    resolver: &dyn SymbolResolver,
) -> Result<u64, LoadError> {
    if index == 0 {
        return Ok(0);
    }
    let symbol = table.symbol(index)?;
    if symbol.section != SHN_UNDEF {
        if symbol.kind() == STT_GNU_IFUNC {
            crate::missing::record(
                "aarch64 STT_GNU_IFUNC resolver call",
                &format!(
                    "arm64::image::load_image cannot run the ifunc resolver for {}",
                    symbol.name
                ),
            );
            return Err(LoadError::UnresolvedSymbol(symbol.name));
        }
        return Ok(defined_address(&symbol, base));
    }
    match resolver.resolve(&symbol.name) {
        Some(address) => Ok(address),
        None if symbol.bind() == STB_WEAK => Ok(0),
        None => Err(LoadError::UnresolvedSymbol(symbol.name)),
    }
}

fn defined_address(symbol: &Symbol, base: u64) -> u64 {
    if symbol.section == SHN_ABS {
        symbol.value
    } else {
        base.wrapping_add(symbol.value)
    }
}

fn exported_symbols(
    inventory: &ElfLoadInventory,
    table: &SymbolTable<'_>,
    base: u64,
) -> Result<Vec<(String, u64)>, LoadError> {
    if table.symtab.is_none() {
        return Ok(Vec::new());
    }
    let Some(count) = inventory.symbols.symbol_count else {
        crate::missing::record(
            "dynamic symbol count without DT_HASH or DT_GNU_HASH",
            "arm64::image::load_image cannot list exported symbols without a symbol count",
        );
        return Ok(Vec::new());
    };
    let count =
        u32::try_from(count).map_err(|_| LoadError::Malformed("dynamic symbol count overflows"))?;
    let mut symbols = Vec::new();
    for index in 1..count {
        let symbol = table.symbol(index)?;
        if symbol.section == SHN_UNDEF {
            continue;
        }
        if !matches!(symbol.bind(), STB_GLOBAL | STB_WEAK) {
            continue;
        }
        if !matches!(symbol.kind(), STT_FUNC | STT_OBJECT) {
            continue;
        }
        let address = defined_address(&symbol, base);
        symbols.push((symbol.name, address));
    }
    symbols.sort();
    Ok(symbols)
}

fn read_function_array(
    space: &AddressSpace,
    base: u64,
    address: Option<u64>,
    size: Option<u64>,
    missing_size: &'static str,
) -> Result<Vec<u64>, LoadError> {
    let Some(address) = address else {
        return Ok(Vec::new());
    };
    let size = size.ok_or(LoadError::Malformed(missing_size))?;
    if size % POINTER_SIZE != 0 {
        return Err(LoadError::Malformed(
            "function array size is not a multiple of 8",
        ));
    }
    let start = base.wrapping_add(address);
    (0..size / POINTER_SIZE)
        .map(|index| read_image_u64(space, start.wrapping_add(index * POINTER_SIZE)))
        .collect()
}

fn image_slot(space: &AddressSpace, address: u64) -> Result<usize, LoadError> {
    let region = space
        .find(address)
        .ok_or(LoadError::Malformed("address outside the mapped segments"))?;
    let offset = (address - region.base) as usize;
    if offset + POINTER_SIZE as usize > region.data.len() {
        return Err(LoadError::Malformed("pointer crosses the end of a segment"));
    }
    Ok(offset)
}

fn read_image_u64(space: &AddressSpace, address: u64) -> Result<u64, LoadError> {
    let offset = image_slot(space, address)?;
    let region = space
        .find(address)
        .ok_or(LoadError::Malformed("address outside the mapped segments"))?;
    read_u64(&region.data, offset)
}

fn write_image_u64(space: &mut AddressSpace, address: u64, value: u64) -> Result<(), LoadError> {
    let offset = image_slot(space, address)?;
    let region = space
        .find_mut(address)
        .ok_or(LoadError::Malformed("address outside the mapped segments"))?;
    region.data[offset..offset + POINTER_SIZE as usize].copy_from_slice(&value.to_le_bytes());
    Ok(())
}

fn file_offset(headers: &[ProgramHeader], address: u64, length: u64) -> Result<usize, LoadError> {
    for header in headers {
        if header.program_type != PT_LOAD || address < header.virtual_address {
            continue;
        }
        let relative = address - header.virtual_address;
        if relative >= header.file_size {
            continue;
        }
        if relative
            .checked_add(length)
            .map_or(true, |end| end > header.file_size)
        {
            return Err(LoadError::Malformed(
                "table crosses the end of PT_LOAD file bytes",
            ));
        }
        return usize::try_from(header.offset + relative)
            .map_err(|_| LoadError::Malformed("file offset overflows"));
    }
    Err(LoadError::Malformed(
        "address is not backed by PT_LOAD file bytes",
    ))
}

fn file_range(data: &[u8], offset: u64, length: u64) -> Result<&[u8], LoadError> {
    let start = usize::try_from(offset).map_err(|_| LoadError::Malformed("offset overflows"))?;
    let length = usize::try_from(length).map_err(|_| LoadError::Malformed("length overflows"))?;
    start
        .checked_add(length)
        .and_then(|end| data.get(start..end))
        .ok_or(LoadError::Malformed("segment file bytes are truncated"))
}

fn read_u16(data: &[u8], offset: usize) -> Result<u16, LoadError> {
    let bytes = file_range(data, offset as u64, 2)?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32, LoadError> {
    let bytes = file_range(data, offset as u64, 4)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_u64(data: &[u8], offset: usize) -> Result<u64, LoadError> {
    let bytes = file_range(data, offset as u64, 8)?;
    let mut buffer = [0u8; 8];
    buffer.copy_from_slice(bytes);
    Ok(u64::from_le_bytes(buffer))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitSource {
    DtInit,
    InitArray(usize),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InitRun {
    pub called: Vec<(InitSource, u64)>,
    pub skipped: Vec<(InitSource, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitFailure<E> {
    pub source: InitSource,
    pub address: u64,
    pub error: E,
    pub completed: InitRun,
}

// cite: bionic linker_soinfo.cpp#call_constructors, call_function, call_array
pub fn run_init_array<E>(
    image: &LoadedImage,
    mut call: impl FnMut(InitSource, u64) -> Result<(), E>,
) -> Result<InitRun, InitFailure<E>> {
    let mut run = InitRun::default();
    let entries = image
        .init
        .map(|address| (InitSource::DtInit, address))
        .into_iter()
        .chain(
            image
                .init_array
                .iter()
                .enumerate()
                .map(|(index, &address)| (InitSource::InitArray(index), address)),
        );
    for (source, address) in entries {
        if address == 0 || address == u64::MAX {
            run.skipped.push((source, address));
            continue;
        }
        if let Err(error) = call(source, address) {
            return Err(InitFailure {
                source,
                address,
                error,
                completed: run,
            });
        }
        run.called.push((source, address));
    }
    Ok(run)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: u64 = 0x4000_0000;
    const DYNAMIC: u64 = 176;
    const RELA: u64 = 272;
    const INIT_ARRAY: u64 = 296;
    const FILE_SIZE: u64 = 304;
    const MEMORY_SIZE: u64 = 0x200;
    const CONSTRUCTOR: u64 = 0x80;

    fn push_u16(out: &mut Vec<u8>, value: u16) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn push_u32(out: &mut Vec<u8>, value: u32) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn push_u64(out: &mut Vec<u8>, value: u64) {
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn program_header(
        out: &mut Vec<u8>,
        kind: u32,
        flags: u32,
        offset: u64,
        filesz: u64,
        memsz: u64,
    ) {
        push_u32(out, kind);
        push_u32(out, flags);
        push_u64(out, offset);
        push_u64(out, offset);
        push_u64(out, offset);
        push_u64(out, filesz);
        push_u64(out, memsz);
        push_u64(out, 8);
    }

    fn tiny_image(machine: u16, relocation_type: u32) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"\x7fELF");
        out.extend_from_slice(&[2, 1, 1, 0]);
        out.extend_from_slice(&[0; 8]);
        push_u16(&mut out, 3);
        push_u16(&mut out, machine);
        push_u32(&mut out, 1);
        push_u64(&mut out, 0);
        push_u64(&mut out, 64);
        push_u64(&mut out, 0);
        push_u32(&mut out, 0);
        push_u16(&mut out, 64);
        push_u16(&mut out, 56);
        push_u16(&mut out, 2);
        push_u16(&mut out, 64);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        assert_eq!(out.len(), 64);

        program_header(&mut out, 1, 6, 0, FILE_SIZE, MEMORY_SIZE);
        program_header(&mut out, 2, 6, DYNAMIC, RELA - DYNAMIC, RELA - DYNAMIC);
        assert_eq!(out.len() as u64, DYNAMIC);

        for (tag, value) in [
            (7u64, RELA),
            (8, 24),
            (9, 24),
            (25, INIT_ARRAY),
            (27, 8),
            (0, 0),
        ] {
            push_u64(&mut out, tag);
            push_u64(&mut out, value);
        }
        assert_eq!(out.len() as u64, RELA);

        push_u64(&mut out, INIT_ARRAY);
        push_u64(&mut out, u64::from(relocation_type));
        push_u64(&mut out, CONSTRUCTOR);
        assert_eq!(out.len() as u64, INIT_ARRAY);

        push_u64(&mut out, CONSTRUCTOR);
        assert_eq!(out.len() as u64, FILE_SIZE);
        out
    }

    #[test]
    fn hand_built_image_maps_pt_load_with_elf_p_flags_rw_as_read_write() {
        let data = tiny_image(183, R_AARCH64_RELATIVE);
        let mut space = AddressSpace::new();
        load_image("tiny.so", &data, BASE, &mut space, &NoSymbols).unwrap();
        let region = space.find(BASE).unwrap();
        assert_eq!(region.base, BASE);
        assert_eq!(region.size(), MEMORY_SIZE);
        assert_eq!(region.permissions, Permissions::READ_WRITE);
        assert_eq!(region.name, "tiny.so:PT_LOAD[0]");
        assert_eq!(&region.data[..4], b"\x7fELF");
        assert!(region.data[FILE_SIZE as usize..]
            .iter()
            .all(|&byte| byte == 0));
    }

    #[test]
    fn hand_built_image_relative_relocation_writes_base_plus_addend_per_bionic_linker_relocate() {
        let data = tiny_image(183, R_AARCH64_RELATIVE);
        let mut space = AddressSpace::new();
        let image = load_image("tiny.so", &data, BASE, &mut space, &NoSymbols).unwrap();
        assert_eq!(space.read_u64(BASE + INIT_ARRAY), Ok(BASE + CONSTRUCTOR));
        assert_eq!(image.relocations_applied, 1);
    }

    #[test]
    fn hand_built_image_init_array_holds_the_relocated_dt_init_array_entry() {
        let data = tiny_image(183, R_AARCH64_RELATIVE);
        let mut space = AddressSpace::new();
        let image = load_image("tiny.so", &data, BASE, &mut space, &NoSymbols).unwrap();
        assert_eq!(image.init_array, vec![BASE + CONSTRUCTOR]);
        assert_eq!(image.init, None);
        assert!(image.fini_array.is_empty());
        assert_eq!(image.tls_base, None);
        assert!(image.symbols.is_empty());
    }

    #[test]
    fn hand_built_image_with_elf_em_x86_64_is_rejected_as_unsupported_machine() {
        let data = tiny_image(62, R_AARCH64_RELATIVE);
        let mut space = AddressSpace::new();
        assert_eq!(
            load_image("tiny.so", &data, BASE, &mut space, &NoSymbols),
            Err(LoadError::UnsupportedMachine)
        );
        assert!(space.regions().is_empty());
    }

    #[test]
    fn hand_built_image_with_r_aarch64_prel64_reports_the_inventory_count_of_one() {
        let data = tiny_image(183, 260);
        let mut space = AddressSpace::new();
        assert_eq!(
            load_image("tiny.so", &data, BASE, &mut space, &NoSymbols),
            Err(LoadError::UnsupportedRelocation {
                relocation_type: 260,
                count: 1
            })
        );
    }

    #[test]
    fn bytes_without_the_elf_common_h_elfmag_magic_are_rejected_as_not_an_elf() {
        let mut space = AddressSpace::new();
        assert_eq!(
            load_image("tiny.so", b"not an elf", BASE, &mut space, &NoSymbols),
            Err(LoadError::NotAnElf)
        );
    }

    #[test]
    fn run_init_array_follows_bionic_call_constructors_order_and_reports_skipped_sentinels() {
        let image = LoadedImage {
            name: "tiny.so".to_owned(),
            base: BASE,
            entry: BASE,
            init: Some(BASE + 0x10),
            fini: None,
            init_array: vec![BASE + 0x20, 0, u64::MAX, BASE + 0x30],
            fini_array: Vec::new(),
            tls_base: None,
            tls_size: 0,
            tls_alignment: 0,
            relocations_applied: 0,
            symbols: Vec::new(),
        };
        let mut seen = Vec::new();
        let run = run_init_array(&image, |_, address| {
            seen.push(address);
            Ok::<(), ()>(())
        })
        .unwrap();
        assert_eq!(seen, vec![BASE + 0x10, BASE + 0x20, BASE + 0x30]);
        assert_eq!(
            run.skipped,
            vec![
                (InitSource::InitArray(1), 0),
                (InitSource::InitArray(2), u64::MAX)
            ]
        );
    }
}
