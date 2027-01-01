//! Tests of attributes.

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

/// Verify attributes at all places where they are possible.
#[test]
fn verify_right_attributes() {
    for source in [
        "[at(0x1601), returns(DE), destroys(AF, BC_)] extern u16 f();",
        "[at(BASE + 2)] extern u8 a; const u16 BASE = 0x4000;",
        "[interrupt] [at(56)] naked void f() {}",
        "extern void f([register(HL)] u16 a, [atreturnaddress] u8 b, \
         [stack] u8 c);",
        "void f() { [register(B)] u8 a = 1; [destroys(A)] asm { XOR A } }",
        "void f() { [at(0x5C00)] static u8 a; [section(S)] static u8 b; } \
         [at(0), size(9)] section S;",
        "void f() { for ([register(B)] u8 i = 0; i < 5; i++) {} }",
        "[section(S)] u8 a, b; [at(0), size(9)] section S;",
        "[noreturn, at(8)] extern void f([atreturnaddress] u8 a);",
    ] {
        assert_eq!(check(source), NO_NUMBERS, "{source}");
    }
}

/// Verify mistakes in attributes.
#[test]
fn verify_wrong_attributes() {
    for (source, number) in [
        ("[apple(5)] void f() {}", 801),
        ("[At(5)] u8 a;", 801),
        ("void f([regster(HL)] u16 a) {}", 801),
        ("void f() { [fast] u8 a; }", 801),
        ("void f() { [fast] asm { NOP } }", 801),
        ("[apple] struct S { u8 a; }", 801),
        ("[careful] u8 a;", 802),
        ("[register(HL)] u16 a;", 802),
        ("void f([at(5)] u16 a) {}", 802),
        ("void f() { [at(5)] u8 a; }", 802),
        ("void f() { [register(B)] static u8 a; }", 802),
        ("void f() { [careful] asm { NOP } }", 802),
        ("[noreturn] u8 a;", 802),
        ("[at(5)] struct S { u8 a; }", 802),
        ("[interrupt, interrupt] void f() {}", 803),
        ("[at(5)] [at(6)] u8 a;", 803),
        ("[at] u8 a;", 804),
        ("[at(1, 2)] u8 a;", 804),
        ("[at(5)] u8 a, b;", 804),
        ("void f() { [register(B)] u8 a, b; }", 804),
        ("[interrupt(1)] void f() {}", 804),
        ("[destroys(5)] extern void f();", 804),
        ("[destroys(A, 5)] extern void f();", 804),
        ("[returns(A, B)] u8 f() { return 1; }", 804),
        ("[section(\"SLOW\")] u8 a;", 804),
        ("[noreturn] extern u8 f();", 804),
        ("[interrupt] u8 f() { return 1; }", 804),
        ("[interrupt] void f(u8 a) {}", 804),
        ("[interrupt] void f() {} void g() { f(); }", 808),
        ("[at(0x10000)] u8 a;", 408),
        ("[at(b)] u8 a; u8 b;", 406),
        ("[at(b)] u8 a;", 501),
    ] {
        assert_eq!(check(source), [number], "{source}");
    }
}

/// Verify the attribute that can stand everywhere, any number of times.
#[test]
fn verify_banana() {
    for source in [
        "[banana] u8 a;",
        "[banana(5, yellow)] void f() {}",
        "void f([banana] u8 a) {}",
        "void f() { [banana] u8 a; }",
        "void f() { [banana] asm { NOP } }",
        "[banana] struct S { u8 a; }",
    ] {
        assert_eq!(check(source), [1008], "{source}");
    }
    assert_eq!(check("[banana, banana] u8 a;"), [1008, 1008]);
    let source = "#pragma warning(C1008, off)\n[banana] u8 a;";
    assert_eq!(check(source), NO_NUMBERS);
}
