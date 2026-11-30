use crate::arm64::{REGISTER_COUNT, VECTOR_REGISTER_COUNT};

// cite: bionic ptrace.h#user_pt_regs, user_fpsimd_state
// cite: bionic ptrace.h#PSR_V_BIT, PSR_C_BIT, PSR_Z_BIT, PSR_N_BIT
// cite: bionic sigcontext.h#sigcontext, fpsimd_context

pub const NZCV_V: u32 = 0x1000_0000;
pub const NZCV_C: u32 = 0x2000_0000;
pub const NZCV_Z: u32 = 0x4000_0000;
pub const NZCV_N: u32 = 0x8000_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Registers {
    pub x: [u64; REGISTER_COUNT],
    pub sp: u64,
    pub pc: u64,
    pub pstate: u32,
    pub v: [u128; VECTOR_REGISTER_COUNT],
    pub fpcr: u32,
    pub fpsr: u32,
}

impl Default for Registers {
    fn default() -> Self {
        Self::new()
    }
}

impl Registers {
    pub fn new() -> Self {
        Self {
            x: [0; REGISTER_COUNT],
            sp: 0,
            pc: 0,
            pstate: 0,
            v: [0; VECTOR_REGISTER_COUNT],
            fpcr: 0,
            fpsr: 0,
        }
    }

    pub fn read(&self, index: u8) -> u64 {
        if index as usize >= REGISTER_COUNT {
            0
        } else {
            self.x[index as usize]
        }
    }

    pub fn write(&mut self, index: u8, value: u64) {
        if (index as usize) < REGISTER_COUNT {
            self.x[index as usize] = value;
        }
    }

    pub fn read_sp(&self, index: u8) -> u64 {
        if index as usize >= REGISTER_COUNT {
            self.sp
        } else {
            self.x[index as usize]
        }
    }

    pub fn write_sp(&mut self, index: u8, value: u64) {
        if index as usize >= REGISTER_COUNT {
            self.sp = value;
        } else {
            self.x[index as usize] = value;
        }
    }

    pub fn read_vector(&self, index: u8) -> u128 {
        if index as usize >= VECTOR_REGISTER_COUNT {
            0
        } else {
            self.v[index as usize]
        }
    }

    pub fn write_vector(&mut self, index: u8, value: u128) {
        if (index as usize) < VECTOR_REGISTER_COUNT {
            self.v[index as usize] = value;
        }
    }

    pub fn flag(&self, mask: u32) -> bool {
        self.pstate & mask != 0
    }

    pub fn set_flag(&mut self, mask: u32, value: bool) {
        if value {
            self.pstate |= mask;
        } else {
            self.pstate &= !mask;
        }
    }

    pub fn n(&self) -> bool {
        self.flag(NZCV_N)
    }

    pub fn z(&self) -> bool {
        self.flag(NZCV_Z)
    }

    pub fn c(&self) -> bool {
        self.flag(NZCV_C)
    }

    pub fn v_flag(&self) -> bool {
        self.flag(NZCV_V)
    }

    pub fn set_nzcv(&mut self, n: bool, z: bool, c: bool, v: bool) {
        self.set_flag(NZCV_N, n);
        self.set_flag(NZCV_Z, z);
        self.set_flag(NZCV_C, c);
        self.set_flag(NZCV_V, v);
    }

    pub fn nzcv(&self) -> u32 {
        self.pstate & (NZCV_N | NZCV_Z | NZCV_C | NZCV_V)
    }

    pub fn set_nzcv_bits(&mut self, bits: u32) {
        self.pstate = (self.pstate & !(NZCV_N | NZCV_Z | NZCV_C | NZCV_V))
            | (bits & (NZCV_N | NZCV_Z | NZCV_C | NZCV_V));
    }

    pub fn set_logical_flags(&mut self, result: u64, sf: bool) {
        let sign = crate::arm64::sign_bit(sf);
        self.set_nzcv(result & sign != 0, result == 0, false, false);
    }

    pub fn set_add_flags(&mut self, left: u64, right: u64, result: u64, sf: bool) {
        let mask = crate::arm64::mask_for(sf);
        let sign = crate::arm64::sign_bit(sf);
        let left = left & mask;
        let right = right & mask;
        let result = result & mask;
        let left_sign = left & sign != 0;
        let right_sign = right & sign != 0;
        let result_sign = result & sign != 0;
        self.set_nzcv(
            result_sign,
            result == 0,
            result < left,
            left_sign == right_sign && result_sign != left_sign,
        );
    }

    pub fn set_sub_flags(&mut self, left: u64, right: u64, result: u64, sf: bool) {
        let mask = crate::arm64::mask_for(sf);
        let sign = crate::arm64::sign_bit(sf);
        let left = left & mask;
        let right = right & mask;
        let result = result & mask;
        let left_sign = left & sign != 0;
        let right_sign = right & sign != 0;
        let result_sign = result & sign != 0;
        self.set_nzcv(
            result_sign,
            result == 0,
            left >= right,
            left_sign != right_sign && result_sign != left_sign,
        );
    }

    fn condition_base(&self, selector: u8) -> bool {
        let n = self.n();
        let z = self.z();
        let c = self.c();
        let v = self.v_flag();
        match selector & 0b111 {
            0b000 => z,
            0b001 => c,
            0b010 => n,
            0b011 => v,
            0b100 => c && !z,
            0b101 => n == v,
            0b110 => n == v && !z,
            _ => true,
        }
    }

    pub fn condition_holds(&self, condition: u8) -> bool {
        let base = self.condition_base(condition >> 1);
        if condition & 1 == 0 {
            base
        } else {
            !base
        }
    }

    pub fn condition_holds_inverted(&self, condition: u8) -> bool {
        !self.condition_holds(condition)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_register_reads_zero_and_ignores_writes() {
        let mut registers = Registers::new();
        registers.write(31, 0xdead_beef);
        assert_eq!(registers.read(31), 0);
        assert_eq!(registers.x[30], 0);
    }

    #[test]
    fn stack_pointer_alias_reads_and_writes_sp() {
        let mut registers = Registers::new();
        registers.sp = 0x1000;
        assert_eq!(registers.read_sp(31), 0x1000);
        registers.write_sp(31, 0x2000);
        assert_eq!(registers.sp, 0x2000);
        assert_eq!(registers.x[30], 0);
    }

    #[test]
    fn add_flags_match_ptrace_psr_bit_layout() {
        let mut registers = Registers::new();
        registers.set_add_flags(1, 1, 2, true);
        assert!(!registers.n());
        assert!(!registers.z());
        assert!(!registers.c());
        assert!(!registers.v_flag());
        registers.set_add_flags(u64::MAX, 1, 0, true);
        assert!(!registers.n());
        assert!(registers.z());
        assert!(registers.c());
        assert!(!registers.v_flag());
        registers.set_add_flags(i64::MAX as u64, 1, 1u64 << 63, true);
        assert!(registers.n());
        assert!(registers.v_flag());
    }

    #[test]
    fn sub_flags_report_borrow_and_overflow() {
        let mut registers = Registers::new();
        registers.set_sub_flags(0, 1, u64::MAX, true);
        assert!(registers.n());
        assert!(!registers.c());
        assert!(!registers.v_flag());
        registers.set_sub_flags(1u64 << 63, 1, (1u64 << 63) - 1, true);
        assert!(!registers.n());
        assert!(registers.v_flag());
    }

    #[test]
    fn conditions_follow_the_ptrace_psr_flags() {
        let mut registers = Registers::new();
        registers.set_nzcv(false, true, false, false);
        assert!(registers.condition_holds(0b0000));
        assert!(!registers.condition_holds(0b0001));
        assert!(registers.condition_holds(0b1110));
        registers.set_nzcv(true, false, true, true);
        assert!(registers.condition_holds(0b1010));
        assert!(!registers.condition_holds(0b1011));
        assert!(registers.condition_holds(0b0110));
    }

    #[test]
    fn nzcv_bits_round_trip_through_pstate() {
        let mut registers = Registers::new();
        registers.set_nzcv_bits(NZCV_N | NZCV_C);
        assert_eq!(registers.nzcv(), NZCV_N | NZCV_C);
        assert!(registers.n());
        assert!(registers.c());
        assert!(!registers.z());
        assert!(!registers.v_flag());
    }
}
