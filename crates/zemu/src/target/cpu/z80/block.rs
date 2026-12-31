//! Block instructions: copy, search, input and output of memory ranges.

use super::Cpu;
use super::flags::{
    CARRY, HALF_CARRY, PARITY, SIGN, SUBTRACT, UNDOCUMENTED, ZERO,
    compute_parity, compute_value_flags, subtract_bytes,
};
use super::instruction::{BlockOperation, Direction};
use crate::target::cpu::z80::bus::Bus;

/// Check for an instruction that repeats itself, such as `LDIR`.
///
/// # Arguments
/// * `bytes` - The first two bytes of the instruction.
///
/// # Returns
/// True if the instruction repeats itself.
///
/// # Details
/// These are the prefix `ED` and `B0` to `B3` or `B8` to `BB`.
pub(crate) fn is_repeated_block(bytes: [u8; 2]) -> bool {
    bytes[0] == 0xED && bytes[1] & 0xF4 == 0xB0
}

impl Cpu {
    /// Carry out a block instruction for one byte.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `operation` - What to do with the byte.
    /// * `direction` - Whether addresses go up or down.
    /// * `is_repeated` - True if the instruction repeats itself.
    ///
    /// # Details
    /// A repeated instruction runs once per step and moves PC back to itself
    /// until it is done. Interrupts can therefore come in between.
    pub(super) fn execute_block(
        &mut self,
        bus: &mut impl Bus,
        operation: BlockOperation,
        direction: Direction,
        is_repeated: bool,
    ) {
        let step = match direction {
            Direction::Up => 1,
            Direction::Down => u16::MAX,
        };
        match operation {
            BlockOperation::Copy => {
                self.copy_block_byte(bus, step, is_repeated);
            }
            BlockOperation::Search => {
                self.search_block_byte(bus, step, is_repeated);
            }
            BlockOperation::Input => {
                self.input_block_byte(bus, step, is_repeated);
            }
            BlockOperation::Output => {
                self.output_block_byte(bus, step, is_repeated);
            }
        }
    }

    /// Move PC back so that the instruction runs again.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `address` - Address left on the bus.
    ///
    /// # Details
    /// The undocumented flags then come from the high byte of PC.
    fn repeat_instruction(&mut self, bus: &mut impl Bus, address: u16) {
        bus.wait(address, 5);
        self.registers.pc = self.registers.pc.wrapping_sub(2);
        self.registers.memptr = self.registers.pc.wrapping_add(1);
        let high = self.registers.pc.to_be_bytes()[0];
        let kept = self.registers.f & !UNDOCUMENTED;
        self.write_flags(kept | (high & UNDOCUMENTED));
    }

    /// Copy one byte from (HL) to (DE) (LDI, LDD, LDIR, LDDR).
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `step` - 1, or `FFFF` to go down.
    /// * `is_repeated` - True to repeat until BC is zero.
    fn copy_block_byte(
        &mut self,
        bus: &mut impl Bus,
        step: u16,
        is_repeated: bool,
    ) {
        let registers = &mut self.registers;
        let source = registers.get_hl();
        let target = registers.get_de();
        let count = registers.get_bc().wrapping_sub(1);
        let value = bus.read_memory(source);
        bus.write_memory(target, value);
        bus.wait(target, 2);
        registers.set_hl(source.wrapping_add(step));
        registers.set_de(target.wrapping_add(step));
        registers.set_bc(count);
        let kept = registers.f & (SIGN | ZERO | CARRY);
        let parity = if count != 0 { PARITY } else { 0 };
        let sum = value.wrapping_add(registers.a);
        self.write_flags(kept | parity | select_undocumented(sum));
        if is_repeated && count != 0 {
            self.repeat_instruction(bus, target);
        }
    }

    /// Compare A with the byte at (HL) (CPI, CPD, CPIR, CPDR).
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `step` - 1, or `FFFF` to go down.
    /// * `is_repeated` - True to repeat until found or BC is zero.
    fn search_block_byte(
        &mut self,
        bus: &mut impl Bus,
        step: u16,
        is_repeated: bool,
    ) {
        let registers = &mut self.registers;
        let source = registers.get_hl();
        let count = registers.get_bc().wrapping_sub(1);
        let value = bus.read_memory(source);
        bus.wait(source, 5);
        registers.set_hl(source.wrapping_add(step));
        registers.set_bc(count);
        registers.memptr = registers.memptr.wrapping_add(step);
        let (result, flags) = subtract_bytes(registers.a, value, 0);
        let half_carry = flags & HALF_CARRY;
        let parity = if count != 0 { PARITY } else { 0 };
        let adjusted = result.wrapping_sub(half_carry >> 4);
        let carry = registers.f & CARRY;
        self.write_flags(
            (flags & (SIGN | ZERO))
                | half_carry
                | parity
                | SUBTRACT
                | carry
                | select_undocumented(adjusted),
        );
        if is_repeated && count != 0 && result != 0 {
            self.repeat_instruction(bus, source);
        }
    }

    /// Read a port into (HL) (INI, IND, INIR, INDR).
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `step` - 1, or `FFFF` to go down.
    /// * `is_repeated` - True to repeat until B is zero.
    fn input_block_byte(
        &mut self,
        bus: &mut impl Bus,
        step: u16,
        is_repeated: bool,
    ) {
        self.wait_after_refresh(bus, 1);
        let port = self.registers.get_bc();
        let target = self.registers.get_hl();
        let value = bus.read_port(port);
        bus.write_memory(target, value);
        self.registers.memptr = port.wrapping_add(step);
        self.registers.b = self.registers.b.wrapping_sub(1);
        self.registers.set_hl(target.wrapping_add(step));
        let other = self.registers.c.wrapping_add(step as u8);
        self.write_block_port_flags(value, other);
        if is_repeated && self.registers.b != 0 {
            self.repeat_instruction(bus, target);
            self.correct_repeated_port_flags(value);
        }
    }

    /// Write the byte at (HL) to a port (OUTI, OUTD, OTIR, OTDR).
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `step` - 1, or `FFFF` to go down.
    /// * `is_repeated` - True to repeat until B is zero.
    fn output_block_byte(
        &mut self,
        bus: &mut impl Bus,
        step: u16,
        is_repeated: bool,
    ) {
        self.wait_after_refresh(bus, 1);
        let source = self.registers.get_hl();
        let value = bus.read_memory(source);
        self.registers.b = self.registers.b.wrapping_sub(1);
        let port = self.registers.get_bc();
        bus.write_port(port, value);
        self.registers.memptr = port.wrapping_add(step);
        self.registers.set_hl(source.wrapping_add(step));
        self.write_block_port_flags(value, self.registers.l);
        if is_repeated && self.registers.b != 0 {
            self.repeat_instruction(bus, port);
            self.correct_repeated_port_flags(value);
        }
    }

    /// Set the flags after a block input or output.
    ///
    /// # Arguments
    /// * `value` - Byte that was transferred.
    /// * `other` - Byte the CPU adds to it internally.
    fn write_block_port_flags(&mut self, value: u8, other: u8) {
        let b = self.registers.b;
        let (sum, has_carry) = value.overflowing_add(other);
        let carries = if has_carry { HALF_CARRY | CARRY } else { 0 };
        self.write_flags(
            compute_value_flags(b)
                | ((value >> 6) & SUBTRACT)
                | compute_parity((sum & 7) ^ b)
                | carries,
        );
    }

    /// Correct half carry and parity while block input or output repeats.
    ///
    /// # Arguments
    /// * `value` - Byte that was transferred.
    fn correct_repeated_port_flags(&mut self, value: u8) {
        let b = self.registers.b;
        let mut flags = self.registers.f;
        let mut changed = b;
        if flags & CARRY != 0 {
            flags &= !HALF_CARRY;
            let is_negative = value & 0x80 != 0;
            let edge = if is_negative { 0x00 } else { 0x0F };
            if b & 0x0F == edge {
                flags |= HALF_CARRY;
            }
            changed = if is_negative {
                b.wrapping_sub(1)
            } else {
                b.wrapping_add(1)
            };
        }
        flags ^= compute_parity(changed & 7) ^ PARITY;
        self.write_flags(flags);
    }
}

/// Select the undocumented flags of a block copy or search.
///
/// # Arguments
/// * `value` - Internal result; its bits 1 and 3 are used.
///
/// # Returns
/// Bit 1 moved to flag bit 5, and bit 3 in place.
fn select_undocumented(value: u8) -> u8 {
    ((value << 4) & 0x20) | (value & 0x08)
}
