//! Tests of the registers of the Z80.

use super::{RESULT_REGISTERS, find_register, list_registers};
use crate::target::Width;

/// Verify that names are unique, and that pairs consist of their halves.
#[test]
fn verify_registers() {
    let names: Vec<_> = list_registers().map(|r| r.name).collect();
    for name in &names {
        let count = names.iter().filter(|other| *other == name).count();
        assert_eq!(count, 1, "{name}");
    }
    let parts = |name| find_register(name).unwrap().parts;
    for (whole, first, second) in [
        ("AF", "A", "F"),
        ("BC", "B", "C"),
        ("DE", "D", "E"),
        ("HL", "H", "L"),
        ("IX", "IXH", "IXL"),
        ("IY", "IYH", "IYL"),
        ("AF_", "A_", "F_"),
        ("BC_", "B_", "C_"),
        ("DE_", "D_", "E_"),
        ("HL_", "H_", "L_"),
    ] {
        assert_eq!(parts(whole), parts(first) | parts(second), "{whole}");
        assert_eq!(parts(first) & parts(second), 0, "{whole}");
    }
    for flag in ["CARRY", "ZERO", "SIGN", "PARITY"] {
        assert_eq!(parts(flag) & parts("F"), parts(flag), "{flag}");
        assert_eq!(parts(flag) & parts("A"), 0, "{flag}");
    }
    let [byte, word] = RESULT_REGISTERS.map(find_register);
    assert_eq!(byte.unwrap().width, Some(Width::Byte));
    assert_eq!(word.unwrap().width, Some(Width::Word));
}

/// Verify which registers can be used at the same time. Each one that has
/// nothing in common with another needs parts of its own.
#[test]
fn verify_common_parts() {
    for (first, second, is_common) in [
        ("H", "HL", true),
        ("HL", "L", true),
        ("H", "L", false),
        ("HL", "HL", true),
        ("HL", "HL_", false),
        ("AF", "CARRY", true),
        ("A", "CARRY", false),
        ("CARRY", "ZERO", false),
        ("IX", "IY", false),
        ("IX", "IXL", true),
        ("SP", "AF", false),
        ("CARRY_", "AF_", true),
        ("CARRY_", "AF", false),
    ] {
        let first = find_register(first).unwrap();
        let second = find_register(second).unwrap();
        assert_eq!(first.has_common_part(second), is_common, "{first:?}");
        assert_eq!(second.has_common_part(first), is_common, "{second:?}");
    }
}
