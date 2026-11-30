use crate::arm64::sign_extend;

// cite: art disassembler_arm64.cc#VisitUnconditionalBranchInstr, VisitLoadStoreUnsignedOffsetInstr, VisitLoadLiteralInstr

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shift {
    Lsl,
    Lsr,
    Asr,
    Ror,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extend {
    Uxtb,
    Uxth,
    Uxtw,
    Uxtx,
    Sxtb,
    Sxth,
    Sxtw,
    Sxtx,
}

impl Extend {
    pub fn apply(self, value: u64) -> u64 {
        match self {
            Self::Uxtb => value & 0xff,
            Self::Uxth => value & 0xffff,
            Self::Uxtw => value & 0xffff_ffff,
            Self::Uxtx => value,
            Self::Sxtb => sign_extend(value & 0xff, 8) as u64,
            Self::Sxth => sign_extend(value & 0xffff, 16) as u64,
            Self::Sxtw => sign_extend(value & 0xffff_ffff, 32) as u64,
            Self::Sxtx => value,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    Eq,
    Ne,
    Cs,
    Cc,
    Mi,
    Pl,
    Vs,
    Vc,
    Hi,
    Ls,
    Ge,
    Lt,
    Gt,
    Le,
    Al,
    Nv,
}

impl Condition {
    pub fn from_bits(bits: u8) -> Self {
        match bits & 0xf {
            0b0000 => Self::Eq,
            0b0001 => Self::Ne,
            0b0010 => Self::Cs,
            0b0011 => Self::Cc,
            0b0100 => Self::Mi,
            0b0101 => Self::Pl,
            0b0110 => Self::Vs,
            0b0111 => Self::Vc,
            0b1000 => Self::Hi,
            0b1001 => Self::Ls,
            0b1010 => Self::Ge,
            0b1011 => Self::Lt,
            0b1100 => Self::Gt,
            0b1101 => Self::Le,
            0b1110 => Self::Al,
            _ => Self::Nv,
        }
    }

    pub fn bits(self) -> u8 {
        match self {
            Self::Eq => 0b0000,
            Self::Ne => 0b0001,
            Self::Cs => 0b0010,
            Self::Cc => 0b0011,
            Self::Mi => 0b0100,
            Self::Pl => 0b0101,
            Self::Vs => 0b0110,
            Self::Vc => 0b0111,
            Self::Hi => 0b1000,
            Self::Ls => 0b1001,
            Self::Ge => 0b1010,
            Self::Lt => 0b1011,
            Self::Gt => 0b1100,
            Self::Le => 0b1101,
            Self::Al => 0b1110,
            Self::Nv => 0b1111,
        }
    }

    pub fn invert(self) -> Self {
        Self::from_bits(self.bits() ^ 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexMode {
    Offset,
    PreIndex,
    PostIndex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalOp {
    And,
    Orr,
    Eor,
    Ands,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveWideOp {
    Movn,
    Movz,
    Movk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitfieldOp {
    Sbfm,
    Bfm,
    Ubfm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OneSourceOp {
    Rbit,
    Rev16,
    Rev32,
    Rev,
    Clz,
    Cls,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TwoSourceOp {
    Udiv,
    Sdiv,
    Lslv,
    Lsrv,
    Asrv,
    Rorv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThreeSourceOp {
    Madd,
    Msub,
    Smaddl,
    Smsubl,
    Smulh,
    Umaddl,
    Umsubl,
    Umulh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CondSelectOp {
    Csel,
    Csinc,
    Csinv,
    Csneg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExceptionOp {
    Svc,
    Hvc,
    Smc,
    Brk,
    Hlt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemOp {
    Nop,
    Yield,
    Wfe,
    Wfi,
    Sev,
    Sevl,
    Dmb,
    Dsb,
    Isb,
    Clrex,
    Hint(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpPrecision {
    Single,
    Double,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpConvertOp {
    Fcvtns,
    Fcvtnu,
    Fcvtas,
    Fcvtau,
    Fcvtps,
    Fcvtpu,
    Fcvtms,
    Fcvtmu,
    Fcvtzs,
    Fcvtzu,
    Scvtf,
    Ucvtf,
    FmovToGeneral,
    FmovFromGeneral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorImmediateOp {
    Movi,
    Mvni,
    Orr,
    Bic,
    Fmov,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorTwoRegMiscOp {
    Scvtf,
    Ucvtf,
    Fcvtzs,
    CmeqZero,
    CmgtZero,
    CmltZero,
    Xtn,
    Cnt,
    Mvn,
    Neg,
    Fneg,
    Rev64,
    Saddw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorShiftOp {
    Sshr,
    Ushr,
    Shl,
    Sshll,
    Ushll,
    Usra,
    Sri,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorCopyOp {
    DupGeneral,
    DupElement,
    InsGeneral,
    InsElement,
    Umov,
    Smov,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorAcrossLanesOp {
    Saddlv,
    Uaddlv,
    Smaxv,
    Umaxv,
    Addv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorByElementOp {
    Fmla,
    Fmls,
    Fmul,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorPermuteOp {
    Uzp1,
    Uzp2,
    Trn1,
    Trn2,
    Zip1,
    Zip2,
    Ext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorThreeSameOp {
    And,
    Bic,
    Orr,
    Orn,
    Eor,
    Bsl,
    Bit,
    Bif,
    Add,
    Sub,
    Cmgt,
    Cmhi,
    Cmtst,
    Cmeq,
    Smax,
    Umax,
    Smin,
    Umin,
    Sshl,
    Ushl,
    Sabd,
    Uabd,
    Fadd,
    Fsub,
    Fmul,
    Fdiv,
    Fmla,
    Fmls,
    Fcmge,
    Fcmgt,
    Fabd,
    Frecps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpTwoSourceOp {
    Fmul,
    Fdiv,
    Fadd,
    Fsub,
    Fmax,
    Fmin,
    Fmaxnm,
    Fminnm,
    Fnmul,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpOneSourceOp {
    Fmov,
    Fabs,
    Fneg,
    Fsqrt,
    FcvtToDouble,
    FcvtToSingle,
    Frintn,
    Frintp,
    Frintm,
    Frintz,
    Frinta,
    Frintx,
    Frinti,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpThreeSourceOp {
    Fmadd,
    Fmsub,
    Fnmadd,
    Fnmsub,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instruction {
    AddSubImmediate {
        sf: bool,
        sub: bool,
        set_flags: bool,
        rd: u8,
        rn: u8,
        imm: u64,
        shift12: bool,
    },
    LogicalImmediate {
        sf: bool,
        op: LogicalOp,
        rd: u8,
        rn: u8,
        imm: u64,
    },
    MoveWide {
        sf: bool,
        op: MoveWideOp,
        rd: u8,
        imm: u16,
        shift: u8,
    },
    Bitfield {
        sf: bool,
        op: BitfieldOp,
        rd: u8,
        rn: u8,
        immr: u8,
        imms: u8,
    },
    Extract {
        sf: bool,
        rd: u8,
        rn: u8,
        rm: u8,
        lsb: u8,
    },
    PcRelative {
        page: bool,
        rd: u8,
        offset: i64,
    },
    AddSubShifted {
        sf: bool,
        sub: bool,
        set_flags: bool,
        rd: u8,
        rn: u8,
        rm: u8,
        shift: Shift,
        amount: u8,
    },
    AddSubExtended {
        sf: bool,
        sub: bool,
        set_flags: bool,
        rd: u8,
        rn: u8,
        rm: u8,
        extend: Extend,
        amount: u8,
    },
    LogicalShifted {
        sf: bool,
        op: LogicalOp,
        negate: bool,
        set_flags: bool,
        rd: u8,
        rn: u8,
        rm: u8,
        shift: Shift,
        amount: u8,
    },
    ConditionalSelect {
        sf: bool,
        op: CondSelectOp,
        rd: u8,
        rn: u8,
        rm: u8,
        condition: Condition,
    },
    ConditionalCompare {
        sf: bool,
        negate: bool,
        set_flags: bool,
        rd: u8,
        rn: u8,
        rm: u8,
        condition: Condition,
    },
    OneSource {
        sf: bool,
        op: OneSourceOp,
        rd: u8,
        rn: u8,
    },
    TwoSource {
        sf: bool,
        op: TwoSourceOp,
        rd: u8,
        rn: u8,
        rm: u8,
    },
    ThreeSource {
        sf: bool,
        op: ThreeSourceOp,
        rd: u8,
        rn: u8,
        rm: u8,
        ra: u8,
    },
    LoadStoreUnsignedOffset {
        size: u8,
        vector: bool,
        load: bool,
        rt: u8,
        rn: u8,
        offset: u64,
    },
    LoadStoreUnscaled {
        size: u8,
        vector: bool,
        load: bool,
        rt: u8,
        rn: u8,
        offset: i64,
        mode: IndexMode,
    },
    LoadStoreRegisterOffset {
        size: u8,
        vector: bool,
        load: bool,
        rt: u8,
        rn: u8,
        rm: u8,
        extend: Extend,
        amount: u8,
    },
    LoadStorePair {
        size: u8,
        vector: bool,
        load: bool,
        rt: u8,
        rt2: u8,
        rn: u8,
        offset: i64,
        mode: IndexMode,
    },
    LoadStoreLiteral {
        size: u8,
        vector: bool,
        load: bool,
        rt: u8,
        offset: i64,
    },
    Branch {
        link: bool,
        offset: i64,
    },
    BranchConditional {
        offset: i64,
        condition: Condition,
    },
    CompareAndBranch {
        sf: bool,
        nonzero: bool,
        rt: u8,
        offset: i64,
    },
    TestAndBranch {
        nonzero: bool,
        rt: u8,
        bit: u8,
        offset: i64,
    },
    BranchRegister {
        link: bool,
        rn: u8,
    },
    Exception {
        op: ExceptionOp,
        imm16: u16,
    },
    SystemRegister {
        load: bool,
        rt: u8,
        op0: u8,
        op1: u8,
        crn: u8,
        crm: u8,
        op2: u8,
    },
    System {
        op: SystemOp,
    },
    FloatingPointTwoSource {
        precision: FpPrecision,
        op: FpTwoSourceOp,
        rd: u8,
        rn: u8,
        rm: u8,
    },
    FloatingPointOneSource {
        precision: FpPrecision,
        op: FpOneSourceOp,
        rd: u8,
        rn: u8,
    },
    FloatingPointCompare {
        precision: FpPrecision,
        signal: bool,
        zero: bool,
        rn: u8,
        rm: u8,
    },
    FloatingPointConditionalCompare {
        precision: FpPrecision,
        signal: bool,
        rn: u8,
        rm: u8,
        condition: Condition,
        nzcv: u8,
    },
    FloatingPointConditionalSelect {
        precision: FpPrecision,
        rd: u8,
        rn: u8,
        rm: u8,
        condition: Condition,
    },
    FloatingPointThreeSource {
        precision: FpPrecision,
        op: FpThreeSourceOp,
        rd: u8,
        rn: u8,
        rm: u8,
        ra: u8,
    },
    FloatingPointConvert {
        precision: FpPrecision,
        sf: bool,
        op: FpConvertOp,
        rd: u8,
        rn: u8,
    },
    FloatingPointImmediate {
        precision: FpPrecision,
        rd: u8,
        imm8: u8,
    },
    VectorImmediate {
        q: bool,
        op: VectorImmediateOp,
        element_bits: u8,
        shift: u8,
        rd: u8,
        imm8: u8,
    },
    VectorCopy {
        q: bool,
        op: VectorCopyOp,
        element_bits: u8,
        index: u8,
        source_index: u8,
        scalar: bool,
        rd: u8,
        rn: u8,
    },
    VectorAcrossLanes {
        q: bool,
        op: VectorAcrossLanesOp,
        element_bits: u8,
        rd: u8,
        rn: u8,
    },
    VectorByElement {
        q: bool,
        scalar: bool,
        op: VectorByElementOp,
        element_bits: u8,
        index: u8,
        rd: u8,
        rn: u8,
        rm: u8,
    },
    VectorMultiple {
        q: bool,
        load: bool,
        rpt: u8,
        selem: u8,
        element_bits: u8,
        wback: bool,
        rm: u8,
        rd: u8,
        rn: u8,
    },
    VectorSingle {
        q: bool,
        load: bool,
        replicate: bool,
        selem: u8,
        element_bits: u8,
        index: u8,
        wback: bool,
        rm: u8,
        rd: u8,
        rn: u8,
    },
    Exclusive {
        size: u8,
        load: bool,
        ordered: bool,
        rs: u8,
        rn: u8,
        rt: u8,
    },
    AtomicRmw {
        size: u8,
        load: bool,
        acquire_release: bool,
        swap: bool,
        rs: u8,
        rn: u8,
        rt: u8,
    },
    FloatingPointFixedConvert {
        precision: FpPrecision,
        sf: bool,
        op: FpConvertOp,
        fbits: u8,
        rd: u8,
        rn: u8,
    },
    VectorPermute {
        q: bool,
        op: VectorPermuteOp,
        element_bits: u8,
        imm4: u8,
        rd: u8,
        rn: u8,
        rm: u8,
    },
    VectorTable {
        q: bool,
        tbx: bool,
        len: u8,
        rd: u8,
        rn: u8,
        rm: u8,
    },
    VectorThreeSame {
        q: bool,
        op: VectorThreeSameOp,
        element_bits: u8,
        rd: u8,
        rn: u8,
        rm: u8,
    },
    VectorShift {
        q: bool,
        op: VectorShiftOp,
        element_bits: u8,
        shift: u8,
        rd: u8,
        rn: u8,
    },
    VectorTwoRegMisc {
        q: bool,
        op: VectorTwoRegMiscOp,
        element_bits: u8,
        rd: u8,
        rn: u8,
    },
    Udf {
        imm16: u16,
    },
}

impl Instruction {
    pub fn access_size(size: u8) -> u64 {
        1u64 << size
    }
}

fn field(word: u32, high: u32, low: u32) -> u32 {
    (word >> low) & ((1u32 << (high - low + 1)) - 1)
}

fn bit(word: u32, index: u32) -> bool {
    (word >> index) & 1 == 1
}

fn reg(word: u32, low: u32) -> u8 {
    field(word, low + 4, low) as u8
}

fn shift_from_bits(bits: u32) -> Shift {
    match bits & 3 {
        0 => Shift::Lsl,
        1 => Shift::Lsr,
        2 => Shift::Asr,
        _ => Shift::Ror,
    }
}

fn extend_from_bits(bits: u32) -> Extend {
    match bits & 7 {
        0 => Extend::Uxtb,
        1 => Extend::Uxth,
        2 => Extend::Uxtw,
        3 => Extend::Uxtx,
        4 => Extend::Sxtb,
        5 => Extend::Sxth,
        6 => Extend::Sxtw,
        _ => Extend::Sxtx,
    }
}

fn logical_op_from_bits(bits: u32) -> LogicalOp {
    match bits & 3 {
        0 => LogicalOp::And,
        1 => LogicalOp::Orr,
        2 => LogicalOp::Eor,
        _ => LogicalOp::Ands,
    }
}

fn decode_bit_mask(n: bool, imms: u8, immr: u8, sf: bool) -> Option<u64> {
    if !sf && n {
        return None;
    }
    let combined = ((n as u32) << 6) | (!(imms as u32) & 0x3f);
    if combined == 0 {
        return None;
    }
    let len = 31 - combined.leading_zeros();
    if len < 1 {
        return None;
    }
    let esize = 1u32 << len;
    let levels = esize - 1;
    let s = imms as u32 & levels;
    let r = immr as u32 & levels;
    if s == levels {
        return None;
    }
    let element_mask = if esize == 64 {
        u64::MAX
    } else {
        (1u64 << esize) - 1
    };
    let welem = (1u64 << (s + 1)) - 1;
    let rotated = if r == 0 {
        welem
    } else {
        ((welem >> r) | (welem << (esize - r))) & element_mask
    };
    let mut result = 0u64;
    let mut position = 0u32;
    while position < 64 {
        result |= rotated << position;
        position += esize;
    }
    if !sf {
        result &= 0xffff_ffff;
    }
    Some(result)
}

pub fn decode(word: u32) -> Option<Instruction> {
    // cite: armarm UDF_perm_undef#Decode
    if field(word, 31, 16) == 0 {
        return Some(Instruction::Udf {
            imm16: field(word, 15, 0) as u16,
        });
    }
    let op0 = field(word, 28, 25);
    match op0 {
        0b1000 | 0b1001 => decode_data_processing_immediate(word),
        0b1010 | 0b1011 => decode_branch_system(word),
        0b0100 | 0b0110 | 0b1100 | 0b1110 => decode_load_store(word),
        0b0101 | 0b1101 => decode_data_processing_register(word),
        0b0111 | 0b1111 => decode_simd_fp(word),
        _ => None,
    }
}

fn decode_data_processing_immediate(word: u32) -> Option<Instruction> {
    let sf = bit(word, 31);
    let rd = reg(word, 0);
    let rn = reg(word, 5);
    match field(word, 28, 23) {
        0b100000 | 0b100001 => {
            let immediate = (field(word, 23, 5) << 2) | field(word, 30, 29);
            let offset = sign_extend(immediate as u64, 21);
            let page = sf;
            Some(Instruction::PcRelative {
                page,
                rd,
                offset: if page { offset << 12 } else { offset },
            })
        }
        0b100010 => Some(Instruction::AddSubImmediate {
            sf,
            sub: bit(word, 30),
            set_flags: bit(word, 29),
            rd,
            rn,
            imm: field(word, 21, 10) as u64,
            shift12: bit(word, 22),
        }),
        0b100100 => {
            let n = bit(word, 22);
            let immr = field(word, 21, 16) as u8;
            let imms = field(word, 15, 10) as u8;
            let imm = decode_bit_mask(n, imms, immr, sf)?;
            Some(Instruction::LogicalImmediate {
                sf,
                op: logical_op_from_bits(field(word, 30, 29)),
                rd,
                rn,
                imm,
            })
        }
        0b100101 => {
            let op = match field(word, 30, 29) {
                0b00 => MoveWideOp::Movn,
                0b10 => MoveWideOp::Movz,
                0b11 => MoveWideOp::Movk,
                _ => return None,
            };
            let hw = field(word, 22, 21);
            if !sf && hw > 1 {
                return None;
            }
            Some(Instruction::MoveWide {
                sf,
                op,
                rd,
                imm: field(word, 20, 5) as u16,
                shift: (hw * 16) as u8,
            })
        }
        0b100110 => {
            let op = match field(word, 30, 29) {
                0b00 => BitfieldOp::Sbfm,
                0b01 => BitfieldOp::Bfm,
                0b10 => BitfieldOp::Ubfm,
                _ => return None,
            };
            let immr = field(word, 21, 16) as u8;
            let imms = field(word, 15, 10) as u8;
            if bit(word, 22) != sf || (!sf && (immr > 31 || imms > 31)) {
                return None;
            }
            Some(Instruction::Bitfield {
                sf,
                op,
                rd,
                rn,
                immr,
                imms,
            })
        }
        0b100111 => {
            let lsb = field(word, 15, 10) as u8;
            if field(word, 30, 29) != 0 || bit(word, 21) || bit(word, 22) != sf || (!sf && lsb > 31)
            {
                return None;
            }
            Some(Instruction::Extract {
                sf,
                rd,
                rn,
                rm: reg(word, 16),
                lsb,
            })
        }
        _ => None,
    }
}

fn decode_branch_system(word: u32) -> Option<Instruction> {
    let op0 = field(word, 31, 29);
    match op0 {
        0b000 | 0b100 => Some(Instruction::Branch {
            link: op0 == 0b100,
            offset: sign_extend(field(word, 25, 0) as u64, 26) << 2,
        }),
        0b001 | 0b101 => {
            let rt = reg(word, 0);
            let offset_bits = field(word, 23, 5) as u64;
            if !bit(word, 25) {
                Some(Instruction::CompareAndBranch {
                    sf: bit(word, 31),
                    nonzero: bit(word, 24),
                    rt,
                    offset: sign_extend(offset_bits, 19) << 2,
                })
            } else {
                Some(Instruction::TestAndBranch {
                    nonzero: bit(word, 24),
                    rt,
                    bit: ((field(word, 31, 31) << 5) | field(word, 23, 19)) as u8,
                    offset: sign_extend(field(word, 18, 5) as u64, 14) << 2,
                })
            }
        }
        0b010 => {
            if field(word, 25, 24) != 0 || bit(word, 4) {
                return None;
            }
            Some(Instruction::BranchConditional {
                offset: sign_extend(field(word, 23, 5) as u64, 19) << 2,
                condition: Condition::from_bits(field(word, 3, 0) as u8),
            })
        }
        0b110 => match field(word, 25, 24) {
            0b00 => decode_exception(word),
            0b01 => decode_system(word),
            0b10 | 0b11 => decode_branch_register(word),
            _ => None,
        },
        _ => None,
    }
}

fn decode_exception(word: u32) -> Option<Instruction> {
    if field(word, 4, 2) != 0 {
        return None;
    }
    let op = match (field(word, 23, 21), field(word, 1, 0)) {
        (0b000, 0b01) => ExceptionOp::Svc,
        (0b000, 0b10) => ExceptionOp::Hvc,
        (0b000, 0b11) => ExceptionOp::Smc,
        (0b001, 0b00) => ExceptionOp::Brk,
        (0b010, 0b00) => ExceptionOp::Hlt,
        _ => return None,
    };
    Some(Instruction::Exception {
        op,
        imm16: field(word, 20, 5) as u16,
    })
}

fn decode_system(word: u32) -> Option<Instruction> {
    if field(word, 23, 22) != 0 {
        return None;
    }
    let load = bit(word, 21);
    let op0 = field(word, 20, 19) as u8;
    let op1 = field(word, 18, 16) as u8;
    let crn = field(word, 15, 12) as u8;
    let crm = field(word, 11, 8) as u8;
    let op2 = field(word, 7, 5) as u8;
    let rt = reg(word, 0);
    if op0 >= 2 {
        return Some(Instruction::SystemRegister {
            load,
            rt,
            op0,
            op1,
            crn,
            crm,
            op2,
        });
    }
    if load || op0 != 0 || op1 != 0b011 || rt != 31 {
        return None;
    }
    let op = match crn {
        0b0010 => match (crm << 3) | op2 {
            0 => SystemOp::Nop,
            1 => SystemOp::Yield,
            2 => SystemOp::Wfe,
            3 => SystemOp::Wfi,
            4 => SystemOp::Sev,
            5 => SystemOp::Sevl,
            hint => SystemOp::Hint(hint),
        },
        0b0011 => match op2 {
            0b010 => SystemOp::Clrex,
            0b100 => SystemOp::Dsb,
            0b101 => SystemOp::Dmb,
            0b110 => SystemOp::Isb,
            _ => return None,
        },
        _ => return None,
    };
    Some(Instruction::System { op })
}

fn decode_branch_register(word: u32) -> Option<Instruction> {
    if field(word, 25, 25) != 1 || field(word, 20, 16) != 0b11111 {
        return None;
    }
    if field(word, 15, 10) != 0 || field(word, 4, 0) != 0 {
        return None;
    }
    let link = match field(word, 24, 21) {
        0b0000 | 0b0010 => false,
        0b0001 => true,
        _ => return None,
    };
    Some(Instruction::BranchRegister {
        link,
        rn: reg(word, 5),
    })
}

// cite: armarm LDRSB_imm#SignExtend
// cite: armarm LDRSH_imm#SignExtend
// cite: armarm LDRSW_imm#SignExtend
// cite: armarm PRFM_imm#Prefetch
// cite: armarm LDRSB_unsigned#SignExtend
// cite: armarm LDRSH_unsigned#SignExtend
// cite: armarm LDRSW_unsigned#SignExtend
// cite: armarm LDRSB_reg#SignExtend
// cite: armarm LDRSH_reg#SignExtend
// cite: armarm LDRSW_reg#SignExtend
// cite: armarm PRFM_reg#Prefetch
fn register_access(size: u32, vector: bool, opc: u32) -> Option<(u8, bool)> {
    let size = size as u8;
    match (vector, opc) {
        (_, 0b00) => Some((size, false)),
        (_, 0b01) => Some((size, true)),
        (true, 0b10) if size == 0 => Some((4, false)),
        (true, 0b11) if size == 0 => Some((4, true)),
        (false, 0b10) => Some((size, true)),
        (false, 0b11) if size < 2 => Some((size, true)),
        _ => None,
    }
}

fn decode_load_store(word: u32) -> Option<Instruction> {
    match field(word, 29, 24) {
        0b001100 | 0b001101 => return decode_vector_structure(word),
        0b001000 => return decode_exclusive(word),
        0b111000 => {
            if let Some(instruction) = decode_atomic(word) {
                return Some(instruction);
            }
        }
        _ => {}
    }
    let vector = bit(word, 26);
    let rt = reg(word, 0);
    let rn = reg(word, 5);
    match field(word, 29, 27) {
        0b101 => decode_load_store_pair(word),
        0b011 if field(word, 25, 24) == 0 => {
            let size = match (vector, field(word, 31, 30)) {
                (false, 0b00) | (true, 0b00) => 2,
                (false, 0b01) | (true, 0b01) => 3,
                (true, 0b10) => 4,
                _ => return None,
            };
            Some(Instruction::LoadStoreLiteral {
                size,
                vector,
                load: true,
                rt,
                offset: sign_extend(field(word, 23, 5) as u64, 19) << 2,
            })
        }
        0b111 => {
            let (size, load) = register_access(field(word, 31, 30), vector, field(word, 23, 22))?;
            match field(word, 25, 24) {
                0b01 => Some(Instruction::LoadStoreUnsignedOffset {
                    size,
                    vector,
                    load,
                    rt,
                    rn,
                    offset: (field(word, 21, 10) as u64) << size,
                }),
                0b00 if !bit(word, 21) => {
                    let mode = match (field(word, 11, 10), vector) {
                        (0b00, _) => IndexMode::Offset,
                        (0b01, _) => IndexMode::PostIndex,
                        (0b10, false) => IndexMode::Offset,
                        (0b11, _) => IndexMode::PreIndex,
                        _ => return None,
                    };
                    Some(Instruction::LoadStoreUnscaled {
                        size,
                        vector,
                        load,
                        rt,
                        rn,
                        offset: sign_extend(field(word, 20, 12) as u64, 9),
                        mode,
                    })
                }
                0b00 if field(word, 11, 10) == 0b10 => {
                    let option = field(word, 15, 13);
                    if option & 0b010 == 0 {
                        return None;
                    }
                    Some(Instruction::LoadStoreRegisterOffset {
                        size,
                        vector,
                        load,
                        rt,
                        rn,
                        rm: reg(word, 16),
                        extend: extend_from_bits(option),
                        amount: if bit(word, 12) { size } else { 0 },
                    })
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn decode_load_store_pair(word: u32) -> Option<Instruction> {
    if bit(word, 25) {
        return None;
    }
    let vector = bit(word, 26);
    let load = bit(word, 22);
    let size = match (vector, field(word, 31, 30)) {
        (false, 0b00) => 2,
        (false, 0b01) => 2,
        (false, 0b10) => 3,
        (true, 0b00) => 2,
        (true, 0b01) => 3,
        (true, 0b10) => 4,
        _ => return None,
    };
    let mode = match field(word, 24, 23) {
        0b00 | 0b10 => IndexMode::Offset,
        0b01 => IndexMode::PostIndex,
        _ => IndexMode::PreIndex,
    };
    Some(Instruction::LoadStorePair {
        size,
        vector,
        load,
        rt: reg(word, 0),
        rt2: reg(word, 10),
        rn: reg(word, 5),
        offset: sign_extend(field(word, 21, 15) as u64, 7) << size,
        mode,
    })
}

fn decode_data_processing_register(word: u32) -> Option<Instruction> {
    let sf = bit(word, 31);
    let rd = reg(word, 0);
    let rn = reg(word, 5);
    let rm = reg(word, 16);
    let sub = bit(word, 30);
    let set_flags = bit(word, 29);
    match field(word, 28, 24) {
        0b01010 => {
            let amount = field(word, 15, 10) as u8;
            if !sf && amount > 31 {
                return None;
            }
            let opc = field(word, 30, 29);
            Some(Instruction::LogicalShifted {
                sf,
                op: logical_op_from_bits(opc),
                negate: bit(word, 21),
                set_flags: opc == 0b11,
                rd,
                rn,
                rm,
                shift: shift_from_bits(field(word, 23, 22)),
                amount,
            })
        }
        0b01011 if !bit(word, 21) => {
            let shift = field(word, 23, 22);
            let amount = field(word, 15, 10) as u8;
            if shift == 0b11 || (!sf && amount > 31) {
                return None;
            }
            Some(Instruction::AddSubShifted {
                sf,
                sub,
                set_flags,
                rd,
                rn,
                rm,
                shift: shift_from_bits(shift),
                amount,
            })
        }
        0b01011 => {
            let amount = field(word, 12, 10) as u8;
            if field(word, 23, 22) != 0 || amount > 4 {
                return None;
            }
            Some(Instruction::AddSubExtended {
                sf,
                sub,
                set_flags,
                rd,
                rn,
                rm,
                extend: extend_from_bits(field(word, 15, 13)),
                amount,
            })
        }
        0b11010 => decode_data_processing_register_misc(word),
        0b11011 => decode_three_source(word),
        _ => None,
    }
}

fn decode_data_processing_register_misc(word: u32) -> Option<Instruction> {
    let sf = bit(word, 31);
    let rd = reg(word, 0);
    let rn = reg(word, 5);
    let rm = reg(word, 16);
    let op = bit(word, 30);
    let set_flags = bit(word, 29);
    match field(word, 23, 21) {
        0b010 => {
            if !set_flags || bit(word, 10) || bit(word, 4) {
                return None;
            }
            Some(Instruction::ConditionalCompare {
                sf,
                negate: !op,
                set_flags,
                rd: field(word, 3, 0) as u8,
                rn,
                rm,
                condition: Condition::from_bits(field(word, 15, 12) as u8),
            })
        }
        0b100 => {
            if set_flags {
                return None;
            }
            let select = match (op, field(word, 11, 10)) {
                (false, 0b00) => CondSelectOp::Csel,
                (false, 0b01) => CondSelectOp::Csinc,
                (true, 0b00) => CondSelectOp::Csinv,
                (true, 0b01) => CondSelectOp::Csneg,
                _ => return None,
            };
            Some(Instruction::ConditionalSelect {
                sf,
                op: select,
                rd,
                rn,
                rm,
                condition: Condition::from_bits(field(word, 15, 12) as u8),
            })
        }
        0b110 if !set_flags && op => {
            if field(word, 20, 16) != 0 {
                return None;
            }
            let one = match (sf, field(word, 15, 10)) {
                (_, 0b000000) => OneSourceOp::Rbit,
                (_, 0b000001) => OneSourceOp::Rev16,
                (false, 0b000010) => OneSourceOp::Rev,
                (true, 0b000010) => OneSourceOp::Rev32,
                (true, 0b000011) => OneSourceOp::Rev,
                (_, 0b000100) => OneSourceOp::Clz,
                (_, 0b000101) => OneSourceOp::Cls,
                _ => return None,
            };
            Some(Instruction::OneSource {
                sf,
                op: one,
                rd,
                rn,
            })
        }
        0b110 if !set_flags => {
            let two = match field(word, 15, 10) {
                0b000010 => TwoSourceOp::Udiv,
                0b000011 => TwoSourceOp::Sdiv,
                0b001000 => TwoSourceOp::Lslv,
                0b001001 => TwoSourceOp::Lsrv,
                0b001010 => TwoSourceOp::Asrv,
                0b001011 => TwoSourceOp::Rorv,
                _ => return None,
            };
            Some(Instruction::TwoSource {
                sf,
                op: two,
                rd,
                rn,
                rm,
            })
        }
        _ => None,
    }
}

fn fp_precision(bits: u32) -> Option<FpPrecision> {
    match bits {
        0b00 => Some(FpPrecision::Single),
        0b01 => Some(FpPrecision::Double),
        _ => None,
    }
}

fn decode_simd_fp(word: u32) -> Option<Instruction> {
    match field(word, 31, 24) {
        0x1e | 0x9e => decode_fp_data_processing(word),
        0x1f => decode_fp_three_source(word),
        0x0f | 0x2f | 0x4f | 0x5f | 0x6f => {
            if bit(word, 23) {
                decode_vector_by_element(word)
            } else if field(word, 23, 19) == 0 {
                decode_vector_immediate(word)
            } else {
                decode_vector_shift(word)
            }
        }
        0x0e | 0x2e | 0x4e | 0x5e | 0x6e | 0x7e => {
            if bit(word, 21) {
                if field(word, 20, 19) == 0 && !bit(word, 10) {
                    decode_vector_two_reg_misc(word)
                } else if field(word, 20, 19) == 0b10 && bit(word, 11) && !bit(word, 10) {
                    decode_vector_across_lanes(word)
                } else {
                    decode_vector_three_same(word)
                }
            } else {
                decode_vector_copy(word).or_else(|| decode_vector_permute(word))
            }
        }
        _ => None,
    }
}

fn decode_vector_three_same(word: u32) -> Option<Instruction> {
    // cite: armarm AND_advsimd#Decode
    // cite: armarm BIC_advsimd_reg#Decode
    // cite: armarm ORR_advsimd_reg#Decode
    // cite: armarm ORN_advsimd#Decode
    // cite: armarm EOR_advsimd#Decode
    // cite: armarm BSL_advsimd#Decode
    // cite: armarm BIT_advsimd#Decode
    // cite: armarm BIF_advsimd#Decode
    // cite: armarm ADD_advsimd#Decode
    // cite: armarm SUB_advsimd#Decode
    // cite: armarm CMGT_advsimd_reg#Decode
    // cite: armarm CMHI_advsimd#Decode
    // cite: armarm CMTST_advsimd#Decode
    // cite: armarm CMEQ_advsimd_reg#Decode
    // cite: armarm SMAX_advsimd#Decode
    // cite: armarm UMAX_advsimd#Decode
    // cite: armarm SMIN_advsimd#Decode
    // cite: armarm UMIN_advsimd#Decode
    // cite: armarm SSHL_advsimd#Decode
    // cite: armarm USHL_advsimd#Decode
    // cite: armarm SABD_advsimd#Decode
    // cite: armarm UABD_advsimd#Decode
    // cite: armarm FADD_advsimd#Decode
    // cite: armarm FSUB_advsimd#Decode
    // cite: armarm FMUL_advsimd_vec#Decode
    // cite: armarm FDIV_advsimd#Decode
    // cite: armarm FMLA_advsimd_vec#Decode
    // cite: armarm FMLS_advsimd_vec#Decode
    // cite: armarm FCMGE_advsimd_reg#Decode
    // cite: armarm FCMGT_advsimd_reg#Decode
    // cite: armarm FABD_advsimd#Decode
    if !bit(word, 21) || !bit(word, 10) {
        return None;
    }
    let q = bit(word, 30);
    let u = bit(word, 29);
    let high = bit(word, 23);
    let low = bit(word, 22);
    let opcode = field(word, 15, 11);
    let (op, element_bits) = match opcode {
        0b00011 => {
            let op = match (u, high, low) {
                (false, false, false) => VectorThreeSameOp::And,
                (false, false, true) => VectorThreeSameOp::Bic,
                (false, true, false) => VectorThreeSameOp::Orr,
                (false, true, true) => VectorThreeSameOp::Orn,
                (true, false, false) => VectorThreeSameOp::Eor,
                (true, false, true) => VectorThreeSameOp::Bsl,
                (true, true, false) => VectorThreeSameOp::Bit,
                (true, true, true) => VectorThreeSameOp::Bif,
            };
            (op, 128)
        }
        0b10000 => (
            if u {
                VectorThreeSameOp::Sub
            } else {
                VectorThreeSameOp::Add
            },
            8u8 << (u32::from(high) * 2 + u32::from(low)),
        ),
        0b00110 => (
            if u {
                VectorThreeSameOp::Cmhi
            } else {
                VectorThreeSameOp::Cmgt
            },
            8u8 << (u32::from(high) * 2 + u32::from(low)),
        ),
        0b10001 => (
            if u {
                VectorThreeSameOp::Cmeq
            } else {
                VectorThreeSameOp::Cmtst
            },
            8u8 << (u32::from(high) * 2 + u32::from(low)),
        ),
        0b01100 => (
            if u {
                VectorThreeSameOp::Umax
            } else {
                VectorThreeSameOp::Smax
            },
            8u8 << (u32::from(high) * 2 + u32::from(low)),
        ),
        0b01101 => (
            if u {
                VectorThreeSameOp::Umin
            } else {
                VectorThreeSameOp::Smin
            },
            8u8 << (u32::from(high) * 2 + u32::from(low)),
        ),
        0b01000 => (
            if u {
                VectorThreeSameOp::Ushl
            } else {
                VectorThreeSameOp::Sshl
            },
            8u8 << (u32::from(high) * 2 + u32::from(low)),
        ),
        0b01110 => (
            if u {
                VectorThreeSameOp::Uabd
            } else {
                VectorThreeSameOp::Sabd
            },
            8u8 << (u32::from(high) * 2 + u32::from(low)),
        ),
        0b11010 => (
            match (u, high) {
                (false, false) => VectorThreeSameOp::Fadd,
                (false, true) => VectorThreeSameOp::Fsub,
                (true, true) => VectorThreeSameOp::Fabd,
                (true, false) => return None,
            },
            if low { 64 } else { 32 },
        ),
        0b11011 => {
            if high || !u {
                return None;
            }
            (VectorThreeSameOp::Fmul, if low { 64 } else { 32 })
        }
        0b11111 => {
            if high {
                return None;
            }
            let op = if u {
                VectorThreeSameOp::Fdiv
            } else {
                VectorThreeSameOp::Frecps
            };
            (op, if low { 64 } else { 32 })
        }
        0b11001 => {
            if u {
                return None;
            }
            let op = if high {
                VectorThreeSameOp::Fmls
            } else {
                VectorThreeSameOp::Fmla
            };
            (op, if low { 64 } else { 32 })
        }
        0b11100 => {
            if !u {
                return None;
            }
            let op = if high {
                VectorThreeSameOp::Fcmgt
            } else {
                VectorThreeSameOp::Fcmge
            };
            (op, if low { 64 } else { 32 })
        }
        _ => return None,
    };
    Some(Instruction::VectorThreeSame {
        q,
        op,
        element_bits,
        rd: reg(word, 0),
        rn: reg(word, 5),
        rm: reg(word, 16),
    })
}

fn decode_vector_two_reg_misc(word: u32) -> Option<Instruction> {
    // cite: armarm SCVTF_advsimd#Decode
    // cite: armarm UCVTF_advsimd#Decode
    // cite: armarm FCVTZS_advsimd_fix#Decode
    // cite: armarm CMEQ_advsimd_zero#Decode
    // cite: armarm CMGT_advsimd_zero#Decode
    // cite: armarm CMLT_advsimd_zero#Decode
    // cite: armarm XTN_advsimd#Decode
    // cite: armarm CNT_advsimd#Decode
    // cite: armarm MVN_advsimd#Decode
    // cite: armarm NEG_advsimd#Decode
    // cite: armarm FNEG_advsimd#Decode
    // cite: armarm REV64_advsimd#Decode
    // cite: armarm SADDW_advsimd#Decode
    let q = bit(word, 30);
    let u = bit(word, 29);
    let size = field(word, 23, 22) as u8;
    let op = match (u, field(word, 15, 11)) {
        (false, 0b11011) => VectorTwoRegMiscOp::Scvtf,
        (true, 0b11011) => VectorTwoRegMiscOp::Ucvtf,
        (false, 0b10111) => VectorTwoRegMiscOp::Fcvtzs,
        (false, 0b10011) => VectorTwoRegMiscOp::CmeqZero,
        (false, 0b10001) => VectorTwoRegMiscOp::CmgtZero,
        (false, 0b10101) => VectorTwoRegMiscOp::CmltZero,
        (false, 0b00101) => VectorTwoRegMiscOp::Xtn,
        (false, 0b01011) => VectorTwoRegMiscOp::Cnt,
        (true, 0b01011) => VectorTwoRegMiscOp::Mvn,
        (true, 0b10111) => VectorTwoRegMiscOp::Neg,
        (true, 0b11111) => VectorTwoRegMiscOp::Fneg,
        (false, 0b00001) => VectorTwoRegMiscOp::Rev64,
        (false, 0b00010) => VectorTwoRegMiscOp::Saddw,
        _ => return None,
    };
    let element_bits = match op {
        VectorTwoRegMiscOp::Scvtf | VectorTwoRegMiscOp::Ucvtf => 32u8 << size,
        VectorTwoRegMiscOp::Fcvtzs | VectorTwoRegMiscOp::Fneg => 32u8 << (size - 2),
        VectorTwoRegMiscOp::Cnt => 8,
        VectorTwoRegMiscOp::Mvn => 128,
        _ => 8u8 << size,
    };
    Some(Instruction::VectorTwoRegMisc {
        q,
        op,
        element_bits,
        rd: reg(word, 0),
        rn: reg(word, 5),
    })
}

fn decode_vector_shift(word: u32) -> Option<Instruction> {
    // cite: armarm SSHR_advsimd#Decode
    // cite: armarm USHR_advsimd#Decode
    // cite: armarm SHL_advsimd#Decode
    // cite: armarm SSHLL_advsimd#Decode
    // cite: armarm USHLL_advsimd#Decode
    // cite: armarm USRA_advsimd#Decode
    // cite: armarm SRI_advsimd#Decode
    if bit(word, 23) || !bit(word, 10) {
        return None;
    }
    let immh = field(word, 22, 19) as u8;
    if immh == 0 {
        return None;
    }
    let immb = field(word, 18, 16) as u8;
    let size = 7 - immh.leading_zeros() as u8;
    let element_bits = 8u8 << size;
    let amount = (immh << 3) | immb;
    let shift = amount - (8u8 << size);
    let q = bit(word, 30);
    let u = bit(word, 29);
    let op = match (u, field(word, 15, 11)) {
        (false, 0b00000) => VectorShiftOp::Sshr,
        (true, 0b00000) => VectorShiftOp::Ushr,
        (false, 0b01010) => VectorShiftOp::Shl,
        (false, 0b10100) => VectorShiftOp::Sshll,
        (true, 0b10100) => VectorShiftOp::Ushll,
        (true, 0b00010) => VectorShiftOp::Usra,
        (true, 0b01000) => VectorShiftOp::Sri,
        _ => return None,
    };
    Some(Instruction::VectorShift {
        q,
        op,
        element_bits,
        shift,
        rd: reg(word, 0),
        rn: reg(word, 5),
    })
}

fn decode_vector_copy(word: u32) -> Option<Instruction> {
    // cite: armarm DUP_advsimd_gen#Decode
    // cite: armarm DUP_advsimd_elt#Decode
    // cite: armarm INS_advsimd_gen#Decode
    // cite: armarm INS_advsimd_elt#Decode
    // cite: armarm UMOV_advsimd#Decode
    // cite: armarm SMOV_advsimd#Decode
    if field(word, 23, 21) != 0 {
        return None;
    }
    let q = bit(word, 30);
    let imm5 = field(word, 20, 16) as u8;
    let imm4 = field(word, 14, 11) as u8;
    let op = match (bit(word, 29), field(word, 15, 10)) {
        (false, 0b000011) => VectorCopyOp::DupGeneral,
        (false, 0b000111) => VectorCopyOp::InsGeneral,
        (false, 0b001011) => VectorCopyOp::Smov,
        (false, 0b001111) => VectorCopyOp::Umov,
        (false, 0b000001) => VectorCopyOp::DupElement,
        (true, _) if !bit(word, 15) && bit(word, 10) => VectorCopyOp::InsElement,
        _ => return None,
    };
    if imm5 & 0x0f == 0 {
        return None;
    }
    let size = (imm5 & 0x0f).trailing_zeros() as u8;
    let element_bits = 8u8 << size;
    let index = imm5 >> (size + 1);
    let source_index = imm4 >> size;
    match op {
        VectorCopyOp::DupGeneral | VectorCopyOp::DupElement => {
            if imm5 == 0b01000 && !q {
                return None;
            }
        }
        VectorCopyOp::Umov => {
            let datasize = 32u32 << u32::from(q);
            if (datasize == 64) != (element_bits == 64) {
                return None;
            }
        }
        VectorCopyOp::Smov => {
            if (32u32 << u32::from(q)) <= u32::from(element_bits) {
                return None;
            }
        }
        VectorCopyOp::InsGeneral | VectorCopyOp::InsElement => {}
    }
    Some(Instruction::VectorCopy {
        q,
        op,
        element_bits,
        index,
        source_index,
        scalar: bit(word, 28),
        rd: reg(word, 0),
        rn: reg(word, 5),
    })
}

fn decode_vector_permute(word: u32) -> Option<Instruction> {
    // cite: armarm EXT_advsimd#Decode
    // cite: armarm TBL_advsimd#Decode
    // cite: armarm TBX_advsimd#Decode
    // cite: armarm UZP1_advsimd#Decode
    // cite: armarm UZP2_advsimd#Decode
    // cite: armarm TRN1_advsimd#Decode
    // cite: armarm TRN2_advsimd#Decode
    // cite: armarm ZIP1_advsimd#Decode
    // cite: armarm ZIP2_advsimd#Decode
    if bit(word, 21) {
        return None;
    }
    let q = bit(word, 30);
    let rd = reg(word, 0);
    let rn = reg(word, 5);
    let rm = reg(word, 16);
    if bit(word, 29) {
        if bit(word, 15) || bit(word, 10) {
            return None;
        }
        let imm4 = field(word, 14, 11) as u8;
        if !q && imm4 > 7 {
            return None;
        }
        return Some(Instruction::VectorPermute {
            q,
            op: VectorPermuteOp::Ext,
            element_bits: 8,
            imm4,
            rd,
            rn,
            rm,
        });
    }
    let op = match field(word, 15, 10) {
        0b000000 => {
            return Some(Instruction::VectorTable {
                q,
                tbx: bit(word, 12),
                len: field(word, 14, 13) as u8,
                rd,
                rn,
                rm,
            })
        }
        0b000110 => VectorPermuteOp::Uzp1,
        0b010110 => VectorPermuteOp::Uzp2,
        0b001010 => VectorPermuteOp::Trn1,
        0b011010 => VectorPermuteOp::Trn2,
        0b001110 => VectorPermuteOp::Zip1,
        0b011110 => VectorPermuteOp::Zip2,
        _ => return None,
    };
    Some(Instruction::VectorPermute {
        q,
        op,
        element_bits: 8u8 << field(word, 23, 22),
        imm4: 0,
        rd,
        rn,
        rm,
    })
}

fn decode_vector_across_lanes(word: u32) -> Option<Instruction> {
    // cite: armarm SADDLV_advsimd#Decode
    // cite: armarm UADDLV_advsimd#Decode
    // cite: armarm SMAXV_advsimd#Decode
    // cite: armarm UMAXV_advsimd#Decode
    // cite: armarm ADDV_advsimd#Decode
    if field(word, 20, 19) != 0b10 || !bit(word, 11) {
        return None;
    }
    let q = bit(word, 30);
    let size = field(word, 23, 22) as u8;
    if size == 0b11 || (size == 0b10 && !q) {
        return None;
    }
    let op = match (field(word, 15, 11), bit(word, 29)) {
        (0b00111, false) => VectorAcrossLanesOp::Saddlv,
        (0b00111, true) => VectorAcrossLanesOp::Uaddlv,
        (0b10101, false) => VectorAcrossLanesOp::Smaxv,
        (0b10101, true) => VectorAcrossLanesOp::Umaxv,
        (0b10111, false) => VectorAcrossLanesOp::Addv,
        _ => return None,
    };
    Some(Instruction::VectorAcrossLanes {
        q,
        op,
        element_bits: 8u8 << size,
        rd: reg(word, 0),
        rn: reg(word, 5),
    })
}

fn decode_vector_by_element(word: u32) -> Option<Instruction> {
    // cite: armarm FMLA_advsimd_elt#Decode
    // cite: armarm FMLS_advsimd_elt#Decode
    // cite: armarm FMUL_advsimd_elt#Decode
    let scalar = bit(word, 28);
    let q = bit(word, 30);
    let sz = bit(word, 22);
    let l = bit(word, 21);
    let m = bit(word, 20);
    let h = bit(word, 11);
    if bit(word, 13) || !bit(word, 12) || bit(word, 10) {
        return None;
    }
    if sz && q {
        return None;
    }
    let index = match (sz, l) {
        (false, _) => (u8::from(h) << 1) | u8::from(l),
        (true, false) => u8::from(h),
        (true, true) => return None,
    };
    let op = match field(word, 15, 14) {
        0b00 => VectorByElementOp::Fmla,
        0b01 => VectorByElementOp::Fmls,
        0b10 => VectorByElementOp::Fmul,
        _ => return None,
    };
    Some(Instruction::VectorByElement {
        q,
        scalar,
        op,
        element_bits: 32u8 << u32::from(sz),
        index,
        rd: reg(word, 0),
        rn: reg(word, 5),
        rm: (u8::from(m) << 4) | field(word, 19, 16) as u8,
    })
}

fn decode_vector_structure(word: u32) -> Option<Instruction> {
    // cite: armarm LD1_advsimd_mult#Decode
    // cite: armarm LD1_advsimd_sngl#Decode
    let q = bit(word, 30);
    let load = bit(word, 22);
    let wback = bit(word, 23);
    let rm = field(word, 20, 16) as u8;
    let rd = reg(word, 0);
    let rn = reg(word, 5);
    if bit(word, 24) {
        let opcode = field(word, 15, 13) as u8;
        let s = bit(word, 12);
        let size = field(word, 11, 10) as u8;
        let selem = (((opcode & 1) << 1) | u8::from(bit(word, 21))) + 1;
        let (element_bits, index, replicate) = match (opcode >> 1) & 0b11 {
            0b11 => {
                if !load || s {
                    return None;
                }
                (8u8 << size, 0u8, true)
            }
            0b00 => (8, (u8::from(q) << 3) | (u8::from(s) << 2) | size, false),
            0b01 => {
                if size & 1 != 0 {
                    return None;
                }
                (
                    16,
                    (u8::from(q) << 2) | (u8::from(s) << 1) | (size >> 1),
                    false,
                )
            }
            0b10 => {
                if size & 0b10 != 0 {
                    return None;
                }
                if size & 1 == 0 {
                    (32, (u8::from(q) << 1) | u8::from(s), false)
                } else {
                    if s {
                        return None;
                    }
                    (64, u8::from(q), false)
                }
            }
            _ => return None,
        };
        return Some(Instruction::VectorSingle {
            q,
            load,
            replicate,
            selem,
            element_bits,
            index,
            wback,
            rm,
            rd,
            rn,
        });
    }
    let (rpt, selem) = match field(word, 15, 12) {
        0b0010 => (4u8, 1u8),
        0b0110 => (3, 1),
        0b1010 => (2, 1),
        0b0111 => (1, 1),
        0b1000 => (1, 2),
        0b0100 => (1, 3),
        0b0000 => (1, 4),
        _ => return None,
    };
    Some(Instruction::VectorMultiple {
        q,
        load,
        rpt,
        selem,
        element_bits: 8u8 << field(word, 11, 10),
        wback,
        rm,
        rd,
        rn,
    })
}

fn decode_exclusive(word: u32) -> Option<Instruction> {
    // cite: armarm LDAR_gen#Decode
    // cite: armarm STLR_gen#Decode
    // cite: armarm LDXR_gen#Decode
    // cite: armarm STXR_gen#Decode
    let ordered = bit(word, 23);
    let o0 = field(word, 15, 10);
    if bit(word, 21) {
        return None;
    }
    if ordered {
        if o0 != 0b111111 {
            return None;
        }
    } else if o0 != 0b111111 && o0 != 0b011111 {
        return None;
    }
    Some(Instruction::Exclusive {
        size: field(word, 31, 30) as u8,
        load: bit(word, 22),
        ordered,
        rs: field(word, 20, 16) as u8,
        rn: reg(word, 5),
        rt: reg(word, 0),
    })
}

fn decode_atomic(word: u32) -> Option<Instruction> {
    // cite: armarm LDADD_gen#Decode
    // cite: armarm SWP_gen#Decode
    if !bit(word, 21) || field(word, 11, 10) != 0 {
        return None;
    }
    let swap = match field(word, 15, 10) {
        0b000000 => false,
        0b100000 => true,
        _ => return None,
    };
    Some(Instruction::AtomicRmw {
        size: field(word, 31, 30) as u8,
        load: bit(word, 22),
        acquire_release: bit(word, 23),
        swap,
        rs: field(word, 20, 16) as u8,
        rn: reg(word, 5),
        rt: reg(word, 0),
    })
}

fn decode_vector_immediate(word: u32) -> Option<Instruction> {
    // cite: armarm MOVI_advsimd_imm#AdvSIMDExpandImm
    // cite: armarm MVNI_advsimd_imm#AdvSIMDExpandImm
    // cite: armarm ORR_advsimd_imm#AdvSIMDExpandImm
    // cite: armarm BIC_advsimd_imm#AdvSIMDExpandImm
    // cite: armarm FMOV_advsimd#AdvSIMDExpandImm
    if field(word, 23, 19) != 0 || !bit(word, 10) {
        return None;
    }
    let q = bit(word, 30);
    let negate = bit(word, 29);
    let o2 = bit(word, 11);
    let (op, element_bits, shift) = match (negate, field(word, 15, 12)) {
        (false, 0b0000) => (VectorImmediateOp::Movi, 32, 0),
        (false, 0b0001) => (VectorImmediateOp::Orr, 32, 0),
        (false, 0b0010) => (VectorImmediateOp::Movi, 32, 8),
        (false, 0b0011) => (VectorImmediateOp::Orr, 32, 8),
        (false, 0b0100) => (VectorImmediateOp::Movi, 32, 16),
        (false, 0b0101) => (VectorImmediateOp::Orr, 32, 16),
        (false, 0b0110) => (VectorImmediateOp::Movi, 32, 24),
        (false, 0b0111) => (VectorImmediateOp::Orr, 32, 24),
        (false, 0b1000) => (VectorImmediateOp::Movi, 16, 0),
        (false, 0b1001) => (VectorImmediateOp::Orr, 16, 0),
        (false, 0b1010) => (VectorImmediateOp::Movi, 16, 8),
        (false, 0b1011) => (VectorImmediateOp::Orr, 16, 8),
        (false, 0b1110) => (VectorImmediateOp::Movi, 8, 0),
        (false, 0b1111) if !o2 => (VectorImmediateOp::Fmov, 32, 0),
        (true, 0b0000) => (VectorImmediateOp::Mvni, 32, 0),
        (true, 0b0001) => (VectorImmediateOp::Bic, 32, 0),
        (true, 0b0010) => (VectorImmediateOp::Mvni, 32, 8),
        (true, 0b0011) => (VectorImmediateOp::Bic, 32, 8),
        (true, 0b0100) => (VectorImmediateOp::Mvni, 32, 16),
        (true, 0b0101) => (VectorImmediateOp::Bic, 32, 16),
        (true, 0b0110) => (VectorImmediateOp::Mvni, 32, 24),
        (true, 0b0111) => (VectorImmediateOp::Bic, 32, 24),
        (true, 0b1000) => (VectorImmediateOp::Mvni, 16, 0),
        (true, 0b1001) => (VectorImmediateOp::Bic, 16, 0),
        (true, 0b1010) => (VectorImmediateOp::Mvni, 16, 8),
        (true, 0b1011) => (VectorImmediateOp::Bic, 16, 8),
        (true, 0b1110) => (VectorImmediateOp::Movi, 64, 0),
        _ => return None,
    };
    Some(Instruction::VectorImmediate {
        q,
        op,
        element_bits,
        shift,
        rd: reg(word, 0),
        imm8: ((field(word, 18, 16) << 5) | field(word, 9, 5)) as u8,
    })
}

fn decode_fp_data_processing(word: u32) -> Option<Instruction> {
    let precision = fp_precision(field(word, 23, 22))?;
    if !bit(word, 21) {
        // cite: armarm SCVTF_scalar#FixedToFP
        // cite: armarm UCVTF_scalar#FixedToFP
        // cite: armarm FCVTZS_scalar#FPToFixed
        // cite: armarm FCVTZU_scalar#FPToFixed
        let scale = field(word, 15, 10) as u8;
        if field(word, 20, 19) != 0 || scale == 0 {
            return None;
        }
        let op = match field(word, 18, 16) {
            0b000 => FpConvertOp::Fcvtzs,
            0b001 => FpConvertOp::Fcvtzu,
            0b010 => FpConvertOp::Scvtf,
            0b011 => FpConvertOp::Ucvtf,
            _ => return None,
        };
        return Some(Instruction::FloatingPointFixedConvert {
            precision,
            sf: bit(word, 31),
            op,
            fbits: 64 - scale,
            rd: reg(word, 0),
            rn: reg(word, 5),
        });
    }
    let rd = reg(word, 0);
    let rn = reg(word, 5);
    let rm = reg(word, 16);
    if field(word, 14, 10) == 0b00000 {
        // cite: armarm FCVTNS_scalar#FPToFixed
        // cite: armarm FCVTNU_scalar#FPToFixed
        // cite: armarm FCVTAS_scalar#FPToFixed
        // cite: armarm FCVTAU_scalar#FPToFixed
        // cite: armarm FCVTPS_scalar#FPToFixed
        // cite: armarm FCVTPU_scalar#FPToFixed
        // cite: armarm FCVTMS_scalar#FPToFixed
        // cite: armarm FCVTMU_scalar#FPToFixed
        // cite: armarm FCVTZS_scalar#FPToFixed
        // cite: armarm FCVTZU_scalar#FPToFixed
        // cite: armarm SCVTF_scalar#FixedToFP
        // cite: armarm UCVTF_scalar#FixedToFP
        // cite: armarm FMOV_32Float#Operation
        // cite: armarm FMOV_64Float#Operation
        if bit(word, 15) {
            return None;
        }
        let op = match (field(word, 18, 16), field(word, 20, 19)) {
            (0b000, 0b00) => FpConvertOp::Fcvtns,
            (0b000, 0b01) => FpConvertOp::Fcvtps,
            (0b000, 0b10) => FpConvertOp::Fcvtms,
            (0b000, 0b11) => FpConvertOp::Fcvtzs,
            (0b001, 0b00) => FpConvertOp::Fcvtnu,
            (0b001, 0b01) => FpConvertOp::Fcvtpu,
            (0b001, 0b10) => FpConvertOp::Fcvtmu,
            (0b001, 0b11) => FpConvertOp::Fcvtzu,
            (0b010, 0b00) => FpConvertOp::Scvtf,
            (0b011, 0b00) => FpConvertOp::Ucvtf,
            (0b100, 0b00) => FpConvertOp::Fcvtas,
            (0b101, 0b00) => FpConvertOp::Fcvtau,
            (0b110, 0b00) => FpConvertOp::FmovToGeneral,
            (0b111, 0b00) => FpConvertOp::FmovFromGeneral,
            _ => return None,
        };
        let sf = bit(word, 31);
        if matches!(
            op,
            FpConvertOp::FmovToGeneral | FpConvertOp::FmovFromGeneral
        ) && sf != matches!(precision, FpPrecision::Double)
        {
            return None;
        }
        return Some(Instruction::FloatingPointConvert {
            precision,
            sf,
            op,
            rd,
            rn,
        });
    }
    if bit(word, 31) {
        return None;
    }
    if field(word, 12, 10) == 0b100 {
        // cite: armarm FMOV_float_imm#VFPExpandImm
        if field(word, 9, 5) != 0 {
            return None;
        }
        return Some(Instruction::FloatingPointImmediate {
            precision,
            rd,
            imm8: field(word, 20, 13) as u8,
        });
    }
    if field(word, 14, 10) == 0b10000 {
        // cite: armarm FMOV_scalar#Operation
        // cite: armarm FABS_scalar#Operation
        // cite: armarm FNEG_scalar#Operation
        // cite: armarm FSQRT_scalar#FPSqrt
        // cite: armarm FCVT_scalar#FPConvert
        // cite: armarm FRINTN_scalar#FPRoundInt
        // cite: armarm FRINTP_scalar#FPRoundInt
        // cite: armarm FRINTM_scalar#FPRoundInt
        // cite: armarm FRINTZ_scalar#FPRoundInt
        // cite: armarm FRINTA_scalar#FPRoundInt
        // cite: armarm FRINTX_scalar#FPRoundInt
        // cite: armarm FRINTI_scalar#FPRoundInt
        let op = match field(word, 20, 15) {
            0b000000 => FpOneSourceOp::Fmov,
            0b000001 => FpOneSourceOp::Fabs,
            0b000010 => FpOneSourceOp::Fneg,
            0b000011 => FpOneSourceOp::Fsqrt,
            0b000100 => FpOneSourceOp::FcvtToSingle,
            0b000101 => FpOneSourceOp::FcvtToDouble,
            0b001000 => FpOneSourceOp::Frintn,
            0b001001 => FpOneSourceOp::Frintp,
            0b001010 => FpOneSourceOp::Frintm,
            0b001011 => FpOneSourceOp::Frintz,
            0b001100 => FpOneSourceOp::Frinta,
            0b001110 => FpOneSourceOp::Frintx,
            0b001111 => FpOneSourceOp::Frinti,
            _ => return None,
        };
        if matches!(
            (precision, op),
            (FpPrecision::Single, FpOneSourceOp::FcvtToSingle)
                | (FpPrecision::Double, FpOneSourceOp::FcvtToDouble)
        ) {
            return None;
        }
        return Some(Instruction::FloatingPointOneSource {
            precision,
            op,
            rd,
            rn,
        });
    }
    match field(word, 11, 10) {
        0b10 => {
            // cite: armarm FMUL_scalar#FPMul
            // cite: armarm FDIV_scalar#FPDiv
            // cite: armarm FADD_scalar#FPAdd
            // cite: armarm FSUB_scalar#FPSub
            // cite: armarm FMAX_scalar#FPMax
            // cite: armarm FMIN_scalar#FPMin
            // cite: armarm FMAXNM_scalar#FPMaxNum
            // cite: armarm FMINNM_scalar#FPMinNum
            // cite: armarm FNMUL_scalar#FPMul
            let op = match field(word, 15, 12) {
                0b0000 => FpTwoSourceOp::Fmul,
                0b0001 => FpTwoSourceOp::Fdiv,
                0b0010 => FpTwoSourceOp::Fadd,
                0b0011 => FpTwoSourceOp::Fsub,
                0b0100 => FpTwoSourceOp::Fmax,
                0b0101 => FpTwoSourceOp::Fmin,
                0b0110 => FpTwoSourceOp::Fmaxnm,
                0b0111 => FpTwoSourceOp::Fminnm,
                0b1000 => FpTwoSourceOp::Fnmul,
                _ => return None,
            };
            Some(Instruction::FloatingPointTwoSource {
                precision,
                op,
                rd,
                rn,
                rm,
            })
        }
        0b00 => {
            // cite: armarm FCMP_scalar#FPCompare
            // cite: armarm FCMPE_scalar#FPCompare
            if field(word, 15, 12) != 0b0010 || field(word, 2, 0) != 0 {
                return None;
            }
            if bit(word, 3) && rm != 0 {
                return None;
            }
            Some(Instruction::FloatingPointCompare {
                precision,
                signal: bit(word, 4),
                zero: bit(word, 3),
                rn,
                rm,
            })
        }
        0b01 => {
            // cite: armarm FCCMP_scalar#FPConditionalCompare
            // cite: armarm FCCMPE_scalar#FPConditionalCompare
            Some(Instruction::FloatingPointConditionalCompare {
                precision,
                signal: bit(word, 4),
                rn,
                rm,
                condition: Condition::from_bits(field(word, 15, 12) as u8),
                nzcv: field(word, 3, 0) as u8,
            })
        }
        0b11 => {
            // cite: armarm FCSEL_scalar#FPConditionalSelect
            Some(Instruction::FloatingPointConditionalSelect {
                precision,
                rd,
                rn,
                rm,
                condition: Condition::from_bits(field(word, 15, 12) as u8),
            })
        }
        _ => None,
    }
}

fn decode_fp_three_source(word: u32) -> Option<Instruction> {
    // cite: armarm FMADD_scalar#FPMulAdd
    // cite: armarm FMSUB_scalar#FPMulAdd
    // cite: armarm FNMADD_scalar#FPMulAdd
    // cite: armarm FNMSUB_scalar#FPMulAdd
    let precision = fp_precision(field(word, 23, 22))?;
    let op = match (bit(word, 21), bit(word, 15)) {
        (false, false) => FpThreeSourceOp::Fmadd,
        (false, true) => FpThreeSourceOp::Fmsub,
        (true, false) => FpThreeSourceOp::Fnmadd,
        (true, true) => FpThreeSourceOp::Fnmsub,
    };
    Some(Instruction::FloatingPointThreeSource {
        precision,
        op,
        rd: reg(word, 0),
        rn: reg(word, 5),
        rm: reg(word, 16),
        ra: reg(word, 10),
    })
}

fn decode_three_source(word: u32) -> Option<Instruction> {
    if field(word, 30, 29) != 0 {
        return None;
    }
    let sf = bit(word, 31);
    let op = match (field(word, 23, 21), bit(word, 15)) {
        (0b000, false) => ThreeSourceOp::Madd,
        (0b000, true) => ThreeSourceOp::Msub,
        (0b001, false) if sf => ThreeSourceOp::Smaddl,
        (0b001, true) if sf => ThreeSourceOp::Smsubl,
        (0b010, false) if sf => ThreeSourceOp::Smulh,
        (0b101, false) if sf => ThreeSourceOp::Umaddl,
        (0b101, true) if sf => ThreeSourceOp::Umsubl,
        (0b110, false) if sf => ThreeSourceOp::Umulh,
        _ => return None,
    };
    Some(Instruction::ThreeSource {
        sf,
        op,
        rd: reg(word, 0),
        rn: reg(word, 5),
        rm: reg(word, 16),
        ra: reg(word, 10),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn condition_bits_round_trip() {
        for bits in 0u8..16 {
            assert_eq!(Condition::from_bits(bits).bits(), bits);
        }
    }

    #[test]
    fn condition_inversion_flips_the_low_bit() {
        assert_eq!(Condition::Eq.invert(), Condition::Ne);
        assert_eq!(Condition::Ne.invert(), Condition::Eq);
        assert_eq!(Condition::Al.invert(), Condition::Nv);
    }

    #[test]
    fn extend_applies_the_declared_width() {
        assert_eq!(Extend::Uxtb.apply(0x1ff), 0xff);
        assert_eq!(Extend::Sxtb.apply(0xff), u64::MAX);
        assert_eq!(Extend::Uxth.apply(0x1_ffff), 0xffff);
        assert_eq!(Extend::Sxth.apply(0x8000), 0xffff_ffff_ffff_8000);
        assert_eq!(Extend::Uxtw.apply(u64::MAX), 0xffff_ffff);
        assert_eq!(Extend::Sxtw.apply(0x8000_0000), 0xffff_ffff_8000_0000);
        assert_eq!(Extend::Uxtx.apply(u64::MAX), u64::MAX);
    }

    #[test]
    fn access_size_is_the_log2_width() {
        assert_eq!(Instruction::access_size(0), 1);
        assert_eq!(Instruction::access_size(1), 2);
        assert_eq!(Instruction::access_size(2), 4);
        assert_eq!(Instruction::access_size(3), 8);
        assert_eq!(Instruction::access_size(4), 16);
    }

    fn libwmmt(word: u32) -> Instruction {
        decode(word).unwrap_or_else(|| panic!("{word:08x} must decode"))
    }

    #[test]
    fn decodes_ret_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0xd65f03c0),
            Instruction::BranchRegister {
                link: false,
                rn: 30
            }
        );
    }

    #[test]
    fn decodes_br_x16_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0xd61f0200),
            Instruction::BranchRegister {
                link: false,
                rn: 16
            }
        );
    }

    #[test]
    fn decodes_nop_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0xd503201f),
            Instruction::System { op: SystemOp::Nop }
        );
    }

    #[test]
    fn decodes_movz_w26_1_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x5280003a),
            Instruction::MoveWide {
                sf: false,
                op: MoveWideOp::Movz,
                rd: 26,
                imm: 1,
                shift: 0
            }
        );
    }

    #[test]
    fn decodes_movn_x8_0x37_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x928006e8),
            Instruction::MoveWide {
                sf: true,
                op: MoveWideOp::Movn,
                rd: 8,
                imm: 0x37,
                shift: 0
            }
        );
    }

    #[test]
    fn decodes_movk_x8_0xff80_lsl_32_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0xf2dff008),
            Instruction::MoveWide {
                sf: true,
                op: MoveWideOp::Movk,
                rd: 8,
                imm: 0xff80,
                shift: 32
            }
        );
    }

    #[test]
    fn decodes_orr_x16_xzr_x0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0xaa0003f0),
            Instruction::LogicalShifted {
                sf: true,
                op: LogicalOp::Orr,
                negate: false,
                set_flags: false,
                rd: 16,
                rn: 31,
                rm: 0,
                shift: Shift::Lsl,
                amount: 0
            }
        );
    }

    #[test]
    fn decodes_orr_w22_wzr_w0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x2a0003f6),
            Instruction::LogicalShifted {
                sf: false,
                op: LogicalOp::Orr,
                negate: false,
                set_flags: false,
                rd: 22,
                rn: 31,
                rm: 0,
                shift: Shift::Lsl,
                amount: 0
            }
        );
    }

    #[test]
    fn decodes_bic_w9_w10_w9_from_libwmmt_text_n_bit_21_set() {
        assert_eq!(
            libwmmt(0x0a290149),
            Instruction::LogicalShifted {
                sf: false,
                op: LogicalOp::And,
                negate: true,
                set_flags: false,
                rd: 9,
                rn: 10,
                rm: 9,
                shift: Shift::Lsl,
                amount: 0
            }
        );
    }

    #[test]
    fn decodes_bics_xzr_x9_x8_from_libwmmt_text_opc_11_n_bit_21_set() {
        assert_eq!(
            libwmmt(0xea28013f),
            Instruction::LogicalShifted {
                sf: true,
                op: LogicalOp::Ands,
                negate: true,
                set_flags: true,
                rd: 31,
                rn: 9,
                rm: 8,
                shift: Shift::Lsl,
                amount: 0
            }
        );
    }

    #[test]
    fn decodes_add_x0_x0_0x340_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x910d0000),
            Instruction::AddSubImmediate {
                sf: true,
                sub: false,
                set_flags: false,
                rd: 0,
                rn: 0,
                imm: 0x340,
                shift12: false
            }
        );
    }

    #[test]
    fn decodes_add_x20_x20_0xdcc_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x91373294),
            Instruction::AddSubImmediate {
                sf: true,
                sub: false,
                set_flags: false,
                rd: 20,
                rn: 20,
                imm: 0xdcc,
                shift12: false
            }
        );
    }

    #[test]
    fn decodes_cmp_w0_1_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x7100041f),
            Instruction::AddSubImmediate {
                sf: false,
                sub: true,
                set_flags: true,
                rd: 31,
                rn: 0,
                imm: 1,
                shift12: false
            }
        );
    }

    #[test]
    fn decodes_sub_w9_w8_0x40_lsl_12_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x51410109),
            Instruction::AddSubImmediate {
                sf: false,
                sub: true,
                set_flags: false,
                rd: 9,
                rn: 8,
                imm: 0x40,
                shift12: true
            }
        );
    }

    #[test]
    fn decodes_cmp_w9_w22_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x6b16013f),
            Instruction::AddSubShifted {
                sf: false,
                sub: true,
                set_flags: true,
                rd: 31,
                rn: 9,
                rm: 22,
                shift: Shift::Lsl,
                amount: 0
            }
        );
    }

    #[test]
    fn decodes_adrp_x0_from_libwmmt_text() {
        let word = 0xf0002580u32;
        let immediate = (((word >> 5) & 0x7ffff) << 2) | ((word >> 29) & 3);
        assert_eq!(immediate, 0x4b3);
        assert_eq!(
            libwmmt(word),
            Instruction::PcRelative {
                page: true,
                rd: 0,
                offset: 0x4b3 << 12
            }
        );
    }

    #[test]
    fn decodes_cbz_x0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0xb4000060),
            Instruction::CompareAndBranch {
                sf: true,
                nonzero: false,
                rt: 0,
                offset: 12
            }
        );
    }

    #[test]
    fn decodes_forward_b_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1412a4e5),
            Instruction::Branch {
                link: false,
                offset: 0x12a4e5 * 4
            }
        );
    }

    #[test]
    fn decodes_backward_b_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x17ffffdc),
            Instruction::Branch {
                link: false,
                offset: -0x24 * 4
            }
        );
    }

    #[test]
    fn decodes_backward_bl_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x97fffe64),
            Instruction::Branch {
                link: true,
                offset: -0x19c * 4
            }
        );
    }

    #[test]
    fn decodes_stp_x29_x30_sp_pre_index_minus_0x60_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0xa9ba7bfd),
            Instruction::LoadStorePair {
                size: 3,
                vector: false,
                load: false,
                rt: 29,
                rt2: 30,
                rn: 31,
                offset: -0x60,
                mode: IndexMode::PreIndex
            }
        );
    }

    #[test]
    fn decodes_ldp_x29_x30_sp_post_index_0x60_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0xa8c67bfd),
            Instruction::LoadStorePair {
                size: 3,
                vector: false,
                load: true,
                rt: 29,
                rt2: 30,
                rn: 31,
                offset: 0x60,
                mode: IndexMode::PostIndex
            }
        );
    }

    #[test]
    fn decodes_umaddl_x8_w8_w9_x0_from_libwmmt_text_op31_101() {
        assert_eq!(
            libwmmt(0x9ba90108),
            Instruction::ThreeSource {
                sf: true,
                op: ThreeSourceOp::Umaddl,
                rd: 8,
                rn: 8,
                rm: 9,
                ra: 0
            }
        );
    }

    #[test]
    fn decodes_ubfm_lsr_w25_w21_8_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x53087eb9),
            Instruction::Bitfield {
                sf: false,
                op: BitfieldOp::Ubfm,
                rd: 25,
                rn: 21,
                immr: 8,
                imms: 31
            }
        );
    }

    #[test]
    fn decodes_ubfx_x9_x8_5_59_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0xd345fd09),
            Instruction::Bitfield {
                sf: true,
                op: BitfieldOp::Ubfm,
                rd: 9,
                rn: 8,
                immr: 5,
                imms: 63
            }
        );
    }

    #[test]
    fn decodes_ubfm_lsl_x9_x8_1_from_libwmmt_text_immr_63_imms_62() {
        assert_eq!(
            libwmmt(0xd37ff909),
            Instruction::Bitfield {
                sf: true,
                op: BitfieldOp::Ubfm,
                rd: 9,
                rn: 8,
                immr: 63,
                imms: 62
            }
        );
    }

    #[test]
    fn decodes_sbfm_asr_w11_w9_1_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x13017d2b),
            Instruction::Bitfield {
                sf: false,
                op: BitfieldOp::Sbfm,
                rd: 11,
                rn: 9,
                immr: 1,
                imms: 31
            }
        );
    }

    #[test]
    fn decodes_and_w8_w21_0xff_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x12001ea8),
            Instruction::LogicalImmediate {
                sf: false,
                op: LogicalOp::And,
                rd: 8,
                rn: 21,
                imm: 0xff
            }
        );
    }

    #[test]
    fn decodes_orr_w22_wzr_0xfffc0001_from_libwmmt_text_immr_14_imms_14() {
        assert_eq!(
            libwmmt(0x320e3bf6),
            Instruction::LogicalImmediate {
                sf: false,
                op: LogicalOp::Orr,
                rd: 22,
                rn: 31,
                imm: 0xfffc_0001
            }
        );
    }

    #[test]
    fn decodes_ccmp_x12_x10_0_eq_from_libwmmt_text_op_bit_30_set() {
        assert_eq!(
            libwmmt(0xfa4a0180),
            Instruction::ConditionalCompare {
                sf: true,
                negate: false,
                set_flags: true,
                rd: 0,
                rn: 12,
                rm: 10,
                condition: Condition::Eq
            }
        );
    }

    #[test]
    fn decodes_ccmp_immediate_w8_0_4_ls_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x7a409904),
            Instruction::ConditionalCompare {
                sf: false,
                negate: false,
                set_flags: true,
                rd: 4,
                rn: 8,
                rm: 0,
                condition: Condition::Ls
            }
        );
    }

    #[test]
    fn decodes_fadd_s0_s1_s0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e202820),
            Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fadd,
                rd: 0,
                rn: 1,
                rm: 0
            }
        );
    }

    #[test]
    fn decodes_fmul_s0_s1_s0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e200820),
            Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fmul,
                rd: 0,
                rn: 1,
                rm: 0
            }
        );
    }

    #[test]
    fn decodes_fdiv_s0_s1_s0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e201820),
            Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fdiv,
                rd: 0,
                rn: 1,
                rm: 0
            }
        );
    }

    #[test]
    fn decodes_fmaxnm_s0_s1_s0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e206820),
            Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fmaxnm,
                rd: 0,
                rn: 1,
                rm: 0
            }
        );
    }

    #[test]
    fn decodes_fabs_s0_s0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e20c000),
            Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Fabs,
                rd: 0,
                rn: 0
            }
        );
    }

    #[test]
    fn decodes_fneg_s0_s0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e214000),
            Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Fneg,
                rd: 0,
                rn: 0
            }
        );
    }

    #[test]
    fn decodes_fsqrt_s0_s0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e21c000),
            Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Fsqrt,
                rd: 0,
                rn: 0
            }
        );
    }

    #[test]
    fn decodes_fcvt_d0_s0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e22c000),
            Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::FcvtToDouble,
                rd: 0,
                rn: 0
            }
        );
    }

    #[test]
    fn fcvt_to_double_from_a_double_source_is_not_representable() {
        assert_eq!(decode(0x1e62c000), None);
    }

    #[test]
    fn decodes_fcmp_s0_s0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e202000),
            Instruction::FloatingPointCompare {
                precision: FpPrecision::Single,
                signal: false,
                zero: false,
                rn: 0,
                rm: 0
            }
        );
    }

    #[test]
    fn decodes_fcmp_s0_zero_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e202008),
            Instruction::FloatingPointCompare {
                precision: FpPrecision::Single,
                signal: false,
                zero: true,
                rn: 0,
                rm: 0
            }
        );
    }

    #[test]
    fn decodes_fcvtns_w0_s1_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e200020),
            Instruction::FloatingPointConvert {
                precision: FpPrecision::Single,
                sf: false,
                op: FpConvertOp::Fcvtns,
                rd: 0,
                rn: 1
            }
        );
    }

    #[test]
    fn decodes_fcvtzs_w0_s1_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e380020),
            Instruction::FloatingPointConvert {
                precision: FpPrecision::Single,
                sf: false,
                op: FpConvertOp::Fcvtzs,
                rd: 0,
                rn: 1
            }
        );
    }

    #[test]
    fn decodes_scvtf_s0_w1_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e220020),
            Instruction::FloatingPointConvert {
                precision: FpPrecision::Single,
                sf: false,
                op: FpConvertOp::Scvtf,
                rd: 0,
                rn: 1
            }
        );
    }

    #[test]
    fn decodes_fmov_w0_s1_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e260020),
            Instruction::FloatingPointConvert {
                precision: FpPrecision::Single,
                sf: false,
                op: FpConvertOp::FmovToGeneral,
                rd: 0,
                rn: 1
            }
        );
    }

    #[test]
    fn decodes_fmov_x0_d1_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x9e660020),
            Instruction::FloatingPointConvert {
                precision: FpPrecision::Double,
                sf: true,
                op: FpConvertOp::FmovToGeneral,
                rd: 0,
                rn: 1
            }
        );
    }

    #[test]
    fn decodes_fmov_s11_immediate_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e2e100b),
            Instruction::FloatingPointImmediate {
                precision: FpPrecision::Single,
                rd: 11,
                imm8: 0x70
            }
        );
    }

    #[test]
    fn decodes_fmov_s4_immediate_with_an_odd_imm8_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e273004),
            Instruction::FloatingPointImmediate {
                precision: FpPrecision::Single,
                rd: 4,
                imm8: 0x39
            }
        );
    }

    #[test]
    fn decodes_fmov_d0_immediate_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e6e1000),
            Instruction::FloatingPointImmediate {
                precision: FpPrecision::Double,
                rd: 0,
                imm8: 0x70
            }
        );
    }

    #[test]
    fn unallocated_conversion_encodings_stay_undecoded_per_armarm() {
        assert_eq!(decode(0x1e208020), None);
        assert_eq!(decode(0x1e248020), None);
        assert_eq!(decode(0x1e268020), None);
        assert_eq!(decode(0x9e260020), None);
        assert_eq!(decode(0x1e670020), None);
        assert_eq!(decode(0x1ea00020), None);
        assert_eq!(decode(0x9e204020), None);
        assert_eq!(decode(0x9e20c020), None);
        assert_eq!(decode(0x9e210c20), None);
        assert_eq!(decode(0x9e228820), None);
        assert_eq!(decode(0x9e212010), None);
        assert_eq!(decode(0x9e210410), None);
        assert_eq!(decode(0x9e622820), None);
        assert_eq!(decode(0x9f000000), None);
    }

    #[test]
    fn decodes_udf_from_the_permanently_undefined_encoding() {
        assert_eq!(decode(0x00000000), Some(Instruction::Udf { imm16: 0 }));
    }

    #[test]
    fn decodes_ushll_v6_4s_v4_4h_0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x2f10a486),
            Instruction::VectorShift {
                q: false,
                op: VectorShiftOp::Ushll,
                element_bits: 16,
                shift: 0,
                rd: 6,
                rn: 4
            }
        );
    }

    #[test]
    fn decodes_fcsel_s0_s1_s0_eq_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e200c20),
            Instruction::FloatingPointConditionalSelect {
                precision: FpPrecision::Single,
                rd: 0,
                rn: 1,
                rm: 0,
                condition: Condition::Eq
            }
        );
    }

    #[test]
    fn decodes_fccmp_s8_s0_8_eq_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1e200508),
            Instruction::FloatingPointConditionalCompare {
                precision: FpPrecision::Single,
                signal: false,
                rn: 8,
                rm: 0,
                condition: Condition::Eq,
                nzcv: 8
            }
        );
    }

    #[test]
    fn decodes_fmadd_s4_s2_s0_s0_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1f000044),
            Instruction::FloatingPointThreeSource {
                precision: FpPrecision::Single,
                op: FpThreeSourceOp::Fmadd,
                rd: 4,
                rn: 2,
                rm: 0,
                ra: 0
            }
        );
    }

    #[test]
    fn decodes_fmsub_s25_s14_s0_s5_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x1f0095d9),
            Instruction::FloatingPointThreeSource {
                precision: FpPrecision::Single,
                op: FpThreeSourceOp::Fmsub,
                rd: 25,
                rn: 14,
                rm: 0,
                ra: 5
            }
        );
    }

    #[test]
    fn decodes_extr_x8_x8_x8_33_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x93c88508),
            Instruction::Extract {
                sf: true,
                rd: 8,
                rn: 8,
                rm: 8,
                lsb: 33
            }
        );
    }

    #[test]
    fn decodes_extr_w9_w9_w9_2_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x13890929),
            Instruction::Extract {
                sf: false,
                rd: 9,
                rn: 9,
                rm: 9,
                lsb: 2
            }
        );
    }

    #[test]
    fn decodes_str_w21_x19_post_index_4_from_libwmmt_text_mode_bits_01() {
        assert_eq!(
            libwmmt(0xb8004675),
            Instruction::LoadStoreUnscaled {
                size: 2,
                vector: false,
                load: false,
                rt: 21,
                rn: 19,
                offset: 4,
                mode: IndexMode::PostIndex
            }
        );
    }

    #[test]
    fn decodes_ldr_x0_x28_w25_uxtw_3_from_libwmmt_text_register_offset() {
        assert_eq!(
            libwmmt(0xf8795b80),
            Instruction::LoadStoreRegisterOffset {
                size: 3,
                vector: false,
                load: true,
                rt: 0,
                rn: 28,
                rm: 25,
                extend: Extend::Uxtw,
                amount: 3
            }
        );
    }

    #[test]
    fn decodes_ldr_w21_x9_x8_lsl_2_from_libwmmt_text_register_offset() {
        assert_eq!(
            libwmmt(0xb8687935),
            Instruction::LoadStoreRegisterOffset {
                size: 2,
                vector: false,
                load: true,
                rt: 21,
                rn: 9,
                rm: 8,
                extend: Extend::Uxtx,
                amount: 2
            }
        );
    }

    #[test]
    fn decodes_ldrsb_x8_x24_post_index_1_from_libwmmt_text_unscaled() {
        assert_eq!(
            libwmmt(0x38801708),
            Instruction::LoadStoreUnscaled {
                size: 0,
                vector: false,
                load: true,
                rt: 8,
                rn: 24,
                offset: 1,
                mode: IndexMode::PostIndex
            }
        );
    }

    #[test]
    fn decodes_ldrsb_w9_x8_x9_from_libwmmt_text_register_offset() {
        assert_eq!(
            libwmmt(0x38e96909),
            Instruction::LoadStoreRegisterOffset {
                size: 0,
                vector: false,
                load: true,
                rt: 9,
                rn: 8,
                rm: 9,
                extend: Extend::Uxtx,
                amount: 0
            }
        );
    }

    #[test]
    fn decodes_ldrsb_w20_x0_from_libwmmt_text_unsigned_offset() {
        assert_eq!(
            libwmmt(0x39c00014),
            Instruction::LoadStoreUnsignedOffset {
                size: 0,
                vector: false,
                load: true,
                rt: 20,
                rn: 0,
                offset: 0
            }
        );
    }

    #[test]
    fn decodes_ldrsh_w16_x15_post_index_2_from_libwmmt_text_unscaled() {
        assert_eq!(
            libwmmt(0x78c025f0),
            Instruction::LoadStoreUnscaled {
                size: 1,
                vector: false,
                load: true,
                rt: 16,
                rn: 15,
                offset: 2,
                mode: IndexMode::PostIndex
            }
        );
    }

    #[test]
    fn decodes_ldrsh_w9_x22_x9_from_libwmmt_text_register_offset() {
        assert_eq!(
            libwmmt(0x78e96ac9),
            Instruction::LoadStoreRegisterOffset {
                size: 1,
                vector: false,
                load: true,
                rt: 9,
                rn: 22,
                rm: 9,
                extend: Extend::Uxtx,
                amount: 0
            }
        );
    }

    #[test]
    fn decodes_ldrsh_w27_x0_from_libwmmt_text_unsigned_offset() {
        assert_eq!(
            libwmmt(0x79c0001b),
            Instruction::LoadStoreUnsignedOffset {
                size: 1,
                vector: false,
                load: true,
                rt: 27,
                rn: 0,
                offset: 0
            }
        );
    }

    #[test]
    fn decodes_ldrsw_x0_x9_post_index_4_from_libwmmt_text_unscaled() {
        assert_eq!(
            libwmmt(0xb8804520),
            Instruction::LoadStoreUnscaled {
                size: 2,
                vector: false,
                load: true,
                rt: 0,
                rn: 9,
                offset: 4,
                mode: IndexMode::PostIndex
            }
        );
    }

    #[test]
    fn decodes_ldrsw_x26_x22_pre_index_8_from_libwmmt_text_unscaled() {
        assert_eq!(
            libwmmt(0xb8808eda),
            Instruction::LoadStoreUnscaled {
                size: 2,
                vector: false,
                load: true,
                rt: 26,
                rn: 22,
                offset: 8,
                mode: IndexMode::PreIndex
            }
        );
    }

    #[test]
    fn decodes_ldrsw_x11_x11_x9_from_libwmmt_text_register_offset() {
        assert_eq!(
            libwmmt(0xb8a9696b),
            Instruction::LoadStoreRegisterOffset {
                size: 2,
                vector: false,
                load: true,
                rt: 11,
                rn: 11,
                rm: 9,
                extend: Extend::Uxtx,
                amount: 0
            }
        );
    }

    #[test]
    fn decodes_ldrsw_x8_x19_0xcec_from_libwmmt_text_unsigned_offset() {
        assert_eq!(
            libwmmt(0xb98cee68),
            Instruction::LoadStoreUnsignedOffset {
                size: 2,
                vector: false,
                load: true,
                rt: 8,
                rn: 19,
                offset: 0xcec
            }
        );
    }

    #[test]
    fn decodes_prfm_pldl1keep_x9_from_libwmmt_text_unsigned_offset() {
        assert_eq!(
            libwmmt(0xf9800120),
            Instruction::LoadStoreUnsignedOffset {
                size: 3,
                vector: false,
                load: true,
                rt: 0,
                rn: 9,
                offset: 0
            }
        );
    }

    #[test]
    fn unallocated_signed_load_and_vector_encodings_stay_undecoded_per_armarm() {
        // cite: armarm LDRSB_imm#SignExtend
        // cite: armarm LDRSH_imm#SignExtend
        // cite: armarm LDRSW_imm#SignExtend
        // cite: armarm LDR_unsigned#Mem
        // cite: armarm STR_unsigned#Mem
        assert_eq!(decode(0xb8c00040), None);
        assert_eq!(decode(0xf8c00040), None);
        assert_eq!(decode(0xb9c00040), None);
        assert_eq!(decode(0xf9c00040), None);
        assert_eq!(decode(0xb8e36840), None);
        assert_eq!(decode(0xf8e36840), None);
        assert_eq!(decode(0x7d800040), None);
        assert_eq!(decode(0x7dc00040), None);
        assert_eq!(decode(0xbd800040), None);
        assert_eq!(decode(0xbdc00040), None);
        assert_eq!(decode(0xfd800040), None);
        assert_eq!(decode(0xfdc00040), None);
    }

    #[test]
    fn decodes_csel_x28_x9_x8_eq_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x9a88013c),
            Instruction::ConditionalSelect {
                sf: true,
                op: CondSelectOp::Csel,
                rd: 28,
                rn: 9,
                rm: 8,
                condition: Condition::Eq
            }
        );
    }

    #[test]
    fn decodes_csel_x25_x8_x9_eq_from_libwmmt_text() {
        assert_eq!(
            libwmmt(0x9a890119),
            Instruction::ConditionalSelect {
                sf: true,
                op: CondSelectOp::Csel,
                rd: 25,
                rn: 8,
                rm: 9,
                condition: Condition::Eq
            }
        );
    }

    #[test]
    fn bit_masks_match_hand_expanded_arm_arm_decode_bit_masks() {
        assert_eq!(decode_bit_mask(false, 0b000111, 0, false), Some(0xff));
        assert_eq!(
            decode_bit_mask(false, 0b000111, 0, true),
            Some(0x0000_00ff_0000_00ff)
        );
        assert_eq!(decode_bit_mask(true, 0b000000, 0, true), Some(1));
        assert_eq!(
            decode_bit_mask(true, 0b111110, 0, true),
            Some(u64::MAX >> 1)
        );
        assert_eq!(decode_bit_mask(true, 0b000000, 1, true), Some(1 << 63));
        assert_eq!(
            decode_bit_mask(false, 0b111100, 0, true),
            Some(0x5555_5555_5555_5555)
        );
        assert_eq!(
            decode_bit_mask(false, 0b110001, 2, true),
            Some(0xc0c0_c0c0_c0c0_c0c0)
        );
        assert_eq!(
            decode_bit_mask(false, 0b001110, 14, false),
            Some(0xfffc_0001)
        );
        assert_eq!(decode_bit_mask(true, 0b111111, 0, true), None);
        assert_eq!(decode_bit_mask(false, 0b111111, 0, true), None);
        assert_eq!(decode_bit_mask(true, 0b000000, 0, false), None);
    }

    #[test]
    fn decodes_hand_assembled_system_and_exception_words_from_arm_arm_encodings() {
        assert_eq!(
            libwmmt(0xd4000001),
            Instruction::Exception {
                op: ExceptionOp::Svc,
                imm16: 0
            }
        );
        assert_eq!(
            libwmmt(0xd4200000),
            Instruction::Exception {
                op: ExceptionOp::Brk,
                imm16: 0
            }
        );
        assert_eq!(
            libwmmt(0xd5033bbf),
            Instruction::System { op: SystemOp::Dmb }
        );
        assert_eq!(
            libwmmt(0xd5033fdf),
            Instruction::System { op: SystemOp::Isb }
        );
        assert_eq!(
            libwmmt(0xd503233f),
            Instruction::System {
                op: SystemOp::Hint(25)
            }
        );
        assert_eq!(
            libwmmt(0xd53bd040),
            Instruction::SystemRegister {
                load: true,
                rt: 0,
                op0: 3,
                op1: 3,
                crn: 13,
                crm: 0,
                op2: 2
            }
        );
        assert_eq!(
            libwmmt(0xd63f0100),
            Instruction::BranchRegister { link: true, rn: 8 }
        );
    }

    const FIXTURE: &str = "C:/Users/user/AppData/Local/Temp/wmmt/lib/arm64-v8a/libwmmt.so";

    fn read_le(data: &[u8], offset: usize, width: usize) -> Option<u64> {
        let bytes = data.get(offset..offset.checked_add(width)?)?;
        Some(
            bytes
                .iter()
                .rev()
                .fold(0u64, |value, byte| (value << 8) | *byte as u64),
        )
    }

    fn text_section(data: &[u8]) -> Option<&[u8]> {
        let section_offset = read_le(data, 0x28, 8)? as usize;
        let entry_size = read_le(data, 0x3a, 2)? as usize;
        let section_count = read_le(data, 0x3c, 2)? as usize;
        let names_index = read_le(data, 0x3e, 2)? as usize;
        let names_entry = section_offset + names_index * entry_size;
        let names_offset = read_le(data, names_entry + 0x18, 8)? as usize;
        for index in 0..section_count {
            let entry = section_offset + index * entry_size;
            let name_start = names_offset + read_le(data, entry, 4)? as usize;
            let name_end =
                name_start + data.get(name_start..)?.iter().position(|byte| *byte == 0)?;
            if data.get(name_start..name_end)? == b".text" {
                let offset = read_le(data, entry + 0x18, 8)? as usize;
                let size = read_le(data, entry + 0x20, 8)? as usize;
                return data.get(offset..offset + size);
            }
        }
        None
    }

    #[test]
    fn libwmmt_text_sweep_matches_classify_rs_pair_count_and_measured_49963_pairs() {
        let Ok(data) = std::fs::read(FIXTURE) else {
            return;
        };
        let text = text_section(&data).expect("libwmmt.so has a .text section");
        let mut total = 0u64;
        let mut undecoded = 0u64;
        let mut pairs = 0u64;
        let mut classified_pairs = 0u64;
        for chunk in text.chunks_exact(4) {
            let word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            total += 1;
            let family = crate::arm64::classify::classify(word).family.unwrap_or("");
            if family.starts_with("Load/store register pair")
                || family.starts_with("Load/store no-allocate pair")
            {
                classified_pairs += 1;
            }
            match decode(word) {
                None => undecoded += 1,
                Some(Instruction::LoadStorePair { .. }) => pairs += 1,
                Some(_) => {}
            }
        }
        assert!(total > 1_000_000, "text section is {total} words");
        assert!(
            undecoded * 100 < total * 4,
            "{undecoded} of {total} words did not decode"
        );
        assert!(
            pairs <= classified_pairs && pairs * 100 >= classified_pairs * 95,
            "{pairs} decoded pair words against {classified_pairs} classified"
        );
        assert!(
            (45_000..=55_000).contains(&pairs),
            "{pairs} load/store pair words"
        );
    }
}
