//! Reading and changing CPU registers by name.

use crate::cpu::Cpu;
use crate::cpu::Registers;

/// Names of all registers, in the order in which they are best shown.
pub const REGISTER_NAMES: [&str; 26] = [
    "af", "bc", "de", "hl", "ix", "iy", "sp", "pc", "af'", "bc'", "de'", "hl'",
    "a", "f", "b", "c", "d", "e", "h", "l", "i", "r", "im", "iff1", "iff2",
    "memptr",
];

/// Read a register.
///
/// # Arguments
/// * `registers` - The registers of the CPU, now or at an earlier time.
/// * `name` - Name of the register in lower case.
///
/// # Returns
/// The value, or nothing if there is no such register.
pub fn read_register(registers: &Registers, name: &str) -> Option<u16> {
    Some(match name {
        "af" => registers.get_af(),
        "bc" => registers.get_bc(),
        "de" => registers.get_de(),
        "hl" => registers.get_hl(),
        "ix" => registers.ix,
        "iy" => registers.iy,
        "sp" => registers.sp,
        "pc" => registers.pc,
        "af'" => registers.alternate_af,
        "bc'" => registers.alternate_bc,
        "de'" => registers.alternate_de,
        "hl'" => registers.alternate_hl,
        "a" => registers.a.into(),
        "f" => registers.f.into(),
        "b" => registers.b.into(),
        "c" => registers.c.into(),
        "d" => registers.d.into(),
        "e" => registers.e.into(),
        "h" => registers.h.into(),
        "l" => registers.l.into(),
        "i" => registers.i.into(),
        "r" => registers.r.into(),
        "im" => registers.interrupt_mode.into(),
        "iff1" => registers.iff1.into(),
        "iff2" => registers.iff2.into(),
        "memptr" => registers.memptr,
        _ => return None,
    })
}

/// Get the largest value a register can hold.
///
/// # Arguments
/// * `name` - Name of the register in lower case.
///
/// # Returns
/// The value.
fn get_maximum(name: &str) -> u16 {
    match name {
        "im" => 2,
        "iff1" | "iff2" => 1,
        _ if name.len() == 1 => 0xFF,
        _ => 0xFFFF,
    }
}

/// Change a register.
///
/// # Arguments
/// * `cpu` - The CPU.
/// * `name` - Name of the register in lower case.
/// * `value` - New value.
///
/// # Returns
/// True if the register exists and can hold the value.
///
/// # Details
/// Changing PC also ends `HALT`.
pub fn write_register(cpu: &mut Cpu, name: &str, value: u16) -> bool {
    if value > get_maximum(name) {
        return false;
    }
    let registers = &mut cpu.registers;
    let byte = value as u8;
    match name {
        "af" => registers.set_af(value),
        "bc" => registers.set_bc(value),
        "de" => registers.set_de(value),
        "hl" => registers.set_hl(value),
        "ix" => registers.ix = value,
        "iy" => registers.iy = value,
        "sp" => registers.sp = value,
        "pc" => cpu.restart_at(value),
        "af'" => registers.alternate_af = value,
        "bc'" => registers.alternate_bc = value,
        "de'" => registers.alternate_de = value,
        "hl'" => registers.alternate_hl = value,
        "a" => registers.a = byte,
        "f" => registers.f = byte,
        "b" => registers.b = byte,
        "c" => registers.c = byte,
        "d" => registers.d = byte,
        "e" => registers.e = byte,
        "h" => registers.h = byte,
        "l" => registers.l = byte,
        "i" => registers.i = byte,
        "r" => registers.r = byte,
        "im" => registers.interrupt_mode = byte,
        "iff1" => registers.iff1 = value != 0,
        "iff2" => registers.iff2 = value != 0,
        "memptr" => registers.memptr = value,
        _ => return false,
    }
    true
}
