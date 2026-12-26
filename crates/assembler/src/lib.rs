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
//!    values of all names. It uses `blocks` for what ends with `end`,
//!    `sections` for areas of memory, and `names` for labels and constants.
//! 5. `program` is the result. `listing`, `tape`, `header` and `debug_file`
//!    write it, with times from `timing` and registers from `interface`.

pub mod assembler;
mod blocks;
pub mod debug_file;
mod expression;
pub mod header;
mod instruction;
pub mod interface;
mod lexer;
pub mod listing;
pub mod names;
mod operand;
pub mod program;
mod sections;
mod source;
mod statement;
pub mod tape;
mod text;
pub mod timing;
