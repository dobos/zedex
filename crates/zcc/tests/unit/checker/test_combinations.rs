//! Tests of rules between attributes.

use crate::checker::tests::{NO_NUMBERS, list_mistakes};

/// List the mistakes in a program.
///
/// # Arguments
/// * `source` - The program.
///
/// # Returns
/// Their numbers.
fn check(source: &str) -> Vec<u16> {
    let found = list_mistakes(source).into_iter();
    found.map(|(number, _)| number).collect()
}

/// Verify the places where a parameter can travel.
#[test]
fn verify_parameter_places() {
    for (source, expected) in [
        ("extern void f([atreturnaddress] u8 a);", &[][..]),
        ("extern void f([banana, stack] u8 a);", &[1008]),
        ("void f([stack] u8 a) {}", &[]),
        ("void f([atreturnaddress] u8 a) {}", &[802]),
        ("naked void f([atreturnaddress] u8 a) {}", &[802]),
        ("extern void f([atreturnaddress] out u8 a);", &[804]),
        ("extern void f([register(A), stack] u8 a);", &[804]),
        (
            "extern void f([atreturnaddress] [register(A)] u8 a);",
            &[804],
        ),
        ("void f([stack, atreturnaddress] u8 a) {}", &[804]),
        ("extern void f([stack, stack] u8 a);", &[803]),
    ] {
        assert_eq!(check(source), expected, "{source}");
    }
}

/// Verify that only constants can stand behind a call.
#[test]
fn verify_arguments_behind_call() {
    const NAMES: &str = "extern void f([atreturnaddress] u8 a); \
                         extern void g([atreturnaddress] u8[] a); \
                         extern void h([atreturnaddress] const u8* a); \
                         const u8 FIVE = 5; const u8[2] LIST = { 1, 2 }; \
                         u8 v; u8 next(u8 a) { return a + 1; } ";
    for (call, expected) in [
        ("f(5)", &[][..]),
        ("f(FIVE * 2)", &[]),
        ("f(next(FIVE))", &[]),
        ("g({ 1, FIVE, 0x38 })", &[]),
        ("f(300)", &[408]),
        ("f(v)", &[406]),
        ("f(FIVE + v)", &[406]),
        ("f(LIST[0])", &[406]),
        ("g({ 1, v })", &[406]),
        // Only its address is known, not where the content comes from.
        ("g(LIST)", &[601]),
        ("h(LIST)", &[]),
        ("h(&LIST[1])", &[]),
    ] {
        let source = format!("{NAMES} void test() {{ {call}; }}");
        assert_eq!(check(&source), expected, "{call}");
    }
    let source = format!("{NAMES} void test(u8 a) {{ f(a); }}");
    assert_eq!(check(&source), [406]);
}

/// Verify what a naked function can contain.
#[test]
fn verify_naked_functions() {
    for (source, expected) in [
        ("naked void f() {}", &[][..]),
        ("naked void f() { asm { NOP } asm { RET } }", &[]),
        ("naked void f([register(A)] u8 a) { asm { RET } }", &[]),
        ("naked void f(u8 a) { asm { RET } }", &[812]),
        ("naked void f([stack] u8 a) { asm { RET } }", &[812]),
        ("naked void f(u8 a, u8 b) { asm { RET } }", &[812, 812]),
        ("naked void f() { u8 a; asm { RET } }", &[812]),
        ("naked void f() { asm { NOP } return; }", &[812]),
        ("naked void f() { f(); f(); }", &[812]),
        ("naked void f() { { asm { RET } } }", &[812]),
        // What is inserted has no place of its own.
        ("naked inline void f() { asm { NOP } }", &[]),
        ("[at(5)] naked inline void f() {}", &[802]),
        ("[interrupt] naked inline void f() {}", &[802]),
        (
            "[at(5), size(5)] section S; [section(S)] naked inline void f() {}",
            &[802],
        ),
        ("[at(5)] inline void f() {}", &[]),
    ] {
        assert_eq!(check(source), expected, "{source}");
    }
}

/// Verify where a list of changed registers is possible.
#[test]
fn verify_changes() {
    for source in [
        "[destroys(A)] extern void f();",
        "[destroys(A)] naked void f() { asm { RET } }",
        "[destroys(A)] void f() { asm { XOR A } }",
        "[destroys(A)] void f() { { asm { XOR A } } }",
        "[destroys(A)] void f(u8 a) { if (a > 1) asm { XOR A } }",
        "[destroys(A)] void f(u8 a) { if (a > 1) {} else { asm { XOR A } } }",
        "[destroys(A)] void f(u8 a) { while (a > 1) { asm { XOR A } } }",
        "[destroys(A)] void f(u8 a) { do { asm { XOR A } } while (a > 1); }",
        "[destroys(A)] void f() { for (u8 i = 0; i < 3; i++) asm { NOP } }",
        "[destroys(A)] void f(u8 a) { switch (a) { default: asm { NOP } \
         break; } }",
    ] {
        assert_eq!(check(source), NO_NUMBERS, "{source}");
    }
    for source in [
        "[destroys(A)] void f() {}",
        "[destroys(A)] void f(u8 a) { if (a > 1) { a = 1; } else a = 2; }",
    ] {
        assert_eq!(check(source), [802], "{source}");
    }
}

/// Verify that only functions that the compiler does not write are careful.
#[test]
fn verify_careful_functions() {
    for (source, expected) in [
        ("[careful] extern void f();", &[][..]),
        ("[careful] naked void f() { asm { RET } }", &[]),
        ("[careful] void f() {}", &[802]),
        ("[careful, careful] extern void f();", &[803]),
        ("[careful(1)] extern void f();", &[804]),
        ("[careful] u8 a;", &[802]),
    ] {
        assert_eq!(check(source), expected, "{source}");
    }
}
