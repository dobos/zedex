//! Tests of local names, together with the statements that open blocks.

use crate::checker::tests::{list_mistakes, list_names};

/// What the functions in these tests can use.
const NAMES: &str = "bool get(out u8 r) { r = 1; return true; } u8 take(u8 v) \
                     { return v; }";

/// Check the body of a function.
///
/// # Arguments
/// * `body` - Its statements, one per line. It has the parameter `p`.
///
/// # Returns
/// The number and line of each mistake.
fn check_body(body: &str) -> Vec<(u16, usize)> {
    list_mistakes(&format!("{NAMES} u8 global; void f(u8 p) {{ {body} }}"))
}

/// Verify where names are known.
#[test]
fn verify_known_names() {
    for body in [
        "u8 a = p; u8 b = a, c = b; c = global;",
        "{ u8 a; } { u16 a; }",
        "for (u8 i = 0; i < p; i++) take(i); for (u8 i = 0; i < 2; i++) {}",
        "for (u8 i = 0, j = i; i < j; i++, j--) { u8 a = j; }",
        "u8 a; if (!get(out a)) return; take(a);",
        "u8 a; while (get(out a)) { u8 b = a; } take(a);",
        "do { u8 a; } while (p == 1); u8 a;",
        "if (p == 1) { u8 a; } else if (p == 2) { u8 a; } else { u8 a; }",
        "switch (p) { case 1: u8 a; break; default: a = 1; break; } u8 a;",
        "switch (p) { case 1: { u8 a; break; } default: u8 a; break; }",
        "const u8 N = 4; u8[N] a; a[N - 1] = sizeof(a);",
    ] {
        assert_eq!(check_body(body), [], "{body}");
    }
}

/// Verify where names are not known. Each is reported once in a function.
#[test]
fn verify_unknown_names() {
    for body in [
        "a = 1;\na = 2; a = 3;",
        "u8 b;\n a = 2; u8 a;",
        "u8 a =\na;",
        "{ u8 a; }\n take(a);",
        "for (u8 a = 0; a < 2; a++) {}\n take(a);",
        "for (;; take(\na)) { u8 a; }",
        "for (;; take(\na)) {\n take(a); }",
        "while (get(out\na)) {}",
        "do { u8 a; } while (\na > 1);",
        "if (p == 1) { u8 a; } else\n take(a);",
        "switch (p) { case 1: { u8 a; break; } default:\n a = 1; break; }",
        "switch (p) { case 1: u8 a; break; default: break; }\n take(a);",
        "switch (p) { case\na: u8 a; break; default: break; }",
        "switch (p) { default: goto case\na; }",
        "take(get(out\na));",
        "take(\na[1].b->c);",
    ] {
        let found = check_body(body);
        let line = if body.starts_with("a = 1") { 1 } else { 2 };
        assert_eq!(found, [(501, line)], "{body}");
    }
    let two = "void f() { a = 1; } void g() { a = 1; }";
    assert_eq!(list_mistakes(two), [(501, 1), (501, 1)]);
}

/// Verify that no name can hide another one.
#[test]
fn verify_hidden_names() {
    for body in [
        "u8 p;",
        "u8 a; u8 a;",
        "u8 a; { u8 a; }",
        "u8 a; for (u8 a = 0; a < 1; a++) {}",
        "for (u8 a = 0; a < 1; a++) { u8 a; }",
        "u8 a; if (p == 1) { u8 a; }",
        "switch (p) { case 1: u8 a; break; default: u8 a; break; }",
        "u8 global;",
        "u8 f;",
    ] {
        assert_eq!(check_body(body), [(502, 1)], "{body}");
    }
    // Without a block, a parameter is only a description.
    assert_eq!(list_mistakes("u8 a; extern void f(u8 a);"), []);
}

/// Verify the list of local names with their types.
#[test]
fn verify_list() {
    let source = "void f(in S a, out u8 b) { b = 1; static u8 c; const u8 D = \
                  sizeof(a); { u8[D] e; } } struct S { u16 x; }";
    let expected = [
        "function void f",
        "in S a",
        "out u8 b",
        "static u8 c",
        "const u8 D = 2",
        "variable u8[2] e",
    ];
    assert_eq!(list_names(source)[..6], expected);
}
