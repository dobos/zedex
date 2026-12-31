//! Tests of the module `views`.

use super::*;
use crate::machine::Machine;

/// Verify that paths get the form that editors use.
#[test]
fn verify_paths() {
    let resolve = |path: &str| resolve_path(Path::new(path));
    assert_eq!(resolve("/a/b/../c/./d.asm"), Path::new("/a/c/d.asm"));
    assert!(resolve("a.asm").is_absolute());
}

/// Verify the values of registers.
#[test]
fn verify_registers() {
    let mut registers = Registers {
        a: 0x41,
        f: 0x41,
        ..Registers::default()
    };
    registers.set_hl(0x0110);
    let debugger = Debugger::new(Machine::new(1));
    let format = |name| {
        let register = find_register(name).unwrap();
        format_register(&debugger.get_view(), &registers, register)
    };
    assert_eq!(format("a"), "0x41 (65) 'A'");
    assert_eq!(format("f"), "0x41 Z C");
    assert_eq!(format("h"), "0x01 (1)");
    assert_eq!(format("hl"), "0x0110 (272)");
    assert_eq!(format("im"), "0");
}
