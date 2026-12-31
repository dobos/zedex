//! Facts about the original ROM.

/// The character for `\n` in a text of a program. The ROM begins a new line
/// with it, and BASIC ends its lines with it. The files of the PC have nothing
/// to do with it.
pub const LINE_END: u8 = b'\r';
