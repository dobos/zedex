//! The ZX Spectrum: how a program gets into its memory, and its characters.

pub mod tape;

/// The character for `\n` in a text of the program. The ROM of the Spectrum
/// begins a new line with it. The files that `zasm` reads and writes are files
/// of the PC and have nothing to do with it.
pub const TEXT_LINE_END: u8 = b'\r';
