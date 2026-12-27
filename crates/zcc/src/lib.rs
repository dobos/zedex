//! `zcc`: a compiler for ZC, a language close to C.
//!
//! The way of a program through the modules, as far as they exist:
//!
//! 1. `lexer` splits a file into tokens: names, numbers, texts and signs. It
//!    uses the lists of `words`.
//!
//! `settings` reads the command line, and `messages` has the numbers of all
//! errors and warnings.
//!
//! No module here knows the processor. The plan for all stages is in
//! `docs/agent/plan/zc_implementation.md`.

pub mod lexer;
pub mod messages;
pub mod settings;
pub mod words;
