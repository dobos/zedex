//! Tests of the meaning of names in `asm` blocks.

use crate::checker::tests::{NO_NUMBERS, list_mistakes};

/// Everything that the blocks of the tests can name.
const NAMES: &str = "u8 border; const u8 SIZE = 5; enum { RED } struct Ball \
                     { u8 x; } [at(1)] extern void clear();\n";

/// Check an `asm` block in a function.
///
/// # Arguments
/// * `start` - What stands in front of the function.
/// * `text` - The text of the block.
///
/// # Returns
/// The numbers of the mistakes.
fn check(start: &str, text: &str) -> Vec<u16> {
    let source = format!(
        "{NAMES}{start}void f([register(B)] u8 count) {{ asm {{ {text} }} }}"
    );
    let found = list_mistakes(&source).into_iter();
    found.map(|(number, _)| number).collect()
}

/// Verify how names of all kinds have to be written.
#[test]
fn verify_names() {
    for text in [
        "LD A,(IX+count)",
        "LD A,(border)",
        "LD A,SIZE+RED",
        "LD A,(IX+SIZE)",
        "CALL clear",
        // The assembler knows more about these.
        "CALL unknown",
        "LD A,Ball",
        "JP f",
    ] {
        assert_eq!(check("", text), NO_NUMBERS, "{text}");
    }
    for text in [
        "LD A,(count)",
        "LD A,count",
        "LD A,(IX-count)",
        "LD A,(IY+count)",
        "RET",
        "RET Z",
    ] {
        assert_eq!(check("", text), [816], "{text}");
    }
    // Without a frame, there are no variables, but a RET has to be there.
    assert_eq!(check("[naked] ", "RET"), NO_NUMBERS);
    assert_eq!(check("[naked] ", "LD A,(IX+count)\nRET"), [816]);
    assert_eq!(check("[naked] ", "LD A,(count)\nRET"), [816]);
}

/// Verify variables of inner blocks, and those that are always there.
#[test]
fn verify_locals() {
    for (body, expected) in [
        ("static u8 x; asm { LD HL,(x) }", &[][..]),
        ("static u8 x; asm { LD L,(IX+x) }", &[816]),
        ("const u8[2] x = { 1, 2 }; asm { LD HL,x }", &[]),
        ("u8[2] x; asm { LD HL,x }", &[816]),
        ("const u8 x = 1; asm { LD L,x }", &[]),
        ("{ u8 x; } asm { LD L,(IX+x) }", &[]),
        ("{ u8 x; } asm { LD L,(x) }", &[]),
        ("{ u8 x; asm { LD L,(x) } }", &[816]),
        // Only the first mistake counts.
        ("missing x; asm { LD L,(x) }", &[501]),
    ] {
        let source = format!("void f() {{ {body} }}");
        let found = list_mistakes(&source).into_iter();
        let found: Vec<_> = found.map(|(number, _)| number).collect();
        assert_eq!(found, expected, "{body}");
    }
}
