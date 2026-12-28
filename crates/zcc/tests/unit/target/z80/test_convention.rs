//! Tests of the places of arguments and results.

use super::*;

/// Verify the order of the registers.
#[test]
fn verify_registers() {
    for (sizes, expected) in [
        (&[][..], ""),
        (&[2, 1, 1], "HL A E"),
        (&[1, 1, 1, 1, 1, 2], "A L E C - -"),
        // A byte that comes late still goes to A.
        (&[2, 2, 2, 2, 1], "HL DE BC - A"),
    ] {
        let registers = assign_registers(sizes);
        let names = registers.iter().map(|register| match register {
            Some(register) => format!("{register:?}"),
            None => "-".to_string(),
        });
        let names: Vec<_> = names.collect();
        assert_eq!(names.join(" "), expected, "{sizes:?}");
    }
}
