//! `zasm`: an assembler for the Z80.
//!
//! The way of a program through the modules:
//!
//! 1. `source` splits a file into lines.
//! 2. `lexer` splits a line into tokens: names, numbers, texts and signs.
//! 3. `statement` finds out what a line means. It uses `expression` for
//!    numbers, `operand` for registers and memory, `instruction` for the
//!    machine code, and `text` for the ways to end a text.
//! 4. `assembler` gives every line its address, and then fills in the
//!    values of all names.
//! 5. `listing` and `tape` write the result, with times from `timing`.

pub mod assembler;
mod expression;
mod instruction;
mod lexer;
pub mod listing;
mod operand;
mod source;
mod statement;
pub mod tape;
mod text;
pub mod timing;
