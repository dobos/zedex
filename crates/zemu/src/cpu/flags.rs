//! Flag bits and the arithmetic that sets them.
//!
//! Functions here do not touch the CPU. They return a result together with
//! the new flags.

use super::instruction::ShiftOperation;

/// Carry out of bit 7.
pub const CARRY: u8 = 0x01;
/// Set by subtraction, cleared by addition.
pub const SUBTRACT: u8 = 0x02;
/// Even parity, or overflow of signed arithmetic.
pub const PARITY: u8 = 0x04;
/// Carry out of bit 3.
pub const HALF_CARRY: u8 = 0x10;
/// Set if the result is zero.
pub const ZERO: u8 = 0x40;
/// Bit 7 of the result.
pub const SIGN: u8 = 0x80;
/// Bits 3 and 5, which are not documented by Zilog.
pub const UNDOCUMENTED: u8 = 0x28;

/// Compute the flags that depend only on the value of a result.
///
/// # Arguments
/// * `value` - The result.
///
/// # Returns
/// The sign, zero and undocumented flags.
pub fn compute_value_flags(value: u8) -> u8 {
    let zero = if value == 0 { ZERO } else { 0 };
    (value & (SIGN | UNDOCUMENTED)) | zero
}

/// Compute the parity flag.
///
/// # Arguments
/// * `value` - The byte to examine.
///
/// # Returns
/// The parity flag if the number of set bits is even, otherwise 0.
pub fn compute_parity(value: u8) -> u8 {
    if value.count_ones().is_multiple_of(2) {
        PARITY
    } else {
        0
    }
}

/// Add two bytes and a carry.
///
/// # Arguments
/// * `left` - First operand.
/// * `right` - Second operand.
/// * `carry` - 0 or 1.
///
/// # Returns
/// The sum and all flags.
pub fn add_bytes(left: u8, right: u8, carry: u8) -> (u8, u8) {
    let sum = u16::from(left) + u16::from(right) + u16::from(carry);
    let [high, result] = sum.to_be_bytes();
    let half_carry = (left ^ right ^ result) & HALF_CARRY;
    let overflow = ((left ^ result) & (right ^ result) & 0x80) >> 5;
    let flags = compute_value_flags(result) | half_carry | overflow | high;
    (result, flags)
}

/// Subtract a byte and a borrow from a byte.
///
/// # Arguments
/// * `left` - Value to subtract from.
/// * `right` - Value to subtract.
/// * `borrow` - 0 or 1.
///
/// # Returns
/// The difference and all flags.
pub fn subtract_bytes(left: u8, right: u8, borrow: u8) -> (u8, u8) {
    let result = left.wrapping_sub(right).wrapping_sub(borrow);
    let needed = u16::from(right) + u16::from(borrow);
    let carry = u8::from(needed > u16::from(left));
    let half_carry = (left ^ right ^ result) & HALF_CARRY;
    let overflow = ((left ^ right) & (left ^ result) & 0x80) >> 5;
    let flags =
        compute_value_flags(result) | half_carry | overflow | SUBTRACT | carry;
    (result, flags)
}

/// Rotate or shift a byte.
///
/// # Arguments
/// * `operation` - How to move the bits.
/// * `value` - Byte to change.
/// * `flags` - Current flags, for operations that use the carry.
///
/// # Returns
/// The new byte and all flags.
pub(super) fn shift_byte(
    operation: ShiftOperation,
    value: u8,
    flags: u8,
) -> (u8, u8) {
    use ShiftOperation as Operation;
    let carry = flags & CARRY;
    let bit_0 = value & 1;
    let bit_7 = value >> 7;
    let (result, new_carry) = match operation {
        Operation::RotateLeft => ((value << 1) | bit_7, bit_7),
        Operation::RotateRight => ((value >> 1) | (bit_0 << 7), bit_0),
        Operation::RotateLeftThroughCarry => ((value << 1) | carry, bit_7),
        Operation::RotateRightThroughCarry => {
            ((value >> 1) | (carry << 7), bit_0)
        }
        Operation::ShiftLeft => (value << 1, bit_7),
        Operation::ShiftRightSigned => ((value >> 1) | (value & 0x80), bit_0),
        Operation::ShiftLeftWithOne => ((value << 1) | 1, bit_7),
        Operation::ShiftRight => (value >> 1, bit_0),
    };
    let new_flags =
        compute_value_flags(result) | compute_parity(result) | new_carry;
    (result, new_flags)
}
