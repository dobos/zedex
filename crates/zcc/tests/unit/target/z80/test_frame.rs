//! Tests of the stack frame.

use super::*;
use crate::lowering::tests::translate_text;

/// Describe the frame of a function.
///
/// # Arguments
/// * `source` - The function.
///
/// # Returns
/// Where its variables are.
fn describe_frame(source: &str) -> String {
    let functions = translate_text(source);
    let function = functions[0].as_ref().unwrap();
    Frame::build(function).unwrap().describe(function)
}

/// Verify in which registers arguments come, and where they go.
#[test]
fn verify_arguments() {
    for (source, expected) in [
        ("void f() {}", ""),
        ("void f(u8 a) {}", "a at IX-1"),
        ("void f(u16 a) {}", "a at IX-2"),
        // The example in the plan: HL, A and E.
        (
            "void f(u16 x, u8 c, u8 d) {}",
            "x at IX-2, c at IX-3, d at IX-6",
        ),
        (
            "void f(u8 a, u8 b, u8 c, u8 d, u8 e, u16 g) {}",
            "a at IX-1, b at IX-4, c at IX-6, d at IX-8, e at IX+4, \
             g at IX+6",
        ),
        (
            "void f(u16 a, u16 b, u16 c, u16 d, u8 e) {}",
            "a at IX-2, b at IX-4, c at IX-6, d at IX+4, e at IX-7",
        ),
    ] {
        assert_eq!(describe_frame(source), expected, "{source}");
    }
}

/// Verify the places of variables, also of those in memory.
#[test]
fn verify_variables() {
    for (source, expected) in [
        (
            "void f(u16 a) { u8 b = 1; u16 c = 2; }",
            "a at IX-2, b at IX-3, c at IX-5",
        ),
        (
            "void f(u8 a) { u8[200] b; b[0] = a; }",
            "a at IX-1, b in memory at IX-202",
        ),
    ] {
        assert_eq!(describe_frame(source), expected, "{source}");
    }
}

/// Verify that temporary values share places, and variables do not.
#[test]
fn verify_sharing() {
    for (source, expected) in [
        // The example in `liveness`.
        (
            "u8 f(u16 a, u16 b, u16 c) \
             { u16 d = (a + b) ^ (b + c) ^ c; return 1; }",
            "a at IX-2, b at IX-4, c at IX-6, d at IX-8, t1 at IX-10, \
             t2 at IX-12, t3 at IX-10",
        ),
        // A small value takes one half of a large place, or lies behind one.
        (
            "void f(u16 a, u8 b) { a = (a + 1) ^ (u16)(b + 1); }",
            "a at IX-2, b at IX-3, t1 at IX-6, t2 at IX-7, t3 at IX-8",
        ),
    ] {
        assert_eq!(describe_frame(source), expected, "{source}");
    }
    // Without sharing, this needs 200 bytes.
    let source = format!("u16 f(u16 a) {{ return a{}; }}", " + a".repeat(100));
    assert!(describe_frame(&source).ends_with("t100 at IX-4"));
}

/// Verify that a frame is not possible if an instruction could not reach all
/// of it.
#[test]
fn verify_reach() {
    for (count, is_possible) in [(63, true), (64, true), (65, false)] {
        let names: Vec<_> = (0..count).map(|n| format!("v{n} = 1")).collect();
        let source = format!("void f() {{ u16 {}; }}", names.join(", "));
        let functions = translate_text(&source);
        let frame = Frame::build(functions[0].as_ref().unwrap());
        assert_eq!(frame.is_some(), is_possible, "{count}");
    }
}
