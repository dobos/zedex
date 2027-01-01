//! `zasm`: an assembler for the Z80.
//!
//! The way of a program through the modules:
//!
//! 1. `source` splits a file into lines.
//! 2. `lexer` splits a line into tokens: names, numbers, texts and signs.
//! 3. `statement` finds out what a line means. It uses `expression` for
//!    numbers, `target` for instructions, and `text` for the ways to end a
//!    text. A line becomes a list of the type `part`.
//! 4. `assembler` gives every line its address, and then fills in the
//!    values of all names. It uses `blocks` for what ends with `end`,
//!    `macros` for lines that are inserted, `sections` for areas of memory,
//!    and `names` for labels and constants. Both passes are repeated if a
//!    choice was wrong, such as the size of a `jump`.
//! 5. `program` is the result. `listing`, `header`, `debug_file` and `sizes`
//!    write it, with times of the type `timing` and registers from
//!    `interface`.
//!
//! `results` collects these files and writes them, also for the compiler `zcc`.
//!
//! Everything about the Z80 is in `target::z80`: registers, instructions, their
//! times and effects. The tape of the ZX Spectrum is below it.
//!
//! `messages` has the numbers of all errors and warnings.

pub mod assembler;
mod blocks;
pub mod debug_file;
mod expression;
pub mod header;
pub mod interface;
pub mod lexer;
pub mod listing;
mod macros;
pub mod messages;
pub mod names;
mod part;
pub mod program;
pub mod results;
mod sections;
pub mod sizes;
mod source;
mod statement;
pub mod target;
mod text;
pub mod timing;

pub use names::is_reserved;
