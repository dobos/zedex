//! Tests of the module `text`.

use super::*;

/// Verify the lines in which a console shows the registers.
#[test]
fn verify_register_lines() {
    let mut registers = Registers {
        a: 0x12,
        f: 0x41,
        b: 0x3,
        ix: 0x8000,
        iy: 0x5C3A,
        sp: 0xFF48,
        pc: 0x38,
        i: 0x3F,
        r: 0x7,
        alternate_af: 0xABCD,
        alternate_hl: 0x1,
        iff1: true,
        interrupt_mode: 1,
        ..Registers::default()
    };
    let first = "AF 1241  BC 0300  DE 0000  HL 0000  IX 8000  IY 5C3A  \
                 SP FF48\n";
    assert_eq!(format_main_registers(&registers), first);
    let second = "AF'ABCD  BC'0000  DE'0000  HL'0001  I  3F    R  07    \
                  PC 0038\n";
    let others = "flags set: Z C\ninterrupts on, mode 1\n";
    assert_eq!(
        format_all_registers(&registers),
        format!("{first}{second}{others}")
    );
    registers.f = 0x28;
    assert!(format_all_registers(&registers).contains("flags set: \n"));
}
