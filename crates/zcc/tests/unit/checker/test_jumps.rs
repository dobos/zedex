//! Tests of `switch` and of the statements that jump.

use crate::checker::tests::{NO_NUMBERS, list_mistakes, list_numbers};

/// Verify what a `switch` can look like.
#[test]
fn verify_right_switches() {
    for body in [
        "switch (a) { default: break; }",
        "switch (t) { case true: break; default: break; }",
        "switch (t) { case true: break; case false: break; }",
        "switch (a > 5) { case true, false: break; }",
        "switch (a) { case 1, 2: break; case 3: case 4: break; default: \
         break; }",
        "switch (a) { case SIZE + 1: return; case ONE: break; default: \
         return; }",
        "switch (c) { case 'a': break; case '\\x00': break; default: break; }",
        "switch (s) { case -128: break; case 127: break; default: break; }",
        "switch (w) { case 0xFFFF: break; default: break; }",
        "switch (a) { case 1: goto case 2; case 2: goto default; default: \
         goto case 1; }",
        "while (t) { switch (a) { case 1: continue; default: break; } break; }",
        "switch (a) { case 1: switch (b) { case 1: break; default: goto case \
         1; } break; default: break; }",
        "switch (a) { case 1: while (true) {} default: { return; } }",
        "switch (a) { case 1: if (t) { break; } else { return; } default: \
         break; }",
    ] {
        assert_eq!(list_numbers(body), NO_NUMBERS, "{body}");
    }
}

/// Verify mistakes in the values and jumps of a `switch`.
#[test]
fn verify_wrong_switches() {
    for (body, number) in [
        ("switch (a) { case 1: break; }", 702),
        ("switch (a) {}", 702),
        (
            "switch (a) { case 1: break; case 1: break; default: break; }",
            701,
        ),
        ("switch (a) { case 1, 0 + 1: break; default: break; }", 701),
        ("switch (a) { case 4, SIZE: break; default: break; }", 701),
        ("switch (a) { default: break; default: break; }", 701),
        ("switch (a) { case 300: break; default: break; }", 408),
        ("switch (a) { case -1: break; default: break; }", 408),
        ("switch (c) { case 65: break; default: break; }", 603),
        ("switch (a) { case b: break; default: break; }", 406),
        ("switch (t) { case true: break; }", 702),
        ("switch (t) { case 1: break; default: break; }", 603),
        (
            "switch (t) { case true, true: break; default: break; }",
            701,
        ),
        (
            "switch (t) { case true: goto default; case false: break; }",
            702,
        ),
        ("switch (t) { default: goto case true; }", 702),
        ("switch (p) { default: break; }", 601),
        ("switch (a) { default: goto case 9; }", 702),
        ("switch (a) { default: goto case b; }", 406),
        ("goto default;", 703),
        ("goto case 1;", 703),
        ("break;", 703),
        ("continue;", 703),
        ("switch (a) { default: continue; }", 703),
        ("while (t) {} break;", 703),
    ] {
        assert_eq!(list_numbers(body), [number], "{body}");
    }
}

/// Verify that a case has to end, and that a pragma allows to run into the
/// next one.
#[test]
fn verify_open_cases() {
    for body in [
        "switch (a) { case 1: b = 1; default: break; }",
        "switch (a) { case 1: break; default: b = 1; }",
        "switch (a) { case 1: break; default: }",
        "switch (a) { case 1: if (t) { break; } default: break; }",
        "switch (a) { case 1: while (t) { return; } default: break; }",
        "switch (a) { case 1: while (true) { break; } default: break; }",
        "switch (a) { case 1: { u8 x = 1; } default: break; }",
    ] {
        assert_eq!(list_numbers(body), [704], "{body}");
        let source = |pragma: &str| {
            format!("u8 a, b; bool t;\n{pragma}\nvoid f() {{\n{body}\n}}")
        };
        let allowed = source("#pragma fallthrough on");
        assert_eq!(list_mistakes(&allowed), [], "{body}");
    }
    // It only counts from its line on.
    let source = "u8 a; void f() { switch (a) { default: a = 1; } }\n\
                  #pragma fallthrough on\n\
                  void g() { switch (a) { default: a = 1; } }";
    assert_eq!(list_mistakes(source), [(704, 1)]);
}

/// Verify that the same pragma allows a `switch` without a `default`. The
/// other values go on behind it then.
#[test]
fn verify_missing_defaults() {
    let check = |body: &str| {
        let source = format!(
            "#pragma fallthrough on\nu8 g; u8 f(u8 x) {{ u8 a; {body} }}"
        );
        let found = list_mistakes(&source).into_iter();
        found.map(|(number, _)| number).collect::<Vec<_>>()
    };
    for (body, expected) in [
        ("switch (x) {} return 1;", &[][..]),
        (
            "switch (x) { case 1: g = 1; case 2: g = 2; } return 1;",
            &[],
        ),
        ("switch (x) { case 1: return 1; } return 2;", &[]),
        ("switch (x) { case 1: return 1; }", &[705]),
        ("switch (x) { case 1: return 1; default: return 2; }", &[]),
        ("switch (x) { case 1: a = 1; } return a;", &[706]),
        (
            "switch (x) { case 1: a = 1; default: a = 2; } return a;",
            &[],
        ),
        ("switch (x) { case 1: goto default; } return 1;", &[702]),
        ("switch (x) { case 1: goto case 2; } return 1;", &[702]),
    ] {
        assert_eq!(check(body), expected, "{body}");
    }
    // Without the pragma, one message is enough.
    let body = "switch (a) { case 1: goto default; }";
    assert_eq!(list_numbers(body), [702]);
}
