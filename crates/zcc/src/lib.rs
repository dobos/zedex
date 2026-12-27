//! `zcc`: a compiler for ZC, a language close to C.
//!
//! The way of a program through the modules, as far as they exist:
//!
//! 1. `lexer` splits a file into tokens: names, numbers, texts and signs. It
//!    uses the lists of `words`.
//! 2. `directives` reads the lines with `#` and decides what is compiled. It
//!    calculates numbers with `constants`.
//! 3. `parser` builds a `tree` from the tokens of one file.
//! 4. `program` does this for the main file and all that it imports.
//!
//! 5. `checker` finds out what all names mean: types, sizes and constants. It
//!    uses the sizes of `target`.
//!
//! `settings` reads the command line, and `messages` has the numbers of all
//! errors and warnings.
//!
//! Only `target` knows the processor. The plan for all stages is in
//! `docs/agent/plan/zc_implementation.md`.

pub mod checker;
pub mod constants;
pub mod directives;
pub mod lexer;
pub mod messages;
pub mod parser;
pub mod program;
pub mod settings;
pub mod target;
pub mod tree;
pub mod words;
