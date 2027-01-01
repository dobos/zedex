//! What the rest of the emulator and the debugger have to know about the
//! processor.
//!
//! All that belongs to a certain processor is in a module below `cpu`. The
//! emulator only knows the Z80: a `Machine` has one. The debugger works with
//! the names from here and has no registers of its own. The computers are in
//! `platform`.

pub mod cpu;
pub mod platform;

pub(crate) use cpu::z80::RETURN_SIZE;
pub(crate) use cpu::z80::block::is_repeated_block;
pub use cpu::z80::bus::Bus;
pub use cpu::z80::conventions::get_frame_pointer;
pub(crate) use cpu::z80::conventions::{
    CONVENTION_SIZE, count_jump_steps, is_frame_start,
};
pub use cpu::z80::disassembler::{AddressUse, Disassembly};
pub use cpu::z80::register_list::{
    PROCESSOR_NAME, REGISTER_GROUPS, REGISTER_LINES, REGISTERS, STACK_POINTERS,
    TIME_UNIT, describe_interrupts,
};
pub use cpu::z80::{Cpu, Registers, StepOutcome};
