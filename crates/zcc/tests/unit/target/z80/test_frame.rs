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

/// Verify that buffers without a name share their memory with those of other
/// statements, and only with those.
#[test]
fn verify_temporary_items() {
    const NAMES: &str = "str[10] make(u8 n) { return make(n); } \
        str[6] cut(u8 n) { return cut(n); } void show(const str a) {} \
        void both(const str a, const str b) {}";
    for (body, expected) in [
        ("show(make(1)); show(make(2));", "t1 -10, t2 -10"),
        ("show(make(1)); show(cut(2));", "t1 -10, t2 -6"),
        (
            "both(make(1), cut(2)); show(cut(3));",
            "t1 -10, t2 -16, t3 -6",
        ),
        // Variables keep their places, also if they come later.
        (
            "show(make(1)); str[5] a = \"\"; show(make(2)); show(a);",
            "t1 -15, a -5, t2 -15",
        ),
        // The condition has been decided when the statements begin.
        (
            "if (make(1) == \"a\") { show(make(2)); } \
             else if (cut(3) == \"b\") { show(cut(4)); } \
             else { show(make(5)); }",
            "t1 -10, t3 -10, t4 -6, t6 -6, t7 -10",
        ),
        (
            "while (make(1) == \"a\") { show(cut(2)); }",
            "t1 -6, t2 -10",
        ),
        (
            "for (show(make(1)); make(2) == \"a\"; show(cut(3))) {}",
            "t1 -10, t2 -6, t3 -10",
        ),
        // All parts of one condition belong together.
        (
            "if (make(1) == \"a\" && cut(2) == \"b\") {}",
            "t1 -10, t3 -16",
        ),
    ] {
        let source = format!("{NAMES} void f() {{ {body} }}");
        let functions = translate_text(&source);
        let function = functions[4].as_ref().unwrap();
        let frame = Frame::build(function).unwrap();
        let items = function.items.iter().zip(&frame.items);
        // Behind the variables, as those have their own places above.
        let top = frame.variables.iter().copied().fold(0, i64::min);
        let items = items.filter_map(|(item, place)| {
            place.map(|place| format!("{} {}", item.name, place - top))
        });
        let found = items.collect::<Vec<_>>().join(", ");
        assert_eq!(found, expected, "{body}");
    }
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
