//! Tests of registers in attributes.

use crate::checker::Checker;
use crate::checker::tests::{NO_NUMBERS, build_program, list_mistakes};
use crate::messages::MessageKind;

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
        "naked void f([register(IY)] u16 a) { asm { RET } }",
        "[destroys(AF, BC_, H, CARRY)] extern void f();",
        "[destroys] extern void f();",
        "[restores] extern u16 f();",
        "[restores(BC, F_)] function void F();",
        "[destroys(AF, HL), restores(BC)] extern u16 f();",
        "[restores(HL)] extern void f([register(HL)] u16 a);",
        "[restores(HL)] extern u8 f();",
        "void f() { [register(B)] u8 a; [register(DE)] u8* b; }",
        "void f() { [destroys(AF)] asm { XOR A } }",
        "void f() { [restores] asm { NOP } }",
        "[returns(DE)] u16 f() { return 1; }",
        "[returns(E)] u8 f() { return 1; }",
        "void f([register(DE)] str a, [register(A)] u8 b) {}",
        "naked str[9] f([register(DE)] u16 a) { asm { RET } }",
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
        ("[destroys(AF, Q)] extern void f();", 809),
        ("void f() { [register(Q)] u8 a; }", 809),
        ("void f() { [destroys(Q)] asm { NOP } }", 809),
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
        ("[destroys(SP)] extern void f();", 810),
        ("[destroys(IX)] extern void f();", 810),
        ("[restores(IYL)] extern void f();", 810),
        ("[restores(SP)] function void F();", 810),
        ("void f() { [restores(Q)] asm { NOP } }", 809),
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

/// Verify promises that contradict each other, or a result.
#[test]
fn verify_wrong_promises() {
    for (source, name) in [
        ("[destroys(AF, HL), restores(HL)] extern void f();", "HL"),
        ("[destroys(B), restores(DE, BC)] extern void f();", "BC"),
        ("[destroys, restores(DE)] extern void f();", "DE"),
        ("[destroys(DE), restores] extern void f();", "DE"),
        ("[destroys, restores] extern void f();", "every register"),
        ("[destroys(A), restores(AF)] function void F();", "AF"),
        ("void f() { [destroys(A), restores(A)] asm { NOP } }", "A"),
        ("[restores(HL)] extern u16 f();", "HL"),
        ("[restores(C), returns(BC)] extern u16 f();", "C"),
        (
            "[restores(DE)] extern void f([register(E)] out u8 a);",
            "DE",
        ),
        ("[restores(AF)] naked u8 f() { asm { RET } }", "AF"),
        ("[restores(A)] function u8 F();", "A"),
    ] {
        let program = build_program(&[source]);
        let problems = Checker::check(&program).collect_problems(0);
        assert_eq!(problems.len(), 1, "{source}");
        assert_eq!(problems[0].kind, MessageKind::WrongPromise, "{source}");
        let text = &problems[0].text;
        let is_named = text.starts_with(&format!("{name} cannot be"))
            || text.contains(&format!(" so {name} cannot be"));
        assert!(is_named, "{source}: {text}");
    }
}
