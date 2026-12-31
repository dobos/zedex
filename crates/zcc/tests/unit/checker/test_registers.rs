//! Tests of registers in attributes.

use crate::checker::tests::{NO_NUMBERS, list_mistakes};

/// List the mistakes in a program.
///
/// # Arguments
/// * `source` - The program. It can use a struct `S`.
///
/// # Returns
/// Their numbers.
fn check(source: &str) -> Vec<u16> {
    let source = format!("struct S {{ u8 a, b; }} {source}");
    let found = list_mistakes(&source).into_iter();
    found.map(|(number, _)| number).collect()
}

/// Verify registers that are possible.
#[test]
fn verify_right_registers() {
    for source in [
        "void f([register(A)] u8 a, [register(HL)] u16 b) {}",
        "void f([register(B)] char a, [register(C)] i8 b) {}",
        "void f([register(DE)] u8* a, [register(BC)] in S b) {}",
        "void f([register(A)] bool a) {}",
        "extern void f([register(CARRY)] bool a, [register(A)] u8 b);",
        "[returns(CARRY)] extern bool f([register(A)] out u8 a);",
        "[returns(ZERO)] extern bool f([register(CARRY)] out bool a);",
        "extern u16 f([register(HL)] u16 a);",
        "extern void f([register(HL)] u8* a, [register(HL)] out u16 b);",
        "extern void f([register(IX)] u16 a, [register(A_)] u8 b);",
        "[naked] void f([register(IY)] u16 a) { asm { RET } }",
        "[changes(AF, BC_, IX, H, CARRY)] extern void f();",
        "void f() { [register(B)] u8 a; [register(DE)] u8* b; }",
        "void f() { [changes(AF)] asm { XOR A } }",
        "[returns(DE)] u16 f() { return 1; }",
        "[returns(E)] u8 f() { return 1; }",
        "void f([register(DE)] str a, [register(A)] u8 b) {}",
        "[naked] str[9] f([register(DE)] u16 a) { asm { RET } }",
    ] {
        assert_eq!(check(source), NO_NUMBERS, "{source}");
    }
}

/// Verify registers that do not exist or do not fit.
#[test]
fn verify_wrong_registers() {
    for (source, number) in [
        ("void f([register(HX)] u16 a) {}", 809),
        ("void f([register(hl)] u16 a) {}", 809),
        ("[returns(Q)] u8 f() { return 1; }", 809),
        ("[changes(AF, Q)] extern void f();", 809),
        ("void f() { [register(Q)] u8 a; }", 809),
        ("void f() { [changes(Q)] asm { NOP } }", 809),
        ("void f([register(A)] u16 a) {}", 810),
        ("void f([register(A)] str a) {}", 810),
        ("[returns(HL)] str[9] f() { return f(); }", 810),
        ("void f() { [register(HL)] str[9] a; }", 810),
        // The address of an out str goes in.
        (
            "void f([register(HL)] out str a, [register(HL)] u16 b) \
             { a[0] = 'x'; }",
            811,
        ),
        ("void f([register(HL)] u8 a) {}", 810),
        ("void f([register(A)] u8* a) {}", 810),
        ("void f([register(HL)] bool a) {}", 810),
        ("extern void f([register(CARRY)] u8 a);", 810),
        ("void f([register(HL)] S a) {}", 810),
        ("extern void f([register(A)] in S a);", 810),
        ("extern void f([register(AF)] u16 a);", 810),
        ("extern void f([register(F)] u8 a);", 810),
        ("extern void f([register(SP)] u16 a);", 810),
        ("[changes(SP)] extern void f();", 810),
        ("void f([register(IX)] u16 a) {}", 810),
        ("void f([register(CARRY)] bool a) {}", 810),
        ("void f([register(BC_)] u16 a) {}", 810),
        ("[returns(HL)] u8 f() { return 1; }", 810),
        ("[returns(HL)] S f() { S s; return s; }", 810),
        ("[returns(A)] void f() {}", 804),
        ("void f() { [register(HL)] u8 a; }", 810),
        ("void f() { [register(IX)] u16 a; }", 810),
        ("void f() { [register(B)] u8[2] a; }", 810),
        ("void f([register(HL)] T a) {}", 501),
    ] {
        assert_eq!(check(source), [number], "{source}");
    }
}

/// Verify registers that two values need at the same time.
#[test]
fn verify_shared_registers() {
    for source in [
        "void f([register(HL)] u16 a, [register(HL)] u16 b) {}",
        "void f([register(HL)] u16 a, [register(L)] u8 b) {}",
        "void f([register(B)] u8 a, [register(BC)] in S b) {}",
        "extern u8 f([register(A)] out u8 a);",
        "extern u16 f([register(H)] out u8 a);",
        "[returns(DE)] extern u16 f([register(E)] out u8 a);",
        "extern void f([register(A)] out u8 a, [register(A)] out u8 b);",
    ] {
        assert_eq!(check(source), [811], "{source}");
    }
}
