//! How programs use instructions of the Z80 for what it has no instruction.

use super::registers::Registers;

/// Number of bytes that are needed to recognize what is here.
pub const CONVENTION_SIZE: usize = 2;

/// Count the instructions of a routine that is only a jump to a register.
///
/// # Arguments
/// * `bytes` - The first bytes of the routine.
///
/// # Returns
/// How many instructions lead to the address in the register. 0 if this is
/// another routine.
///
/// # Details
/// The Z80 has no `CALL (HL)`. So programs call a `JP (HL)`, and the original
/// ROM does, too. There is no `JP (DE)` either, which is `PUSH DE` and `RET`.
pub fn count_jump_steps(bytes: [u8; CONVENTION_SIZE]) -> usize {
    match bytes {
        // JP (HL), JP (IX), JP (IY)
        [0xE9, _] | [0xDD | 0xFD, 0xE9] => 1,
        // PUSH BC, PUSH DE or PUSH HL, and RET
        [0xC5 | 0xD5 | 0xE5, 0xC9] => 2,
        _ => 0,
    }
}

/// Check whether an instruction gives a routine its frame pointer.
///
/// # Arguments
/// * `bytes` - The first bytes of the instruction.
///
/// # Returns
/// True for `ADD IX,SP`. There is no `LD IX,SP`, so `zcc` adds SP to 0.
pub fn is_frame_start(bytes: [u8; CONVENTION_SIZE]) -> bool {
    bytes == [0xDD, 0x39]
}

/// Get the address from which a compiled function counts to its variables.
///
/// # Arguments
/// * `registers` - The registers while the function runs.
///
/// # Returns
/// The address. `zcc` keeps it in IX, except while it calls a routine that
/// needs something else there.
pub fn get_frame_pointer(registers: &Registers) -> u16 {
    registers.ix
}

#[cfg(test)]
#[path = "../../../../tests/unit/target/cpu/z80/test_conventions.rs"]
mod tests;
