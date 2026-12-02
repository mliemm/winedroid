use crate::arm64::decode::{
    decode, BitfieldOp, CondSelectOp, Condition, ExceptionOp, FpConvertOp, FpOneSourceOp,
    FpPrecision, FpThreeSourceOp, FpTwoSourceOp, IndexMode, Instruction, LogicalOp, MoveWideOp,
    OneSourceOp, Shift, SystemOp, ThreeSourceOp, TwoSourceOp, VectorAcrossLanesOp,
    VectorByElementOp, VectorCopyOp, VectorImmediateOp, VectorPermuteOp, VectorShiftOp,
    VectorThreeSameOp, VectorTwoRegMiscOp,
};
use crate::arm64::memory::{AddressSpace, Fault};
use crate::arm64::regs::Registers;
use crate::arm64::syscall::{SyscallHandler, SyscallOutcome};
use crate::arm64::{mask_for, sign_extend, truncate_to, width, INSTRUCTION_SIZE};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    Returned { pc: u64 },
    Syscall { pc: u64, number: u64 },
    UnsupportedInstruction { pc: u64, word: u32 },
    Fault { pc: u64, fault: Fault },
    BudgetExhausted { pc: u64 },
}

impl StopReason {
    pub fn pc(&self) -> u64 {
        match self {
            Self::Returned { pc }
            | Self::Syscall { pc, .. }
            | Self::UnsupportedInstruction { pc, .. }
            | Self::Fault { pc, .. }
            | Self::BudgetExhausted { pc } => *pc,
        }
    }
}

const TPIDR_EL0: (u8, u8, u8, u8, u8) = (3, 3, 13, 0, 2);
const NZCV: (u8, u8, u8, u8, u8) = (3, 3, 4, 2, 0);
const FPCR: (u8, u8, u8, u8, u8) = (3, 3, 4, 4, 0);
const FPSR: (u8, u8, u8, u8, u8) = (3, 3, 4, 4, 1);

pub struct Interpreter<'a> {
    pub registers: Registers,
    pub memory: &'a mut AddressSpace,
    pub syscalls: &'a mut dyn SyscallHandler,
    pub budget: u64,
    pub executed: u64,
    pub thread_pointer: u64,
    pub word: u32,
}

impl<'a> Interpreter<'a> {
    pub fn new(
        registers: Registers,
        memory: &'a mut AddressSpace,
        syscalls: &'a mut dyn SyscallHandler,
        budget: u64,
    ) -> Self {
        Self {
            registers,
            memory,
            syscalls,
            budget,
            executed: 0,
            thread_pointer: 0,
            word: 0,
        }
    }

    pub fn step(&mut self) -> Option<StopReason> {
        let pc = self.registers.pc;
        let word = match self.memory.read_u32(pc) {
            Ok(word) => word,
            Err(fault) => return Some(StopReason::Fault { pc, fault }),
        };
        self.word = word;
        let Some(instruction) = decode(word) else {
            crate::missing::record(
                "AArch64 instruction",
                &format!("undecoded word {word:#010x} at pc {pc:#x}"),
            );
            return Some(StopReason::UnsupportedInstruction { pc, word });
        };
        self.executed += 1;
        self.execute(instruction).err()
    }

    pub fn run(&mut self) -> StopReason {
        loop {
            if self.executed >= self.budget {
                return StopReason::BudgetExhausted {
                    pc: self.registers.pc,
                };
            }
            if let Some(reason) = self.step() {
                return reason;
            }
        }
    }

    fn unsupported(&self, primitive: &str, what: &str) -> StopReason {
        let pc = self.registers.pc;
        crate::missing::record(
            primitive,
            &format!("{what} word {:#010x} at pc {pc:#x}", self.word),
        );
        StopReason::UnsupportedInstruction {
            pc,
            word: self.word,
        }
    }

    fn fault(&self, fault: Fault) -> StopReason {
        StopReason::Fault {
            pc: self.registers.pc,
            fault,
        }
    }

    fn holds(&self, condition: Condition) -> bool {
        let bits = condition.bits();
        if bits >> 1 == 0b111 {
            true
        } else {
            self.registers.condition_holds(bits)
        }
    }

    fn read_fp(&self, index: u8, precision: FpPrecision) -> f64 {
        let bits = self.registers.read_vector(index);
        match precision {
            FpPrecision::Single => f64::from(f32::from_bits(bits as u32)),
            FpPrecision::Double => f64::from_bits(bits as u64),
        }
    }

    fn write_fp(&mut self, index: u8, precision: FpPrecision, value: f64) {
        let bits = match precision {
            FpPrecision::Single => u128::from((value as f32).to_bits()),
            FpPrecision::Double => u128::from(value.to_bits()),
        };
        self.registers.write_vector(index, bits);
    }

    fn fp_two_source(&mut self, precision: FpPrecision, op: FpTwoSourceOp, rd: u8, rn: u8, rm: u8) {
        let n = self.registers.read_vector(rn);
        let m = self.registers.read_vector(rm);
        let result = match precision {
            FpPrecision::Single => u128::from(
                fp_two_source_f32(op, f32::from_bits(n as u32), f32::from_bits(m as u32)).to_bits(),
            ),
            FpPrecision::Double => u128::from(
                fp_two_source_f64(op, f64::from_bits(n as u64), f64::from_bits(m as u64)).to_bits(),
            ),
        };
        self.registers.write_vector(rd, result);
    }

    fn fp_one_source(&mut self, precision: FpPrecision, op: FpOneSourceOp, rd: u8, rn: u8) {
        let bits = self.registers.read_vector(rn);
        let result = match (precision, op) {
            (FpPrecision::Single, FpOneSourceOp::FcvtToDouble) => {
                u128::from(f64::from(f32::from_bits(bits as u32)).to_bits())
            }
            (FpPrecision::Double, FpOneSourceOp::FcvtToSingle) => {
                u128::from((f64::from_bits(bits as u64) as f32).to_bits())
            }
            (FpPrecision::Single, op) => {
                u128::from(fp_one_source_f32(op, f32::from_bits(bits as u32)).to_bits())
            }
            (FpPrecision::Double, op) => {
                u128::from(fp_one_source_f64(op, f64::from_bits(bits as u64)).to_bits())
            }
        };
        self.registers.write_vector(rd, result);
    }

    fn fp_three_source(
        &mut self,
        precision: FpPrecision,
        op: FpThreeSourceOp,
        rd: u8,
        rn: u8,
        rm: u8,
        ra: u8,
    ) {
        let n = self.registers.read_vector(rn);
        let m = self.registers.read_vector(rm);
        let a = self.registers.read_vector(ra);
        let result = match precision {
            FpPrecision::Single => u128::from(
                fp_three_source_f32(
                    op,
                    f32::from_bits(n as u32),
                    f32::from_bits(m as u32),
                    f32::from_bits(a as u32),
                )
                .to_bits(),
            ),
            FpPrecision::Double => u128::from(
                fp_three_source_f64(
                    op,
                    f64::from_bits(n as u64),
                    f64::from_bits(m as u64),
                    f64::from_bits(a as u64),
                )
                .to_bits(),
            ),
        };
        self.registers.write_vector(rd, result);
    }

    fn fp_convert(&mut self, precision: FpPrecision, sf: bool, op: FpConvertOp, rd: u8, rn: u8) {
        let bits = self.registers.read_vector(rn);
        let value = match precision {
            FpPrecision::Single => f64::from(f32::from_bits(bits as u32)),
            FpPrecision::Double => f64::from_bits(bits as u64),
        };
        let raw = self.registers.read(rn);
        let integer = if sf { raw } else { u64::from(raw as u32) };
        let signed = if sf {
            raw as i64
        } else {
            i64::from(raw as u32 as i32)
        };
        match op {
            FpConvertOp::Fcvtns => {
                let result = fp_to_signed(value.round_ties_even(), sf);
                self.registers.write(rd, result);
            }
            FpConvertOp::Fcvtnu => {
                let result = fp_to_unsigned(value.round_ties_even(), sf);
                self.registers.write(rd, result);
            }
            FpConvertOp::Fcvtas => {
                let result = fp_to_signed(value.round(), sf);
                self.registers.write(rd, result);
            }
            FpConvertOp::Fcvtau => {
                let result = fp_to_unsigned(value.round(), sf);
                self.registers.write(rd, result);
            }
            FpConvertOp::Fcvtps => {
                let result = fp_to_signed(value.ceil(), sf);
                self.registers.write(rd, result);
            }
            FpConvertOp::Fcvtpu => {
                let result = fp_to_unsigned(value.ceil(), sf);
                self.registers.write(rd, result);
            }
            FpConvertOp::Fcvtms => {
                let result = fp_to_signed(value.floor(), sf);
                self.registers.write(rd, result);
            }
            FpConvertOp::Fcvtmu => {
                let result = fp_to_unsigned(value.floor(), sf);
                self.registers.write(rd, result);
            }
            FpConvertOp::Fcvtzs => {
                let result = fp_to_signed(value.trunc(), sf);
                self.registers.write(rd, result);
            }
            FpConvertOp::Fcvtzu => {
                let result = fp_to_unsigned(value.trunc(), sf);
                self.registers.write(rd, result);
            }
            FpConvertOp::Scvtf => {
                self.write_fp(rd, precision, signed as f64);
            }
            FpConvertOp::Ucvtf => {
                self.write_fp(rd, precision, integer as f64);
            }
            FpConvertOp::FmovToGeneral => {
                let mask = match precision {
                    FpPrecision::Single => u128::from(u32::MAX),
                    FpPrecision::Double => u128::from(u64::MAX),
                };
                self.registers.write(rd, (bits & mask) as u64);
            }
            FpConvertOp::FmovFromGeneral => {
                let mask = match precision {
                    FpPrecision::Single => u128::from(u32::MAX),
                    FpPrecision::Double => u128::from(u64::MAX),
                };
                self.registers.write_vector(rd, u128::from(integer) & mask);
            }
        }
    }

    fn branch_to(&mut self, target: u64) -> Result<(), StopReason> {
        let pc = self.registers.pc;
        self.registers.pc = target;
        if target == 0 {
            Err(StopReason::Returned { pc })
        } else {
            Ok(())
        }
    }

    fn load(&self, address: u64, size: u8) -> Result<u64, StopReason> {
        let value = match size {
            0 => self.memory.read_u8(address).map(u64::from),
            1 => self.memory.read_u16(address).map(u64::from),
            2 => self.memory.read_u32(address).map(u64::from),
            _ => self.memory.read_u64(address),
        };
        value.map_err(|fault| self.fault(fault))
    }

    fn store(&mut self, address: u64, size: u8, value: u64) -> Result<(), StopReason> {
        let result = match size {
            0 => self.memory.write_u8(address, value as u8),
            1 => self.memory.write_u16(address, value as u16),
            2 => self.memory.write_u32(address, value as u32),
            _ => self.memory.write_u64(address, value),
        };
        result.map_err(|fault| self.fault(fault))
    }

    fn single_transfer(
        &mut self,
        size: u8,
        vector: bool,
        load: bool,
        rt: u8,
        address: u64,
    ) -> Result<(), StopReason> {
        if vector {
            return self.simd_transfer(size, load, rt, address);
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
        let opc = (self.word >> 22) & 0b11;
        if !load && opc & 0b10 == 0 {
            return self.store(address, size, self.registers.read(rt));
        }
        match (size, opc) {
            (3, 0b10) => Ok(()),
            (_, 0b10) => {
                let value = self.load(address, size)?;
                let bits = 8u32 << size;
                self.registers.write(rt, sign_extend(value, bits) as u64);
                Ok(())
            }
            (_, 0b11) => {
                let value = self.load(address, size)?;
                let bits = 8u32 << size;
                self.registers
                    .write(rt, truncate_to(sign_extend(value, bits) as u64, false));
                Ok(())
            }
            _ => {
                let value = self.load(address, size)?;
                self.registers.write(rt, value);
                Ok(())
            }
        }
    }

    fn simd_transfer(
        &mut self,
        size: u8,
        load: bool,
        rt: u8,
        address: u64,
    ) -> Result<(), StopReason> {
        // cite: armarm LDR_imm_fpsimd#V
        // cite: armarm STR_imm_fpsimd#Mem
        // cite: armarm LDR_reg_fpsimd#V
        // cite: armarm STR_reg_fpsimd#Mem
        // cite: armarm LDUR_fpsimd#V
        // cite: armarm STUR_fpsimd#Mem
        if load {
            let bits = if size == 4 {
                self.memory
                    .read_u128(address)
                    .map_err(|fault| self.fault(fault))?
            } else {
                u128::from(self.load(address, size)?)
            };
            self.registers.write_vector(rt, bits);
            return Ok(());
        }
        let bits = self.registers.read_vector(rt);
        if size == 4 {
            self.memory
                .write_u128(address, bits)
                .map_err(|fault| self.fault(fault))
        } else {
            self.store(address, size, bits as u64)
        }
    }

    fn indexed_address(&self, rn: u8, offset: i64, mode: IndexMode) -> (u64, Option<u64>) {
        let base = self.registers.read_sp(rn);
        let moved = base.wrapping_add(offset as u64);
        match mode {
            IndexMode::Offset => (moved, None),
            IndexMode::PreIndex => (moved, Some(moved)),
            IndexMode::PostIndex => (base, Some(moved)),
        }
    }

    fn system_register(
        &mut self,
        load: bool,
        rt: u8,
        key: (u8, u8, u8, u8, u8),
    ) -> Result<(), StopReason> {
        match (key, load) {
            (TPIDR_EL0, true) => self.registers.write(rt, self.thread_pointer),
            (TPIDR_EL0, false) => self.thread_pointer = self.registers.read(rt),
            (NZCV, true) => self.registers.write(rt, u64::from(self.registers.nzcv())),
            (NZCV, false) => self.registers.set_nzcv_bits(self.registers.read(rt) as u32),
            (FPCR, true) => self.registers.write(rt, u64::from(self.registers.fpcr)),
            (FPCR, false) => self.registers.fpcr = self.registers.read(rt) as u32,
            (FPSR, true) => self.registers.write(rt, u64::from(self.registers.fpsr)),
            (FPSR, false) => self.registers.fpsr = self.registers.read(rt) as u32,
            ((op0, op1, crn, crm, op2), _) => {
                let kind = if load { "MRS" } else { "MSR" };
                crate::missing::record(
                    "AArch64 system register",
                    &format!(
                        "{kind} S{op0}_{op1}_C{crn}_C{crm}_{op2} word {:#010x} at pc {:#x}",
                        self.word, self.registers.pc
                    ),
                );
            }
        }
        Ok(())
    }

    pub fn execute(&mut self, instruction: Instruction) -> Result<(), StopReason> {
        let pc = self.registers.pc;
        let next = pc.wrapping_add(INSTRUCTION_SIZE);
        match instruction {
            Instruction::AddSubImmediate {
                sf,
                sub,
                set_flags,
                rd,
                rn,
                imm,
                shift12,
            } => {
                let right = truncate_to(if shift12 { imm << 12 } else { imm }, sf);
                let left = truncate_to(self.registers.read_sp(rn), sf);
                let result = add_sub(&mut self.registers, left, right, sub, set_flags, sf);
                if set_flags {
                    self.registers.write(rd, result);
                } else {
                    self.registers.write_sp(rd, result);
                }
            }
            Instruction::AddSubShifted {
                sf,
                sub,
                set_flags,
                rd,
                rn,
                rm,
                shift,
                amount,
            } => {
                let left = truncate_to(self.registers.read(rn), sf);
                let right = shift_value(self.registers.read(rm), shift, amount, sf);
                let result = add_sub(&mut self.registers, left, right, sub, set_flags, sf);
                self.registers.write(rd, result);
            }
            Instruction::AddSubExtended {
                sf,
                sub,
                set_flags,
                rd,
                rn,
                rm,
                extend,
                amount,
            } => {
                let left = truncate_to(self.registers.read_sp(rn), sf);
                let right = truncate_to(extend.apply(self.registers.read(rm)) << (amount & 63), sf);
                let result = add_sub(&mut self.registers, left, right, sub, set_flags, sf);
                if set_flags {
                    self.registers.write(rd, result);
                } else {
                    self.registers.write_sp(rd, result);
                }
            }
            Instruction::LogicalImmediate {
                sf,
                op,
                rd,
                rn,
                imm,
            } => {
                let left = truncate_to(self.registers.read(rn), sf);
                let result = truncate_to(logical(op, left, imm), sf);
                if op == LogicalOp::Ands {
                    self.registers.set_logical_flags(result, sf);
                    self.registers.write(rd, result);
                } else {
                    self.registers.write_sp(rd, result);
                }
            }
            Instruction::LogicalShifted {
                sf,
                op,
                negate,
                set_flags,
                rd,
                rn,
                rm,
                shift,
                amount,
            } => {
                let left = truncate_to(self.registers.read(rn), sf);
                let mut right = shift_value(self.registers.read(rm), shift, amount, sf);
                if negate {
                    right = truncate_to(!right, sf);
                }
                let result = truncate_to(logical(op, left, right), sf);
                if set_flags || op == LogicalOp::Ands {
                    self.registers.set_logical_flags(result, sf);
                }
                self.registers.write(rd, result);
            }
            Instruction::MoveWide {
                sf,
                op,
                rd,
                imm,
                shift,
            } => {
                let bits = u32::from(if shift < 4 { shift * 16 } else { shift }) & 63;
                let placed = u64::from(imm) << bits;
                let result = match op {
                    MoveWideOp::Movz => placed,
                    MoveWideOp::Movn => !placed,
                    MoveWideOp::Movk => (self.registers.read(rd) & !(0xffffu64 << bits)) | placed,
                };
                self.registers.write(rd, truncate_to(result, sf));
            }
            Instruction::Bitfield {
                sf,
                op,
                rd,
                rn,
                immr,
                imms,
            } => {
                let destination = self.registers.read(rd);
                let source = self.registers.read(rn);
                let result = bitfield(op, sf, destination, source, immr, imms);
                self.registers.write(rd, result);
            }
            Instruction::Extract {
                sf,
                rd,
                rn,
                rm,
                lsb,
            } => {
                let bits = width(sf);
                let lsb = u32::from(lsb) & (bits - 1);
                let high = truncate_to(self.registers.read(rn), sf);
                let low = truncate_to(self.registers.read(rm), sf);
                let result = if lsb == 0 {
                    low
                } else {
                    (low >> lsb) | (high << (bits - lsb))
                };
                self.registers.write(rd, truncate_to(result, sf));
            }
            Instruction::PcRelative { page, rd, offset } => {
                let base = if page { pc & !0xfff } else { pc };
                self.registers.write(rd, base.wrapping_add(offset as u64));
            }
            Instruction::ConditionalSelect {
                sf,
                op,
                rd,
                rn,
                rm,
                condition,
            } => {
                let result = if self.holds(condition) {
                    self.registers.read(rn)
                } else {
                    let value = self.registers.read(rm);
                    match op {
                        CondSelectOp::Csel => value,
                        CondSelectOp::Csinc => value.wrapping_add(1),
                        CondSelectOp::Csinv => !value,
                        CondSelectOp::Csneg => value.wrapping_neg(),
                    }
                };
                self.registers.write(rd, truncate_to(result, sf));
            }
            Instruction::ConditionalCompare {
                sf,
                negate,
                set_flags: _,
                rd,
                rn,
                rm,
                condition,
            } => {
                if self.holds(condition) {
                    let left = truncate_to(self.registers.read(rn), sf);
                    let immediate_form = self.word & 0x3fe0_0c10 == 0x3a40_0800;
                    let right = if immediate_form {
                        u64::from(rm & 0x1f)
                    } else {
                        truncate_to(self.registers.read(rm), sf)
                    };
                    add_sub(&mut self.registers, left, right, !negate, true, sf);
                } else {
                    self.registers.set_nzcv_bits(u32::from(rd & 0xf) << 28);
                }
            }
            Instruction::OneSource { sf, op, rd, rn } => {
                let value = truncate_to(self.registers.read(rn), sf);
                let result = one_source(op, sf, value);
                self.registers.write(rd, result);
            }
            Instruction::TwoSource { sf, op, rd, rn, rm } => {
                let left = truncate_to(self.registers.read(rn), sf);
                let right = truncate_to(self.registers.read(rm), sf);
                let result = two_source(op, sf, left, right);
                self.registers.write(rd, truncate_to(result, sf));
            }
            Instruction::ThreeSource {
                sf,
                op,
                rd,
                rn,
                rm,
                ra,
            } => {
                let n = self.registers.read(rn);
                let m = self.registers.read(rm);
                let a = self.registers.read(ra);
                let result = three_source(op, sf, n, m, a);
                self.registers.write(rd, result);
            }
            Instruction::FloatingPointTwoSource {
                precision,
                op,
                rd,
                rn,
                rm,
            } => self.fp_two_source(precision, op, rd, rn, rm),
            Instruction::FloatingPointOneSource {
                precision,
                op,
                rd,
                rn,
            } => self.fp_one_source(precision, op, rd, rn),
            Instruction::FloatingPointCompare {
                precision,
                signal: _,
                zero,
                rn,
                rm,
            } => {
                let left = self.read_fp(rn, precision);
                let right = if zero {
                    0.0
                } else {
                    self.read_fp(rm, precision)
                };
                let (n, z, c, v) = fp_compare(left, right);
                self.registers.set_nzcv(n, z, c, v);
            }
            Instruction::FloatingPointConditionalCompare {
                precision,
                signal: _,
                rn,
                rm,
                condition,
                nzcv,
            } => {
                if self.holds(condition) {
                    let left = self.read_fp(rn, precision);
                    let right = self.read_fp(rm, precision);
                    let (n, z, c, v) = fp_compare(left, right);
                    self.registers.set_nzcv(n, z, c, v);
                } else {
                    self.registers.set_nzcv_bits(u32::from(nzcv) << 28);
                }
            }
            Instruction::FloatingPointConditionalSelect {
                precision,
                rd,
                rn,
                rm,
                condition,
            } => {
                let source = if self.holds(condition) { rn } else { rm };
                let bits = self.registers.read_vector(source);
                let mask = match precision {
                    FpPrecision::Single => u128::from(u32::MAX),
                    FpPrecision::Double => u128::from(u64::MAX),
                };
                self.registers.write_vector(rd, bits & mask);
            }
            Instruction::FloatingPointThreeSource {
                precision,
                op,
                rd,
                rn,
                rm,
                ra,
            } => self.fp_three_source(precision, op, rd, rn, rm, ra),
            Instruction::FloatingPointConvert {
                precision,
                sf,
                op,
                rd,
                rn,
            } => self.fp_convert(precision, sf, op, rd, rn),
            Instruction::FloatingPointImmediate {
                precision,
                rd,
                imm8,
            } => {
                let bits = vfp_expand_imm(imm8, precision);
                self.registers.write_vector(rd, bits);
            }
            Instruction::VectorImmediate {
                q,
                op,
                element_bits,
                shift,
                rd,
                imm8,
            } => {
                let lanes = if q {
                    128 / u32::from(element_bits)
                } else {
                    64 / u32::from(element_bits)
                };
                let raw = match op {
                    VectorImmediateOp::Fmov => vfp_expand_imm(imm8, FpPrecision::Single) as u64,
                    VectorImmediateOp::Movi if element_bits == 64 => {
                        u64::from(imm8) * 0x0101_0101_0101_0101
                    }
                    _ => u64::from(imm8) << shift,
                };
                let element = match op {
                    VectorImmediateOp::Mvni | VectorImmediateOp::Bic => !raw,
                    _ => raw,
                };
                let element_mask = if element_bits == 64 {
                    u64::MAX
                } else {
                    (1u64 << element_bits) - 1
                };
                let element = element & element_mask;
                let mut value = 0u128;
                for lane in 0..lanes {
                    value |= u128::from(element) << (lane * u32::from(element_bits));
                }
                let width_mask = if q { u128::MAX } else { u128::from(u64::MAX) };
                let existing = self.registers.read_vector(rd);
                let result = match op {
                    VectorImmediateOp::Orr => (existing | value) & width_mask,
                    VectorImmediateOp::Bic => (existing & !value) & width_mask,
                    _ => value,
                };
                self.registers.write_vector(rd, result);
            }
            Instruction::VectorTwoRegMisc {
                q,
                op,
                element_bits,
                rd,
                rn,
            } => {
                let n = self.registers.read_vector(rn);
                let width_mask = if q { u128::MAX } else { u128::from(u64::MAX) };
                let result = match op {
                    VectorTwoRegMiscOp::Mvn => !n & width_mask,
                    VectorTwoRegMiscOp::Cnt => {
                        let mut value = 0u128;
                        for lane in 0..16u8 {
                            let byte = read_lane(n, 8, lane).count_ones();
                            write_lane(&mut value, 8, lane, u64::from(byte));
                        }
                        value & width_mask
                    }
                    VectorTwoRegMiscOp::Xtn => {
                        let source_bits = element_bits * 2;
                        let lanes = 64 / u32::from(element_bits);
                        let mut value = if q { self.registers.read_vector(rd) } else { 0 };
                        for lane in 0..lanes {
                            let element = read_lane(n, source_bits, lane as u8);
                            let target = if q { lane + lanes } else { lane };
                            write_lane(&mut value, element_bits, target as u8, element);
                        }
                        value
                    }
                    VectorTwoRegMiscOp::Saddw => {
                        let source_bits = element_bits / 2;
                        let lanes = 128 / u32::from(element_bits);
                        let mut value = 0u128;
                        for lane in 0..lanes {
                            let index = lane as u8;
                            let a = read_lane(n, element_bits, index);
                            let source = if q { index + lanes as u8 } else { index };
                            let b = read_lane(self.registers.read_vector(rd), source_bits, source);
                            let widened = sign_extend(b, u32::from(source_bits)) as u64;
                            write_lane(&mut value, element_bits, index, a.wrapping_add(widened));
                        }
                        value
                    }
                    VectorTwoRegMiscOp::Rev64 => {
                        let lanes = 128 / u32::from(element_bits);
                        let per_half = 64 / u32::from(element_bits);
                        let mut value = 0u128;
                        for lane in 0..lanes {
                            let half = lane / per_half;
                            let offset = lane % per_half;
                            let source = half * per_half + (per_half - 1 - offset);
                            let element = read_lane(n, element_bits, source as u8);
                            write_lane(&mut value, element_bits, lane as u8, element);
                        }
                        value
                    }
                    _ => {
                        let lanes = if q {
                            128 / u32::from(element_bits)
                        } else {
                            64 / u32::from(element_bits)
                        };
                        let mut value = 0u128;
                        for lane in 0..lanes {
                            let index = lane as u8;
                            let a = read_lane(n, element_bits, index);
                            let r = match op {
                                VectorTwoRegMiscOp::Scvtf => {
                                    let v = sign_extend(a, u32::from(element_bits)) as f64;
                                    if element_bits == 64 {
                                        v.to_bits()
                                    } else {
                                        u64::from((v as f32).to_bits())
                                    }
                                }
                                VectorTwoRegMiscOp::Ucvtf => {
                                    let v = a as f64;
                                    if element_bits == 64 {
                                        v.to_bits()
                                    } else {
                                        u64::from((v as f32).to_bits())
                                    }
                                }
                                VectorTwoRegMiscOp::Fcvtzs => {
                                    let v = if element_bits == 64 {
                                        f64::from_bits(a)
                                    } else {
                                        f64::from(f32::from_bits(a as u32))
                                    };
                                    fp_to_signed(v.trunc(), element_bits == 64)
                                }
                                VectorTwoRegMiscOp::Fneg => a ^ (1u64 << (element_bits - 1)),
                                VectorTwoRegMiscOp::Neg => (0u64).wrapping_sub(a),
                                VectorTwoRegMiscOp::CmeqZero => {
                                    if a == 0 {
                                        if element_bits == 64 {
                                            u64::MAX
                                        } else {
                                            (1u64 << element_bits) - 1
                                        }
                                    } else {
                                        0
                                    }
                                }
                                VectorTwoRegMiscOp::CmgtZero => {
                                    if sign_extend(a, u32::from(element_bits)) > 0 {
                                        if element_bits == 64 {
                                            u64::MAX
                                        } else {
                                            (1u64 << element_bits) - 1
                                        }
                                    } else {
                                        0
                                    }
                                }
                                VectorTwoRegMiscOp::CmltZero => {
                                    if sign_extend(a, u32::from(element_bits)) < 0 {
                                        if element_bits == 64 {
                                            u64::MAX
                                        } else {
                                            (1u64 << element_bits) - 1
                                        }
                                    } else {
                                        0
                                    }
                                }
                                _ => {
                                    return Err(
                                        self.unsupported("AArch64 SIMD two register", "misc")
                                    )
                                }
                            };
                            write_lane(&mut value, element_bits, index, r);
                        }
                        value
                    }
                };
                self.registers.write_vector(rd, result);
            }
            Instruction::VectorShift {
                q,
                op,
                element_bits,
                shift,
                rd,
                rn,
            } => {
                let n = self.registers.read_vector(rn);
                let d = self.registers.read_vector(rd);
                let widening = matches!(op, VectorShiftOp::Sshll | VectorShiftOp::Ushll);
                let result_bits = if widening {
                    element_bits * 2
                } else {
                    element_bits
                };
                let lanes = if q {
                    128 / u32::from(result_bits)
                } else {
                    64 / u32::from(result_bits)
                };
                let mut value = 0u128;
                for lane in 0..lanes {
                    let index = lane as u8;
                    let source_index = if widening && q {
                        index + lanes as u8
                    } else {
                        index
                    };
                    let a = read_lane(n, element_bits, source_index);
                    let c = read_lane(d, result_bits, index);
                    let r = match op {
                        VectorShiftOp::Sshr => {
                            (sign_extend(a, u32::from(element_bits)) >> shift) as u64
                        }
                        VectorShiftOp::Ushr => a >> shift,
                        VectorShiftOp::Shl => a << shift,
                        VectorShiftOp::Sshll => {
                            (sign_extend(a, u32::from(element_bits)) << shift) as u64
                        }
                        VectorShiftOp::Ushll => a << shift,
                        VectorShiftOp::Usra => c.wrapping_add(a >> shift),
                        VectorShiftOp::Sri => {
                            let low_mask = (1u64 << shift) - 1;
                            (c & low_mask) | ((a >> shift) << shift)
                        }
                    };
                    write_lane(&mut value, result_bits, index, r);
                }
                self.registers.write_vector(rd, value);
            }
            Instruction::Udf { .. } => {
                return Err(self.unsupported("AArch64 instruction", "UDF"));
            }
            Instruction::VectorThreeSame {
                q,
                op,
                element_bits,
                rd,
                rn,
                rm,
            } => {
                let n = self.registers.read_vector(rn);
                let m = self.registers.read_vector(rm);
                let d = self.registers.read_vector(rd);
                let width_mask = if q { u128::MAX } else { u128::from(u64::MAX) };
                let result = if element_bits == 128 {
                    let value = match op {
                        VectorThreeSameOp::And => n & m,
                        VectorThreeSameOp::Bic => n & !m,
                        VectorThreeSameOp::Orr => n | m,
                        VectorThreeSameOp::Orn => n | !m,
                        VectorThreeSameOp::Eor => n ^ m,
                        VectorThreeSameOp::Bsl | VectorThreeSameOp::Bit => (n & m) | (!n & d),
                        VectorThreeSameOp::Bif => (m & !n) | (n & d),
                        _ => return Err(self.unsupported("AArch64 SIMD three same", "logical")),
                    };
                    value & width_mask
                } else {
                    let lanes = if q {
                        128 / u32::from(element_bits)
                    } else {
                        64 / u32::from(element_bits)
                    };
                    let mut value = 0u128;
                    for lane in 0..lanes {
                        let index = lane as u8;
                        let a = read_lane(n, element_bits, index);
                        let b = read_lane(m, element_bits, index);
                        let c = read_lane(d, element_bits, index);
                        let r = vector_three_same_lane(op, element_bits, a, b, c)?;
                        write_lane(&mut value, element_bits, index, r);
                    }
                    value
                };
                self.registers.write_vector(rd, result);
            }
            Instruction::VectorCopy {
                q,
                op,
                element_bits,
                index,
                source_index,
                scalar,
                rd,
                rn,
            } => {
                let lanes = if q {
                    128 / u32::from(element_bits)
                } else {
                    64 / u32::from(element_bits)
                };
                match op {
                    VectorCopyOp::DupGeneral => {
                        let element = if element_bits == 64 {
                            self.registers.read(rn)
                        } else {
                            self.registers.read(rn) & ((1u64 << element_bits) - 1)
                        };
                        let mut value = 0u128;
                        for lane in 0..lanes {
                            value |= u128::from(element) << (lane * u32::from(element_bits));
                        }
                        self.registers.write_vector(rd, value);
                    }
                    VectorCopyOp::DupElement => {
                        let element =
                            read_lane(self.registers.read_vector(rn), element_bits, index);
                        let mut value = 0u128;
                        let count = if scalar { 1 } else { lanes };
                        for lane in 0..count {
                            value |= u128::from(element) << (lane * u32::from(element_bits));
                        }
                        self.registers.write_vector(rd, value);
                    }
                    VectorCopyOp::InsGeneral => {
                        let element = if element_bits == 64 {
                            self.registers.read(rn)
                        } else {
                            self.registers.read(rn) & ((1u64 << element_bits) - 1)
                        };
                        let mut value = self.registers.read_vector(rd);
                        write_lane(&mut value, element_bits, index, element);
                        self.registers.write_vector(rd, value);
                    }
                    VectorCopyOp::InsElement => {
                        let element =
                            read_lane(self.registers.read_vector(rn), element_bits, source_index);
                        let mut value = self.registers.read_vector(rd);
                        write_lane(&mut value, element_bits, index, element);
                        self.registers.write_vector(rd, value);
                    }
                    VectorCopyOp::Umov => {
                        let element =
                            read_lane(self.registers.read_vector(rn), element_bits, index);
                        self.registers.write(rd, element);
                    }
                    VectorCopyOp::Smov => {
                        let element =
                            read_lane(self.registers.read_vector(rn), element_bits, index);
                        let widened = sign_extend(element, u32::from(element_bits)) as u64;
                        self.registers.write(rd, widened);
                    }
                }
            }
            Instruction::VectorPermute {
                q,
                op,
                element_bits,
                imm4,
                rd,
                rn,
                rm,
            } => {
                let n = self.registers.read_vector(rn);
                let m = self.registers.read_vector(rm);
                let width_mask = if q { u128::MAX } else { u128::from(u64::MAX) };
                let result = match op {
                    VectorPermuteOp::Ext => {
                        let shift = u32::from(imm4) * 8;
                        let low = n & width_mask;
                        let high = m & width_mask;
                        if shift == 0 {
                            low
                        } else {
                            ((low >> shift) | (high << (128 - shift))) & width_mask
                        }
                    }
                    _ => {
                        let lanes = if q {
                            128 / u32::from(element_bits)
                        } else {
                            64 / u32::from(element_bits)
                        };
                        let half = lanes / 2;
                        let mut value = 0u128;
                        for lane in 0..lanes {
                            let (index, from_m) = match op {
                                VectorPermuteOp::Uzp1 => {
                                    if lane < half {
                                        (lane * 2, false)
                                    } else {
                                        ((lane - half) * 2, true)
                                    }
                                }
                                VectorPermuteOp::Uzp2 => {
                                    if lane < half {
                                        (lane * 2 + 1, false)
                                    } else {
                                        ((lane - half) * 2 + 1, true)
                                    }
                                }
                                VectorPermuteOp::Trn1 => {
                                    if lane % 2 == 0 {
                                        (lane, false)
                                    } else {
                                        (lane - 1, true)
                                    }
                                }
                                VectorPermuteOp::Trn2 => {
                                    if lane % 2 == 0 {
                                        (lane + 1, false)
                                    } else {
                                        (lane, true)
                                    }
                                }
                                VectorPermuteOp::Zip1 => (lane / 2, lane % 2 == 1),
                                VectorPermuteOp::Zip2 => (lane / 2 + half, lane % 2 == 1),
                                VectorPermuteOp::Ext => (lane, false),
                            };
                            let element = if from_m {
                                read_lane(m, element_bits, index as u8)
                            } else {
                                read_lane(n, element_bits, index as u8)
                            };
                            write_lane(&mut value, element_bits, lane as u8, element);
                        }
                        value
                    }
                };
                self.registers.write_vector(rd, result);
            }
            Instruction::VectorTable {
                q,
                tbx,
                len,
                rd,
                rn,
                rm,
            } => {
                let bytes = if q { 16u8 } else { 8u8 };
                let count = u32::from(len) + 1;
                let m = self.registers.read_vector(rm);
                let mut value = if tbx {
                    self.registers.read_vector(rd)
                } else {
                    0
                };
                for index in 0..bytes {
                    let selector = read_lane(m, 8, index);
                    if selector < u64::from(count) * 8 {
                        let register = (u32::from(rn) + (selector / 8) as u32) % 32;
                        let byte = read_lane(
                            self.registers.read_vector(register as u8),
                            8,
                            (selector % 8) as u8,
                        );
                        write_lane(&mut value, 8, index, byte);
                    }
                }
                self.registers.write_vector(rd, value);
            }
            Instruction::VectorAcrossLanes {
                q,
                op,
                element_bits,
                rd,
                rn,
            } => {
                let n = self.registers.read_vector(rn);
                let lanes = if q {
                    128 / u32::from(element_bits)
                } else {
                    64 / u32::from(element_bits)
                };
                let result = match op {
                    VectorAcrossLanesOp::Saddlv | VectorAcrossLanesOp::Uaddlv => {
                        let mut sum = 0i128;
                        for lane in 0..lanes {
                            let element = read_lane(n, element_bits, lane as u8);
                            sum += if matches!(op, VectorAcrossLanesOp::Saddlv) {
                                i128::from(sign_extend(element, u32::from(element_bits)))
                            } else {
                                i128::from(element)
                            };
                        }
                        let bits = u32::from(element_bits) * 2;
                        sum as u128 & ((1u128 << bits) - 1)
                    }
                    VectorAcrossLanesOp::Smaxv | VectorAcrossLanesOp::Umaxv => {
                        let mut best = read_lane(n, element_bits, 0);
                        for lane in 1..lanes {
                            let element = read_lane(n, element_bits, lane as u8);
                            let better = if matches!(op, VectorAcrossLanesOp::Smaxv) {
                                i64::from(sign_extend(element, u32::from(element_bits)))
                                    > i64::from(sign_extend(best, u32::from(element_bits)))
                            } else {
                                element > best
                            };
                            if better {
                                best = element;
                            }
                        }
                        u128::from(best)
                    }
                    VectorAcrossLanesOp::Addv => {
                        let mut sum = 0u128;
                        for lane in 0..lanes {
                            sum = sum.wrapping_add(u128::from(read_lane(
                                n,
                                element_bits,
                                lane as u8,
                            )));
                        }
                        sum & ((1u128 << u32::from(element_bits)) - 1)
                    }
                };
                self.registers.write_vector(rd, result);
            }
            Instruction::VectorByElement {
                q,
                scalar,
                op,
                element_bits,
                index,
                rd,
                rn,
                rm,
            } => {
                let n = self.registers.read_vector(rn);
                let m = self.registers.read_vector(rm);
                let element = read_lane(m, element_bits, index);
                let lanes = if scalar {
                    1
                } else if q {
                    128 / u32::from(element_bits)
                } else {
                    64 / u32::from(element_bits)
                };
                let mut value = if matches!(op, VectorByElementOp::Fmul) {
                    0
                } else {
                    self.registers.read_vector(rd)
                };
                for lane in 0..lanes {
                    let a = read_lane(n, element_bits, lane as u8);
                    let acc = read_lane(value, element_bits, lane as u8);
                    let result = if element_bits == 32 {
                        let a = f32::from_bits(a as u32);
                        let b = f32::from_bits(element as u32);
                        let acc = f32::from_bits(acc as u32);
                        let r = match op {
                            VectorByElementOp::Fmla => acc + a * b,
                            VectorByElementOp::Fmls => acc - a * b,
                            VectorByElementOp::Fmul => a * b,
                        };
                        u64::from(r.to_bits())
                    } else {
                        let a = f64::from_bits(a);
                        let b = f64::from_bits(element);
                        let acc = f64::from_bits(acc);
                        let r = match op {
                            VectorByElementOp::Fmla => acc + a * b,
                            VectorByElementOp::Fmls => acc - a * b,
                            VectorByElementOp::Fmul => a * b,
                        };
                        r.to_bits()
                    };
                    write_lane(&mut value, element_bits, lane as u8, result);
                }
                self.registers.write_vector(rd, value);
            }
            Instruction::VectorMultiple {
                q,
                load,
                rpt,
                selem,
                element_bits,
                wback,
                rm,
                rd,
                rn,
            } => {
                let datasize = if q { 128u32 } else { 64u32 };
                let elements = datasize / u32::from(element_bits);
                let ebytes = u64::from(element_bits / 8);
                let size = (element_bits / 8).trailing_zeros() as u8;
                let address = self.registers.read_sp(rn);
                let mut offset = 0u64;
                for r in 0..rpt {
                    for e in 0..elements {
                        let mut t = (rd + r) % 32;
                        for _ in 0..selem {
                            let eaddr = address.wrapping_add(offset);
                            if load {
                                let value = self.load(eaddr, size)?;
                                let mut vector = self.registers.read_vector(t);
                                write_lane(&mut vector, element_bits, e as u8, value);
                                self.registers.write_vector(t, vector);
                            } else {
                                let value =
                                    read_lane(self.registers.read_vector(t), element_bits, e as u8);
                                self.store(eaddr, size, value)?;
                            }
                            offset += ebytes;
                            t = (t + 1) % 32;
                        }
                    }
                }
                if wback {
                    let delta = if rm == 31 {
                        u64::from(rpt) * u64::from(selem) * u64::from(datasize / 8)
                    } else {
                        self.registers.read(rm)
                    };
                    self.registers.write_sp(rn, address.wrapping_add(delta));
                }
            }
            Instruction::VectorSingle {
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
            } => {
                let datasize = if q { 128u32 } else { 64u32 };
                let ebytes = u64::from(element_bits / 8);
                let size = (element_bits / 8).trailing_zeros() as u8;
                let address = self.registers.read_sp(rn);
                let mut offset = 0u64;
                let mut t = rd;
                for _ in 0..selem {
                    let eaddr = address.wrapping_add(offset);
                    if load {
                        let value = self.load(eaddr, size)?;
                        if replicate {
                            let mut vector = 0u128;
                            let lanes = datasize / u32::from(element_bits);
                            for lane in 0..lanes {
                                write_lane(&mut vector, element_bits, lane as u8, value);
                            }
                            self.registers.write_vector(t, vector);
                        } else {
                            let mut vector = self.registers.read_vector(t);
                            write_lane(&mut vector, element_bits, index, value);
                            self.registers.write_vector(t, vector);
                        }
                    } else {
                        let value = read_lane(self.registers.read_vector(t), element_bits, index);
                        self.store(eaddr, size, value)?;
                    }
                    offset += ebytes;
                    t = (t + 1) % 32;
                }
                if wback {
                    let delta = if rm == 31 {
                        u64::from(selem) * ebytes
                    } else {
                        self.registers.read(rm)
                    };
                    self.registers.write_sp(rn, address.wrapping_add(delta));
                }
            }
            Instruction::Exclusive {
                size,
                load,
                ordered,
                rs,
                rn,
                rt,
            } => {
                let address = self.registers.read_sp(rn);
                if load {
                    let value = self.load(address, size)?;
                    self.registers.write(rt, value);
                } else {
                    let value = self.registers.read(rt);
                    self.store(address, size, value)?;
                    if !ordered {
                        self.registers.write(rs, 0);
                    }
                }
            }
            Instruction::AtomicRmw {
                size,
                load,
                acquire_release,
                swap,
                rs,
                rn,
                rt,
            } => {
                let _ = acquire_release;
                let address = self.registers.read_sp(rn);
                let old = self.load(address, size)?;
                let operand = self.registers.read(rs);
                let new = if swap {
                    operand
                } else {
                    old.wrapping_add(operand)
                };
                self.store(address, size, new)?;
                if load {
                    self.registers.write(rt, old);
                }
            }
            Instruction::FloatingPointFixedConvert {
                precision,
                sf,
                op,
                fbits,
                rd,
                rn,
            } => {
                let scale = 2f64.powi(i32::from(fbits));
                match op {
                    FpConvertOp::Scvtf => {
                        let raw = self.registers.read(rn);
                        let signed = if sf {
                            raw as i64
                        } else {
                            i64::from(raw as u32 as i32)
                        };
                        self.write_fp(rd, precision, signed as f64 / scale);
                    }
                    FpConvertOp::Ucvtf => {
                        let raw = self.registers.read(rn);
                        let unsigned = if sf { raw } else { u64::from(raw as u32) };
                        self.write_fp(rd, precision, unsigned as f64 / scale);
                    }
                    FpConvertOp::Fcvtzs | FpConvertOp::Fcvtzu => {
                        let bits = self.registers.read_vector(rn);
                        let value = match precision {
                            FpPrecision::Single => f64::from(f32::from_bits(bits as u32)),
                            FpPrecision::Double => f64::from_bits(bits as u64),
                        };
                        let result = if matches!(op, FpConvertOp::Fcvtzs) {
                            fp_to_signed((value * scale).trunc(), sf)
                        } else {
                            fp_to_unsigned((value * scale).trunc(), sf)
                        };
                        self.registers.write(rd, result);
                    }
                    _ => {
                        return Err(self.unsupported("AArch64 floating point", "fixed convert"));
                    }
                }
            }
            Instruction::LoadStoreUnsignedOffset {
                size,
                vector,
                load,
                rt,
                rn,
                offset,
            } => {
                let address = self.registers.read_sp(rn).wrapping_add(offset);
                self.single_transfer(size, vector, load, rt, address)?;
            }
            Instruction::LoadStoreUnscaled {
                size,
                vector,
                load,
                rt,
                rn,
                offset,
                mode,
            } => {
                let (address, writeback) = self.indexed_address(rn, offset, mode);
                self.single_transfer(size, vector, load, rt, address)?;
                if let Some(value) = writeback {
                    self.registers.write_sp(rn, value);
                }
            }
            Instruction::LoadStoreRegisterOffset {
                size,
                vector,
                load,
                rt,
                rn,
                rm,
                extend,
                amount,
            } => {
                let index = extend.apply(self.registers.read(rm)) << (amount & 63);
                let address = self.registers.read_sp(rn).wrapping_add(index);
                self.single_transfer(size, vector, load, rt, address)?;
            }
            Instruction::LoadStorePair {
                size,
                vector,
                load,
                rt,
                rt2,
                rn,
                offset,
                mode,
            } => {
                if vector {
                    return Err(self.unsupported("AArch64 SIMD load/store", "vector LDP/STP"));
                }
                let (address, writeback) = self.indexed_address(rn, offset, mode);
                let second = address.wrapping_add(Instruction::access_size(size));
                if load {
                    let signed = self.word & 0xfc40_0000 == 0x6840_0000;
                    let first_value = self.load(address, size)?;
                    let second_value = self.load(second, size)?;
                    let widen = |value: u64| {
                        if signed {
                            sign_extend(value, 8u32 << size) as u64
                        } else {
                            value
                        }
                    };
                    self.registers.write(rt, widen(first_value));
                    self.registers.write(rt2, widen(second_value));
                } else {
                    let first_value = self.registers.read(rt);
                    let second_value = self.registers.read(rt2);
                    self.store(address, size, first_value)?;
                    self.store(second, size, second_value)?;
                }
                if let Some(value) = writeback {
                    self.registers.write_sp(rn, value);
                }
            }
            Instruction::LoadStoreLiteral {
                size,
                vector,
                load,
                rt,
                offset,
            } => {
                if vector {
                    return Err(self.unsupported("AArch64 SIMD load/store", "vector LDR literal"));
                }
                let address = pc.wrapping_add(offset as u64);
                if load {
                    let literal_word = self.word & 0x3b00_0000 == 0x1800_0000;
                    let opc = if literal_word {
                        (self.word >> 30) & 0b11
                    } else {
                        0
                    };
                    match opc {
                        0b10 => {
                            let value = self.load(address, 2)?;
                            self.registers.write(rt, sign_extend(value, 32) as u64);
                        }
                        0b11 => {}
                        _ => {
                            let value = self.load(address, size)?;
                            self.registers.write(rt, value);
                        }
                    }
                } else {
                    return Err(self.unsupported("AArch64 instruction", "store literal"));
                }
            }
            Instruction::Branch { link, offset } => {
                if link {
                    self.registers.write(30, next);
                }
                return self.branch_to(pc.wrapping_add(offset as u64));
            }
            Instruction::BranchConditional { offset, condition } => {
                if self.holds(condition) {
                    return self.branch_to(pc.wrapping_add(offset as u64));
                }
            }
            Instruction::CompareAndBranch {
                sf,
                nonzero,
                rt,
                offset,
            } => {
                let value = truncate_to(self.registers.read(rt), sf);
                if (value != 0) == nonzero {
                    return self.branch_to(pc.wrapping_add(offset as u64));
                }
            }
            Instruction::TestAndBranch {
                nonzero,
                rt,
                bit,
                offset,
            } => {
                let set = (self.registers.read(rt) >> (bit & 63)) & 1 != 0;
                if set == nonzero {
                    return self.branch_to(pc.wrapping_add(offset as u64));
                }
            }
            Instruction::BranchRegister { link, rn } => {
                let target = self.registers.read(rn);
                if link {
                    self.registers.write(30, next);
                }
                return self.branch_to(target);
            }
            Instruction::Exception { op, imm16 } => match op {
                ExceptionOp::Svc => {
                    let number = self.registers.read(8);
                    let outcome = self
                        .syscalls
                        .syscall(number, &mut self.registers, self.memory);
                    self.registers.pc = next;
                    if outcome == SyscallOutcome::Stop {
                        return Err(StopReason::Syscall { pc, number });
                    }
                    return Ok(());
                }
                ExceptionOp::Brk => {
                    return Err(self.unsupported("AArch64 BRK", &format!("BRK #{imm16:#x}")));
                }
                ExceptionOp::Hlt => {
                    return Err(self.unsupported("AArch64 HLT", &format!("HLT #{imm16:#x}")));
                }
                ExceptionOp::Hvc => {
                    return Err(self.unsupported("AArch64 HVC", &format!("HVC #{imm16:#x}")));
                }
                ExceptionOp::Smc => {
                    return Err(self.unsupported("AArch64 SMC", &format!("SMC #{imm16:#x}")));
                }
            },
            Instruction::SystemRegister {
                load,
                rt,
                op0,
                op1,
                crn,
                crm,
                op2,
            } => {
                self.system_register(load, rt, (op0, op1, crn, crm, op2))?;
            }
            Instruction::System { op } => match op {
                SystemOp::Nop
                | SystemOp::Yield
                | SystemOp::Wfe
                | SystemOp::Wfi
                | SystemOp::Sev
                | SystemOp::Sevl
                | SystemOp::Dmb
                | SystemOp::Dsb
                | SystemOp::Isb
                | SystemOp::Clrex
                | SystemOp::Hint(_) => {}
            },
        }
        self.registers.pc = next;
        Ok(())
    }

    pub fn call(&mut self, target: u64, arguments: &[u64]) -> Result<u64, StopReason> {
        for (index, value) in arguments.iter().enumerate().take(8) {
            self.registers.write(index as u8, *value);
        }
        self.registers.x[30] = 0;
        self.registers.pc = target;
        match self.run() {
            StopReason::Returned { .. } => Ok(self.registers.x[0]),
            other => Err(other),
        }
    }
}

fn add_sub(
    registers: &mut Registers,
    left: u64,
    right: u64,
    sub: bool,
    set_flags: bool,
    sf: bool,
) -> u64 {
    let result = if sub {
        truncate_to(left.wrapping_sub(right), sf)
    } else {
        truncate_to(left.wrapping_add(right), sf)
    };
    if set_flags {
        if sub {
            registers.set_sub_flags(left, right, result, sf);
        } else {
            registers.set_add_flags(left, right, result, sf);
        }
    }
    result
}

fn logical(op: LogicalOp, left: u64, right: u64) -> u64 {
    match op {
        LogicalOp::And | LogicalOp::Ands => left & right,
        LogicalOp::Orr => left | right,
        LogicalOp::Eor => left ^ right,
    }
}

fn rotate_right(value: u64, amount: u32, sf: bool) -> u64 {
    let bits = width(sf);
    let value = truncate_to(value, sf);
    let amount = amount % bits;
    if amount == 0 {
        value
    } else {
        truncate_to((value >> amount) | (value << (bits - amount)), sf)
    }
}

fn shift_value(value: u64, shift: Shift, amount: u8, sf: bool) -> u64 {
    let bits = width(sf);
    let amount = u32::from(amount) & (bits - 1);
    let value = truncate_to(value, sf);
    match shift {
        Shift::Lsl => truncate_to(value << amount, sf),
        Shift::Lsr => value >> amount,
        Shift::Asr => truncate_to((sign_extend(value, bits) >> amount) as u64, sf),
        Shift::Ror => rotate_right(value, amount, sf),
    }
}

fn ones(count: u32) -> u64 {
    if count >= 64 {
        u64::MAX
    } else {
        (1u64 << count) - 1
    }
}

fn bitfield(op: BitfieldOp, sf: bool, destination: u64, source: u64, immr: u8, imms: u8) -> u64 {
    let bits = width(sf);
    let r = u32::from(immr) & (bits - 1);
    let s = u32::from(imms) & (bits - 1);
    let d = s.wrapping_sub(r) & (bits - 1);
    let wmask = rotate_right(ones(s + 1), r, sf);
    let tmask = ones(d + 1) & mask_for(sf);
    let rotated = rotate_right(source, r, sf);
    let result = match op {
        BitfieldOp::Bfm => {
            let bottom = (destination & !wmask) | (rotated & wmask);
            (destination & !tmask) | (bottom & tmask)
        }
        BitfieldOp::Ubfm => rotated & wmask & tmask,
        BitfieldOp::Sbfm => {
            let bottom = rotated & wmask;
            let top = if (source >> s) & 1 != 0 { u64::MAX } else { 0 };
            (top & !tmask) | (bottom & tmask)
        }
    };
    truncate_to(result, sf)
}

fn one_source(op: OneSourceOp, sf: bool, value: u64) -> u64 {
    if sf {
        match op {
            OneSourceOp::Rbit => value.reverse_bits(),
            OneSourceOp::Rev16 => {
                ((value & 0x00ff_00ff_00ff_00ff) << 8) | ((value >> 8) & 0x00ff_00ff_00ff_00ff)
            }
            OneSourceOp::Rev32 => {
                let low = (value as u32).swap_bytes() as u64;
                let high = ((value >> 32) as u32).swap_bytes() as u64;
                (high << 32) | low
            }
            OneSourceOp::Rev => value.swap_bytes(),
            OneSourceOp::Clz => u64::from(value.leading_zeros()),
            OneSourceOp::Cls => {
                let magnitude = if (value as i64) < 0 { !value } else { value };
                u64::from(magnitude.leading_zeros() - 1)
            }
        }
    } else {
        let value = value as u32;
        let result = match op {
            OneSourceOp::Rbit => value.reverse_bits(),
            OneSourceOp::Rev16 => ((value & 0x00ff_00ff) << 8) | ((value >> 8) & 0x00ff_00ff),
            OneSourceOp::Rev32 | OneSourceOp::Rev => value.swap_bytes(),
            OneSourceOp::Clz => value.leading_zeros(),
            OneSourceOp::Cls => {
                let magnitude = if (value as i32) < 0 { !value } else { value };
                magnitude.leading_zeros() - 1
            }
        };
        u64::from(result)
    }
}

fn two_source(op: TwoSourceOp, sf: bool, left: u64, right: u64) -> u64 {
    let bits = u64::from(width(sf));
    match op {
        TwoSourceOp::Udiv => {
            if right == 0 {
                0
            } else {
                left / right
            }
        }
        TwoSourceOp::Sdiv => {
            if right == 0 {
                0
            } else if sf {
                (left as i64).wrapping_div(right as i64) as u64
            } else {
                (left as u32 as i32).wrapping_div(right as u32 as i32) as u32 as u64
            }
        }
        TwoSourceOp::Lslv => left << (right % bits),
        TwoSourceOp::Lsrv => left >> (right % bits),
        TwoSourceOp::Asrv => (sign_extend(left, bits as u32) >> (right % bits)) as u64,
        TwoSourceOp::Rorv => rotate_right(left, (right % bits) as u32, sf),
    }
}

fn three_source(op: ThreeSourceOp, sf: bool, n: u64, m: u64, a: u64) -> u64 {
    let signed_word = |value: u64| sign_extend(value & 0xffff_ffff, 32) as u64;
    let unsigned_word = |value: u64| value & 0xffff_ffff;
    match op {
        ThreeSourceOp::Madd => truncate_to(a.wrapping_add(n.wrapping_mul(m)), sf),
        ThreeSourceOp::Msub => truncate_to(a.wrapping_sub(n.wrapping_mul(m)), sf),
        ThreeSourceOp::Smaddl => a.wrapping_add(signed_word(n).wrapping_mul(signed_word(m))),
        ThreeSourceOp::Smsubl => a.wrapping_sub(signed_word(n).wrapping_mul(signed_word(m))),
        ThreeSourceOp::Umaddl => a.wrapping_add(unsigned_word(n).wrapping_mul(unsigned_word(m))),
        ThreeSourceOp::Umsubl => a.wrapping_sub(unsigned_word(n).wrapping_mul(unsigned_word(m))),
        ThreeSourceOp::Smulh => ((i128::from(n as i64) * i128::from(m as i64)) >> 64) as u64,
        ThreeSourceOp::Umulh => ((u128::from(n) * u128::from(m)) >> 64) as u64,
    }
}

pub fn syscall_outcome_continues(outcome: SyscallOutcome) -> bool {
    matches!(outcome, SyscallOutcome::Continue)
}

fn fp_two_source_f32(op: FpTwoSourceOp, n: f32, m: f32) -> f32 {
    match op {
        FpTwoSourceOp::Fmul => n * m,
        FpTwoSourceOp::Fdiv => n / m,
        FpTwoSourceOp::Fadd => n + m,
        FpTwoSourceOp::Fsub => n - m,
        FpTwoSourceOp::Fmax => fp_max(f64::from(n), f64::from(m)) as f32,
        FpTwoSourceOp::Fmin => fp_min(f64::from(n), f64::from(m)) as f32,
        FpTwoSourceOp::Fmaxnm => fp_max_num(f64::from(n), f64::from(m)) as f32,
        FpTwoSourceOp::Fminnm => fp_min_num(f64::from(n), f64::from(m)) as f32,
        FpTwoSourceOp::Fnmul => -(n * m),
    }
}

fn fp_two_source_f64(op: FpTwoSourceOp, n: f64, m: f64) -> f64 {
    match op {
        FpTwoSourceOp::Fmul => n * m,
        FpTwoSourceOp::Fdiv => n / m,
        FpTwoSourceOp::Fadd => n + m,
        FpTwoSourceOp::Fsub => n - m,
        FpTwoSourceOp::Fmax => fp_max(n, m),
        FpTwoSourceOp::Fmin => fp_min(n, m),
        FpTwoSourceOp::Fmaxnm => fp_max_num(n, m),
        FpTwoSourceOp::Fminnm => fp_min_num(n, m),
        FpTwoSourceOp::Fnmul => -(n * m),
    }
}

fn fp_max(n: f64, m: f64) -> f64 {
    if n.is_nan() || m.is_nan() {
        return f64::NAN;
    }
    if n == 0.0 && m == 0.0 {
        return if n.is_sign_negative() { m } else { n };
    }
    if n > m {
        n
    } else {
        m
    }
}

fn fp_min(n: f64, m: f64) -> f64 {
    if n.is_nan() || m.is_nan() {
        return f64::NAN;
    }
    if n == 0.0 && m == 0.0 {
        return if n.is_sign_negative() { n } else { m };
    }
    if n < m {
        n
    } else {
        m
    }
}

fn fp_max_num(n: f64, m: f64) -> f64 {
    if n.is_nan() && m.is_nan() {
        return f64::NAN;
    }
    if n.is_nan() {
        return m;
    }
    if m.is_nan() {
        return n;
    }
    if n == 0.0 && m == 0.0 {
        return if n.is_sign_negative() { m } else { n };
    }
    if n > m {
        n
    } else {
        m
    }
}

fn fp_min_num(n: f64, m: f64) -> f64 {
    if n.is_nan() && m.is_nan() {
        return f64::NAN;
    }
    if n.is_nan() {
        return m;
    }
    if m.is_nan() {
        return n;
    }
    if n == 0.0 && m == 0.0 {
        return if n.is_sign_negative() { n } else { m };
    }
    if n < m {
        n
    } else {
        m
    }
}

fn fp_one_source_f32(op: FpOneSourceOp, n: f32) -> f32 {
    match op {
        FpOneSourceOp::Fmov => n,
        FpOneSourceOp::Fabs => n.abs(),
        FpOneSourceOp::Fneg => -n,
        FpOneSourceOp::Fsqrt => n.sqrt(),
        FpOneSourceOp::Frintn => n.round_ties_even(),
        FpOneSourceOp::Frintp => n.ceil(),
        FpOneSourceOp::Frintm => n.floor(),
        FpOneSourceOp::Frintz => n.trunc(),
        FpOneSourceOp::Frinta => n.round(),
        FpOneSourceOp::Frintx => n.round_ties_even(),
        FpOneSourceOp::Frinti => n.round_ties_even(),
        FpOneSourceOp::FcvtToDouble | FpOneSourceOp::FcvtToSingle => n,
    }
}

fn fp_one_source_f64(op: FpOneSourceOp, n: f64) -> f64 {
    match op {
        FpOneSourceOp::Fmov => n,
        FpOneSourceOp::Fabs => n.abs(),
        FpOneSourceOp::Fneg => -n,
        FpOneSourceOp::Fsqrt => n.sqrt(),
        FpOneSourceOp::Frintn => n.round_ties_even(),
        FpOneSourceOp::Frintp => n.ceil(),
        FpOneSourceOp::Frintm => n.floor(),
        FpOneSourceOp::Frintz => n.trunc(),
        FpOneSourceOp::Frinta => n.round(),
        FpOneSourceOp::Frintx => n.round_ties_even(),
        FpOneSourceOp::Frinti => n.round_ties_even(),
        FpOneSourceOp::FcvtToDouble | FpOneSourceOp::FcvtToSingle => n,
    }
}

fn vector_three_same_lane(
    op: VectorThreeSameOp,
    element_bits: u8,
    a: u64,
    b: u64,
    c: u64,
) -> Result<u64, StopReason> {
    let mask = if element_bits == 64 {
        u64::MAX
    } else {
        (1u64 << element_bits) - 1
    };
    let signed = |value: u64| sign_extend(value, u32::from(element_bits));
    let result = match op {
        VectorThreeSameOp::Add => a.wrapping_add(b),
        VectorThreeSameOp::Sub => a.wrapping_sub(b),
        VectorThreeSameOp::Cmgt => {
            if signed(a) > signed(b) {
                mask
            } else {
                0
            }
        }
        VectorThreeSameOp::Cmhi => {
            if a > b {
                mask
            } else {
                0
            }
        }
        VectorThreeSameOp::Cmtst => {
            if a & b != 0 {
                mask
            } else {
                0
            }
        }
        VectorThreeSameOp::Cmeq => {
            if a == b {
                mask
            } else {
                0
            }
        }
        VectorThreeSameOp::Smax => {
            if signed(a) > signed(b) {
                a
            } else {
                b
            }
        }
        VectorThreeSameOp::Umax => {
            if a > b {
                a
            } else {
                b
            }
        }
        VectorThreeSameOp::Smin => {
            if signed(a) < signed(b) {
                a
            } else {
                b
            }
        }
        VectorThreeSameOp::Umin => {
            if a < b {
                a
            } else {
                b
            }
        }
        VectorThreeSameOp::Sshl | VectorThreeSameOp::Ushl => {
            let shift = b & u64::from(element_bits - 1);
            if b & 0x80 != 0 {
                let amount = u32::from(element_bits) - shift as u32;
                if amount >= u32::from(element_bits) {
                    0
                } else if op == VectorThreeSameOp::Sshl {
                    (signed(a) >> amount) as u64
                } else {
                    a >> amount
                }
            } else {
                a << shift
            }
        }
        VectorThreeSameOp::Sabd => signed(a).abs_diff(signed(b)),
        VectorThreeSameOp::Uabd => a.abs_diff(b),
        VectorThreeSameOp::Fadd
        | VectorThreeSameOp::Fsub
        | VectorThreeSameOp::Fmul
        | VectorThreeSameOp::Fdiv
        | VectorThreeSameOp::Fmla
        | VectorThreeSameOp::Fmls
        | VectorThreeSameOp::Fcmge
        | VectorThreeSameOp::Fcmgt
        | VectorThreeSameOp::Fabd
        | VectorThreeSameOp::Frecps => {
            let (x, y, z) = if element_bits == 64 {
                (f64::from_bits(a), f64::from_bits(b), f64::from_bits(c))
            } else {
                (
                    f64::from(f32::from_bits(a as u32)),
                    f64::from(f32::from_bits(b as u32)),
                    f64::from(f32::from_bits(c as u32)),
                )
            };
            let value = match op {
                VectorThreeSameOp::Fadd => x + y,
                VectorThreeSameOp::Fsub => x - y,
                VectorThreeSameOp::Fmul => x * y,
                VectorThreeSameOp::Fdiv => x / y,
                VectorThreeSameOp::Fmla => z + x * y,
                VectorThreeSameOp::Fmls => z - x * y,
                VectorThreeSameOp::Fabd => (x - y).abs(),
                VectorThreeSameOp::Frecps => 2.0 - x * y,
                VectorThreeSameOp::Fcmge => {
                    return Ok(if x >= y { mask } else { 0 });
                }
                VectorThreeSameOp::Fcmgt => {
                    return Ok(if x > y { mask } else { 0 });
                }
                _ => unreachable!(),
            };
            if element_bits == 64 {
                value.to_bits()
            } else {
                u64::from((value as f32).to_bits())
            }
        }
        _ => return Err(StopReason::UnsupportedInstruction { pc: 0, word: 0 }),
    };
    Ok(result & mask)
}

fn read_lane(register: u128, element_bits: u8, index: u8) -> u64 {
    let shift = u32::from(index) * u32::from(element_bits);
    let mask = if element_bits == 64 {
        u64::MAX
    } else {
        (1u64 << element_bits) - 1
    };
    ((register >> shift) as u64) & mask
}

fn write_lane(register: &mut u128, element_bits: u8, index: u8, value: u64) {
    let shift = u32::from(index) * u32::from(element_bits);
    let mask = if element_bits == 64 {
        u128::from(u64::MAX)
    } else {
        (1u128 << element_bits) - 1
    };
    let shifted = mask << shift;
    *register = (*register & !shifted) | ((u128::from(value) << shift) & shifted);
}

fn vfp_expand_imm(imm8: u8, precision: FpPrecision) -> u128 {
    let sign = u64::from(imm8 >> 7);
    let exponent = i32::from((imm8 >> 4) & 7);
    let mantissa = u64::from(imm8 & 15);
    let unbiased = if exponent < 4 {
        exponent + 1
    } else {
        exponent - 7
    };
    match precision {
        FpPrecision::Single => {
            let biased = (127 + unbiased) as u64;
            u128::from((sign << 31) | (biased << 23) | (mantissa << 19))
        }
        FpPrecision::Double => {
            let biased = (1023 + unbiased) as u64;
            u128::from((sign << 63) | (biased << 52) | (mantissa << 48))
        }
    }
}

fn fp_to_signed(value: f64, sf: bool) -> u64 {
    if value.is_nan() {
        return 0;
    }
    let bits = width(sf);
    let min = -(1i128 << (bits - 1));
    let max = (1i128 << (bits - 1)) - 1;
    if value <= min as f64 {
        return truncate_to(min as i64 as u64, sf);
    }
    if value >= max as f64 {
        return truncate_to(max as i64 as u64, sf);
    }
    truncate_to(value as i128 as i64 as u64, sf)
}

fn fp_to_unsigned(value: f64, sf: bool) -> u64 {
    if value.is_nan() {
        return 0;
    }
    let max = (1i128 << width(sf)) - 1;
    if value <= 0.0 {
        return 0;
    }
    if value >= max as f64 {
        return truncate_to(max as u64, sf);
    }
    truncate_to(value as i128 as u64, sf)
}

fn fp_three_source_f32(op: FpThreeSourceOp, n: f32, m: f32, a: f32) -> f32 {
    match op {
        FpThreeSourceOp::Fmadd => n.mul_add(m, a),
        FpThreeSourceOp::Fmsub => (-n).mul_add(m, a),
        FpThreeSourceOp::Fnmadd => (-n).mul_add(m, -a),
        FpThreeSourceOp::Fnmsub => n.mul_add(m, -a),
    }
}

fn fp_three_source_f64(op: FpThreeSourceOp, n: f64, m: f64, a: f64) -> f64 {
    match op {
        FpThreeSourceOp::Fmadd => n.mul_add(m, a),
        FpThreeSourceOp::Fmsub => (-n).mul_add(m, a),
        FpThreeSourceOp::Fnmadd => (-n).mul_add(m, -a),
        FpThreeSourceOp::Fnmsub => n.mul_add(m, -a),
    }
}

fn fp_compare(left: f64, right: f64) -> (bool, bool, bool, bool) {
    if left.is_nan() || right.is_nan() {
        (false, false, true, true)
    } else if left == right {
        (false, true, true, false)
    } else if left < right {
        (true, false, false, false)
    } else {
        (false, false, true, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arm64::decode::{ExceptionOp, Extend, IndexMode, OneSourceOp};
    use crate::arm64::memory::Permissions;
    use crate::arm64::regs::{NZCV_C, NZCV_N, NZCV_V, NZCV_Z};
    use crate::arm64::syscall::RecordingSyscalls;

    const TEXT: u64 = 0x1000;
    const DATA: u64 = 0x8000;

    struct StoppingSyscalls {
        numbers: Vec<u64>,
    }

    impl SyscallHandler for StoppingSyscalls {
        fn syscall(
            &mut self,
            number: u64,
            _registers: &mut Registers,
            _memory: &mut AddressSpace,
        ) -> SyscallOutcome {
            self.numbers.push(number);
            SyscallOutcome::Stop
        }
    }

    fn space() -> AddressSpace {
        let mut memory = AddressSpace::new();
        memory
            .map(TEXT, 0x1000, Permissions::READ_WRITE_EXECUTE, "text")
            .unwrap();
        memory
            .map(DATA, 0x1000, Permissions::READ_WRITE, "data")
            .unwrap();
        memory
    }

    fn with<F: FnOnce(&mut Interpreter)>(f: F) {
        let mut memory = space();
        let mut syscalls = RecordingSyscalls::default();
        let mut interpreter = Interpreter::new(Registers::new(), &mut memory, &mut syscalls, 64);
        interpreter.registers.pc = TEXT;
        f(&mut interpreter);
    }

    fn run(
        interpreter: &mut Interpreter,
        word: u32,
        instruction: Instruction,
    ) -> Result<(), StopReason> {
        interpreter.word = word;
        interpreter.execute(instruction)
    }

    #[test]
    fn add_immediate_sets_carry_from_the_encoding() {
        with(|it| {
            it.registers.x[1] = u64::MAX;
            let adds = Instruction::AddSubImmediate {
                sf: true,
                sub: false,
                set_flags: true,
                rd: 0,
                rn: 1,
                imm: 1,
                shift12: false,
            };
            run(it, 0xb100_0420, adds).unwrap();
            assert_eq!(it.registers.x[0], 0);
            assert_eq!(it.registers.nzcv(), NZCV_Z | NZCV_C);
            assert_eq!(it.registers.pc, TEXT + 4);
        });
    }

    #[test]
    fn sub_immediate_without_flags_writes_sp_from_the_encoding() {
        with(|it| {
            it.registers.sp = 0x9000;
            let sub = Instruction::AddSubImmediate {
                sf: true,
                sub: true,
                set_flags: false,
                rd: 31,
                rn: 31,
                imm: 0x10,
                shift12: false,
            };
            run(it, 0xd100_43ff, sub).unwrap();
            assert_eq!(it.registers.sp, 0x8ff0);
            assert_eq!(it.registers.nzcv(), 0);
        });
    }

    #[test]
    fn add_immediate_shift12_scales_by_4096_from_the_encoding() {
        with(|it| {
            it.registers.x[3] = 5;
            let add = Instruction::AddSubImmediate {
                sf: true,
                sub: false,
                set_flags: false,
                rd: 2,
                rn: 3,
                imm: 1,
                shift12: true,
            };
            run(it, 0x9140_0462, add).unwrap();
            assert_eq!(it.registers.x[2], 0x1005);
        });
    }

    #[test]
    fn add_shifted_lsl_and_subs_word_borrow_from_the_arm_pseudocode() {
        with(|it| {
            it.registers.x[1] = 1;
            it.registers.x[2] = 2;
            let add = Instruction::AddSubShifted {
                sf: true,
                sub: false,
                set_flags: false,
                rd: 0,
                rn: 1,
                rm: 2,
                shift: Shift::Lsl,
                amount: 3,
            };
            run(it, 0x8b02_0c20, add).unwrap();
            assert_eq!(it.registers.x[0], 17);
            let subs = Instruction::AddSubShifted {
                sf: false,
                sub: true,
                set_flags: true,
                rd: 0,
                rn: 1,
                rm: 2,
                shift: Shift::Lsl,
                amount: 0,
            };
            run(it, 0x6b02_0020, subs).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ffff);
            assert_eq!(it.registers.nzcv(), NZCV_N);
        });
    }

    #[test]
    fn shift_amount_is_masked_to_the_operand_width_from_the_arm_pseudocode() {
        with(|it| {
            it.registers.x[2] = 1;
            let add = Instruction::AddSubShifted {
                sf: false,
                sub: false,
                set_flags: false,
                rd: 0,
                rn: 31,
                rm: 2,
                shift: Shift::Lsl,
                amount: 33,
            };
            run(it, 0, add).unwrap();
            assert_eq!(it.registers.x[0], 2);
        });
    }

    #[test]
    fn add_extended_uxtw_shift_uses_sp_base_from_the_encoding() {
        with(|it| {
            it.registers.sp = 0x8000;
            it.registers.x[1] = 0xffff_ffff_0000_0003;
            let add = Instruction::AddSubExtended {
                sf: true,
                sub: false,
                set_flags: false,
                rd: 0,
                rn: 31,
                rm: 1,
                extend: Extend::Uxtw,
                amount: 2,
            };
            run(it, 0x8b21_4be0, add).unwrap();
            assert_eq!(it.registers.x[0], 0x800c);
        });
    }

    #[test]
    fn logical_shifted_eor_ands_and_orn_from_the_arm_pseudocode() {
        with(|it| {
            it.registers.x[1] = 0xff00;
            it.registers.x[2] = 0xf0f0;
            let eor = Instruction::LogicalShifted {
                sf: true,
                op: LogicalOp::Eor,
                negate: false,
                set_flags: false,
                rd: 0,
                rn: 1,
                rm: 2,
                shift: Shift::Lsr,
                amount: 4,
            };
            run(it, 0xca42_1020, eor).unwrap();
            assert_eq!(it.registers.x[0], 0xff00 ^ 0x0f0f);
            it.registers.x[2] = 0x00ff;
            let ands = Instruction::LogicalShifted {
                sf: false,
                op: LogicalOp::Ands,
                negate: false,
                set_flags: true,
                rd: 0,
                rn: 1,
                rm: 2,
                shift: Shift::Lsl,
                amount: 0,
            };
            run(it, 0x6a02_0020, ands).unwrap();
            assert_eq!(it.registers.x[0], 0);
            assert_eq!(it.registers.nzcv(), NZCV_Z);
            let mvn = Instruction::LogicalShifted {
                sf: true,
                op: LogicalOp::Orr,
                negate: true,
                set_flags: false,
                rd: 0,
                rn: 31,
                rm: 1,
                shift: Shift::Lsl,
                amount: 0,
            };
            run(it, 0xaa21_03e0, mvn).unwrap();
            assert_eq!(it.registers.x[0], !0xff00u64);
        });
    }

    #[test]
    fn logical_immediate_orr_can_write_sp_from_the_encoding() {
        with(|it| {
            let orr = Instruction::LogicalImmediate {
                sf: true,
                op: LogicalOp::Orr,
                rd: 31,
                rn: 31,
                imm: 0xff0,
            };
            run(it, 0, orr).unwrap();
            assert_eq!(it.registers.sp, 0xff0);
        });
    }

    #[test]
    fn move_wide_movz_movk_movn_from_the_encoding() {
        with(|it| {
            let movz = Instruction::MoveWide {
                sf: true,
                op: MoveWideOp::Movz,
                rd: 0,
                imm: 0x1234,
                shift: 1,
            };
            run(it, 0xd2a2_4680, movz).unwrap();
            assert_eq!(it.registers.x[0], 0x1234_0000);
            let movk = Instruction::MoveWide {
                sf: true,
                op: MoveWideOp::Movk,
                rd: 0,
                imm: 0xabcd,
                shift: 32,
            };
            run(it, 0xf2d5_79a0, movk).unwrap();
            assert_eq!(it.registers.x[0], 0xabcd_1234_0000);
            it.registers.x[1] = u64::MAX;
            let movn = Instruction::MoveWide {
                sf: false,
                op: MoveWideOp::Movn,
                rd: 1,
                imm: 0,
                shift: 0,
            };
            run(it, 0x1280_0001, movn).unwrap();
            assert_eq!(it.registers.x[1], 0xffff_ffff);
        });
    }

    fn bitfield_result(
        sf: bool,
        op: BitfieldOp,
        rd_value: u64,
        rn_value: u64,
        immr: u8,
        imms: u8,
    ) -> u64 {
        let mut out = 0;
        with(|it| {
            it.registers.x[0] = rd_value;
            it.registers.x[1] = rn_value;
            let instruction = Instruction::Bitfield {
                sf,
                op,
                rd: 0,
                rn: 1,
                immr,
                imms,
            };
            run(it, 0, instruction).unwrap();
            out = it.registers.x[0];
        });
        out
    }

    #[test]
    fn bitfield_aliases_match_the_arm_pseudocode() {
        let value = 0x1234_5678_9abc_def0u64;
        assert_eq!(
            bitfield_result(true, BitfieldOp::Ubfm, 0, value, 4, 63),
            value >> 4
        );
        assert_eq!(
            bitfield_result(true, BitfieldOp::Ubfm, 0, value, 60, 59),
            value << 4
        );
        assert_eq!(
            bitfield_result(true, BitfieldOp::Ubfm, 0, value, 8, 15),
            0xde
        );
        assert_eq!(
            bitfield_result(true, BitfieldOp::Sbfm, 0, 0x80, 0, 7),
            0xffff_ffff_ffff_ff80
        );
        assert_eq!(
            bitfield_result(true, BitfieldOp::Sbfm, 0, 1u64 << 63, 4, 63),
            0xf800_0000_0000_0000
        );
        assert_eq!(
            bitfield_result(false, BitfieldOp::Bfm, 0xffff_ffff, 5, 24, 3),
            0xffff_f5ff
        );
        assert_eq!(
            bitfield_result(false, BitfieldOp::Sbfm, 0, 0x8, 28, 3),
            0xffff_ff80
        );
    }

    fn select(op: CondSelectOp, zero: bool) -> u64 {
        let mut out = 0;
        with(|it| {
            it.registers.x[1] = 10;
            it.registers.x[2] = 20;
            it.registers.set_nzcv(false, zero, false, false);
            let instruction = Instruction::ConditionalSelect {
                sf: true,
                op,
                rd: 0,
                rn: 1,
                rm: 2,
                condition: Condition::Ne,
            };
            run(it, 0, instruction).unwrap();
            out = it.registers.x[0];
        });
        out
    }

    #[test]
    fn conditional_select_variants_from_the_arm_pseudocode() {
        assert_eq!(select(CondSelectOp::Csel, false), 10);
        assert_eq!(select(CondSelectOp::Csel, true), 20);
        assert_eq!(select(CondSelectOp::Csinc, true), 21);
        assert_eq!(select(CondSelectOp::Csinv, true), !20u64);
        assert_eq!(select(CondSelectOp::Csneg, true), 20u64.wrapping_neg());
        assert_eq!(select(CondSelectOp::Csinc, false), 10);
    }

    #[test]
    fn conditional_compare_immediate_and_register_from_the_encoding() {
        with(|it| {
            it.registers.x[1] = 5;
            let ccmp = Instruction::ConditionalCompare {
                sf: true,
                negate: false,
                set_flags: true,
                rd: 0b0010,
                rn: 1,
                rm: 5,
                condition: Condition::Ne,
            };
            it.registers.set_nzcv(false, false, false, false);
            run(it, 0xfa45_1822, ccmp).unwrap();
            assert_eq!(it.registers.nzcv(), NZCV_Z | NZCV_C);
            it.registers.set_nzcv(false, true, false, false);
            run(it, 0xfa45_1822, ccmp).unwrap();
            assert_eq!(it.registers.nzcv(), NZCV_C);
            it.registers.x[1] = 3;
            it.registers.x[2] = 5;
            let register_form = Instruction::ConditionalCompare {
                sf: true,
                negate: false,
                set_flags: true,
                rd: 0,
                rn: 1,
                rm: 2,
                condition: Condition::Eq,
            };
            it.registers.set_nzcv(false, true, false, false);
            run(it, 0xfa42_0020, register_form).unwrap();
            assert_eq!(it.registers.nzcv(), NZCV_N);
            it.registers.x[1] = i64::MAX as u64;
            it.registers.x[2] = 1;
            let ccmn = Instruction::ConditionalCompare {
                sf: true,
                negate: true,
                set_flags: true,
                rd: 0,
                rn: 1,
                rm: 2,
                condition: Condition::Al,
            };
            run(it, 0xba42_e020, ccmn).unwrap();
            assert_eq!(it.registers.nzcv(), NZCV_N | NZCV_V);
        });
    }

    fn three(op: ThreeSourceOp, sf: bool, n: u64, m: u64, a: u64) -> u64 {
        let mut out = 0;
        with(|it| {
            it.registers.x[1] = n;
            it.registers.x[2] = m;
            it.registers.x[3] = a;
            let instruction = Instruction::ThreeSource {
                sf,
                op,
                rd: 0,
                rn: 1,
                rm: 2,
                ra: 3,
            };
            run(it, 0, instruction).unwrap();
            out = it.registers.x[0];
        });
        out
    }

    #[test]
    fn three_source_multiply_widening_from_the_arm_pseudocode() {
        assert_eq!(three(ThreeSourceOp::Madd, true, 6, 7, 8), 50);
        assert_eq!(three(ThreeSourceOp::Msub, true, 6, 7, 50), 8);
        assert_eq!(
            three(ThreeSourceOp::Madd, false, 0x1_0000_0002, 0x8000_0000, 0),
            0
        );
        assert_eq!(
            three(ThreeSourceOp::Smaddl, true, 0xffff_fffe, 3, 0),
            (-6i64) as u64
        );
        assert_eq!(three(ThreeSourceOp::Smsubl, true, 0xffff_fffe, 3, 0), 6);
        assert_eq!(
            three(ThreeSourceOp::Umaddl, true, 0xffff_fffe, 3, 1),
            0x2_ffff_fffb
        );
        assert_eq!(three(ThreeSourceOp::Umsubl, true, 2, 3, 10), 4);
        assert_eq!(three(ThreeSourceOp::Umulh, true, u64::MAX, 2, 0), 1);
        assert_eq!(three(ThreeSourceOp::Smulh, true, u64::MAX, 2, 0), u64::MAX);
    }

    #[test]
    fn load_store_pair_pre_and_post_index_writeback_from_the_encoding() {
        with(|it| {
            it.registers.sp = 0x9000;
            it.registers.x[1] = 0x1111;
            it.registers.x[2] = 0x2222;
            let stp = Instruction::LoadStorePair {
                size: 3,
                vector: false,
                load: false,
                rt: 1,
                rt2: 2,
                rn: 31,
                offset: -16,
                mode: IndexMode::PreIndex,
            };
            run(it, 0xa9bf_0be1, stp).unwrap();
            assert_eq!(it.registers.sp, 0x8ff0);
            assert_eq!(it.memory.read_u64(0x8ff0), Ok(0x1111));
            assert_eq!(it.memory.read_u64(0x8ff8), Ok(0x2222));
            let ldp = Instruction::LoadStorePair {
                size: 3,
                vector: false,
                load: true,
                rt: 3,
                rt2: 4,
                rn: 31,
                offset: 16,
                mode: IndexMode::PostIndex,
            };
            run(it, 0xa8c1_13e3, ldp).unwrap();
            assert_eq!(it.registers.x[3], 0x1111);
            assert_eq!(it.registers.x[4], 0x2222);
            assert_eq!(it.registers.sp, 0x9000);
        });
    }

    #[test]
    fn ldpsw_sign_extends_both_words_from_the_encoding() {
        with(|it| {
            it.registers.x[2] = DATA;
            it.memory.write_u32(DATA, 0xffff_fffe).unwrap();
            it.memory.write_u32(DATA + 4, 7).unwrap();
            let ldpsw = Instruction::LoadStorePair {
                size: 2,
                vector: false,
                load: true,
                rt: 0,
                rt2: 1,
                rn: 2,
                offset: 0,
                mode: IndexMode::Offset,
            };
            run(it, 0x6940_0440, ldpsw).unwrap();
            assert_eq!(it.registers.x[0], (-2i64) as u64);
            assert_eq!(it.registers.x[1], 7);
        });
    }

    fn unsigned_offset(size: u8, load: bool, rt: u8, offset: u64) -> Instruction {
        Instruction::LoadStoreUnsignedOffset {
            size,
            vector: false,
            load,
            rt,
            rn: 2,
            offset,
        }
    }

    fn unscaled(size: u8, load: bool, rt: u8, offset: i64, mode: IndexMode) -> Instruction {
        Instruction::LoadStoreUnscaled {
            size,
            vector: false,
            load,
            rt,
            rn: 2,
            offset,
            mode,
        }
    }

    fn register_offset(size: u8, load: bool, rt: u8, rm: u8) -> Instruction {
        Instruction::LoadStoreRegisterOffset {
            size,
            vector: false,
            load,
            rt,
            rn: 2,
            rm,
            extend: Extend::Uxtx,
            amount: 0,
        }
    }

    #[test]
    fn load_store_unsigned_offset_sizes_and_signedness_from_the_encoding() {
        with(|it| {
            it.registers.x[2] = DATA;
            it.registers.x[1] = 0x8081_8283;
            run(it, 0xb900_0441, unsigned_offset(2, false, 1, 4)).unwrap();
            assert_eq!(it.memory.read_u32(DATA + 4), Ok(0x8081_8283));
            run(it, 0x3940_1043, unsigned_offset(0, true, 3, 4)).unwrap();
            assert_eq!(it.registers.x[3], 0x83);
            run(it, 0x3980_1044, unsigned_offset(0, true, 4, 4)).unwrap();
            assert_eq!(it.registers.x[4], 0xffff_ffff_ffff_ff83);
            run(it, 0x3980_1047, unsigned_offset(0, false, 7, 4)).unwrap();
            assert_eq!(it.registers.x[7], 0xffff_ffff_ffff_ff83);
            run(it, 0x79c0_0c45, unsigned_offset(1, true, 5, 6)).unwrap();
            assert_eq!(it.registers.x[5], 0xffff_8081);
            it.memory
                .write_u64(DATA + 8, 0x0102_0304_0506_0708)
                .unwrap();
            run(it, 0xf940_0446, unsigned_offset(3, true, 6, 8)).unwrap();
            assert_eq!(it.registers.x[6], 0x0102_0304_0506_0708);
        });
    }

    #[test]
    fn ldrsb_sign_extends_a_negative_byte_in_each_addressing_form_from_the_encoding() {
        with(|it| {
            it.registers.x[2] = DATA;
            it.memory.write_u8(DATA, 0x80).unwrap();
            run(it, 0x3980_0040, unsigned_offset(0, true, 0, 0)).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ffff_ffff_ff80);
            run(it, 0x3880_0040, unscaled(0, true, 0, 0, IndexMode::Offset)).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ffff_ffff_ff80);
            run(it, 0x38a3_6840, register_offset(0, true, 0, 3)).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ffff_ffff_ff80);
            run(it, 0x39c0_0040, unsigned_offset(0, true, 0, 0)).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ff80);
        });
    }

    #[test]
    fn ldrsh_sign_extends_a_negative_halfword_in_each_addressing_form_from_the_encoding() {
        with(|it| {
            it.registers.x[2] = DATA;
            it.memory.write_u16(DATA, 0x8001).unwrap();
            run(it, 0x7980_0040, unsigned_offset(1, true, 0, 0)).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ffff_ffff_8001);
            run(it, 0x7880_0040, unscaled(1, true, 0, 0, IndexMode::Offset)).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ffff_ffff_8001);
            run(it, 0x78a3_6840, register_offset(1, true, 0, 3)).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ffff_ffff_8001);
            run(it, 0x79c0_0040, unsigned_offset(1, true, 0, 0)).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_8001);
        });
    }

    #[test]
    fn ldrsw_sign_extends_a_negative_word_in_each_addressing_form_from_the_encoding() {
        with(|it| {
            it.registers.x[2] = DATA;
            it.memory.write_u32(DATA, 0x8000_0001).unwrap();
            run(it, 0xb980_0040, unsigned_offset(2, true, 0, 0)).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ffff_8000_0001);
            run(it, 0xb880_0040, unscaled(2, true, 0, 0, IndexMode::Offset)).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ffff_8000_0001);
            run(it, 0xb8a3_6840, register_offset(2, true, 0, 3)).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ffff_8000_0001);
        });
    }

    #[test]
    fn prfm_writes_no_register_from_the_encoding() {
        with(|it| {
            it.registers.x[0] = 0x1234_5678_9abc_def0;
            it.registers.x[2] = 0xdead_0000;
            run(it, 0xf980_0040, unsigned_offset(3, true, 0, 0)).unwrap();
            assert_eq!(it.registers.x[0], 0x1234_5678_9abc_def0);
            run(it, 0xf880_0040, unscaled(3, true, 0, 0, IndexMode::Offset)).unwrap();
            assert_eq!(it.registers.x[0], 0x1234_5678_9abc_def0);
            run(it, 0xf8a3_6840, register_offset(3, true, 0, 3)).unwrap();
            assert_eq!(it.registers.x[0], 0x1234_5678_9abc_def0);
        });
    }

    #[test]
    fn load_literal_is_pc_relative_from_the_encoding() {
        with(|it| {
            it.memory.write_u32(TEXT + 8, 0xffff_fff0).unwrap();
            it.memory.write_u32(TEXT + 12, 0).unwrap();
            let ldr = Instruction::LoadStoreLiteral {
                size: 3,
                vector: false,
                load: true,
                rt: 0,
                offset: 8,
            };
            run(it, 0x5800_0040, ldr).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_fff0);
            it.registers.pc = TEXT;
            let ldrsw = Instruction::LoadStoreLiteral {
                size: 2,
                vector: false,
                load: true,
                rt: 1,
                offset: 8,
            };
            run(it, 0x9800_0041, ldrsw).unwrap();
            assert_eq!(it.registers.x[1], (-16i64) as u64);
        });
    }

    #[test]
    fn adr_and_adrp_are_pc_relative_from_the_encoding() {
        with(|it| {
            it.registers.pc = 0x1234;
            let adr = Instruction::PcRelative {
                page: false,
                rd: 0,
                offset: 0x10,
            };
            run(it, 0x1000_0080, adr).unwrap();
            assert_eq!(it.registers.x[0], 0x1244);
            it.registers.pc = 0x1234;
            let adrp = Instruction::PcRelative {
                page: true,
                rd: 1,
                offset: 0x2000,
            };
            run(it, 0x9000_0011, adrp).unwrap();
            assert_eq!(it.registers.x[1], 0x3000);
        });
    }

    #[test]
    fn branch_and_link_sets_x30_to_pc_plus_4_from_the_encoding() {
        with(|it| {
            let bl = Instruction::Branch {
                link: true,
                offset: 0x100,
            };
            run(it, 0x9400_0040, bl).unwrap();
            assert_eq!(it.registers.pc, TEXT + 0x100);
            assert_eq!(it.registers.x[30], TEXT + 4);
        });
    }

    #[test]
    fn conditional_branch_taken_and_not_taken_from_the_encoding() {
        with(|it| {
            let beq = Instruction::BranchConditional {
                offset: 8,
                condition: Condition::Eq,
            };
            it.registers.set_nzcv(false, true, false, false);
            run(it, 0x5400_0040, beq).unwrap();
            assert_eq!(it.registers.pc, TEXT + 8);
            it.registers.pc = TEXT;
            it.registers.set_nzcv(false, false, false, false);
            run(it, 0x5400_0040, beq).unwrap();
            assert_eq!(it.registers.pc, TEXT + 4);
        });
    }

    #[test]
    fn compare_and_test_branch_use_the_operand_width_from_the_encoding() {
        with(|it| {
            it.registers.x[0] = 0x2_0000_0000;
            let cbz_w = Instruction::CompareAndBranch {
                sf: false,
                nonzero: false,
                rt: 0,
                offset: 12,
            };
            run(it, 0x3400_0060, cbz_w).unwrap();
            assert_eq!(it.registers.pc, TEXT + 12);
            it.registers.pc = TEXT;
            let cbz_x = Instruction::CompareAndBranch {
                sf: true,
                nonzero: false,
                rt: 0,
                offset: 12,
            };
            run(it, 0xb400_0060, cbz_x).unwrap();
            assert_eq!(it.registers.pc, TEXT + 4);
            it.registers.pc = TEXT;
            let cbnz_x = Instruction::CompareAndBranch {
                sf: true,
                nonzero: true,
                rt: 0,
                offset: 12,
            };
            run(it, 0xb500_0060, cbnz_x).unwrap();
            assert_eq!(it.registers.pc, TEXT + 12);
            it.registers.pc = TEXT;
            let tbnz = Instruction::TestAndBranch {
                nonzero: true,
                rt: 0,
                bit: 33,
                offset: 8,
            };
            run(it, 0xb708_0040, tbnz).unwrap();
            assert_eq!(it.registers.pc, TEXT + 8);
            it.registers.pc = TEXT;
            let tbz = Instruction::TestAndBranch {
                nonzero: false,
                rt: 0,
                bit: 33,
                offset: 8,
            };
            run(it, 0xb608_0040, tbz).unwrap();
            assert_eq!(it.registers.pc, TEXT + 4);
        });
    }

    #[test]
    fn ret_to_the_zero_sentinel_is_returned_and_blr_links_from_the_encoding() {
        with(|it| {
            it.registers.x[1] = TEXT + 0x40;
            let blr = Instruction::BranchRegister { link: true, rn: 1 };
            run(it, 0xd63f_0020, blr).unwrap();
            assert_eq!(it.registers.pc, TEXT + 0x40);
            assert_eq!(it.registers.x[30], TEXT + 4);
            it.registers.x[30] = 0;
            let ret = Instruction::BranchRegister {
                link: false,
                rn: 30,
            };
            assert_eq!(
                run(it, 0xd65f_03c0, ret),
                Err(StopReason::Returned { pc: TEXT + 0x40 })
            );
        });
    }

    #[test]
    fn svc_dispatches_x8_and_applies_the_outcome_from_the_syscall_handler() {
        with(|it| {
            it.registers.x[8] = 93;
            let svc = Instruction::Exception {
                op: ExceptionOp::Svc,
                imm16: 0,
            };
            run(it, 0xd400_0001, svc).unwrap();
            assert_eq!(it.registers.x[0], u64::MAX);
            assert_eq!(it.registers.pc, TEXT + 4);
        });
        let mut memory = space();
        let mut syscalls = StoppingSyscalls {
            numbers: Vec::new(),
        };
        let mut it = Interpreter::new(Registers::new(), &mut memory, &mut syscalls, 8);
        it.registers.pc = TEXT;
        it.registers.x[8] = 64;
        let svc = Instruction::Exception {
            op: ExceptionOp::Svc,
            imm16: 0,
        };
        assert_eq!(
            run(&mut it, 0xd400_0001, svc),
            Err(StopReason::Syscall {
                pc: TEXT,
                number: 64
            })
        );
        drop(it);
        assert_eq!(syscalls.numbers, vec![64]);
    }

    #[test]
    fn memory_fault_becomes_a_fault_stop_without_writeback_from_the_address_space() {
        with(|it| {
            it.registers.x[1] = 0x50000;
            let ldr = Instruction::LoadStoreUnscaled {
                size: 3,
                vector: false,
                load: true,
                rt: 0,
                rn: 1,
                offset: 8,
                mode: IndexMode::PostIndex,
            };
            assert_eq!(
                run(it, 0xf840_8420, ldr),
                Err(StopReason::Fault {
                    pc: TEXT,
                    fault: Fault::Unmapped {
                        address: 0x50000,
                        size: 8
                    }
                })
            );
            assert_eq!(it.registers.x[1], 0x50000);
            assert_eq!(it.registers.pc, TEXT);
        });
    }

    #[test]
    fn word_forms_zero_the_upper_half_from_the_arm_pseudocode() {
        with(|it| {
            it.registers.x[1] = u64::MAX;
            let add = Instruction::AddSubImmediate {
                sf: false,
                sub: false,
                set_flags: false,
                rd: 0,
                rn: 1,
                imm: 2,
                shift12: false,
            };
            run(it, 0x1100_0820, add).unwrap();
            assert_eq!(it.registers.x[0], 1);
            let orr = Instruction::LogicalShifted {
                sf: false,
                op: LogicalOp::Orr,
                negate: false,
                set_flags: false,
                rd: 2,
                rn: 31,
                rm: 1,
                shift: Shift::Lsl,
                amount: 0,
            };
            run(it, 0x2a01_03e2, orr).unwrap();
            assert_eq!(it.registers.x[2], 0xffff_ffff);
        });
    }

    #[test]
    fn register_31_is_zero_or_sp_by_form_from_the_arm_pseudocode() {
        with(|it| {
            it.registers.sp = 0x8800;
            it.registers.x[1] = 7;
            let add_shifted = Instruction::AddSubShifted {
                sf: true,
                sub: false,
                set_flags: false,
                rd: 0,
                rn: 31,
                rm: 1,
                shift: Shift::Lsl,
                amount: 0,
            };
            run(it, 0x8b01_03e0, add_shifted).unwrap();
            assert_eq!(it.registers.x[0], 7);
            let mov_sp = Instruction::AddSubImmediate {
                sf: true,
                sub: false,
                set_flags: false,
                rd: 0,
                rn: 31,
                imm: 0,
                shift12: false,
            };
            run(it, 0x9100_03e0, mov_sp).unwrap();
            assert_eq!(it.registers.x[0], 0x8800);
            let cmn = Instruction::AddSubImmediate {
                sf: true,
                sub: false,
                set_flags: true,
                rd: 31,
                rn: 1,
                imm: 1,
                shift12: false,
            };
            run(it, 0xb100_043f, cmn).unwrap();
            assert_eq!(it.registers.sp, 0x8800);
            it.memory.write_u64(0x8800, u64::MAX).unwrap();
            let str_zr = Instruction::LoadStoreUnsignedOffset {
                size: 3,
                vector: false,
                load: false,
                rt: 31,
                rn: 31,
                offset: 0,
            };
            run(it, 0xf900_03ff, str_zr).unwrap();
            assert_eq!(it.memory.read_u64(0x8800), Ok(0));
        });
    }

    #[test]
    fn tpidr_el0_round_trips_and_unknown_registers_are_left_alone_from_the_encoding() {
        with(|it| {
            it.registers.x[1] = 0x7000_1234;
            let msr = Instruction::SystemRegister {
                load: false,
                rt: 1,
                op0: 3,
                op1: 3,
                crn: 13,
                crm: 0,
                op2: 2,
            };
            run(it, 0xd51b_d041, msr).unwrap();
            assert_eq!(it.thread_pointer, 0x7000_1234);
            let mrs = Instruction::SystemRegister {
                load: true,
                rt: 0,
                op0: 3,
                op1: 3,
                crn: 13,
                crm: 0,
                op2: 2,
            };
            run(it, 0xd53b_d040, mrs).unwrap();
            assert_eq!(it.registers.x[0], 0x7000_1234);
            it.registers.x[5] = 99;
            let cntvct = Instruction::SystemRegister {
                load: true,
                rt: 5,
                op0: 3,
                op1: 3,
                crn: 14,
                crm: 0,
                op2: 2,
            };
            run(it, 0xd53b_e045, cntvct).unwrap();
            assert_eq!(it.registers.x[5], 99);
            let pc = it.registers.pc;
            run(it, 0xd503_201f, Instruction::System { op: SystemOp::Nop }).unwrap();
            assert_eq!(it.registers.pc, pc + 4);
        });
        assert!(crate::missing::recorded_entries()
            .iter()
            .any(|entry| entry.primitive == "AArch64 system register"));
    }

    #[test]
    fn simd_and_brk_stop_as_unsupported_from_the_missing_primitive_policy() {
        with(|it| {
            let vector = Instruction::LoadStorePair {
                size: 3,
                vector: true,
                load: true,
                rt: 0,
                rt2: 2,
                rn: 1,
                offset: 0,
                mode: IndexMode::Offset,
            };
            assert_eq!(
                run(it, 0x6d40_0820, vector),
                Err(StopReason::UnsupportedInstruction {
                    pc: TEXT,
                    word: 0x6d40_0820
                })
            );
            let brk = Instruction::Exception {
                op: ExceptionOp::Brk,
                imm16: 0,
            };
            assert_eq!(
                run(it, 0xd420_0000, brk),
                Err(StopReason::UnsupportedInstruction {
                    pc: TEXT,
                    word: 0xd420_0000
                })
            );
        });
        let primitives: Vec<String> = crate::missing::recorded_entries()
            .into_iter()
            .map(|entry| entry.primitive)
            .collect();
        assert!(primitives.iter().any(|name| name == "AArch64 BRK"));
        assert!(primitives
            .iter()
            .any(|name| name == "AArch64 SIMD load/store"));
    }

    #[test]
    fn division_extract_and_count_from_the_arm_pseudocode() {
        with(|it| {
            it.registers.x[1] = 10;
            it.registers.x[2] = 0;
            let udiv = Instruction::TwoSource {
                sf: true,
                op: TwoSourceOp::Udiv,
                rd: 0,
                rn: 1,
                rm: 2,
            };
            run(it, 0, udiv).unwrap();
            assert_eq!(it.registers.x[0], 0);
            it.registers.x[1] = 0x8000_0000;
            it.registers.x[2] = 0xffff_ffff;
            let sdiv = Instruction::TwoSource {
                sf: false,
                op: TwoSourceOp::Sdiv,
                rd: 0,
                rn: 1,
                rm: 2,
            };
            run(it, 0, sdiv).unwrap();
            assert_eq!(it.registers.x[0], 0x8000_0000);
            it.registers.x[1] = 0x1122_3344_5566_7788;
            it.registers.x[2] = 0x99aa_bbcc_ddee_ff00;
            let extr = Instruction::Extract {
                sf: true,
                rd: 0,
                rn: 1,
                rm: 2,
                lsb: 8,
            };
            run(it, 0, extr).unwrap();
            assert_eq!(it.registers.x[0], 0x8899_aabb_ccdd_eeff);
            it.registers.x[1] = 0x0000_ffff;
            let clz = Instruction::OneSource {
                sf: false,
                op: OneSourceOp::Clz,
                rd: 0,
                rn: 1,
            };
            run(it, 0, clz).unwrap();
            assert_eq!(it.registers.x[0], 16);
            it.registers.x[1] = 0;
            let cls = Instruction::OneSource {
                sf: true,
                op: OneSourceOp::Cls,
                rd: 0,
                rn: 1,
            };
            run(it, 0, cls).unwrap();
            assert_eq!(it.registers.x[0], 63);
        });
    }

    #[test]
    fn step_reports_an_undecoded_word_from_the_decoder_contract() {
        with(|it| {
            it.memory.write_u32(TEXT, 0).unwrap();
            assert_eq!(
                it.step(),
                Some(StopReason::UnsupportedInstruction { pc: TEXT, word: 0 })
            );
        });
        assert!(crate::missing::recorded_entries()
            .iter()
            .any(|entry| entry.primitive == "AArch64 instruction"));
    }

    #[test]
    fn step_from_an_unmapped_pc_is_a_fault_from_the_address_space() {
        with(|it| {
            it.registers.pc = 0x40_0000;
            assert_eq!(
                it.step(),
                Some(StopReason::Fault {
                    pc: 0x40_0000,
                    fault: Fault::Unmapped {
                        address: 0x40_0000,
                        size: 4
                    }
                })
            );
        });
    }

    #[test]
    fn run_with_no_budget_stops_immediately_from_the_budget_contract() {
        let mut memory = space();
        let mut syscalls = RecordingSyscalls::default();
        let mut it = Interpreter::new(Registers::new(), &mut memory, &mut syscalls, 0);
        it.registers.pc = TEXT;
        assert_eq!(it.run(), StopReason::BudgetExhausted { pc: TEXT });
    }

    #[test]
    fn call_loads_arguments_and_the_zero_sentinel_from_the_aapcs64_contract() {
        with(|it| {
            it.registers.x[30] = 0xdead;
            let result = it.call(TEXT, &[1, 2, 3]);
            assert_eq!(
                result,
                Err(StopReason::UnsupportedInstruction { pc: TEXT, word: 0 })
            );
            assert_eq!(&it.registers.x[0..3], &[1, 2, 3]);
            assert_eq!(it.registers.x[30], 0);
        });
    }

    #[test]
    fn fadd_single_adds_the_low_word_of_each_vector_register() {
        with(|it| {
            it.registers.write_vector(1, u128::from(1.5f32.to_bits()));
            it.registers.write_vector(2, u128::from(2.25f32.to_bits()));
            let add = Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fadd,
                rd: 0,
                rn: 1,
                rm: 2,
            };
            run(it, 0x1e222820, add).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 3.75);
        });
    }

    #[test]
    fn fadd_single_zeroes_the_upper_bits_of_the_destination() {
        with(|it| {
            it.registers.write_vector(0, u128::MAX);
            it.registers.write_vector(1, u128::from(1.0f32.to_bits()));
            it.registers.write_vector(2, u128::from(2.0f32.to_bits()));
            let add = Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fadd,
                rd: 0,
                rn: 1,
                rm: 2,
            };
            run(it, 0x1e222820, add).unwrap();
            assert_eq!(it.registers.read_vector(0), u128::from(3.0f32.to_bits()));
        });
    }

    #[test]
    fn fdiv_single_divides_the_operands() {
        with(|it| {
            it.registers.write_vector(1, u128::from(7.0f32.to_bits()));
            it.registers.write_vector(2, u128::from(2.0f32.to_bits()));
            let div = Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fdiv,
                rd: 0,
                rn: 1,
                rm: 2,
            };
            run(it, 0x1e221820, div).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 3.5);
        });
    }

    #[test]
    fn fneg_single_flips_the_sign_bit() {
        with(|it| {
            it.registers.write_vector(1, u128::from(2.5f32.to_bits()));
            let neg = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Fneg,
                rd: 0,
                rn: 1,
            };
            run(it, 0x1e214020, neg).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), -2.5);
        });
    }

    #[test]
    fn fsqrt_single_takes_the_square_root() {
        with(|it| {
            it.registers.write_vector(1, u128::from(9.0f32.to_bits()));
            let sqrt = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Fsqrt,
                rd: 0,
                rn: 1,
            };
            run(it, 0x1e21c020, sqrt).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 3.0);
        });
    }

    #[test]
    fn fcvt_widens_a_single_to_a_double_in_the_low_doubleword() {
        with(|it| {
            it.registers.write_vector(0, u128::from(1.5f32.to_bits()));
            let convert = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::FcvtToDouble,
                rd: 0,
                rn: 0,
            };
            run(it, 0x1e22c000, convert).unwrap();
            assert_eq!(f64::from_bits(it.registers.read_vector(0) as u64), 1.5);
        });
    }

    #[test]
    fn fcmp_sets_zero_and_carry_when_the_operands_are_equal() {
        with(|it| {
            it.registers.write_vector(0, u128::from(1.0f32.to_bits()));
            it.registers.write_vector(1, u128::from(1.0f32.to_bits()));
            let compare = Instruction::FloatingPointCompare {
                precision: FpPrecision::Single,
                signal: false,
                zero: false,
                rn: 0,
                rm: 1,
            };
            run(it, 0x1e212000, compare).unwrap();
            assert_eq!(it.registers.nzcv(), NZCV_Z | NZCV_C);
        });
    }

    #[test]
    fn fcmp_sets_negative_when_the_left_operand_is_smaller() {
        with(|it| {
            it.registers.write_vector(0, u128::from(1.0f32.to_bits()));
            it.registers.write_vector(1, u128::from(2.0f32.to_bits()));
            let compare = Instruction::FloatingPointCompare {
                precision: FpPrecision::Single,
                signal: false,
                zero: false,
                rn: 0,
                rm: 1,
            };
            run(it, 0x1e212000, compare).unwrap();
            assert_eq!(it.registers.nzcv(), NZCV_N);
        });
    }

    #[test]
    fn fcmp_sets_carry_and_overflow_when_an_operand_is_nan() {
        with(|it| {
            it.registers.write_vector(0, u128::from(f32::NAN.to_bits()));
            it.registers.write_vector(1, u128::from(1.0f32.to_bits()));
            let compare = Instruction::FloatingPointCompare {
                precision: FpPrecision::Single,
                signal: false,
                zero: false,
                rn: 0,
                rm: 1,
            };
            run(it, 0x1e212000, compare).unwrap();
            assert_eq!(it.registers.nzcv(), NZCV_C | NZCV_V);
        });
    }

    #[test]
    fn fcmp_against_zero_compares_against_zero_not_the_second_register() {
        with(|it| {
            it.registers.write_vector(0, u128::from(5.0f32.to_bits()));
            let compare = Instruction::FloatingPointCompare {
                precision: FpPrecision::Single,
                signal: false,
                zero: true,
                rn: 0,
                rm: 0,
            };
            run(it, 0x1e202008, compare).unwrap();
            assert_eq!(it.registers.nzcv(), NZCV_C);
        });
    }

    #[test]
    fn fcsel_takes_the_first_source_when_the_condition_holds() {
        with(|it| {
            it.registers.set_nzcv(false, true, false, false);
            it.registers.write_vector(1, u128::from(1.0f32.to_bits()));
            it.registers.write_vector(2, u128::from(2.0f32.to_bits()));
            let select = Instruction::FloatingPointConditionalSelect {
                precision: FpPrecision::Single,
                rd: 0,
                rn: 1,
                rm: 2,
                condition: Condition::Eq,
            };
            run(it, 0x1e220c20, select).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 1.0);
        });
    }

    #[test]
    fn fccmp_compares_when_the_condition_holds() {
        with(|it| {
            it.registers.set_nzcv(false, true, false, false);
            it.registers.write_vector(0, u128::from(1.0f32.to_bits()));
            it.registers.write_vector(1, u128::from(2.0f32.to_bits()));
            let compare = Instruction::FloatingPointConditionalCompare {
                precision: FpPrecision::Single,
                signal: false,
                rn: 0,
                rm: 1,
                condition: Condition::Eq,
                nzcv: 0,
            };
            run(it, 0x1e210400, compare).unwrap();
            assert_eq!(it.registers.nzcv(), NZCV_N);
        });
    }

    #[test]
    fn fccmp_takes_the_immediate_flags_when_the_condition_fails() {
        with(|it| {
            it.registers.set_nzcv(false, false, false, false);
            let compare = Instruction::FloatingPointConditionalCompare {
                precision: FpPrecision::Single,
                signal: false,
                rn: 0,
                rm: 1,
                condition: Condition::Eq,
                nzcv: 0b1000,
            };
            run(it, 0x1e210408, compare).unwrap();
            assert_eq!(it.registers.nzcv(), NZCV_N);
        });
    }

    #[test]
    fn fmadd_fuses_the_multiply_and_add() {
        with(|it| {
            it.registers.write_vector(1, u128::from(2.0f32.to_bits()));
            it.registers.write_vector(2, u128::from(3.0f32.to_bits()));
            it.registers.write_vector(3, u128::from(4.0f32.to_bits()));
            let madd = Instruction::FloatingPointThreeSource {
                precision: FpPrecision::Single,
                op: FpThreeSourceOp::Fmadd,
                rd: 0,
                rn: 1,
                rm: 2,
                ra: 3,
            };
            run(it, 0x1f020c20, madd).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 10.0);
        });
    }

    #[test]
    fn fmsub_subtracts_the_product_from_the_addend() {
        with(|it| {
            it.registers.write_vector(1, u128::from(2.0f32.to_bits()));
            it.registers.write_vector(2, u128::from(3.0f32.to_bits()));
            it.registers.write_vector(3, u128::from(10.0f32.to_bits()));
            let msub = Instruction::FloatingPointThreeSource {
                precision: FpPrecision::Single,
                op: FpThreeSourceOp::Fmsub,
                rd: 0,
                rn: 1,
                rm: 2,
                ra: 3,
            };
            run(it, 0x1f028c20, msub).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 4.0);
        });
    }

    #[test]
    fn fmadd_does_not_round_the_intermediate_product() {
        with(|it| {
            it.registers.write_vector(1, u128::from(0x3f80_0800u32));
            it.registers.write_vector(2, u128::from(0xbf80_0000u32));
            let madd = Instruction::FloatingPointThreeSource {
                precision: FpPrecision::Single,
                op: FpThreeSourceOp::Fmadd,
                rd: 0,
                rn: 1,
                rm: 1,
                ra: 2,
            };
            run(it, 0x1f010820, madd).unwrap();
            assert_eq!(it.registers.read_vector(0), u128::from(0x3a00_0400u32));
        });
    }

    #[test]
    fn fmax_propagates_a_nan_operand() {
        with(|it| {
            it.registers.write_vector(1, u128::from(f32::NAN.to_bits()));
            it.registers.write_vector(2, u128::from(1.0f32.to_bits()));
            let max = Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fmax,
                rd: 0,
                rn: 1,
                rm: 2,
            };
            run(it, 0x1e224820, max).unwrap();
            assert!(f32::from_bits(it.registers.read_vector(0) as u32).is_nan());
        });
    }

    #[test]
    fn fmaxnm_returns_the_non_nan_operand() {
        with(|it| {
            it.registers.write_vector(1, u128::from(f32::NAN.to_bits()));
            it.registers.write_vector(2, u128::from(1.0f32.to_bits()));
            let max = Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fmaxnm,
                rd: 0,
                rn: 1,
                rm: 2,
            };
            run(it, 0x1e226820, max).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 1.0);
        });
    }

    #[test]
    fn fmax_prefers_positive_zero() {
        with(|it| {
            it.registers
                .write_vector(1, u128::from((-0.0f32).to_bits()));
            it.registers.write_vector(2, u128::from(0.0f32.to_bits()));
            let max = Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fmax,
                rd: 0,
                rn: 1,
                rm: 2,
            };
            run(it, 0x1e224820, max).unwrap();
            assert_eq!(it.registers.read_vector(0), u128::from(0.0f32.to_bits()));
        });
    }

    #[test]
    fn fmin_prefers_negative_zero() {
        with(|it| {
            it.registers.write_vector(1, u128::from(0.0f32.to_bits()));
            it.registers
                .write_vector(2, u128::from((-0.0f32).to_bits()));
            let min = Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fmin,
                rd: 0,
                rn: 1,
                rm: 2,
            };
            run(it, 0x1e225820, min).unwrap();
            assert_eq!(it.registers.read_vector(0), u128::from((-0.0f32).to_bits()));
        });
    }

    #[test]
    fn fsub_and_fnmul_follow_the_encoding() {
        with(|it| {
            it.registers.write_vector(1, u128::from(7.0f32.to_bits()));
            it.registers.write_vector(2, u128::from(2.0f32.to_bits()));
            let sub = Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fsub,
                rd: 0,
                rn: 1,
                rm: 2,
            };
            run(it, 0x1e223820, sub).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 5.0);
            let nmul = Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Single,
                op: FpTwoSourceOp::Fnmul,
                rd: 0,
                rn: 1,
                rm: 2,
            };
            run(it, 0x1e228820, nmul).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), -14.0);
        });
    }

    #[test]
    fn fabs_single_clears_the_sign_bit() {
        with(|it| {
            it.registers
                .write_vector(1, u128::from((-3.5f32).to_bits()));
            let abs = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Fabs,
                rd: 0,
                rn: 1,
            };
            run(it, 0x1e20c020, abs).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 3.5);
        });
    }

    #[test]
    fn fmov_single_copies_a_signalling_nan_without_quieting_it() {
        with(|it| {
            it.registers.write_vector(1, u128::from(0x7f80_0001u32));
            let mov = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Fmov,
                rd: 0,
                rn: 1,
            };
            run(it, 0x1e204020, mov).unwrap();
            assert_eq!(it.registers.read_vector(0), u128::from(0x7f80_0001u32));
        });
    }

    #[test]
    fn frintn_rounds_ties_to_even() {
        with(|it| {
            it.registers.write_vector(1, u128::from(2.5f32.to_bits()));
            let round = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Frintn,
                rd: 0,
                rn: 1,
            };
            run(it, 0x1e244020, round).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 2.0);
        });
    }

    #[test]
    fn frinta_rounds_ties_away_from_zero() {
        with(|it| {
            it.registers.write_vector(1, u128::from(2.5f32.to_bits()));
            let round = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Frinta,
                rd: 0,
                rn: 1,
            };
            run(it, 0x1e264020, round).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 3.0);
        });
    }

    #[test]
    fn frintp_rounds_toward_positive_infinity() {
        with(|it| {
            it.registers
                .write_vector(1, u128::from((-2.5f32).to_bits()));
            let round = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Frintp,
                rd: 0,
                rn: 1,
            };
            run(it, 0x1e24c020, round).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), -2.0);
        });
    }

    #[test]
    fn frintm_rounds_toward_negative_infinity() {
        with(|it| {
            it.registers
                .write_vector(1, u128::from((-2.5f32).to_bits()));
            let round = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Frintm,
                rd: 0,
                rn: 1,
            };
            run(it, 0x1e254020, round).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), -3.0);
        });
    }

    #[test]
    fn frintz_rounds_toward_zero() {
        with(|it| {
            it.registers
                .write_vector(1, u128::from((-2.5f32).to_bits()));
            let round = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Frintz,
                rd: 0,
                rn: 1,
            };
            run(it, 0x1e25c020, round).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), -2.0);
        });
    }

    #[test]
    fn frintx_and_frinti_round_ties_to_even() {
        with(|it| {
            it.registers.write_vector(1, u128::from(2.5f32.to_bits()));
            let exact = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Frintx,
                rd: 0,
                rn: 1,
            };
            run(it, 0x1e274020, exact).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 2.0);
            let current = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Single,
                op: FpOneSourceOp::Frinti,
                rd: 0,
                rn: 1,
            };
            run(it, 0x1e27c020, current).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 2.0);
        });
    }

    #[test]
    fn fcvt_narrows_a_double_to_a_single() {
        with(|it| {
            it.registers.write_vector(0, u128::from(1.5f64.to_bits()));
            let convert = Instruction::FloatingPointOneSource {
                precision: FpPrecision::Double,
                op: FpOneSourceOp::FcvtToSingle,
                rd: 0,
                rn: 0,
            };
            run(it, 0x1e624000, convert).unwrap();
            assert_eq!(it.registers.read_vector(0), u128::from(1.5f32.to_bits()));
        });
    }

    #[test]
    fn fcsel_takes_the_second_source_when_the_condition_fails() {
        with(|it| {
            it.registers.set_nzcv(false, false, false, false);
            it.registers.write_vector(1, u128::from(1.0f32.to_bits()));
            it.registers.write_vector(2, u128::from(2.0f32.to_bits()));
            let select = Instruction::FloatingPointConditionalSelect {
                precision: FpPrecision::Single,
                rd: 0,
                rn: 1,
                rm: 2,
                condition: Condition::Eq,
            };
            run(it, 0x1e220c20, select).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 2.0);
        });
    }

    #[test]
    fn fcsel_copies_a_signalling_nan_without_quieting_it() {
        with(|it| {
            it.registers.set_nzcv(false, true, false, false);
            it.registers.write_vector(1, u128::from(0x7f80_0001u32));
            let select = Instruction::FloatingPointConditionalSelect {
                precision: FpPrecision::Single,
                rd: 0,
                rn: 1,
                rm: 1,
                condition: Condition::Eq,
            };
            run(it, 0x1e210c20, select).unwrap();
            assert_eq!(it.registers.read_vector(0), u128::from(0x7f80_0001u32));
        });
    }

    #[test]
    fn fcmpe_sets_the_same_flags_as_fcmp() {
        with(|it| {
            it.registers.write_vector(0, u128::from(1.0f32.to_bits()));
            it.registers.write_vector(1, u128::from(2.0f32.to_bits()));
            let compare = Instruction::FloatingPointCompare {
                precision: FpPrecision::Single,
                signal: true,
                zero: false,
                rn: 0,
                rm: 1,
            };
            run(it, 0x1e212010, compare).unwrap();
            assert_eq!(it.registers.nzcv(), NZCV_N);
        });
    }

    #[test]
    fn fccmpe_takes_the_immediate_flags_when_the_condition_fails() {
        with(|it| {
            it.registers.set_nzcv(false, false, false, false);
            let compare = Instruction::FloatingPointConditionalCompare {
                precision: FpPrecision::Single,
                signal: true,
                rn: 0,
                rm: 1,
                condition: Condition::Eq,
                nzcv: 0b0010,
            };
            run(it, 0x1e210410, compare).unwrap();
            assert_eq!(it.registers.nzcv(), NZCV_C);
        });
    }

    #[test]
    fn fadd_double_adds_the_low_doubleword() {
        with(|it| {
            it.registers.write_vector(1, u128::from(1.5f64.to_bits()));
            it.registers.write_vector(2, u128::from(2.25f64.to_bits()));
            let add = Instruction::FloatingPointTwoSource {
                precision: FpPrecision::Double,
                op: FpTwoSourceOp::Fadd,
                rd: 0,
                rn: 1,
                rm: 2,
            };
            run(it, 0x1e622820, add).unwrap();
            assert_eq!(f64::from_bits(it.registers.read_vector(0) as u64), 3.75);
        });
    }

    fn convert(precision: FpPrecision, sf: bool, op: FpConvertOp) -> Instruction {
        Instruction::FloatingPointConvert {
            precision,
            sf,
            op,
            rd: 0,
            rn: 1,
        }
    }

    #[test]
    fn fcvtns_rounds_ties_to_even() {
        with(|it| {
            it.registers.write_vector(1, u128::from(2.5f32.to_bits()));
            run(
                it,
                0x1e200020,
                convert(FpPrecision::Single, false, FpConvertOp::Fcvtns),
            )
            .unwrap();
            assert_eq!(it.registers.x[0], 2);
        });
    }

    #[test]
    fn fcvtas_rounds_ties_away_from_zero() {
        with(|it| {
            it.registers.write_vector(1, u128::from(2.5f32.to_bits()));
            run(
                it,
                0x1e240020,
                convert(FpPrecision::Single, false, FpConvertOp::Fcvtas),
            )
            .unwrap();
            assert_eq!(it.registers.x[0], 3);
        });
    }

    #[test]
    fn fcvtzs_truncates_toward_zero() {
        with(|it| {
            it.registers
                .write_vector(1, u128::from((-2.7f32).to_bits()));
            run(
                it,
                0x1e380020,
                convert(FpPrecision::Single, false, FpConvertOp::Fcvtzs),
            )
            .unwrap();
            assert_eq!(it.registers.x[0], u64::from((-2i32) as u32));
        });
    }

    #[test]
    fn fcvtms_rounds_toward_negative_infinity() {
        with(|it| {
            it.registers
                .write_vector(1, u128::from((-2.5f32).to_bits()));
            run(
                it,
                0x1e300020,
                convert(FpPrecision::Single, false, FpConvertOp::Fcvtms),
            )
            .unwrap();
            assert_eq!(it.registers.x[0], u64::from((-3i32) as u32));
        });
    }

    #[test]
    fn fcvtps_rounds_toward_positive_infinity() {
        with(|it| {
            it.registers.write_vector(1, u128::from(2.1f32.to_bits()));
            run(
                it,
                0x1e280020,
                convert(FpPrecision::Single, false, FpConvertOp::Fcvtps),
            )
            .unwrap();
            assert_eq!(it.registers.x[0], 3);
        });
    }

    #[test]
    fn fcvtns_saturates_above_the_signed_range() {
        with(|it| {
            it.registers.write_vector(1, u128::from(1e10f32.to_bits()));
            run(
                it,
                0x1e200020,
                convert(FpPrecision::Single, false, FpConvertOp::Fcvtns),
            )
            .unwrap();
            assert_eq!(it.registers.x[0], 0x7fff_ffff);
        });
    }

    #[test]
    fn fcvtnu_saturates_above_the_unsigned_range() {
        with(|it| {
            it.registers.write_vector(1, u128::from(1e10f32.to_bits()));
            run(
                it,
                0x1e210020,
                convert(FpPrecision::Single, false, FpConvertOp::Fcvtnu),
            )
            .unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ffff);
        });
    }

    #[test]
    fn fcvtzu_saturates_a_negative_value_to_zero() {
        with(|it| {
            it.registers
                .write_vector(1, u128::from((-1.0f32).to_bits()));
            run(
                it,
                0x1e390020,
                convert(FpPrecision::Single, false, FpConvertOp::Fcvtzu),
            )
            .unwrap();
            assert_eq!(it.registers.x[0], 0);
        });
    }

    #[test]
    fn fcvtns_returns_zero_for_a_nan() {
        with(|it| {
            it.registers.write_vector(1, u128::from(0x7fc0_0000u32));
            run(
                it,
                0x1e200020,
                convert(FpPrecision::Single, false, FpConvertOp::Fcvtns),
            )
            .unwrap();
            assert_eq!(it.registers.x[0], 0);
        });
    }

    #[test]
    fn fcvtns_keeps_the_full_doubleword_when_sf_is_set() {
        with(|it| {
            it.registers.write_vector(1, u128::from(1e10f64.to_bits()));
            run(
                it,
                0x9e200020,
                convert(FpPrecision::Double, true, FpConvertOp::Fcvtns),
            )
            .unwrap();
            assert_eq!(it.registers.x[0], 10_000_000_000);
        });
    }

    #[test]
    fn scvtf_converts_a_signed_word() {
        with(|it| {
            it.registers.x[1] = u64::from((-3i32) as u32);
            run(
                it,
                0x1e220020,
                convert(FpPrecision::Single, false, FpConvertOp::Scvtf),
            )
            .unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), -3.0);
        });
    }

    #[test]
    fn ucvtf_converts_an_unsigned_word() {
        with(|it| {
            it.registers.x[1] = 0xffff_ffff;
            run(
                it,
                0x1e230020,
                convert(FpPrecision::Single, false, FpConvertOp::Ucvtf),
            )
            .unwrap();
            assert_eq!(
                f32::from_bits(it.registers.read_vector(0) as u32),
                4_294_967_295.0
            );
        });
    }

    #[test]
    fn scvtf_double_converts_a_signed_doubleword() {
        with(|it| {
            it.registers.x[1] = (-3i64) as u64;
            run(
                it,
                0x9e620020,
                convert(FpPrecision::Double, true, FpConvertOp::Scvtf),
            )
            .unwrap();
            assert_eq!(f64::from_bits(it.registers.read_vector(0) as u64), -3.0);
        });
    }

    #[test]
    fn fmov_to_general_copies_the_single_bits() {
        with(|it| {
            it.registers.write_vector(1, u128::from(0x7f80_0001u32));
            run(
                it,
                0x1e260020,
                convert(FpPrecision::Single, false, FpConvertOp::FmovToGeneral),
            )
            .unwrap();
            assert_eq!(it.registers.x[0], 0x7f80_0001);
        });
    }

    #[test]
    fn fmov_from_general_copies_the_word_bits() {
        with(|it| {
            it.registers.x[1] = 0x7f80_0001;
            run(
                it,
                0x1e270020,
                convert(FpPrecision::Single, false, FpConvertOp::FmovFromGeneral),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), u128::from(0x7f80_0001u32));
        });
    }

    #[test]
    fn fmov_to_general_double_copies_the_double_bits() {
        with(|it| {
            it.registers
                .write_vector(1, u128::from(0x7ff0_0000_0000_0001u64));
            run(
                it,
                0x9e660020,
                convert(FpPrecision::Double, true, FpConvertOp::FmovToGeneral),
            )
            .unwrap();
            assert_eq!(it.registers.x[0], 0x7ff0_0000_0000_0001);
        });
    }

    fn immediate(precision: FpPrecision, imm8: u8) -> Instruction {
        Instruction::FloatingPointImmediate {
            precision,
            rd: 0,
            imm8,
        }
    }

    #[test]
    fn fmov_single_immediate_expands_one() {
        with(|it| {
            run(it, 0x1e2e1000, immediate(FpPrecision::Single, 0x70)).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 1.0);
        });
    }

    #[test]
    fn fmov_single_immediate_expands_two() {
        with(|it| {
            run(it, 0x1e201000, immediate(FpPrecision::Single, 0x00)).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 2.0);
        });
    }

    #[test]
    fn fmov_single_immediate_expands_the_smallest_magnitude() {
        with(|it| {
            run(it, 0x1e281000, immediate(FpPrecision::Single, 0x40)).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), 0.125);
        });
    }

    #[test]
    fn fmov_single_immediate_expands_a_negative_fraction() {
        with(|it| {
            run(it, 0x1e3ff000, immediate(FpPrecision::Single, 0xff)).unwrap();
            assert_eq!(f32::from_bits(it.registers.read_vector(0) as u32), -1.9375);
        });
    }

    #[test]
    fn fmov_double_immediate_expands_one() {
        with(|it| {
            run(it, 0x1e6e1000, immediate(FpPrecision::Double, 0x70)).unwrap();
            assert_eq!(f64::from_bits(it.registers.read_vector(0) as u64), 1.0);
        });
    }

    fn vector_immediate(
        q: bool,
        op: VectorImmediateOp,
        element_bits: u8,
        shift: u8,
        imm8: u8,
    ) -> Instruction {
        Instruction::VectorImmediate {
            q,
            op,
            element_bits,
            shift,
            rd: 0,
            imm8,
        }
    }

    fn replicate(element: u64, element_bits: u8, lanes: u32) -> u128 {
        let mut value = 0u128;
        for lane in 0..lanes {
            value |= u128::from(element) << (lane * u32::from(element_bits));
        }
        value
    }

    #[test]
    fn movi_places_the_byte_in_every_word() {
        with(|it| {
            run(
                it,
                0x4f0707e0,
                vector_immediate(true, VectorImmediateOp::Movi, 32, 0, 0xff),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), replicate(0xff, 32, 4));
        });
    }

    #[test]
    fn movi_shifted_by_24_places_the_byte_in_the_top_of_every_word() {
        with(|it| {
            run(
                it,
                0x4f0767e0,
                vector_immediate(true, VectorImmediateOp::Movi, 32, 24, 0xff),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), replicate(0xff00_0000, 32, 4));
        });
    }

    #[test]
    fn movi_places_the_byte_in_every_halfword() {
        with(|it| {
            run(
                it,
                0x4f0787e0,
                vector_immediate(true, VectorImmediateOp::Movi, 16, 0, 0xff),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), replicate(0xff, 16, 8));
        });
    }

    #[test]
    fn movi_places_the_byte_in_every_byte() {
        with(|it| {
            run(
                it,
                0x4f07e7e0,
                vector_immediate(true, VectorImmediateOp::Movi, 8, 0, 0xff),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), u128::MAX);
        });
    }

    #[test]
    fn movi_replicates_the_byte_across_the_doubleword() {
        with(|it| {
            run(
                it,
                0x6f07e7e0,
                vector_immediate(true, VectorImmediateOp::Movi, 64, 0, 0xff),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), u128::MAX);
        });
    }

    #[test]
    fn mvni_inverts_the_element() {
        with(|it| {
            run(
                it,
                0x6f0707e0,
                vector_immediate(true, VectorImmediateOp::Mvni, 32, 0, 0xff),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), replicate(0xffff_ff00, 32, 4));
        });
    }

    #[test]
    fn orr_vector_immediate_keeps_the_destination_bits() {
        with(|it| {
            it.registers.write_vector(0, replicate(0x100, 32, 4));
            run(
                it,
                0x4f0717e0,
                vector_immediate(true, VectorImmediateOp::Orr, 32, 0, 0xff),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), replicate(0x1ff, 32, 4));
        });
    }

    #[test]
    fn bic_vector_immediate_clears_the_immediate_bits() {
        with(|it| {
            it.registers.write_vector(3, u128::MAX);
            let bic = Instruction::VectorImmediate {
                q: true,
                op: VectorImmediateOp::Bic,
                element_bits: 16,
                shift: 0,
                rd: 3,
                imm8: 0x7c,
            };
            run(it, 0x6f039783, bic).unwrap();
            assert_eq!(it.registers.read_vector(3), replicate(0x7c, 16, 8));
        });
    }

    #[test]
    fn fmov_vector_immediate_replicates_the_expanded_constant() {
        with(|it| {
            run(
                it,
                0x4f07f7e0,
                vector_immediate(true, VectorImmediateOp::Fmov, 32, 0, 0xff),
            )
            .unwrap();
            assert_eq!(
                it.registers.read_vector(0),
                replicate(u64::from((-1.9375f32).to_bits()), 32, 4)
            );
        });
    }

    #[test]
    fn movi_zeroes_the_whole_register() {
        with(|it| {
            it.registers.write_vector(0, u128::MAX);
            run(
                it,
                0x6f00e400,
                vector_immediate(true, VectorImmediateOp::Movi, 64, 0, 0),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), 0);
        });
    }

    fn copy(
        q: bool,
        op: VectorCopyOp,
        element_bits: u8,
        index: u8,
        source_index: u8,
    ) -> Instruction {
        Instruction::VectorCopy {
            q,
            op,
            element_bits,
            index,
            source_index,
            scalar: false,
            rd: 0,
            rn: 1,
        }
    }

    #[test]
    fn dup_general_replicates_a_word() {
        with(|it| {
            it.registers.x[1] = 0x1234_5678;
            run(
                it,
                0x4e040c20,
                copy(true, VectorCopyOp::DupGeneral, 32, 0, 0),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), replicate(0x1234_5678, 32, 4));
        });
    }

    #[test]
    fn dup_general_replicates_a_byte() {
        with(|it| {
            it.registers.x[1] = 0xab;
            run(
                it,
                0x4e010c20,
                copy(true, VectorCopyOp::DupGeneral, 8, 0, 0),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), replicate(0xab, 8, 16));
        });
    }

    #[test]
    fn dup_element_copies_one_lane_and_zeroes_the_rest() {
        with(|it| {
            it.registers.write_vector(1, replicate(0xdead_beef, 32, 4));
            run(
                it,
                0x5e040420,
                Instruction::VectorCopy {
                    q: true,
                    op: VectorCopyOp::DupElement,
                    element_bits: 32,
                    index: 0,
                    source_index: 0,
                    scalar: true,
                    rd: 0,
                    rn: 1,
                },
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), u128::from(0xdead_beefu64));
        });
    }

    #[test]
    fn ins_general_writes_one_lane_and_keeps_the_others() {
        with(|it| {
            it.registers.write_vector(0, u128::MAX);
            it.registers.x[1] = 0x1122_3344;
            run(
                it,
                0x4e041c20,
                copy(true, VectorCopyOp::InsGeneral, 32, 0, 0),
            )
            .unwrap();
            assert_eq!(
                it.registers.read_vector(0),
                replicate(0xffff_ffff, 32, 4) & !u128::from(0xffff_ffffu64)
                    | u128::from(0x1122_3344u64)
            );
        });
    }

    #[test]
    fn ins_element_copies_between_lanes() {
        with(|it| {
            it.registers.write_vector(0, 0);
            it.registers.write_vector(1, replicate(0xdead_beef, 32, 4));
            run(
                it,
                0x6e041420,
                copy(true, VectorCopyOp::InsElement, 32, 0, 0),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), u128::from(0xdead_beefu64));
        });
    }

    #[test]
    fn umov_reads_a_lane_without_sign_extension() {
        with(|it| {
            it.registers.write_vector(1, replicate(0xffff_ffff, 32, 4));
            run(it, 0x0e043c20, copy(false, VectorCopyOp::Umov, 32, 0, 0)).unwrap();
            assert_eq!(it.registers.x[0], 0xffff_ffff);
        });
    }

    #[test]
    fn smov_sign_extends_a_lane() {
        with(|it| {
            it.registers.write_vector(1, replicate(0xffff_ffff, 32, 4));
            run(it, 0x4e042c20, copy(true, VectorCopyOp::Smov, 32, 0, 0)).unwrap();
            assert_eq!(it.registers.x[0], u64::MAX);
        });
    }

    fn three_same(q: bool, op: VectorThreeSameOp, element_bits: u8) -> Instruction {
        Instruction::VectorThreeSame {
            q,
            op,
            element_bits,
            rd: 0,
            rn: 1,
            rm: 2,
        }
    }

    #[test]
    fn add_vector_words_adds_lane_wise() {
        with(|it| {
            it.registers.write_vector(1, replicate(5, 32, 2));
            it.registers.write_vector(2, replicate(7, 32, 2));
            run(
                it,
                0x0ea08421,
                three_same(false, VectorThreeSameOp::Add, 32),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), replicate(12, 32, 2));
        });
    }

    #[test]
    fn and_vector_bytes_ands_the_whole_register() {
        with(|it| {
            it.registers.write_vector(1, u128::MAX);
            it.registers.write_vector(2, 0x00ff_00ff);
            run(
                it,
                0x4e381c01,
                three_same(true, VectorThreeSameOp::And, 128),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), 0x00ff_00ff);
        });
    }

    #[test]
    fn cmeq_vector_words_sets_all_ones_per_equal_lane() {
        with(|it| {
            it.registers.write_vector(1, replicate(9, 32, 2));
            it.registers.write_vector(2, replicate(9, 32, 2));
            run(
                it,
                0x2ea88c01,
                three_same(false, VectorThreeSameOp::Cmeq, 32),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), replicate(0xffff_ffff, 32, 2));
        });
    }

    #[test]
    fn fadd_vector_singles_adds_lane_wise() {
        with(|it| {
            it.registers
                .write_vector(1, replicate(u64::from(1.5f32.to_bits()), 32, 2));
            it.registers
                .write_vector(2, replicate(u64::from(2.25f32.to_bits()), 32, 2));
            run(
                it,
                0x0e25d460,
                three_same(false, VectorThreeSameOp::Fadd, 32),
            )
            .unwrap();
            assert_eq!(
                it.registers.read_vector(0),
                replicate(u64::from(3.75f32.to_bits()), 32, 2)
            );
        });
    }

    #[test]
    fn umax_vector_words_takes_the_unsigned_maximum() {
        with(|it| {
            it.registers.write_vector(1, replicate(0xffff_ffff, 32, 2));
            it.registers.write_vector(2, replicate(1, 32, 2));
            run(
                it,
                0x2eaa640d,
                three_same(false, VectorThreeSameOp::Umax, 32),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), replicate(0xffff_ffff, 32, 2));
        });
    }

    #[test]
    fn bsl_selects_bits_from_the_mask() {
        with(|it| {
            it.registers.write_vector(0, 0x0f0f);
            it.registers.write_vector(1, 0xff00);
            it.registers.write_vector(2, 0x00aa);
            run(
                it,
                0x6e621c25,
                three_same(true, VectorThreeSameOp::Bsl, 128),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), 0x000f);
        });
    }

    fn two_reg_misc(q: bool, op: VectorTwoRegMiscOp, element_bits: u8) -> Instruction {
        Instruction::VectorTwoRegMisc {
            q,
            op,
            element_bits,
            rd: 0,
            rn: 1,
        }
    }

    #[test]
    fn scvtf_vector_converts_signed_words_to_singles() {
        with(|it| {
            it.registers
                .write_vector(1, replicate(u64::from((-3i32) as u32), 32, 4));
            run(
                it,
                0x4e21d800,
                two_reg_misc(true, VectorTwoRegMiscOp::Scvtf, 32),
            )
            .unwrap();
            assert_eq!(
                it.registers.read_vector(0),
                replicate(u64::from((-3.0f32).to_bits()), 32, 4)
            );
        });
    }

    #[test]
    fn xtn_narrows_halfwords_to_bytes() {
        with(|it| {
            it.registers.write_vector(1, replicate(0x0102, 16, 8));
            run(
                it,
                0x0e212854,
                two_reg_misc(false, VectorTwoRegMiscOp::Xtn, 8),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), replicate(0x02, 8, 8));
        });
    }

    #[test]
    fn cmeq_zero_sets_all_ones_for_zero_lanes() {
        with(|it| {
            it.registers.write_vector(1, 0x0100);
            run(
                it,
                0x4e209801,
                two_reg_misc(true, VectorTwoRegMiscOp::CmeqZero, 8),
            )
            .unwrap();
            assert_eq!(
                it.registers.read_vector(0),
                0xffff_ffff_ffff_ffff_ffff_ffff_ffff_00ff
            );
        });
    }

    #[test]
    fn mvn_inverts_every_bit() {
        with(|it| {
            it.registers.write_vector(1, 0x0f);
            run(
                it,
                0x2e205820,
                two_reg_misc(false, VectorTwoRegMiscOp::Mvn, 128),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), 0xffff_ffff_ffff_fff0);
        });
    }

    #[test]
    fn cnt_counts_set_bits_per_byte() {
        with(|it| {
            it.registers.write_vector(1, 0xff);
            run(
                it,
                0x0e205820,
                two_reg_misc(false, VectorTwoRegMiscOp::Cnt, 8),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), 8);
        });
    }

    fn permute(q: bool, op: VectorPermuteOp, element_bits: u8, imm4: u8) -> Instruction {
        Instruction::VectorPermute {
            q,
            op,
            element_bits,
            imm4,
            rd: 0,
            rn: 1,
            rm: 2,
        }
    }

    #[test]
    fn dup_element_replicates_a_lane() {
        with(|it| {
            it.registers
                .write_vector(1, 0x0000_0004_0000_0003_0000_0002_0000_0001);
            run(
                it,
                0x4e0c0420,
                copy(false, VectorCopyOp::DupElement, 32, 1, 0),
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), 0x0000_0002_0000_0002);
        });
    }

    #[test]
    fn zip1_interleaves_the_low_halves() {
        with(|it| {
            it.registers
                .write_vector(1, 0x0000_0004_0000_0003_0000_0002_0000_0001);
            it.registers
                .write_vector(2, 0x0000_0008_0000_0007_0000_0006_0000_0005);
            run(it, 0x4e803801, permute(true, VectorPermuteOp::Zip1, 32, 0)).unwrap();
            assert_eq!(
                it.registers.read_vector(0),
                0x0000_0006_0000_0002_0000_0005_0000_0001
            );
        });
    }

    #[test]
    fn trn1_transposes_pairs() {
        with(|it| {
            it.registers
                .write_vector(1, 0x0000_0004_0000_0003_0000_0002_0000_0001);
            it.registers
                .write_vector(2, 0x0000_0008_0000_0007_0000_0006_0000_0005);
            run(it, 0x4e822800, permute(true, VectorPermuteOp::Trn1, 32, 0)).unwrap();
            assert_eq!(
                it.registers.read_vector(0),
                0x0000_0007_0000_0003_0000_0005_0000_0001
            );
        });
    }

    #[test]
    fn uzp1_takes_the_even_elements() {
        with(|it| {
            it.registers
                .write_vector(1, 0x0f0e_0d0c_0b0a_0908_0706_0504_0302_0100);
            it.registers
                .write_vector(2, 0x1f1e_1d1c_1b1a_1918_1716_1514_1312_1110);
            run(it, 0x4e031850, permute(true, VectorPermuteOp::Uzp1, 8, 0)).unwrap();
            assert_eq!(
                it.registers.read_vector(0),
                0x1e1c_1a18_1614_1210_0e0c_0a08_0604_0200
            );
        });
    }

    #[test]
    fn ext_extracts_across_the_register_pair() {
        with(|it| {
            it.registers
                .write_vector(1, 0x0f0e_0d0c_0b0a_0908_0706_0504_0302_0100);
            it.registers
                .write_vector(2, 0x1f1e_1d1c_1b1a_1918_1716_1514_1312_1110);
            run(it, 0x6e014022, permute(true, VectorPermuteOp::Ext, 8, 8)).unwrap();
            assert_eq!(
                it.registers.read_vector(0),
                0x1716_1514_1312_1110_0f0e_0d0c_0b0a_0908
            );
        });
    }

    #[test]
    fn tbl_looks_up_bytes_in_the_table() {
        with(|it| {
            it.registers
                .write_vector(1, 0x0f0e_0d0c_0b0a_0908_0706_0504_0302_0100);
            it.registers
                .write_vector(2, 0x0f0e_0d0c_0b0a_0908_0706_0504_0302_0100);
            run(
                it,
                0x4e1a0211,
                Instruction::VectorTable {
                    q: true,
                    tbx: false,
                    len: 0,
                    rd: 0,
                    rn: 1,
                    rm: 2,
                },
            )
            .unwrap();
            assert_eq!(
                it.registers.read_vector(0),
                0x0000_0000_0000_0000_0706_0504_0302_0100
            );
        });
    }

    #[test]
    fn addv_sums_every_lane() {
        with(|it| {
            it.registers
                .write_vector(1, 0x0000_0004_0000_0003_0000_0002_0000_0001);
            run(
                it,
                0x4eb1b821,
                Instruction::VectorAcrossLanes {
                    q: true,
                    op: VectorAcrossLanesOp::Addv,
                    element_bits: 32,
                    rd: 0,
                    rn: 1,
                },
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), 10);
        });
    }

    #[test]
    fn umaxv_takes_the_unsigned_maximum() {
        with(|it| {
            it.registers
                .write_vector(1, 0x0000_0004_ffff_ffff_0000_0002_0000_0001);
            run(
                it,
                0x6eb0a800,
                Instruction::VectorAcrossLanes {
                    q: true,
                    op: VectorAcrossLanesOp::Umaxv,
                    element_bits: 32,
                    rd: 0,
                    rn: 1,
                },
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), 0xffff_ffff);
        });
    }

    #[test]
    fn uaddlv_widens_the_sum() {
        with(|it| {
            it.registers.write_vector(1, 0x0101_0101_0101_0101);
            run(
                it,
                0x2e303842,
                Instruction::VectorAcrossLanes {
                    q: false,
                    op: VectorAcrossLanesOp::Uaddlv,
                    element_bits: 8,
                    rd: 0,
                    rn: 1,
                },
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), 8);
        });
    }

    #[test]
    fn fmla_by_element_accumulates() {
        with(|it| {
            it.registers.write_vector(
                0,
                u128::from(1.0f32.to_bits()) << 32 | u128::from(1.0f32.to_bits()),
            );
            it.registers.write_vector(
                1,
                u128::from(3.0f32.to_bits()) << 32 | u128::from(2.0f32.to_bits()),
            );
            it.registers.write_vector(
                2,
                u128::from(1.0f32.to_bits()) << 32 | u128::from(1.0f32.to_bits()),
            );
            run(
                it,
                0x0f801022,
                Instruction::VectorByElement {
                    q: false,
                    scalar: false,
                    op: VectorByElementOp::Fmla,
                    element_bits: 32,
                    index: 0,
                    rd: 0,
                    rn: 1,
                    rm: 2,
                },
            )
            .unwrap();
            assert_eq!(
                it.registers.read_vector(0),
                u128::from(4.0f32.to_bits()) << 32 | u128::from(3.0f32.to_bits())
            );
        });
    }

    #[test]
    fn fmul_by_element_multiplies() {
        with(|it| {
            it.registers.write_vector(
                1,
                u128::from(3.0f32.to_bits()) << 32 | u128::from(2.0f32.to_bits()),
            );
            it.registers.write_vector(2, u128::from(4.0f32.to_bits()));
            run(
                it,
                0x0f809020,
                Instruction::VectorByElement {
                    q: false,
                    scalar: false,
                    op: VectorByElementOp::Fmul,
                    element_bits: 32,
                    index: 0,
                    rd: 0,
                    rn: 1,
                    rm: 2,
                },
            )
            .unwrap();
            assert_eq!(
                it.registers.read_vector(0),
                u128::from(12.0f32.to_bits()) << 32 | u128::from(8.0f32.to_bits())
            );
        });
    }

    #[test]
    fn ld1_multiple_loads_consecutive_registers() {
        with(|it| {
            it.registers.x[1] = DATA;
            for index in 0..8u64 {
                it.memory
                    .write_u64(DATA + index * 8, 0x1111 * (index + 1))
                    .unwrap();
            }
            run(
                it,
                0x4c402d14,
                Instruction::VectorMultiple {
                    q: true,
                    load: true,
                    rpt: 4,
                    selem: 1,
                    element_bits: 64,
                    wback: false,
                    rm: 0,
                    rd: 0,
                    rn: 1,
                },
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), (0x2222u128 << 64) | 0x1111);
            assert_eq!(it.registers.read_vector(1), (0x4444u128 << 64) | 0x3333);
            assert_eq!(it.registers.read_vector(2), (0x6666u128 << 64) | 0x5555);
            assert_eq!(it.registers.read_vector(3), (0x8888u128 << 64) | 0x7777);
        });
    }

    #[test]
    fn st1_multiple_stores_consecutive_registers() {
        with(|it| {
            it.registers.x[1] = DATA;
            it.registers.write_vector(0, (0x2222u128 << 64) | 0x1111);
            it.registers.write_vector(1, (0x4444u128 << 64) | 0x3333);
            run(
                it,
                0x4c002d10,
                Instruction::VectorMultiple {
                    q: true,
                    load: false,
                    rpt: 2,
                    selem: 1,
                    element_bits: 64,
                    wback: false,
                    rm: 0,
                    rd: 0,
                    rn: 1,
                },
            )
            .unwrap();
            assert_eq!(it.memory.read_u64(DATA), Ok(0x1111));
            assert_eq!(it.memory.read_u64(DATA + 8), Ok(0x2222));
            assert_eq!(it.memory.read_u64(DATA + 16), Ok(0x3333));
            assert_eq!(it.memory.read_u64(DATA + 24), Ok(0x4444));
        });
    }

    #[test]
    fn ld1_single_loads_one_lane() {
        with(|it| {
            it.registers.x[1] = DATA;
            it.memory.write_u32(DATA, 0xabcd).unwrap();
            run(
                it,
                0x0d409280,
                Instruction::VectorSingle {
                    q: false,
                    load: true,
                    replicate: false,
                    selem: 1,
                    element_bits: 32,
                    index: 1,
                    wback: false,
                    rm: 0,
                    rd: 0,
                    rn: 1,
                },
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), 0xabcd_0000_0000);
        });
    }

    #[test]
    fn ld1r_replicates_the_element() {
        with(|it| {
            it.registers.x[1] = DATA;
            it.memory.write_u32(DATA, 0xabcd).unwrap();
            run(
                it,
                0x4d40c921,
                Instruction::VectorSingle {
                    q: true,
                    load: true,
                    replicate: true,
                    selem: 1,
                    element_bits: 32,
                    index: 0,
                    wback: false,
                    rm: 0,
                    rd: 0,
                    rn: 1,
                },
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), replicate(0xabcd, 32, 4));
        });
    }

    #[test]
    fn ldar_loads_and_stlr_stores() {
        with(|it| {
            it.registers.x[1] = DATA;
            it.memory.write_u64(DATA, 0x1234).unwrap();
            run(
                it,
                0xc8dffd08,
                Instruction::Exclusive {
                    size: 3,
                    load: true,
                    ordered: true,
                    rs: 31,
                    rn: 1,
                    rt: 0,
                },
            )
            .unwrap();
            assert_eq!(it.registers.x[0], 0x1234);
            it.registers.x[2] = 0x5678;
            run(
                it,
                0xc89ffd28,
                Instruction::Exclusive {
                    size: 3,
                    load: false,
                    ordered: true,
                    rs: 31,
                    rn: 1,
                    rt: 2,
                },
            )
            .unwrap();
            assert_eq!(it.memory.read_u64(DATA), Ok(0x5678));
        });
    }

    #[test]
    fn stxr_reports_success() {
        with(|it| {
            it.registers.x[1] = DATA;
            it.registers.x[2] = 0x99;
            it.registers.x[0] = 1;
            run(
                it,
                0x880f7c31,
                Instruction::Exclusive {
                    size: 2,
                    load: false,
                    ordered: false,
                    rs: 0,
                    rn: 1,
                    rt: 2,
                },
            )
            .unwrap();
            assert_eq!(it.registers.x[0], 0);
            assert_eq!(it.memory.read_u32(DATA), Ok(0x99));
        });
    }

    #[test]
    fn ldadd_returns_the_old_value() {
        with(|it| {
            it.registers.x[1] = DATA;
            it.registers.x[0] = 5;
            it.memory.write_u32(DATA, 7).unwrap();
            run(
                it,
                0xb8200020,
                Instruction::AtomicRmw {
                    size: 2,
                    load: true,
                    acquire_release: false,
                    swap: false,
                    rs: 0,
                    rn: 1,
                    rt: 2,
                },
            )
            .unwrap();
            assert_eq!(it.registers.x[2], 7);
            assert_eq!(it.memory.read_u32(DATA), Ok(12));
        });
    }

    #[test]
    fn scvtf_fixed_point_divides_by_the_scale() {
        with(|it| {
            it.registers.x[1] = 24;
            run(
                it,
                0x1e02f525,
                Instruction::FloatingPointFixedConvert {
                    precision: FpPrecision::Single,
                    sf: false,
                    op: FpConvertOp::Scvtf,
                    fbits: 3,
                    rd: 0,
                    rn: 1,
                },
            )
            .unwrap();
            assert_eq!(it.registers.read_vector(0), u128::from(3.0f32.to_bits()));
        });
    }

    #[test]
    fn ldpsw_sign_extends_both_words() {
        with(|it| {
            it.registers.x[2] = DATA;
            it.memory.write_u32(DATA, 0xffff_ffff).unwrap();
            it.memory.write_u32(DATA + 4, 7).unwrap();
            run(
                it,
                0x6955a3e9,
                Instruction::LoadStorePair {
                    size: 2,
                    vector: false,
                    load: true,
                    rt: 0,
                    rt2: 1,
                    rn: 2,
                    offset: 0,
                    mode: IndexMode::Offset,
                },
            )
            .unwrap();
            assert_eq!(it.registers.x[0], u64::MAX);
            assert_eq!(it.registers.x[1], 7);
        });
    }
}
