//! What the rest of the emulator and the debugger have to know about the
//! processor.
//!
//! All that belongs to a certain processor is in a module of its own, `z80`.
//! The emulator only knows this one: a `Machine` has a Z80. The debugger works
//! with the names from here and has no registers of its own.

pub mod z80;

pub use z80::bus::Bus;
pub(crate) use z80::cpu::RETURN_SIZE;
pub(crate) use z80::cpu::block::is_repeated_block;
pub use z80::cpu::{Cpu, Registers, StepOutcome};
pub use z80::disassembler::{AddressUse, Disassembly};
pub use z80::register_list::{
    PROCESSOR_NAME, REGISTER_GROUPS, REGISTER_LINES, REGISTERS, STACK_POINTERS,
    TIME_UNIT, describe_interrupts, get_frame_pointer,
};
