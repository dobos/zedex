//! Arithmetic and logic on the accumulator and on 16-bit registers.

use super::flags::{
    CARRY, HALF_CARRY, PARITY, SIGN, SUBTRACT, UNDOCUMENTED, ZERO, add_bytes,
    compute_parity, compute_value_flags, shift_byte, subtract_bytes,
};
use super::instruction::{AccumulatorOperation, ShiftOperation};
use super::{Cpu, IndexMode};
use crate::target::cpu::z80::bus::Bus;

impl Cpu {
    /// Combine the accumulator with a byte.
    ///
    /// # Arguments
    /// * `operation` - What to do.
    /// * `value` - Second operand.
    pub(super) fn combine_accumulator(
        &mut self,
        operation: AccumulatorOperation,
        value: u8,
    ) {
        use AccumulatorOperation as Operation;
        let a = self.registers.a;
        let carry = self.registers.f & CARRY;
        let compute_logic_flags =
            |result| compute_value_flags(result) | compute_parity(result);
        let (result, flags) = match operation {
            Operation::Add => add_bytes(a, value, 0),
            Operation::AddWithCarry => add_bytes(a, value, carry),
            Operation::Subtract => subtract_bytes(a, value, 0),
            Operation::SubtractWithCarry => subtract_bytes(a, value, carry),
            Operation::And => {
                let result = a & value;
                (result, compute_logic_flags(result) | HALF_CARRY)
            }
            Operation::Xor => (a ^ value, compute_logic_flags(a ^ value)),
            Operation::Or => (a | value, compute_logic_flags(a | value)),
            Operation::Compare => {
                // A is kept, and the undocumented flags show the operand.
                let (_, flags) = subtract_bytes(a, value, 0);
                (a, (flags & !UNDOCUMENTED) | (value & UNDOCUMENTED))
            }
        };
        self.registers.a = result;
        self.write_flags(flags);
    }

    /// Set the flags for a byte that was read or put together. Carry is kept.
    ///
    /// # Arguments
    /// * `value` - The byte.
    pub(super) fn write_logic_flags(&mut self, value: u8) {
        let carry = self.registers.f & CARRY;
        self.write_flags(
            compute_value_flags(value) | compute_parity(value) | carry,
        );
    }

    /// Add one to a byte and set the flags. Carry is kept.
    ///
    /// # Arguments
    /// * `value` - Byte to change.
    ///
    /// # Returns
    /// The new byte.
    pub(super) fn increment_byte(&mut self, value: u8) -> u8 {
        let (result, flags) = add_bytes(value, 1, 0);
        self.write_flags((flags & !CARRY) | (self.registers.f & CARRY));
        result
    }

    /// Subtract one from a byte and set the flags. Carry is kept.
    ///
    /// # Arguments
    /// * `value` - Byte to change.
    ///
    /// # Returns
    /// The new byte.
    pub(super) fn decrement_byte(&mut self, value: u8) -> u8 {
        let (result, flags) = subtract_bytes(value, 1, 0);
        self.write_flags((flags & !CARRY) | (self.registers.f & CARRY));
        result
    }

    /// Rotate the accumulator. Sign, zero and parity are kept.
    ///
    /// # Arguments
    /// * `operation` - How to rotate.
    pub(super) fn shift_accumulator(&mut self, operation: ShiftOperation) {
        let f = self.registers.f;
        let (result, flags) = shift_byte(operation, self.registers.a, f);
        self.registers.a = result;
        let kept = f & (SIGN | ZERO | PARITY);
        self.write_flags(kept | (flags & (CARRY | UNDOCUMENTED)));
    }

    /// Invert all bits of the accumulator (CPL).
    pub(super) fn complement_accumulator(&mut self) {
        let result = !self.registers.a;
        self.registers.a = result;
        let kept = self.registers.f & (SIGN | ZERO | PARITY | CARRY);
        let copied = result & UNDOCUMENTED;
        self.write_flags(kept | copied | HALF_CARRY | SUBTRACT);
    }

    /// Set the carry flag (SCF).
    pub(super) fn set_carry(&mut self) {
        self.write_carry_flags(CARRY);
    }

    /// Invert the carry flag (CCF). Half carry receives the old carry.
    pub(super) fn complement_carry(&mut self) {
        if self.registers.f & CARRY != 0 {
            self.write_carry_flags(HALF_CARRY);
        } else {
            self.write_carry_flags(CARRY);
        }
    }

    /// Set the flags of SCF and CCF.
    ///
    /// # Arguments
    /// * `carries` - New carry and half carry flags.
    ///
    /// # Details
    /// The undocumented flags come from A if the previous instruction wrote
    /// the flags. Otherwise they come from A and F together.
    fn write_carry_flags(&mut self, carries: u8) {
        let f = self.registers.f;
        let kept = f & (SIGN | ZERO | PARITY);
        let source = (self.previous_flags ^ f) | self.registers.a;
        self.write_flags(kept | (source & UNDOCUMENTED) | carries);
    }

    /// Correct the accumulator after decimal arithmetic (DAA).
    pub(super) fn adjust_decimal(&mut self) {
        let a = self.registers.a;
        let f = self.registers.f;
        let mut correction = 0;
        let mut carry = f & CARRY;
        if f & HALF_CARRY != 0 || a & 0x0F > 9 {
            correction |= 0x06;
        }
        if carry != 0 || a > 0x99 {
            correction |= 0x60;
            carry = CARRY;
        }
        let result = if f & SUBTRACT != 0 {
            a.wrapping_sub(correction)
        } else {
            a.wrapping_add(correction)
        };
        self.registers.a = result;
        self.write_flags(
            compute_value_flags(result)
                | compute_parity(result)
                | ((a ^ result) & HALF_CARRY)
                | (f & SUBTRACT)
                | carry,
        );
    }

    /// Add a 16-bit register to HL, IX or IY.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `value` - Value to add.
    /// * `mode` - Register that receives the sum.
    pub(super) fn add_to_index(
        &mut self,
        bus: &mut impl Bus,
        value: u16,
        mode: IndexMode,
    ) {
        self.wait_after_refresh(bus, 7);
        let left = self.get_index(mode);
        let (low, low_flags) = add_bytes(left as u8, value as u8, 0);
        let (high, high_flags) =
            add_bytes((left >> 8) as u8, (value >> 8) as u8, low_flags & CARRY);
        self.registers.memptr = left.wrapping_add(1);
        self.set_index(mode, u16::from_be_bytes([high, low]));
        let kept = self.registers.f & (SIGN | ZERO | PARITY);
        let changed = high_flags & (CARRY | HALF_CARRY | UNDOCUMENTED);
        self.write_flags(kept | changed);
    }

    /// Add to or subtract from HL with carry.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `value` - Second operand.
    /// * `is_addition` - True for ADC, false for SBC.
    pub(super) fn combine_hl_with_carry(
        &mut self,
        bus: &mut impl Bus,
        value: u16,
        is_addition: bool,
    ) {
        self.wait_after_refresh(bus, 7);
        let combine = if is_addition {
            add_bytes
        } else {
            subtract_bytes
        };
        let left = self.registers.get_hl();
        let carry = self.registers.f & CARRY;
        let (low, low_flags) = combine(left as u8, value as u8, carry);
        let (high, high_flags) =
            combine((left >> 8) as u8, (value >> 8) as u8, low_flags & CARRY);
        let result = u16::from_be_bytes([high, low]);
        let zero = if result == 0 { ZERO } else { 0 };
        self.registers.memptr = left.wrapping_add(1);
        self.registers.set_hl(result);
        self.write_flags((high_flags & !ZERO) | zero);
    }

    /// Rotate hexadecimal digits between A and memory (RLD and RRD).
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `is_left` - True for RLD, false for RRD.
    pub(super) fn rotate_digits(&mut self, bus: &mut impl Bus, is_left: bool) {
        let address = self.registers.get_hl();
        let value = bus.read_memory(address);
        bus.wait(address, 4);
        let a = self.registers.a;
        let (digit, result) = if is_left {
            (value >> 4, (value << 4) | (a & 0x0F))
        } else {
            (value & 0x0F, (value >> 4) | (a << 4))
        };
        bus.write_memory(address, result);
        self.registers.memptr = address.wrapping_add(1);
        let new_a = (a & 0xF0) | digit;
        self.registers.a = new_a;
        self.write_logic_flags(new_a);
    }
}
