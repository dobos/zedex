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

/// What the tests of strings can use. It is one line.
const STRINGS: &str = "struct E { str[8] name; u8 n; } str[20] line; \
    str[4][20] lines; E entry; str[8] other; const char* q; char* p; \
    const str TITLE = \"T\"; const str[2] TITLES = { \"T\", \"U\" }; \
    str[20] make(const str text) { return make(text); } \
    str[20] change(str text) { return change(text); } \
    str[20] read(const char* text) { return read(text); } \
    str[20] number(u16 n, out char c) { return number(n, out c); } \
    function str[20] Maker(const str text); void show(const str text) {}";

/// Verify the warning for an address that is wrong when it arrives.
#[test]
fn verify_lost_addresses() {
    let warning = [(MessageKind::LostAddress as u16, 2)];
    for (kind, body, is_expected) in [
        ("const str", "return own;", true),
        ("const str", "return &own[1] == q ? TITLE : own;", true),
        ("const str", "return own + \"a\";", true),
        ("const str", "return make(TITLE);", true),
        ("const str", "return (str[5])line;", true),
        ("const str", "const str same = own; return same;", true),
        ("const str", "return copy.name;", true),
        ("char*", "return own;", true),
        ("char*", "return &own[2];", true),
        ("u8*", "return &i;", true),
        ("u8*", "return &numbers[i];", true),
        ("const str", "return line;", false),
        ("const str", "return b;", false),
        ("const str", "return a;", false),
        ("const str", "return kept;", false),
        ("const str", "return TITLE;", false),
        ("const str", "return i == 0 ? \"a\" : line;", false),
        ("const str", "const str same = line; return same;", false),
        ("char*", "return p;", false),
        ("str[9]", "return own;", false),
        ("u8*", "return &entry.n;", false),
    ] {
        let source = format!(
            "{STRINGS}\n{kind} f(str a, const str b, u8 i, E copy) {{ \
             str[9] own = \"\"; static str[9] kept; u8[3] numbers; {body} }}"
        );
        let expected = if is_expected { &warning[..] } else { &[] };
        assert_eq!(list_mistakes(&source), expected, "{kind}: {body}");
    }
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
