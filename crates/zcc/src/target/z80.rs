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
mod initialization;
pub mod instructions;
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

/// How many bytes the code of a callback has: `LD HL,value` and `JP function`.
pub const CALLBACK_SIZE: i64 = 6;

/// How many bytes the code in front of a constant has that is a callback: `CALL
/// function`.
pub const CALLBACK_HEAD_SIZE: i64 = 3;

/// Where the processor begins after it was switched on.
pub const RESET_ADDRESS: i64 = 0;

/// What the program sees of the function that sets its variables. The writer
/// puts the real instructions there, see `initialization`.
pub const INITIALIZER_SOURCE: &str =
    "[destroys(AF, BC, DE, HL)] naked inline void init() { asm { } }";
