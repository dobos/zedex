//! Instructions with a `CB` prefix: rotate, shift, test, reset and set bits.

use super::flags::{
    CARRY, HALF_CARRY, PARITY, SIGN, UNDOCUMENTED, ZERO, shift_byte,
};
use super::instruction::{BitOperation, Instruction, Operand};
use super::{Cpu, IndexMode};
use crate::target::cpu::z80::bus::Bus;

impl Cpu {
    /// Carry out a bit instruction that has no index prefix.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `operation` - What to do.
    /// * `operand` - Byte to work on.
    pub(super) fn change_bits(
        &mut self,
        bus: &mut impl Bus,
        operation: BitOperation,
        operand: Operand,
    ) {
        match operand {
            Operand::Register(register) => {
                let value = self.get_register(register, IndexMode::Hl);
                let result = self.compute_bit_result(operation, value, value);
                if let Some(result) = result {
                    self.set_register(register, IndexMode::Hl, result);
                }
            }
            Operand::Memory => {
                let address = self.registers.get_hl();
                self.change_memory_bits(bus, operation, address);
            }
        }
    }

    /// Execute an instruction after the prefixes `DD CB` or `FD CB`.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `mode` - Register that holds the base address.
    ///
    /// # Details
    /// The offset comes before the opcode. The instruction always works on
    /// memory. If the opcode names a register, the result is also copied
    /// there, which Zilog does not document.
    pub(super) fn execute_indexed_bit_opcode(
        &mut self,
        bus: &mut impl Bus,
        mode: IndexMode,
    ) {
        let offset = self.read_operand(bus);
        let address = self.compute_indexed_address(offset, mode);
        let opcode = self.read_operand(bus);
        let (operation, operand) = Instruction::decode_bit(opcode);
        bus.wait(self.registers.pc.wrapping_sub(1), 2);
        let result = self.change_memory_bits(bus, operation, address);
        if let Some(result) = result
            && let Operand::Register(register) = operand
        {
            self.set_register(register, IndexMode::Hl, result);
        }
    }

    /// Apply a bit instruction to a byte in memory.
    ///
    /// # Arguments
    /// * `bus` - Bus to use.
    /// * `operation` - What to do.
    /// * `address` - Address of the byte.
    ///
    /// # Returns
    /// The byte written back, or nothing if the byte was only tested.
    fn change_memory_bits(
        &mut self,
        bus: &mut impl Bus,
        operation: BitOperation,
        address: u16,
    ) -> Option<u8> {
        let value = bus.read_memory(address);
        bus.wait(address, 1);
        let leaked = self.registers.memptr.to_be_bytes()[0];
        let result = self.compute_bit_result(operation, value, leaked)?;
        bus.write_memory(address, result);
        Some(result)
    }

    /// Compute the result of a bit instruction and set the flags.
    ///
    /// # Arguments
    /// * `operation` - What to do.
    /// * `value` - Byte to work on.
    /// * `leaked` - Byte that supplies the undocumented flags of BIT.
    ///
    /// # Returns
    /// The changed byte, or nothing if the byte was only tested.
    fn compute_bit_result(
        &mut self,
        operation: BitOperation,
        value: u8,
        leaked: u8,
    ) -> Option<u8> {
        match operation {
            BitOperation::Shift(shift) => {
                let (result, flags) =
                    shift_byte(shift, value, self.registers.f);
                self.write_flags(flags);
                Some(result)
            }
            BitOperation::Test(mask) => {
                let tested = value & mask;
                let zero = if tested == 0 { ZERO | PARITY } else { 0 };
                let copied = leaked & UNDOCUMENTED;
                let carry = self.registers.f & CARRY;
                self.write_flags(
                    (tested & SIGN) | zero | HALF_CARRY | copied | carry,
                );
                None
            }
            BitOperation::Reset(mask) => Some(value & !mask),
            BitOperation::Set(mask) => Some(value | mask),
        }
    }
}
