//! What the general part of the compiler has to know about the processor.
//!
//! Only sizes for now. The registers follow with the generator.

/// How many bytes an address has.
pub const POINTER_SIZE: i64 = 2;

/// How many bytes one thing can have at most. With one more, it would fill the
/// whole memory.
pub const MAXIMUM_SIZE: i64 = 0xFFFF;
