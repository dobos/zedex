//! The Z80: its registers, in `generator` the way to its instructions, and in
//! `writer` that to a whole program. `interrupts` completes the functions that
//! the hardware calls. `verifier` looks for mistakes of the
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
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "kept for the optimizer, see the module")
)]
mod initialization;
pub mod instructions;
pub mod interrupts;
pub mod promise;
pub mod registers;
mod switch;
pub mod verifier;
pub mod writer;

use crate::intermediate::NumberType;

/// How many bytes an address has.
pub const POINTER_SIZE: i64 = 2;

/// The type of an address.
pub const ADDRESS_TYPE: NumberType = NumberType::U16;

/// Where the Z80 goes on for the interrupt that `DI` does not stop, the NMI.
pub const FORCED_INTERRUPT_ADDRESS: i64 = 0x0066;

/// How many bytes the code of a callback has: `LD HL,value` and `JP function`.
pub const CALLBACK_SIZE: i64 = 6;

/// How many bytes the code in front of a constant has that is a callback: `CALL
/// function`.
pub const CALLBACK_HEAD_SIZE: i64 = 3;
