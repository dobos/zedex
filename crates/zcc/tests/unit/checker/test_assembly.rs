//! Tests of the meaning of names in `asm` blocks.

use crate::checker::tests::{NO_NUMBERS, list_mistakes};

/// Everything that the blocks of the tests can name.
const NAMES: &str = "u8 border; const u8 SIZE = 5; enum { RED } struct Ball \
                     { u8 x; } [at(1)] extern void clear(); inline void \
                     help() { }\n";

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
    assert_eq!(check("naked ", "RET"), NO_NUMBERS);
    assert_eq!(check("naked ", "LD A,(IX+count)\nRET"), [816]);
    assert_eq!(check("naked ", "LD A,(count)\nRET"), [816]);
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

/// Verify the warnings about assembly that leaves its caller, and that nobody
/// needs the address of an inline function.
#[test]
fn verify_inline_functions() {
    for (text, expected) in [
        (".a: DJNZ .a\nCALL clear", &[][..]),
        ("RET", &[1015]),
        ("JP NZ,clear\nRET Z\nJP (HL)", &[1015, 1015, 1015]),
        // This would need its address.
        ("CALL help", &[817]),
        ("JP help", &[817, 1015]),
    ] {
        let mut found = check("naked inline ", text);
        found.sort_unstable();
        assert_eq!(found, expected, "{text}");
    }
    // Who never comes back can go anywhere.
    let start = "[noreturn] naked inline ";
    assert_eq!(check(start, "JP 0"), NO_NUMBERS);
    assert_eq!(check("naked ", "JP clear"), NO_NUMBERS);
    // Nothing is known about HELP. A function cannot insert itself either.
    assert_eq!(check("", "CALL HELP"), NO_NUMBERS);
    let source = "naked inline void help() { asm { CALL help } }";
    assert_eq!(list_mistakes(source)[0].0, 817);
    assert_eq!(check("inline ", "JP clear"), NO_NUMBERS);
    assert_eq!(check("inline ", "JP help"), [817]);
}

/// Verify that the name of an inline function is only possible in a call.
#[test]
fn verify_inline_addresses() {
    for word in ["inline", "naked inline"] {
        for (body, expected) in [
            ("f(); f();", &[][..]),
            ("F p = f;", &[817]),
            ("F p = &f;", &[817]),
            ("F p; if (p == f) { }", &[817]),
            ("(*f)();", &[817]),
            ("u16 a = (u16)f;", &[817]),
            ("call(f);", &[817]),
        ] {
            let source = format!(
                "function void F(); {word} void f() {{ }} void call(F p) {{ }} \
                 void g() {{ {body} }}"
            );
            let found = list_mistakes(&source).into_iter();
            let found: Vec<_> = found.map(|(number, _)| number).collect();
            assert_eq!(found, expected, "{word}: {body}");
        }
    }
    let source = "function void F(); inline void f() { } F table = f;";
    assert_eq!(list_mistakes(source).len(), 1);
}
