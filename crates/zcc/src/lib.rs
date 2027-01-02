//! `zcc`: a compiler for ZC, a language close to C.
//!
//! The way of a program through the modules, as far as they exist:
//!
//! 1. `lexer` splits a file into tokens: names, numbers, strings and signs. It
//!    uses the lists of `words`.
//! 2. `directives` reads the lines with `#` and decides what is compiled. It
//!    calculates numbers with `constants`.
//! 3. `parser` builds a `tree` from the tokens of one file.
//! 4. `program` does this for the main file and all that it imports.
//!    `libraries` says where they are searched. `inheritance` completes the
//!    functions with `override`.
//!
//! 5. `checker` finds out what all names mean: types, sizes and constants. It
//!    uses the sizes of `target`.
//! 6. `lowering` turns each function into simple steps, the `intermediate`
//!    code. `interpreter` can run them, for looking and testing.
//!
//! 7. `operators` replaces what the processor cannot calculate by calls, and
//!    `target` turns the steps into its instructions. `liveness` tells it which
//!    values are needed at the same time.
//! 8. `results` lets `zasm` assemble them, and writes a tape or other files.
//!
//! `settings` reads the command line, and `messages` has the numbers of all
//! errors and warnings.
//!
//! Only `target` knows the processor. The plan for all stages is in
//! `docs/agent/plan/zc_implementation.md`.

pub mod checker;
pub mod constants;
pub mod directives;
mod inheritance;
pub mod intermediate;
pub mod interpreter;
pub mod lexer;
pub mod libraries;
pub mod liveness;
pub mod lowering;
pub mod messages;
pub mod operators;
pub mod parser;
pub mod program;
pub mod results;
pub mod settings;
pub mod target;
pub mod tree;
pub mod words;
