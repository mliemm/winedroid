use std::collections::BTreeMap;
use std::fmt;

const UNKNOWN_WORD_SAMPLE: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InstructionGroup {
    DataProcessingImmediate,
    DataProcessingRegister,
    LoadAndStore,
    BranchAndException,
    System,
    SimdAndFloatingPoint,
    Unknown,
}

impl InstructionGroup {
    pub fn name(self) -> &'static str {
        match self {
            Self::DataProcessingImmediate => "data processing immediate",
            Self::DataProcessingRegister => "data processing register",
            Self::LoadAndStore => "load and store",
            Self::BranchAndException => "branch and exception",
            Self::System => "system",
            Self::SimdAndFloatingPoint => "SIMD and floating point",
            Self::Unknown => "unknown",
        }
    }
}

impl fmt::Display for InstructionGroup {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Classification {
    pub group: InstructionGroup,
    pub family: Option<&'static str>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstructionHistogram {
    pub total: u64,
    pub trailing_bytes: usize,
    pub groups: BTreeMap<InstructionGroup, u64>,
    pub families: BTreeMap<&'static str, u64>,
    pub first_unknown_words: Vec<u32>,
}

impl InstructionHistogram {
    pub fn group_count(&self, group: InstructionGroup) -> u64 {
        self.groups.get(&group).copied().unwrap_or(0)
    }

    pub fn family_count(&self, family: &str) -> u64 {
        self.families.get(family).copied().unwrap_or(0)
    }

    pub fn unknown_count(&self) -> u64 {
        self.group_count(InstructionGroup::Unknown)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TopLevel {
    Reserved,
    Sme,
    Sve,
    Unallocated,
    DataProcessingImmediate,
    BranchExceptionSystem,
    DataProcessingRegister,
    SimdAndFloatingPoint,
    LoadAndStore,
}

fn top_level(word: u32) -> TopLevel {
    let op1 = (word >> 25) & 0xF;
    match op1 {
        0b0000 if word >> 31 == 0 => TopLevel::Reserved,
        0b0000 => TopLevel::Sme,
        0b0010 => TopLevel::Sve,
        0b0001 | 0b0011 => TopLevel::Unallocated,
        0b1000 | 0b1001 => TopLevel::DataProcessingImmediate,
        0b1010 | 0b1011 => TopLevel::BranchExceptionSystem,
        0b0101 | 0b1101 => TopLevel::DataProcessingRegister,
        0b0111 | 0b1111 => TopLevel::SimdAndFloatingPoint,
        0b0100 | 0b0110 | 0b1100 | 0b1110 => TopLevel::LoadAndStore,
        _ => TopLevel::Unallocated,
    }
}

pub fn classify(word: u32) -> Classification {
    match top_level(word) {
        TopLevel::DataProcessingImmediate => classify_family(
            InstructionGroup::DataProcessingImmediate,
            DATA_PROCESSING_IMMEDIATE_ROWS,
            word,
        ),
        TopLevel::DataProcessingRegister => classify_family(
            InstructionGroup::DataProcessingRegister,
            DATA_PROCESSING_REGISTER_ROWS,
            word,
        ),
        TopLevel::LoadAndStore => {
            classify_family(InstructionGroup::LoadAndStore, LOAD_STORE_ROWS, word)
        }
        TopLevel::BranchExceptionSystem => classify_control(word),
        TopLevel::SimdAndFloatingPoint => classify_family(
            InstructionGroup::SimdAndFloatingPoint,
            SIMD_AND_FLOATING_POINT_ROWS,
            word,
        ),
        TopLevel::Reserved => unknown("Reserved"),
        TopLevel::Sme => unknown("SME encodings"),
        TopLevel::Sve => unknown("SVE encodings"),
        TopLevel::Unallocated => unknown("UNALLOCATED"),
    }
}

fn unknown(family: &'static str) -> Classification {
    Classification {
        group: InstructionGroup::Unknown,
        family: Some(family),
    }
}

fn classify_family(group: InstructionGroup, rows: &[DecodeRow], word: u32) -> Classification {
    match decode(rows, word) {
        Some("UNALLOCATED") => unknown("UNALLOCATED"),
        Some(family) => Classification {
            group,
            family: Some(family),
        },
        None => Classification {
            group: InstructionGroup::Unknown,
            family: None,
        },
    }
}

// cite: art disassembler_arm64.cc#VisitUnconditionalBranchInstr
fn classify_control(word: u32) -> Classification {
    let Some(family) = decode(CONTROL_ROWS, word) else {
        return Classification {
            group: InstructionGroup::Unknown,
            family: None,
        };
    };
    let group = match family {
        "UNALLOCATED" => InstructionGroup::Unknown,
        "System instructions with register argument"
        | "Hints"
        | "Barriers"
        | "PSTATE"
        | "System instructions"
        | "System register move"
        | "System pair instructions"
        | "System register pair move" => InstructionGroup::System,
        _ => InstructionGroup::BranchAndException,
    };
    Classification {
        group,
        family: Some(family),
    }
}

#[derive(Debug, Clone, Copy)]
struct DecodeRow {
    mask: u32,
    value: u32,
    name: &'static str,
}

const fn row(name: &'static str, pattern: &str) -> DecodeRow {
    assert!(pattern.len() == 32);
    let bytes = pattern.as_bytes();
    let mut mask = 0u32;
    let mut value = 0u32;
    let mut index = 0;
    while index < bytes.len() {
        mask <<= 1;
        value <<= 1;
        if bytes[index] == b'0' {
            mask |= 1;
        } else if bytes[index] == b'1' {
            mask |= 1;
            value |= 1;
        }
        index += 1;
    }
    DecodeRow { mask, value, name }
}

fn decode(rows: &[DecodeRow], word: u32) -> Option<&'static str> {
    rows.iter()
        .find(|row| word & row.mask == row.value)
        .map(|row| row.name)
}

#[rustfmt::skip]
const DATA_PROCESSING_IMMEDIATE_ROWS: &[DecodeRow] = &[
    row("Data-processing (1 source immediate)", concat!("x", "11", "1", "0", "0", "111x", "xxxxxxxxxxxxxxxxxxxxxx")),
    row("PC-rel. addressing", concat!("x", "xx", "1", "0", "0", "00xx", "xxxxxxxxxxxxxxxxxxxxxx")),
    row("Add/subtract (immediate)", concat!("x", "xx", "1", "0", "0", "010x", "xxxxxxxxxxxxxxxxxxxxxx")),
    row("Add/subtract (immediate, with tags)", concat!("x", "xx", "1", "0", "0", "0110", "xxxxxxxxxxxxxxxxxxxxxx")),
    row("Min/max (immediate)", concat!("x", "xx", "1", "0", "0", "0111", "xxxxxxxxxxxxxxxxxxxxxx")),
    row("Logical (immediate)", concat!("x", "xx", "1", "0", "0", "100x", "xxxxxxxxxxxxxxxxxxxxxx")),
    row("Move wide (immediate)", concat!("x", "xx", "1", "0", "0", "101x", "xxxxxxxxxxxxxxxxxxxxxx")),
    row("Bitfield", concat!("x", "xx", "1", "0", "0", "110x", "xxxxxxxxxxxxxxxxxxxxxx")),
    row("Extract", concat!("x", "xx", "1", "0", "0", "111x", "xxxxxxxxxxxxxxxxxxxxxx")),
];

#[rustfmt::skip]
const DATA_PROCESSING_REGISTER_ROWS: &[DecodeRow] = &[
    row("Data-processing (2 source)", concat!("x", "0", "x", "1", "1", "0", "1", "0110", "xxxxx", "xxxxxx", "xxxxxxxxxx")),
    row("Data-processing (1 source)", concat!("x", "1", "x", "1", "1", "0", "1", "0110", "xxxxx", "xxxxxx", "xxxxxxxxxx")),
    row("Logical (shifted register)", concat!("x", "x", "x", "0", "1", "0", "1", "0xxx", "xxxxx", "xxxxxx", "xxxxxxxxxx")),
    row("Add/subtract (shifted register)", concat!("x", "x", "x", "0", "1", "0", "1", "1xx0", "xxxxx", "xxxxxx", "xxxxxxxxxx")),
    row("Add/subtract (extended register)", concat!("x", "x", "x", "0", "1", "0", "1", "1xx1", "xxxxx", "xxxxxx", "xxxxxxxxxx")),
    row("Add/subtract (with carry)", concat!("x", "x", "x", "1", "1", "0", "1", "0000", "xxxxx", "000000", "xxxxxxxxxx")),
    row("Add/subtract (checked pointer)", concat!("x", "x", "x", "1", "1", "0", "1", "0000", "xxxxx", "001xxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("x", "x", "x", "1", "1", "0", "1", "0000", "xxxxx", "011xxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("x", "x", "x", "1", "1", "0", "1", "0000", "xxxxx", "100000", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("x", "x", "x", "1", "1", "0", "1", "0000", "xxxxx", "1x1xxx", "xxxxxxxxxx")),
    row("Rotate right into flags", concat!("x", "x", "x", "1", "1", "0", "1", "0000", "xxxxx", "x00001", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("x", "x", "x", "1", "1", "0", "1", "0000", "xxxxx", "x0010x", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("x", "x", "x", "1", "1", "0", "1", "0000", "xxxxx", "x10x0x", "xxxxxxxxxx")),
    row("Evaluate into flags", concat!("x", "x", "x", "1", "1", "0", "1", "0000", "xxxxx", "xx0010", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("x", "x", "x", "1", "1", "0", "1", "0000", "xxxxx", "xx0011", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("x", "x", "x", "1", "1", "0", "1", "0000", "xxxxx", "xx011x", "xxxxxxxxxx")),
    row("Conditional compare (register)", concat!("x", "x", "x", "1", "1", "0", "1", "0010", "xxxxx", "xxxx0x", "xxxxxxxxxx")),
    row("Conditional compare (immediate)", concat!("x", "x", "x", "1", "1", "0", "1", "0010", "xxxxx", "xxxx1x", "xxxxxxxxxx")),
    row("Conditional select", concat!("x", "x", "x", "1", "1", "0", "1", "0100", "xxxxx", "xxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("x", "x", "x", "1", "1", "0", "1", "0xx1", "xxxxx", "xxxxxx", "xxxxxxxxxx")),
    row("Data-processing (3 source)", concat!("x", "x", "x", "1", "1", "0", "1", "1xxx", "xxxxx", "xxxxxx", "xxxxxxxxxx")),
];

// cite: art disassembler_arm64.cc#VisitUnconditionalBranchInstr
#[rustfmt::skip]
const CONTROL_ROWS: &[DecodeRow] = &[
    row("Conditional branch (immediate)", concat!("010", "1", "0", "1", "00xxxxxxxxxxxx", "xxxxxxx", "xxxxx")),
    row("Miscellaneous branch (immediate)", concat!("010", "1", "0", "1", "01xxxxxxxxxxxx", "xxxxxxx", "xxxxx")),
    row("Compare bytes/halfwords in registers and branch", concat!("011", "1", "0", "1", "00xxxxxxxx1xxx", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("01x", "1", "0", "1", "1xxxxxxxxxxxxx", "xxxxxxx", "xxxxx")),
    row("Exception generation", concat!("110", "1", "0", "1", "00xxxxxxxxxxxx", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("110", "1", "0", "1", "010000000x00xx", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("110", "1", "0", "1", "010000001000xx", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("110", "1", "0", "1", "01000000110000", "xxxxxxx", "xxxxx")),
    row("System instructions with register argument", concat!("110", "1", "0", "1", "01000000110001", "xxxxxxx", "xxxxx")),
    row("Hints", concat!("110", "1", "0", "1", "01000000110010", "xxxxxxx", "11111")),
    row("UNALLOCATED", concat!("110", "1", "0", "1", "01000000110010", "xxxxxxx", "xxxxx")),
    row("Barriers", concat!("110", "1", "0", "1", "01000000110011", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("110", "1", "0", "1", "01000001xx00xx", "xxxxxxx", "xxxxx")),
    row("PSTATE", concat!("110", "1", "0", "1", "0100000xxx0100", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("110", "1", "0", "1", "0100000xxx0101", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("110", "1", "0", "1", "0100000xxx011x", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("110", "1", "0", "1", "0100000xxx1xxx", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("110", "1", "0", "1", "0100100xxxxxxx", "xxxxxxx", "xxxxx")),
    row("System instructions", concat!("110", "1", "0", "1", "0100x01xxxxxxx", "xxxxxxx", "xxxxx")),
    row("System register move", concat!("110", "1", "0", "1", "0100x1xxxxxxxx", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("110", "1", "0", "1", "0101x00xxxxxxx", "xxxxxxx", "xxxxx")),
    row("System pair instructions", concat!("110", "1", "0", "1", "0101x01xxxxxxx", "xxxxxxx", "xxxxx")),
    row("System register pair move", concat!("110", "1", "0", "1", "0101x1xxxxxxxx", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("110", "1", "0", "1", "011xxxxxxxxxxx", "xxxxxxx", "xxxxx")),
    row("Unconditional branch (register)", concat!("110", "1", "0", "1", "1xxxxxxxxxxxxx", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("111", "1", "0", "1", "00xxxxxxxx1xxx", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("111", "1", "0", "1", "1xxxxxxxxxxxxx", "xxxxxxx", "xxxxx")),
    row("Unconditional branch (immediate)", concat!("x00", "1", "0", "1", "xxxxxxxxxxxxxx", "xxxxxxx", "xxxxx")),
    row("Compare and branch (immediate)", concat!("x01", "1", "0", "1", "0xxxxxxxxxxxxx", "xxxxxxx", "xxxxx")),
    row("Test and branch (immediate)", concat!("x01", "1", "0", "1", "1xxxxxxxxxxxxx", "xxxxxxx", "xxxxx")),
    row("Compare registers and branch", concat!("x11", "1", "0", "1", "00xxxxxxxx00xx", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("x11", "1", "0", "1", "00xxxxxxxx01xx", "xxxxxxx", "xxxxx")),
    row("Compare register with immediate and branch", concat!("x11", "1", "0", "1", "01xxxxxxxxx0xx", "xxxxxxx", "xxxxx")),
    row("UNALLOCATED", concat!("x11", "1", "0", "1", "01xxxxxxxxx1xx", "xxxxxxx", "xxxxx")),
];

// cite: art disassembler_arm64.cc#VisitLoadStoreUnsignedOffsetInstr
#[rustfmt::skip]
const LOAD_STORE_ROWS: &[DecodeRow] = &[
    row("UNALLOCATED", concat!("0000", "1", "0", "0", "1xx1xxxxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0001", "1", "1", "0", "1xx1xxxxxxxxxxx", "xxxxxxxxxx")),
    row("Compare and swap pair", concat!("0x00", "1", "0", "0", "00x1xxxxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x00", "1", "0", "0", "10x0xxxxxxxxxxx", "xxxxxxxxxx")),
    row("Compare and swap pair (unprivileged)", concat!("0x00", "1", "0", "0", "11x0xxxxxxxxxxx", "xxxxxxxxxx")),
    row("Advanced SIMD load/store multiple structures", concat!("0x00", "1", "1", "0", "00x000000xxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x00", "1", "1", "0", "00x000001xxxxxx", "xxxxxxxxxx")),
    row("Advanced SIMD load/store multiple structures (post-indexed)", concat!("0x00", "1", "1", "0", "01x0xxxxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x00", "1", "1", "0", "0xx1xxxxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x00", "1", "1", "0", "10x10001xxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x00", "1", "1", "0", "10x1001xxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x00", "1", "1", "0", "10x101xxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x00", "1", "1", "0", "10x11xxxxxxxxxx", "xxxxxxxxxx")),
    row("Advanced SIMD load/store single structure", concat!("0x00", "1", "1", "0", "10xx0000xxxxxxx", "xxxxxxxxxx")),
    row("Advanced SIMD load/store single structure (post-indexed)", concat!("0x00", "1", "1", "0", "11xxxxxxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x00", "1", "1", "0", "x0x00001xxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x00", "1", "1", "0", "x0x0001xxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x00", "1", "1", "0", "x0x001xxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x00", "1", "1", "0", "x0x01xxxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x01", "1", "0", "0", "1xx0xxxxxxxxx11", "xxxxxxxxxx")),
    row("RCW compare and swap", concat!("0x01", "1", "0", "0", "1xx1xxxxx000010", "xxxxxxxxxx")),
    row("RCW compare and swap pair", concat!("0x01", "1", "0", "0", "1xx1xxxxx000011", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x01", "1", "0", "0", "1xx1xxxxx00011x", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x01", "1", "0", "0", "1xx1xxxxx001x1x", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x01", "1", "0", "0", "1xx1xxxxx01xx1x", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0x01", "1", "0", "0", "1xx1xxxxx1xxx1x", "xxxxxxxxxx")),
    row("128-bit atomic memory operations", concat!("0x01", "1", "0", "0", "1xx1xxxxxxxxx00", "xxxxxxxxxx")),
    row("Atomic memory operations (unprivileged)", concat!("0x01", "1", "0", "0", "1xx1xxxxxxxxx01", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1001", "1", "0", "0", "1xx0xxxxxxxxx11", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1001", "1", "1", "0", "1xx1xxxxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("100x", "1", "0", "0", "1xx1xxxxxxxxxxx", "xxxxxxxxxx")),
    row("GCS load/store", concat!("1101", "1", "0", "0", "1000111110xxx11", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1101", "1", "0", "0", "1100111110xxx11", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1101", "1", "0", "0", "1x000xxxxxxxx11", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1101", "1", "0", "0", "1x0010xxxxxxx11", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1101", "1", "0", "0", "1x00110xxxxxx11", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1101", "1", "0", "0", "1x001110xxxxx11", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1101", "1", "0", "0", "1x0011110xxxx11", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1101", "1", "0", "0", "1x00111111xxx11", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1101", "1", "0", "0", "1x10xxxxxxxxx11", "xxxxxxxxxx")),
    row("Load/store memory tags", concat!("1101", "1", "0", "0", "1xx1xxxxxxxxxxx", "xxxxxxxxxx")),
    row("Load/store exclusive pair", concat!("1x00", "1", "0", "0", "00x1xxxxxxxxxxx", "xxxxxxxxxx")),
    row("Load/store exclusive register (unprivileged)", concat!("1x00", "1", "0", "0", "10x0xxxxxxxxxxx", "xxxxxxxxxx")),
    row("Compare and swap (unprivileged)", concat!("1x00", "1", "0", "0", "11x0xxxxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1x00", "1", "1", "0", "xxxxxxxxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("x100", "1", "0", "0", "1xx1xxxxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("x101", "1", "1", "0", "1xx1xxxxxxxxxxx", "xxxxxxxxxx")),
    row("Load/store exclusive register", concat!("xx00", "1", "0", "0", "00x0xxxxxxxxxxx", "xxxxxxxxxx")),
    row("Load/store ordered", concat!("xx00", "1", "0", "0", "01x0xxxxxxxxxxx", "xxxxxxxxxx")),
    row("Compare and swap", concat!("xx00", "1", "0", "0", "01x1xxxxxxxxxxx", "xxxxxxxxxx")),
    row("Load/store ordered register pair", concat!("xx01", "1", "0", "0", "10x0xxxxxxxxx10", "xxxxxxxxxx")),
    row("Load/store ordered (writeback)", concat!("xx01", "1", "0", "0", "11x000000000010", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("xx01", "1", "0", "0", "11x000000000110", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("xx01", "1", "0", "0", "11x000000001x10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("xx01", "1", "0", "0", "11x00000001xx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("xx01", "1", "0", "0", "11x0000001xxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("xx01", "1", "0", "0", "11x000001xxxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("xx01", "1", "0", "0", "11x00001xxxxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("xx01", "1", "0", "0", "11x0001xxxxxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("xx01", "1", "0", "0", "11x001xxxxxxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("xx01", "1", "0", "0", "11x01xxxxxxxx10", "xxxxxxxxxx")),
    row("Load/store ordered (unscaled immediate)", concat!("xx01", "1", "0", "0", "1xx0xxxxxxxxx00", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("xx01", "1", "1", "0", "1xx0xxxxxxxxx00", "xxxxxxxxxx")),
    row("Load/store ordered (SIMD&FP)", concat!("xx01", "1", "1", "0", "1xx0xxxxxxxxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("xx01", "1", "1", "0", "1xx0xxxxxxxxx11", "xxxxxxxxxx")),
    row("Load register (literal)", concat!("xx01", "1", "x", "0", "0xxxxxxxxxxxxxx", "xxxxxxxxxx")),
    row("Memory Copy and Memory Set", concat!("xx01", "1", "x", "0", "1xx0xxxxxxxxx01", "xxxxxxxxxx")),
    row("Load/store no-allocate pair (offset)", concat!("xx10", "1", "x", "0", "00xxxxxxxxxxxxx", "xxxxxxxxxx")),
    row("Load/store register pair (post-indexed)", concat!("xx10", "1", "x", "0", "01xxxxxxxxxxxxx", "xxxxxxxxxx")),
    row("Load/store register pair (offset)", concat!("xx10", "1", "x", "0", "10xxxxxxxxxxxxx", "xxxxxxxxxx")),
    row("Load/store register pair (pre-indexed)", concat!("xx10", "1", "x", "0", "11xxxxxxxxxxxxx", "xxxxxxxxxx")),
    row("Load/store register (unscaled immediate)", concat!("xx11", "1", "x", "0", "0xx0xxxxxxxxx00", "xxxxxxxxxx")),
    row("Load/store register (immediate post-indexed)", concat!("xx11", "1", "x", "0", "0xx0xxxxxxxxx01", "xxxxxxxxxx")),
    row("Load/store register (unprivileged)", concat!("xx11", "1", "x", "0", "0xx0xxxxxxxxx10", "xxxxxxxxxx")),
    row("Load/store register (immediate pre-indexed)", concat!("xx11", "1", "x", "0", "0xx0xxxxxxxxx11", "xxxxxxxxxx")),
    row("Atomic memory operations", concat!("xx11", "1", "x", "0", "0xx1xxxxxxxxx00", "xxxxxxxxxx")),
    row("Load/store register (register offset)", concat!("xx11", "1", "x", "0", "0xx1xxxxxxxxx10", "xxxxxxxxxx")),
    row("Load/store register (pac)", concat!("xx11", "1", "x", "0", "0xx1xxxxxxxxxx1", "xxxxxxxxxx")),
    row("Load/store register (unsigned immediate)", concat!("xx11", "1", "x", "0", "1xxxxxxxxxxxxxx", "xxxxxxxxxx")),
];

#[rustfmt::skip]
const SIMD_AND_FLOATING_POINT_ROWS: &[DecodeRow] = &[
    row("UNALLOCATED", concat!("00x0", "1", "1", "1", "0x", "x101", "00xxxxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("00x0", "1", "1", "1", "11", "xxxx", "xxxxxxxx1", "xxxxxxxxxx")),
    row("Cryptographic AES", concat!("0100", "1", "1", "1", "0x", "x101", "00xxxxx10", "xxxxxxxxxx")),
    row("Cryptographic three-register SHA", concat!("0101", "1", "1", "1", "0x", "x0xx", "xxx0xxx00", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0101", "1", "1", "1", "0x", "x0xx", "xxx0xxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0101", "1", "1", "1", "0x", "x0xx", "xxx1xxxx0", "xxxxxxxxxx")),
    row("Cryptographic two-register SHA", concat!("0101", "1", "1", "1", "0x", "x101", "00xxxxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0111", "1", "1", "1", "0x", "x0xx", "xxxxxxxx0", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("011x", "1", "1", "1", "0x", "x101", "00xxxxx10", "xxxxxxxxxx")),
    row("Advanced SIMD scalar copy", concat!("01x1", "1", "1", "1", "00", "00xx", "xxx0xxxx1", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("01x1", "1", "1", "1", "01", "00xx", "xxx0xxxx1", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("01x1", "1", "1", "1", "0x", "0111", "00xxxxx10", "xxxxxxxxxx")),
    row("Advanced SIMD scalar three same FP16", concat!("01x1", "1", "1", "1", "0x", "10xx", "xxx00xxx1", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("01x1", "1", "1", "1", "0x", "10xx", "xxx01xxx1", "xxxxxxxxxx")),
    row("Advanced SIMD scalar two-register miscellaneous FP16", concat!("01x1", "1", "1", "1", "0x", "1111", "00xxxxx10", "xxxxxxxxxx")),
    row("Advanced SIMD scalar three same extra", concat!("01x1", "1", "1", "1", "0x", "x0xx", "xxx1xxxx1", "xxxxxxxxxx")),
    row("Advanced SIMD scalar two-register miscellaneous", concat!("01x1", "1", "1", "1", "0x", "x100", "00xxxxx10", "xxxxxxxxxx")),
    row("Advanced SIMD scalar pairwise", concat!("01x1", "1", "1", "1", "0x", "x110", "00xxxxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("01x1", "1", "1", "1", "0x", "x1xx", "01xxxxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("01x1", "1", "1", "1", "0x", "x1xx", "1xxxxxx10", "xxxxxxxxxx")),
    row("Advanced SIMD scalar three different", concat!("01x1", "1", "1", "1", "0x", "x1xx", "xxxxxxx00", "xxxxxxxxxx")),
    row("Advanced SIMD scalar three same", concat!("01x1", "1", "1", "1", "0x", "x1xx", "xxxxxxxx1", "xxxxxxxxxx")),
    row("Advanced SIMD scalar shift by immediate", concat!("01x1", "1", "1", "1", "10", "xxxx", "xxxxxxxx1", "xxxxxxxxxx")),
    row("Advanced SIMD scalar x indexed element", concat!("01x1", "1", "1", "1", "1x", "xxxx", "xxxxxxxx0", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("01xx", "1", "1", "1", "11", "xxxx", "xxxxxxxx1", "xxxxxxxxxx")),
    row("Advanced SIMD table lookup", concat!("0x00", "1", "1", "1", "0x", "x0xx", "xxx0xxx00", "xxxxxxxxxx")),
    row("Advanced SIMD permute", concat!("0x00", "1", "1", "1", "0x", "x0xx", "xxx0xxx10", "xxxxxxxxxx")),
    row("Advanced SIMD extract", concat!("0x10", "1", "1", "1", "0x", "x0xx", "xxx0xxxx0", "xxxxxxxxxx")),
    row("Advanced SIMD copy", concat!("0xx0", "1", "1", "1", "00", "00xx", "xxx0xxxx1", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0xx0", "1", "1", "1", "01", "00xx", "xxx0xxxx1", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0xx0", "1", "1", "1", "0x", "0111", "00xxxxx10", "xxxxxxxxxx")),
    row("Advanced SIMD three same (FP16)", concat!("0xx0", "1", "1", "1", "0x", "10xx", "xxx00xxx1", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0xx0", "1", "1", "1", "0x", "10xx", "xxx01xxx1", "xxxxxxxxxx")),
    row("Advanced SIMD two-register miscellaneous (FP16)", concat!("0xx0", "1", "1", "1", "0x", "1111", "00xxxxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0xx0", "1", "1", "1", "0x", "x0xx", "xxx1xxxx0", "xxxxxxxxxx")),
    row("Advanced SIMD three-register extension", concat!("0xx0", "1", "1", "1", "0x", "x0xx", "xxx1xxxx1", "xxxxxxxxxx")),
    row("Advanced SIMD two-register miscellaneous", concat!("0xx0", "1", "1", "1", "0x", "x100", "00xxxxx10", "xxxxxxxxxx")),
    row("Advanced SIMD across lanes", concat!("0xx0", "1", "1", "1", "0x", "x110", "00xxxxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0xx0", "1", "1", "1", "0x", "x1xx", "01xxxxx10", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("0xx0", "1", "1", "1", "0x", "x1xx", "1xxxxxx10", "xxxxxxxxxx")),
    row("Advanced SIMD three different", concat!("0xx0", "1", "1", "1", "0x", "x1xx", "xxxxxxx00", "xxxxxxxxxx")),
    row("Advanced SIMD three same", concat!("0xx0", "1", "1", "1", "0x", "x1xx", "xxxxxxxx1", "xxxxxxxxxx")),
    row("Advanced SIMD modified immediate", concat!("0xx0", "1", "1", "1", "10", "0000", "xxxxxxxx1", "xxxxxxxxxx")),
    row("Advanced SIMD shift by immediate", concat!("0xx0", "1", "1", "1", "10", "xxxx", "xxxxxxxx1", "xxxxxxxxxx")),
    row("Advanced SIMD vector x indexed element", concat!("0xx0", "1", "1", "1", "1x", "xxxx", "xxxxxxxx0", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("10x0", "1", "1", "1", "xx", "xxxx", "xxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1100", "1", "1", "1", "00", "0xxx", "xxx1xxxxx", "xxxxxxxxxx")),
    row("Cryptographic three-register, imm2", concat!("1100", "1", "1", "1", "00", "10xx", "xxx10xxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1100", "1", "1", "1", "00", "10xx", "xxx11xxxx", "xxxxxxxxxx")),
    row("Cryptographic three-register SHA 512", concat!("1100", "1", "1", "1", "00", "11xx", "xxx1x00xx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1100", "1", "1", "1", "00", "11xx", "xxx1x01xx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1100", "1", "1", "1", "00", "11xx", "xxx1x1xxx", "xxxxxxxxxx")),
    row("Cryptographic four-register", concat!("1100", "1", "1", "1", "00", "xxxx", "xxx0xxxxx", "xxxxxxxxxx")),
    row("XAR", concat!("1100", "1", "1", "1", "01", "00xx", "xxxxxxxxx", "xxxxxxxxxx")),
    row("Cryptographic two-register SHA 512", concat!("1100", "1", "1", "1", "01", "1000", "0001000xx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1100", "1", "1", "1", "01", "1000", "xxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1100", "1", "1", "1", "01", "1001", "xxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1100", "1", "1", "1", "01", "101x", "xxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1100", "1", "1", "1", "01", "x1xx", "xxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1100", "1", "1", "1", "1x", "xxxx", "xxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("1110", "1", "1", "1", "xx", "xxxx", "xxxxxxxxx", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("11x1", "1", "1", "1", "xx", "xxxx", "xxxxxxxxx", "xxxxxxxxxx")),
    row("Conversion between floating-point and fixed-point", concat!("x0x1", "1", "1", "1", "0x", "x0xx", "xxxxxxxxx", "xxxxxxxxxx")),
    row("Conversion between floating-point and integer", concat!("x0x1", "1", "1", "1", "0x", "x1xx", "xxx000000", "xxxxxxxxxx")),
    row("UNALLOCATED", concat!("x0x1", "1", "1", "1", "0x", "x1xx", "xxx100000", "xxxxxxxxxx")),
    row("Floating-point data-processing (1 source)", concat!("x0x1", "1", "1", "1", "0x", "x1xx", "xxxx10000", "xxxxxxxxxx")),
    row("Floating-point compare", concat!("x0x1", "1", "1", "1", "0x", "x1xx", "xxxxx1000", "xxxxxxxxxx")),
    row("Floating-point immediate", concat!("x0x1", "1", "1", "1", "0x", "x1xx", "xxxxxx100", "xxxxxxxxxx")),
    row("Floating-point conditional compare", concat!("x0x1", "1", "1", "1", "0x", "x1xx", "xxxxxxx01", "xxxxxxxxxx")),
    row("Floating-point data-processing (2 source)", concat!("x0x1", "1", "1", "1", "0x", "x1xx", "xxxxxxx10", "xxxxxxxxxx")),
    row("Floating-point conditional select", concat!("x0x1", "1", "1", "1", "0x", "x1xx", "xxxxxxx11", "xxxxxxxxxx")),
    row("Floating-point data-processing (3 source)", concat!("x0x1", "1", "1", "1", "1x", "xxxx", "xxxxxxxxx", "xxxxxxxxxx")),
];

pub fn histogram(bytes: &[u8]) -> InstructionHistogram {
    let mut histogram = InstructionHistogram {
        trailing_bytes: bytes.len() % 4,
        ..InstructionHistogram::default()
    };
    for chunk in bytes.chunks_exact(4) {
        let word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let classification = classify(word);
        histogram.total += 1;
        *histogram.groups.entry(classification.group).or_insert(0) += 1;
        if let Some(family) = classification.family {
            *histogram.families.entry(family).or_insert(0) += 1;
        }
        if classification.group == InstructionGroup::Unknown
            && histogram.first_unknown_words.len() < UNKNOWN_WORD_SAMPLE
        {
            histogram.first_unknown_words.push(word);
        }
    }
    if histogram.unknown_count() > 0 {
        crate::missing::record(
            "ARM64 instruction classification",
            &format!(
                "unknown ARM64 instruction words: {} of {}; first: {:#010x}",
                histogram.unknown_count(),
                histogram.total,
                histogram.first_unknown_words[0]
            ),
        );
    }
    histogram
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_hand_checked_instruction_words() {
        let cases: &[(u32, InstructionGroup, &str)] = &[
            (
                0x9100_0000,
                InstructionGroup::DataProcessingImmediate,
                "Add/subtract (immediate)",
            ),
            (
                0xd280_0000,
                InstructionGroup::DataProcessingImmediate,
                "Move wide (immediate)",
            ),
            (
                0x9200_0000,
                InstructionGroup::DataProcessingImmediate,
                "Logical (immediate)",
            ),
            (
                0x1000_0000,
                InstructionGroup::DataProcessingImmediate,
                "PC-rel. addressing",
            ),
            (
                0x8b00_0000,
                InstructionGroup::DataProcessingRegister,
                "Add/subtract (shifted register)",
            ),
            (
                0xaa00_0000,
                InstructionGroup::DataProcessingRegister,
                "Logical (shifted register)",
            ),
            (
                0x9a80_0000,
                InstructionGroup::DataProcessingRegister,
                "Conditional select",
            ),
            (
                0x9b00_0000,
                InstructionGroup::DataProcessingRegister,
                "Data-processing (3 source)",
            ),
            (
                0x9ac0_0800,
                InstructionGroup::DataProcessingRegister,
                "Data-processing (2 source)",
            ),
            (
                0xf940_0000,
                InstructionGroup::LoadAndStore,
                "Load/store register (unsigned immediate)",
            ),
            (
                0xa900_0000,
                InstructionGroup::LoadAndStore,
                "Load/store register pair (offset)",
            ),
            (
                0x5800_0000,
                InstructionGroup::LoadAndStore,
                "Load register (literal)",
            ),
            (
                0xbd40_0000,
                InstructionGroup::LoadAndStore,
                "Load/store register (unsigned immediate)",
            ),
            (
                0x1400_0000,
                InstructionGroup::BranchAndException,
                "Unconditional branch (immediate)",
            ),
            (
                0x9400_0000,
                InstructionGroup::BranchAndException,
                "Unconditional branch (immediate)",
            ),
            (
                0x5400_0000,
                InstructionGroup::BranchAndException,
                "Conditional branch (immediate)",
            ),
            (
                0xd61f_0000,
                InstructionGroup::BranchAndException,
                "Unconditional branch (register)",
            ),
            (
                0xd400_0001,
                InstructionGroup::BranchAndException,
                "Exception generation",
            ),
            (0xd503_201f, InstructionGroup::System, "Hints"),
            (
                0xd530_0000,
                InstructionGroup::System,
                "System register move",
            ),
            (0xd503_3fdf, InstructionGroup::System, "Barriers"),
            (
                0x1e20_2800,
                InstructionGroup::SimdAndFloatingPoint,
                "Floating-point data-processing (2 source)",
            ),
            (
                0x4e20_d400,
                InstructionGroup::SimdAndFloatingPoint,
                "Advanced SIMD three same",
            ),
            (
                0x4f00_e400,
                InstructionGroup::SimdAndFloatingPoint,
                "Advanced SIMD modified immediate",
            ),
            (0x0000_0000, InstructionGroup::Unknown, "Reserved"),
            (0x0400_0000, InstructionGroup::Unknown, "SVE encodings"),
            (0x0200_0000, InstructionGroup::Unknown, "UNALLOCATED"),
        ];

        for (word, group, family) in cases {
            let classification = classify(*word);
            assert_eq!(classification.group, *group, "word {word:#010x}");
            assert_eq!(classification.family, Some(*family), "word {word:#010x}");
        }
    }

    #[test]
    fn histogram_of_hand_built_slice_is_exact() {
        let words: [u32; 8] = [
            0x9100_0000,
            0x8b00_0000,
            0xf940_0000,
            0x1400_0000,
            0xd503_201f,
            0x1e20_2800,
            0x0000_0000,
            0x9100_0000,
        ];
        let mut bytes = Vec::new();
        for word in words {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.extend_from_slice(&[0xaa, 0xbb]);

        let histogram = histogram(&bytes);

        assert_eq!(histogram.total, 8);
        assert_eq!(histogram.trailing_bytes, 2);
        assert_eq!(
            histogram.group_count(InstructionGroup::DataProcessingImmediate),
            2
        );
        assert_eq!(
            histogram.group_count(InstructionGroup::DataProcessingRegister),
            1
        );
        assert_eq!(histogram.group_count(InstructionGroup::LoadAndStore), 1);
        assert_eq!(
            histogram.group_count(InstructionGroup::BranchAndException),
            1
        );
        assert_eq!(histogram.group_count(InstructionGroup::System), 1);
        assert_eq!(
            histogram.group_count(InstructionGroup::SimdAndFloatingPoint),
            1
        );
        assert_eq!(histogram.group_count(InstructionGroup::Unknown), 1);
        assert_eq!(histogram.unknown_count(), 1);
        assert_eq!(histogram.family_count("Add/subtract (immediate)"), 2);
        assert_eq!(histogram.family_count("Reserved"), 1);
        assert_eq!(histogram.first_unknown_words, vec![0x0000_0000]);
    }
}
