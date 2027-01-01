//! Tests of the places of arguments and results.

use super::*;
use crate::target::Cargo;
use crate::target::z80::registers::list_registers;

/// Assign slots, and write them as a text.
///
/// # Arguments
/// * `values` - The size of each value, with what the source says about it:
///   `2`, `1 stack`, `1 CARRY`.
///
/// # Returns
/// The slots with a space between them, `-` for the stack.
///
/// # Errors
/// Fails as the assignment does.
fn describe_slots(values: &[&str]) -> Result<String, &'static str> {
    let (mut sizes, mut routes) = (vec![], vec![]);
    for value in values {
        let (size, route) = value.split_once(' ').unwrap_or((value, ""));
        sizes.push(size.parse().unwrap());
        routes.push(match route {
            "" => Route::Usual,
            "stack" => Route::Stack,
            name => Route::Register(find_register(name).unwrap()),
        });
    }
    let slots = assign_slots(&sizes, &routes)?;
    let names = slots.iter().map(|slot| match slot {
        Slot::Register(register) => format!("{register:?}"),
        Slot::Flag(condition) => format!("{condition:?}"),
        Slot::SecondRegister(register) => format!("{register:?}'"),
        Slot::SecondFlag(condition) => format!("{condition:?}'"),
        Slot::Stack => "-".to_string(),
    });
    Ok(names.collect::<Vec<_>>().join(" "))
}

/// Verify the order of the registers.
#[test]
fn verify_registers() {
    for (values, expected) in [
        (&[][..], ""),
        (&["2", "1", "1"], "HL A E"),
        (&["1", "1", "1", "1", "1", "2"], "A L E C - -"),
        // A byte that comes late still goes to A.
        (&["2", "2", "2", "2", "1"], "HL DE BC - A"),
        // A register that is named later is not free for those before.
        (&["1", "2", "1 A"], "L DE A"),
        (&["2", "1 L", "1"], "DE L A"),
        (&["2", "2 BC", "2", "2"], "HL BC DE -"),
        // Nobody else gets the other half of a named one.
        (&["1 D", "2", "2", "2"], "D HL BC -"),
        // What is on the stack takes no register.
        (&["1 stack", "1", "2 stack", "2"], "- A - HL"),
        (&["1 CARRY", "2 IX", "1"], "Carry IX A"),
        (&["1 ZERO", "1 SIGN", "1 PARITY"], "Zero Sign ParityEven"),
        // The second set takes nothing away from the first one.
        (&["2 HL_", "2", "1 A_", "1", "1 L_"], "HL' HL A' A L'"),
        (&["1 CARRY_", "1 ZERO_", "1"], "Carry' Zero' A"),
    ] {
        assert_eq!(describe_slots(values).as_deref(), Ok(expected));
    }
}

/// Verify which registers are not possible yet.
#[test]
fn verify_gaps() {
    let registers = list_registers().filter(|register| {
        [Cargo::Truth, Cargo::Number(1), Cargo::Number(2)]
            .iter()
            .any(|cargo| register.check_cargo("x", *cargo, true).is_ok())
    });
    let missing = registers.filter(|name| find_slot(name).is_err());
    let missing: Vec<_> = missing.map(Register::get_name).collect();
    assert_eq!(missing.join(" "), "IXH IXL IYH IYL");
}
