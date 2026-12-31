//! Tests of what is reached, and of what has a value.

use crate::checker::tests::{NO_NUMBERS, list_mistakes};

/// List the mistakes in a function.
///
/// # Arguments
/// * `head` - Its result and parameters, such as `u8 f(u8 x)`.
/// * `body` - Its statements. They are in line 3.
/// * `pragma` - What stands in line 1.
///
/// # Returns
/// Their numbers.
fn check_function(head: &str, body: &str, pragma: &str) -> Vec<u16> {
    let source = format!(
        "{pragma}\nu8 g; extern bool read(out u8 r); extern void take(u8 v); \
         extern void fill(u8* p); struct S {{ u8 x; }} const u8 DEBUG = 0;\n\
         {head} {{ {body} }}"
    );
    let found = list_mistakes(&source).into_iter();
    found.map(|(number, _)| number).collect()
}

/// Verify which functions come to their end without a result.
#[test]
fn verify_missing_returns() {
    for body in [
        "return 1;",
        "if (x > 1) { return 1; } return 2;",
        "if (x > 1) { return 1; } else { return 2; }",
        "if (x > 2) return 1; else if (x > 1) return 2; else return 3;",
        "while (true) {}",
        "for (;;) { x++; }",
        "do { x++; } while (true);",
        "while (true) { if (x > 1) { return 1; } }",
        "do { return 1; } while (x > 1);",
        "switch (x) { case 1: return 1; default: return 2; }",
        "switch (x) { case 1: while (true) {} default: return 2; }",
        "{ { return 1; } }",
    ] {
        assert_eq!(
            check_function("u8 f(u8 x)", body, ""),
            NO_NUMBERS,
            "{body}"
        );
    }
    for body in [
        "",
        "x = 1;",
        "if (x > 1) { return 1; }",
        "if (x > 2) { return 1; } else if (x > 1) { return 2; }",
        "while (x > 1) { return 1; }",
        "while (true) { if (x > 1) { break; } }",
        "for (;;) { break; }",
        "do { if (x > 1) { continue; } return 1; } while (x > 2);",
        "switch (x) { case 1: return 1; default: break; }",
        "if (x > 1) { asm { RET } }",
        "asm { LD A,1\nRET }",
    ] {
        assert_eq!(check_function("u8 f(u8 x)", body, ""), [705], "{body}");
        assert_eq!(check_function("void f(u8 x)", body, "").len(), {
            // Only a value behind return is wrong there.
            body.matches("return ").count()
        });
        let pragma = "#pragma unreturned on";
        assert_eq!(
            check_function("u8 f(u8 x)", body, pragma),
            NO_NUMBERS,
            "{body}"
        );
    }
}

/// Verify the warning about statements that never run. One for each place.
#[test]
fn verify_dead_code() {
    for (body, count) in [
        ("return; g = 1; g = 2;", 1),
        ("return; { g = 1; } g = 2;", 1),
        ("return; while (x > 1) { g = 1; } g = 2;", 1),
        ("return; if (x > 1) { g = 1; } else { g = 2; } g = 3;", 1),
        ("return; switch (x) { default: g = 1; break; } g = 3;", 1),
        ("while (true) {} g = 1;", 1),
        ("while (x > 1) { break; g = 1; }", 1),
        ("while (x > 1) { continue; g = 1; } g = 2;", 1),
        ("while (false) { g = 1; }", 1),
        ("if (DEBUG != 0) { g = 1; } g = 2;", 1),
        ("if (x > 1) { return; g = 1; } else { return; } g = 2;", 2),
        ("switch (x) { case 1: return; break; default: break; }", 1),
        ("do { return; } while (x > 1); g = 1;", 1),
        ("if (x > 1) { return; } g = 1;", 0),
        ("while (true) { if (x > 1) { break; } } g = 1;", 0),
        ("for (;;) { if (x > 1) { return; } g = 1; }", 0),
        (
            "do { if (x > 1) { continue; } g = 1; } while (x > 2); g = 2;",
            0,
        ),
    ] {
        let found = check_function("void f(u8 x)", body, "");
        assert_eq!(found, vec![1005; count], "{body}");
    }
    let body = "return; g = 1;";
    let pragma = "#pragma warning(C1005, off)";
    assert_eq!(check_function("void f()", body, pragma), NO_NUMBERS);
}

/// Verify functions that never come back, and calls of them.
#[test]
fn verify_endless_functions() {
    let stop = "[noreturn] extern void stop(u8 code);";
    for (function, expected) in [
        ("u8 f(u8 x) { if (x > 1) { return 1; } stop(5); }", &[][..]),
        ("u8 f(u8 x) { if (x > 1) { stop(5); } }", &[705]),
        ("void f(u8 x) { stop(5); x = 1; x = 2; }", &[1005]),
        ("void f(out u8 r) { stop(5); }", &[]),
        (
            "u8 f(u8 x) { u8 a; if (x > 1) { a = 1; } else { stop(x); } \
          return a; }",
            &[],
        ),
        (
            "u8 f(u8 x) { switch (x) { case 1: stop(1); default: return 1; } }",
            &[],
        ),
        ("u8 f(u8 x) { u8 a; stop(a); }", &[706]),
        ("[noreturn] void f() { stop(1); }", &[]),
        ("[noreturn] void f() { while (true) {} }", &[]),
        ("[noreturn] void f() { asm { RST 8 } }", &[705]),
        ("[noreturn, naked] void f() { asm { RST 8 } }", &[]),
        ("[naked] u8 f() { asm { LD A,1\nRET } }", &[]),
        ("[noreturn] void f() {}", &[705]),
        (
            "[noreturn] void f(u8 x) { if (x > 1) { return; } stop(1); }",
            &[703],
        ),
    ] {
        let found = list_mistakes(&format!("{stop} {function}")).into_iter();
        let found = found.map(|(number, _)| number);
        assert_eq!(found.collect::<Vec<_>>(), expected, "{function}");
    }
}

/// Verify where a variable surely has a value.
#[test]
fn verify_assigned_variables() {
    for body in [
        "a = 1; g = a;",
        "if (x > 1) { a = 1; } else { a = 2; } g = a;",
        "if (x > 1) { a = 1; } else { return; } g = a;",
        "if (x > 1) { return; } else { a = 1; } g = a;",
        "switch (x) { case 1: a = 1; break; default: a = 2; break; } g = a;",
        "switch (x) { case 1: a = 1; break; default: return; } g = a;",
        "while (true) { a = 1; break; } g = a;",
        "while (true) { if (x > 1) { a = 1; break; } } g = a;",
        "do { a = 1; } while (a > x); g = a;",
        "for (a = 0; a < 5; a++) {} g = a;",
        "for (;; g = a) { if (x > 1) { a = 1; continue; } a = 2; }",
        "while ((a = x) > 1) { g = a; } g = a;",
        "if (read(out a)) { g = a; } g = a;",
        "if (x > 1 && read(out a)) { g = a; }",
        "if (x > 1 || read(out a)) {} else { g = a; }",
        "if (!(x > 1 && read(out a))) { return; } g = a;",
        "if (x > 1 && read(out a) || read(out a)) { g = a; }",
        "g = x > 1 ? (a = 1) : (a = 2); g = a;",
        "g = x > 1 && read(out a) ? a : 0;",
        "fill(&a); g = a;",
        "g = sizeof(a);",
        "a = 1; take(a = a + 1);",
        "u8[4] l; l[0] = 1; g = l[1];",
        "S s; g = s.x;",
        "static u8 n; g = n;",
        "asm { XOR A } g = a;",
        "return; g = a;",
        "if (DEBUG == 0) { a = 1; } g = a;",
        "bool t; if (x > 1) { t = true; } else { t = false; } if (t) {}",
    ] {
        let mut found =
            check_function("void f(u8 x)", &format!("u8 a; {body}"), "");
        // Statements behind a return are another topic.
        found.retain(|number| *number != 1005);
        assert_eq!(found, NO_NUMBERS, "{body}");
    }
}

/// Verify where a variable may have no value. Each is reported once.
#[test]
fn verify_unassigned_variables() {
    for body in [
        "g = a; g = a;",
        "a = a + 1;",
        "a++;",
        "a += 1;",
        "if (x > 1) { a = 1; } g = a;",
        "if (x > 1) { a = 1; } else if (x > 0) { a = 2; } g = a;",
        "while (x > 1) { a = 1; } g = a;",
        "for (; x > 1;) { a = 1; } g = a;",
        "while (x > 1) { u8 b; g = b; b = 1; }",
        "while (true) { if (x > 1) { break; } a = 1; } g = a;",
        "do { if (x > 1) { continue; } a = 1; } while (a > 1);",
        "for (;; g = a) { if (x > 1) { continue; } a = 1; }",
        "switch (x) { case 1: a = 1; break; default: break; } g = a;",
        "switch (x) { case 1: a = 1; break; default: g = a; break; }",
        "switch (x) { case 1: u8 b = 1; g = b; break; default: g = b; break; }",
        "if (x > 1 && read(out a)) {} g = a;",
        "if (x > 1 || read(out a)) { g = a; }",
        "g = x > 1 ? (a = 1) : 2; g = a;",
        "u8* p; *p = 1;",
        "u8* p; p[0] = 1;",
        "u8* p; g = *p;",
        "u8* p; p++;",
        "u8[4] l; l[a] = 1;",
        "take(a);",
        "bool t; if (t) {}",
        "switch (a) { default: break; }",
    ] {
        let body = format!("u8 a; {body}");
        let found = check_function("void f(u8 x)", &body, "");
        assert_eq!(found, [706], "{body}");
        let pragma = "#pragma unassigned on";
        let found = check_function("void f(u8 x)", &body, pragma);
        assert_eq!(found, NO_NUMBERS, "{body}");
    }
    let body = "u8 a; return a;";
    assert_eq!(check_function("u8 f()", body, ""), [706]);
    // After another mistake, nobody knows what has a value.
    let body = "u8 a; missing(out a); g = a;";
    assert_eq!(check_function("void f()", body, ""), [501]);
}

/// Verify that `out` parameters have a value wherever a function ends.
#[test]
fn verify_results() {
    let head = "u8 f(u8 x, out u8 r)";
    for body in [
        "r = 1; return 1;",
        "if (x > 1) { r = 1; } else { r = 2; } return r;",
        "return r = 1;",
        "read(out r); return 1;",
        "while (true) {}",
        "asm { NOP }\nreturn 1;",
    ] {
        assert_eq!(check_function(head, body, ""), NO_NUMBERS, "{body}");
    }
    for (body, count) in [
        ("return 1;", 1),
        ("if (x > 1) { r = 1; } return 1;", 1),
        ("if (x > 1) { return 1; } r = 1; return 2;", 1),
        ("if (x > 1) { return 1; } return 2;", 2),
        ("x = r; r = 1; return 1;", 1),
    ] {
        assert_eq!(check_function(head, body, ""), vec![706; count], "{body}");
        let pragma = "#pragma unassigned on";
        assert_eq!(check_function(head, body, pragma), NO_NUMBERS, "{body}");
    }
    for body in ["", "if (x > 1) { r = 1; }"] {
        assert_eq!(check_function("void f(u8 x, out u8 r)", body, ""), [706]);
    }
    assert_eq!(check_function("void f(out S r)", "", ""), [601]);
}
