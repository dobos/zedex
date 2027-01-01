//! The Z80: its registers, in `generator` the way to its instructions, and in
//! `writer` that to a whole program. `verifier` looks for mistakes of the
//! generator.
//!
//! ```text
//! A F   B C   D E   H L      8 bits each, AF BC DE HL together 16
//! A_F_  B_C_  D_E_  H_L_     the second set, which EXX and EX AF exchange
//! IXH IXL     IYH IYL        IX and IY
//! ```
//!
//! `F` consists of flags. A routine can take or return a `bool` in one of
//! them, `[returns(CARRY)]`.
//!
//! The underscore of the second set is an apostrophe in assembly: `AF'`.

pub mod assembly;
pub mod convention;
mod copies;
pub mod costs;
pub mod frame;
pub mod generator;
pub mod instructions;
mod switch;
pub mod verifier;
pub mod writer;

use zasm::target::z80::effects::{
    A, B, C, CARRY, D, E, F, H, IXH, IXL, IYH, IYL, L, PARITY, SECOND, SIGN,
    SP, ZERO,
};

use super::{Register, Usage, Width};
use crate::intermediate::NumberType;

/// How many bytes an address has.
pub const POINTER_SIZE: i64 = 2;

/// The type of an address.
pub const ADDRESS_TYPE: NumberType = NumberType::U16;

/// How many bytes the code of a callback has: `LD HL,value` and `JP function`.
pub const CALLBACK_SIZE: i64 = 6;

/// How many bytes the code in front of a constant has that is a callback: `CALL
/// function`.
pub const CALLBACK_HEAD_SIZE: i64 = 3;

/// All registers with their names.
const REGISTERS: [Register; 39] = [
    build("A", Width::Byte, Usage::Free, A),
    build("B", Width::Byte, Usage::Free, B),
    build("C", Width::Byte, Usage::Free, C),
    build("D", Width::Byte, Usage::Free, D),
    build("E", Width::Byte, Usage::Free, E),
    build("H", Width::Byte, Usage::Free, H),
    build("L", Width::Byte, Usage::Free, L),
    build("BC", Width::Word, Usage::Free, B | C),
    build("DE", Width::Word, Usage::Free, D | E),
    build("HL", Width::Word, Usage::Free, H | L),
    build("IX", Width::Word, Usage::Special, IXH | IXL),
    build("IY", Width::Word, Usage::Special, IYH | IYL),
    build("IXH", Width::Byte, Usage::Special, IXH),
    build("IXL", Width::Byte, Usage::Special, IXL),
    build("IYH", Width::Byte, Usage::Special, IYH),
    build("IYL", Width::Byte, Usage::Special, IYL),
    build("CARRY", Width::Flag, Usage::Special, CARRY),
    build("ZERO", Width::Flag, Usage::Special, ZERO),
    build("SIGN", Width::Flag, Usage::Special, SIGN),
    build("PARITY", Width::Flag, Usage::Special, PARITY),
    build_empty("F", Usage::Listed, F),
    build_empty("AF", Usage::Listed, A | F),
    build_empty("SP", Usage::Fixed, SP),
    build("A_", Width::Byte, Usage::Special, A << SECOND),
    build("B_", Width::Byte, Usage::Special, B << SECOND),
    build("C_", Width::Byte, Usage::Special, C << SECOND),
    build("D_", Width::Byte, Usage::Special, D << SECOND),
    build("E_", Width::Byte, Usage::Special, E << SECOND),
    build("H_", Width::Byte, Usage::Special, H << SECOND),
    build("L_", Width::Byte, Usage::Special, L << SECOND),
    build("BC_", Width::Word, Usage::Special, (B | C) << SECOND),
    build("DE_", Width::Word, Usage::Special, (D | E) << SECOND),
    build("HL_", Width::Word, Usage::Special, (H | L) << SECOND),
    build("CARRY_", Width::Flag, Usage::Special, CARRY << SECOND),
    build("ZERO_", Width::Flag, Usage::Special, ZERO << SECOND),
    build("SIGN_", Width::Flag, Usage::Special, SIGN << SECOND),
    build("PARITY_", Width::Flag, Usage::Special, PARITY << SECOND),
    build_empty("F_", Usage::Listed, F << SECOND),
    build_empty("AF_", Usage::Listed, (A | F) << SECOND),
];

/// Where a result is that has no `[returns]`: one with 8 bits, and one with
/// 16.
pub const RESULT_REGISTERS: [&str; 2] = ["A", "HL"];

/// What a function never changes, unless its `[changes]` says so.
pub const KEPT_REGISTERS: [&str; 2] = ["IX", "IY"];

/// Build a register that can have a value.
///
/// # Arguments
/// * `name` - Its name.
/// * `width` - How much it holds.
/// * `usage` - Who can use it.
/// * `parts` - What it consists of.
///
/// # Returns
/// The register.
const fn build(
    name: &'static str,
    width: Width,
    usage: Usage,
    parts: u64,
) -> Register {
    Register {
        name,
        width: Some(width),
        usage,
        parts,
    }
}

/// Build a register that never has a value of its own.
///
/// # Arguments
/// * `name` - Its name.
/// * `usage` - Who can use it.
/// * `parts` - What it consists of.
///
/// # Returns
/// The register.
const fn build_empty(name: &'static str, usage: Usage, parts: u64) -> Register {
    Register {
        name,
        width: None,
        usage,
        parts,
    }
}

/// Find a register by its name.
///
/// # Arguments
/// * `name` - The name, in capitals.
///
/// # Returns
/// The register, or nothing if there is none.
pub fn find_register(name: &str) -> Option<&'static Register> {
    list_registers().find(|register| register.name == name)
}

/// List all registers.
///
/// # Returns
/// The registers, the usual ones first.
pub fn list_registers() -> impl Iterator<Item = &'static Register> {
    const { &REGISTERS }.iter()
}

#[cfg(test)]
#[path = "../../tests/unit/target/test_z80.rs"]
mod tests;
