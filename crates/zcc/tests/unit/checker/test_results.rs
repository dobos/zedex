//! Tests of structs as results of functions that the compiler does not write.

use crate::checker::tests::list_mistakes;
use crate::messages::MessageKind;

/// What all tests here can use. It is one line.
const DECLARATIONS: &str = "struct P { u8 x; u8 y; } struct Q { P one; \
    P two; } P a; P b; Q t; P[3] l; extern P turn(in P p); \
    [naked] P spin([register(HL)] in P p) { asm { RET } } \
    [careful] extern P safe(in P p); extern P from(const P* p); \
    extern P read(const char* text); extern P whole(in Q q); \
    extern P copy(P p); extern P split(in P p, out u8 rest); \
    extern P numbers(const u8* p); P own(in P p) { return p; }";

/// Verify whether there is a warning in functions.
///
/// # Arguments
/// * `is_expected` - Whether there is exactly one, or none.
/// * `sources` - The functions. They can use what is in `DECLARATIONS`.
fn verify_warnings(is_expected: bool, sources: &[&str]) {
    let expected = match is_expected {
        true => vec![(MessageKind::SharedResult as u16, 2)],
        false => vec![],
    };
    for source in sources {
        let found = list_mistakes(&format!("{DECLARATIONS}\n{source}"));
        assert_eq!(found, expected, "{source}");
    }
}

/// Verify the warning if the result goes to the place of an argument.
#[test]
fn verify_same_places() {
    verify_warnings(
        true,
        &[
            "void f() { a = turn(a); }",
            "void f() { a = spin(a); }",
            "void f() { a = from(&a); }",
            "void f() { t.one = whole(t); }",
            "void f() { l[2] = from(l); }",
            "void f() { l[2] = from(&l[0]); }",
            "void f(u8 n) { u8 r; a = split(a, out r); }",
        ],
    );
}

/// Verify the warning if only the running program knows the places.
#[test]
fn verify_possible_places() {
    verify_warnings(
        true,
        &[
            "void f(P* p) { a = turn(*p); }",
            "void f(u8 i) { l[0] = turn(l[i]); }",
            "void f(u8* p) { a = numbers(p); }",
            "void f(P* p) { P c; P* q = &c; c = turn(*p); }",
            "P f(in P p) { return turn(p); }",
            "P f() { return turn(a); }",
            "P f() { static P c; return turn(c); }",
        ],
    );
}

/// Verify that there is no warning where nothing can go wrong.
#[test]
fn verify_different_places() {
    verify_warnings(
        false,
        &[
            "void f() { a = turn(b); }",
            "void f() { P c = turn(a); }",
            // Nobody took the address of c.
            "void f(P* p) { P c; c = turn(*p); }",
            "P f(P p) { return turn(p); }",
            "void f() { t.one = turn(t.two); }",
            "void f() { l[0] = turn(l[1]); }",
            "void f() { a = turn(turn(a)); }",
            "void f() { a = turn((a = b)); }",
            "void f() { a = read(\"x\"); }",
            "void f() { a = copy(a); }",
            // The result goes to another place first.
            "void f() { a = safe(a); }",
            "void f() { a = split(a, out a.x); }",
            // The compiler takes care of this one.
            "void f() { a = own(a); }",
        ],
    );
}

/// Verify that the pragma counts where the function is declared.
#[test]
fn verify_pragma() {
    const CALL: &str = "void f() { a = far(a); }";
    const OFF: &str = "#pragma warning(C1009, off)";
    const ON: &str = "#pragma warning(C1009, on)";
    const FAR: &str = "extern P far(in P p);";
    let warning = vec![1009];
    for (source, expected) in [
        (format!("\n{FAR}\n{CALL}"), &warning),
        (format!("\n{OFF}\n{FAR}\n{ON}\n{CALL}"), &vec![]),
        (format!("\n{FAR}\n{OFF}\n{CALL}\n{ON}"), &warning),
    ] {
        let found = list_mistakes(&format!("{DECLARATIONS}{source}"));
        let found: Vec<_> = found.iter().map(|(number, _)| *number).collect();
        assert_eq!(found, *expected, "{source}");
    }
}
