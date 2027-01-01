//! Tests of the registers of the Z80.

use super::*;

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

/// Verify what the general part of the compiler learns about names.
#[test]
fn verify_names() {
    assert_eq!(read_register("DE").unwrap().get_name(), "DE");
    for (name, expected) in [
        ("hl", "registers have capitals: HL"),
        (
            "XY",
            "there is no register XY; the usual ones are A, B, C, D, E, H, L, \
             BC, DE, HL",
        ),
    ] {
        let fault = read_register(name).unwrap_err();
        assert_eq!(fault.kind, MessageKind::UnknownRegister);
        assert_eq!(fault.text, expected);
    }
}

/// Verify where values can be, and where a result is by itself.
#[test]
fn verify_cargo() {
    for (cargo, usual, possible) in [
        (
            Cargo::Truth,
            Some("A"),
            &["A", "B", "CARRY", "IXL", "L_"][..],
        ),
        (Cargo::Number(1), Some("A"), &["A", "B", "IXL", "L_"]),
        (Cargo::Number(2), Some("HL"), &["BC", "HL", "IX", "DE_"]),
        (Cargo::Address, Some("HL"), &["BC", "HL", "IX", "DE_"]),
        (Cargo::Copy, None, &[]),
    ] {
        let found = find_usual_result(cargo).map(Register::get_name);
        assert_eq!(found, usual, "{cargo:?}");
        for name in [
            "A", "B", "CARRY", "IXL", "L_", "BC", "HL", "IX", "DE_", "AF",
            "F_", "SP",
        ] {
            let register = find_register(name).unwrap();
            let is_possible = possible.contains(&name);
            let fits = register.check_cargo("x", cargo, true);
            assert_eq!(fits.is_ok(), is_possible, "{cargo:?} in {name}");
            // The code of the compiler only uses the first ones.
            let fits = register.check_cargo("x", cargo, false);
            let is_usual = is_possible && register.usage == Usage::Free;
            assert_eq!(fits.is_ok(), is_usual, "{cargo:?} in {name}");
        }
    }
}

/// Verify the registers that no promise can name.
#[test]
fn verify_kept_registers() {
    let kept = list_registers().filter(|r| r.check_promised().is_err());
    let names: Vec<_> = kept.map(Register::get_name).collect();
    assert_eq!(names, ["IX", "IY", "IXH", "IXL", "IYH", "IYL", "SP"]);
}
