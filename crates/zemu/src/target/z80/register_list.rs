//! The registers of the Z80 as a debugger shows them.
//!
//! This is the only place that tells which registers there are. What a
//! console and an editor show follows from it.

use super::cpu::Registers;
use super::cpu::flags::{CARRY, HALF_CARRY, PARITY, SIGN, SUBTRACT, ZERO};
use crate::debugger::registers::RegisterKind::{
    Byte, Character, Code, Flags, Pair, Setting, Word,
};
use crate::debugger::registers::{Flag, Register, RegisterGroup, RegisterKind};

/// Name of the processor.
pub const PROCESSOR_NAME: &str = "Z80";

/// Name of the unit in which its time is counted.
pub const TIME_UNIT: &str = "T-states";

/// The flags in F. Bits 5 and 3 have no names.
static FLAGS: [Flag; 6] = [
    Flag::new("S", SIGN),
    Flag::new("Z", ZERO),
    Flag::new("H", HALF_CARRY),
    Flag::new("P", PARITY),
    Flag::new("N", SUBTRACT),
    Flag::new("C", CARRY),
];

/// All registers, in the order in which their names are best listed. Each has
/// its name, what it holds, and how to get and set it.
#[rustfmt::skip]
pub static REGISTERS: [Register; 26] = [
    build("af", Pair(&["a", "f"]), Registers::get_af, Registers::set_af),
    build("bc", Pair(&["b", "c"]), Registers::get_bc, Registers::set_bc),
    build("de", Pair(&["d", "e"]), Registers::get_de, Registers::set_de),
    build("hl", Pair(&["h", "l"]), Registers::get_hl, Registers::set_hl),
    build("ix", Word, |it| it.ix, |it, new| it.ix = new),
    build("iy", Word, |it| it.iy, |it, new| it.iy = new),
    build("sp", Word, |it| it.sp, |it, new| it.sp = new),
    build("pc", Code, |it| it.pc, |it, new| it.pc = new),
    build("af'", Word, |it| it.alternate_af, |it, new| it.alternate_af = new),
    build("bc'", Word, |it| it.alternate_bc, |it, new| it.alternate_bc = new),
    build("de'", Word, |it| it.alternate_de, |it, new| it.alternate_de = new),
    build("hl'", Word, |it| it.alternate_hl, |it, new| it.alternate_hl = new),
    build("a", Character, |it| it.a.into(), |it, new| it.a = new as u8),
    build("f", Flags(&FLAGS), |it| it.f.into(), |it, new| it.f = new as u8),
    build("b", Byte, |it| it.b.into(), |it, new| it.b = new as u8),
    build("c", Byte, |it| it.c.into(), |it, new| it.c = new as u8),
    build("d", Byte, |it| it.d.into(), |it, new| it.d = new as u8),
    build("e", Byte, |it| it.e.into(), |it, new| it.e = new as u8),
    build("h", Byte, |it| it.h.into(), |it, new| it.h = new as u8),
    build("l", Byte, |it| it.l.into(), |it, new| it.l = new as u8),
    build("i", Byte, |it| it.i.into(), |it, new| it.i = new as u8),
    build("r", Byte, |it| it.r.into(), |it, new| it.r = new as u8),
    build("im", Setting(2),
        |it| it.interrupt_mode.into(), |it, new| it.interrupt_mode = new as u8),
    build("iff1", Setting(1), |it| it.iff1.into(), |it, new| it.iff1 = new > 0),
    build("iff2", Setting(1), |it| it.iff2.into(), |it, new| it.iff2 = new > 0),
    build("memptr", Word, |it| it.memptr, |it, new| it.memptr = new),
];

/// The registers as an editor groups them. The first group has those that
/// programs use all the time.
pub static REGISTER_GROUPS: [RegisterGroup; 3] = [
    RegisterGroup {
        title: "Registers",
        names: &["a", "f", "bc", "de", "hl", "ix", "iy", "sp", "pc"],
    },
    RegisterGroup {
        title: "Alternate registers",
        names: &["af'", "bc'", "de'", "hl'"],
    },
    RegisterGroup {
        title: "Interrupts and refresh",
        names: &["i", "r", "im", "iff1", "iff2"],
    },
];

/// The registers as a console shows them, line by line. The first line has
/// those that matter most, and is also shown alone.
pub static REGISTER_LINES: [&[&str]; 2] = [
    &["af", "bc", "de", "hl", "ix", "iy", "sp"],
    &["af'", "bc'", "de'", "hl'", "i", "r", "pc"],
];

/// The registers that often point to something on the stack.
pub static STACK_POINTERS: [&str; 3] = ["sp", "ix", "iy"];

/// Build the entry for a register.
///
/// # Arguments
/// * `name` - Its name in lower case.
/// * `kind` - What it holds.
/// * `read` - Gets the value.
/// * `write` - Sets the value.
///
/// # Returns
/// The entry.
const fn build(
    name: &'static str,
    kind: RegisterKind,
    read: fn(&Registers) -> u16,
    write: fn(&mut Registers, u16),
) -> Register {
    Register {
        name,
        kind,
        read,
        write,
    }
}

/// Get the address from which a compiled function counts to its variables.
///
/// # Arguments
/// * `registers` - The registers while the function runs.
///
/// # Returns
/// The address. `zcc` keeps it in IX.
pub fn get_frame_pointer(registers: &Registers) -> u16 {
    registers.ix
}

/// Describe whether the processor accepts interrupts.
///
/// # Arguments
/// * `registers` - The registers.
///
/// # Returns
/// A text such as `interrupts on, mode 1`.
pub fn describe_interrupts(registers: &Registers) -> String {
    let state = if registers.iff1 { "on" } else { "off" };
    format!("interrupts {state}, mode {}", registers.interrupt_mode)
}
