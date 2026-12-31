//! Tests of calls, and of the functions behind operators.

use crate::checker::tests::{NO_NUMBERS, list_mistakes, list_numbers};

/// Verify the arguments of calls.
#[test]
fn verify_arguments() {
    let check = |body: &str| {
        let source = format!(
            "extern u8 get(u8 n, out u16 size, out bool is_right); extern \
             void send(const u8[3] bytes); \
             extern void print(const char* text); u8 \
             a; u16 w; bool t; const u16 K = 1; void f() {{ {body} }}"
        );
        let found = list_mistakes(&source).into_iter();
        found.map(|(number, _)| number).collect::<Vec<_>>()
    };
    for body in [
        "a = get(1, out w, out t);",
        "get(a, out, out);",
        "send({1, 2, 3});",
        "print(\"abc\");",
    ] {
        assert_eq!(check(body), NO_NUMBERS, "{body}");
    }
    for (body, number) in [
        ("get();", 606),
        ("get(1, out w);", 606),
        ("get(1, out w, out t, 1);", 606),
        ("get(1, w, out t);", 606),
        ("get(out a, out w, out t);", 606),
        ("get(out, out w, out t);", 606),
        ("get(1, out a, out t);", 606),
        ("get(1, out K, out t);", 605),
        ("get(w, out w, out t);", 603),
        ("get(300, out w, out t);", 408),
        ("send({1, 300});", 408),
        ("send({1, missing});", 501),
        ("missing(1);", 501),
        ("a();", 503),
        ("K();", 503),
        ("u8 b; b();", 503),
    ] {
        assert_eq!(check(body), [number], "{body}");
    }
}

/// Verify arrays as arguments: the types have to be the same, and what can
/// only be read stays as it is.
#[test]
fn verify_array_arguments() {
    let functions = "void change(u8[4] a) { a[0] = 1; } void read(const \
        u8[4] a) {} void look(in u8[4] a) {} void set(u8[2][4] a) {} const \
        u8[4] C = { 1 }; u8[4] v; u8[5] w; u8[2][4] t; u8* p;";
    for (body, number) in [
        ("change(v); read(v); look(v); set(t); change(t[1]);", 0),
        ("read(C); look(C);", 0),
        ("read(i); look(i);", 0),
        ("change(C);", 605),
        ("change(i);", 605),
        ("change(w);", 601),
        ("change(t);", 601),
        ("change(p);", 601),
        ("change(5);", 601),
    ] {
        let source = format!("{functions} void f(in u8[4] i) {{ {body} }}");
        let found = list_mistakes(&source).into_iter();
        let found = found.map(|(number, _)| number).collect::<Vec<_>>();
        let expected = if number == 0 { vec![] } else { vec![number] };
        assert_eq!(found, expected, "{body}");
    }
}

/// Verify the values behind `return`.
#[test]
fn verify_results() {
    for (source, number) in [
        ("u8 f() { return 5; }", 0),
        ("u16 f(u8 a) { return a; }", 0),
        ("char f() { return 'a'; }", 0),
        ("void f() { return; }", 0),
        ("u8* f(u8* p) { return p + 1; }", 0),
        ("u8 f() { return; }", 601),
        ("void f() { return 1; }", 601),
        ("u8 f() { return 300; }", 408),
        ("u8 f(u16 a) { return a; }", 603),
        ("u8* f(const u8* p) { return p; }", 603),
        ("u16 f(u8 a) { return a * a; }", 1002),
        ("Missing f() { return 1; }", 501),
    ] {
        let expected = if number == 0 {
            vec![]
        } else {
            vec![(number, 1)]
        };
        assert_eq!(list_mistakes(source), expected, "{source}");
    }
}

/// Verify the functions behind operators between structs.
#[test]
fn verify_struct_operators() {
    let functions = "struct n { u8 b; } n x, y, z; bool t; n add_n(in n p, in \
                     n q) { return p; } n negate_n(n p) { return p; } bool \
                     is_less_n(in n p, in n q) { return true; } n \
                     divide_n(in n p) { return p; }";
    let check = |body: &str| {
        let found =
            list_mistakes(&format!("{functions} void f() {{ {body} }}"));
        found.into_iter().map(|(n, _)| n).collect::<Vec<_>>()
    };
    for body in [
        "x = y + z + x;",
        "x += y;",
        "x = -y;",
        "t = x < y || x > y || x <= y || x >= y;",
    ] {
        assert_eq!(check(body), NO_NUMBERS, "{body}");
    }
    for (body, number) in [
        ("x = y - z;", 601),
        ("x -= y;", 601),
        ("t = x == y;", 601),
        ("x = x % y;", 601),
        ("x = ~x;", 601),
        ("x = x + 1;", 601),
        ("x = x / y;", 606),
    ] {
        assert_eq!(check(body), [number], "{body}");
    }
    assert_eq!(list_numbers("ball = ball + ball;"), [601]);
}
