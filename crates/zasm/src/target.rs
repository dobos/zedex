//! What the general part of the assembler has to know about the processor.
//!
//! Which registers and instructions there are, how they become bytes, how long
//! they take, and how far a short jump reaches. All that belongs to a certain
//! processor is in a module of its own, `z80`, and what belongs to a machine
//! with this processor is in a module below it. The general part only uses the
//! names from here.

pub mod z80;

pub(crate) use z80::instruction::{TargetValue, is_instruction};
pub(crate) use z80::operand::{is_named_operand, is_register};
pub(crate) use z80::spectrum48::TEXT_LINE_END;
pub use z80::spectrum48::tape::build_tape;
pub use z80::timing::measure_time;
pub(crate) use z80::{
    FAR_JUMP_WARNING, MEMORY_SIZE, NEAR_DISTANCES, NEAR_JUMP_SIZE,
    parse_instruction, parse_jump,
};
