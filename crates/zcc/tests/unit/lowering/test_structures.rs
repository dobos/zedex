//! Tests of structs, and of start values with several parts.

use crate::lowering::tests::translate_file;

/// What all tests here can use. A `B` has 8 bytes.
const DECLARATIONS: &str = "struct A { u8 x; u16 y; } struct B { A a; \
    u8[4] c; u8 d; } B b; B[3] l; A[200] m; A n;\n";

/// List the steps of a function.
///
/// # Arguments
/// * `body` - Its statements. They can use `i`, `k`, `p` and what is in
///   `DECLARATIONS`.
///
/// # Returns
/// The data that the function adds and its steps, with a semicolon between
/// them, without the last `return`.
fn list_steps(body: &str) -> String {
    let source =
        format!("{DECLARATIONS} void f(u8 i, i8 k, B* p) {{ {body} }}");
    let program = translate_file(&source);
    let data = program.data[4..].iter();
    let mut lines: Vec<String> = data
        .map(|data| data.as_ref().unwrap().to_string())
        .collect();
    let text = program.functions[0].as_ref().unwrap().to_string();
    let (_, steps) = text.split_once("start:\n").unwrap();
    lines.extend(steps.lines().map(|line| {
        let step = line.split("  line ").next();
        step.unwrap_or_default().trim().to_string()
    }));
    let steps = lines.join("; ");
    steps.strip_suffix("; return").unwrap().to_string()
}

/// Verify a number of steps.
///
/// # Arguments
/// * `cases` - Statements, and the steps that they need.
fn verify_steps(cases: &[(&str, &str)]) {
    for (body, expected) in cases {
        assert_eq!(list_steps(body), *expected, "{body}");
    }
}

/// Verify how fields are found.
#[test]
fn verify_fields() {
    verify_steps(&[
        ("b.a.x = 1;", "store u8 1 at &b"),
        ("b.a.y = 1;", "store u16 1 at &b + 1"),
        ("i = b.c[2];", "i = load u8 at &b + 5"),
        ("p->d = i;", "t1 = p + 7; store u8 i at t1"),
        (
            "i = l[i].d;",
            "t1 = i * 8; t2 = (u16)t1; t3 = &l + 7 + t2; i = load u8 at t3",
        ),
        // With a sign, the constant stays in the distance.
        (
            "l[k].d = 1;",
            "t1 = k * 8; t2 = t1 + 7; t3 = (u16)t2; t4 = &l + t3; \
             store u8 1 at t4",
        ),
        // The array has 600 bytes, so 8 bits are not enough.
        (
            "i = m[i].x;",
            "t1 = (u16)i; t2 = t1 * 3; t3 = &m + t2; i = load u8 at t3",
        ),
        ("A* q = &p->a; q++;", "q = p; q = q + 3"),
    ]);
}

/// Verify copies of whole structs.
#[test]
fn verify_copies() {
    verify_steps(&[
        ("b = l[1];", "copy 8 bytes from &l + 8 to &b"),
        ("*p = b;", "copy 8 bytes from &b to p"),
        ("B c = *p;", "copy 8 bytes from p to &c"),
        (
            "b = l[2] = *p;",
            "copy 8 bytes from p to &l + 16; \
             copy 8 bytes from &l + 16 to &b",
        ),
        (
            "i = (b = *p).d;",
            "copy 8 bytes from p to &b; i = load u8 at &b + 7",
        ),
        // The target is found before the right side changes p.
        (
            "*p = *(p = &b);",
            "t1 = p; p = &b; copy 8 bytes from p to t1",
        ),
        (
            "n = i > k ? b.a : p->a;",
            "t2 = (i16)i; t3 = (i16)k; if t2 > t3 go to then, else else; \
             then:; t1 = &b; go to end; else:; t1 = p; go to end; end:; \
             copy 3 bytes from t1 to &n",
        ),
    ]);
}

/// Verify start values in functions: what is known is data.
#[test]
fn verify_start_values() {
    verify_steps(&[
        (
            "u8[4] a = { 1, 2 };",
            "constant value.1, 4 bytes: u8 1, 2, 2 zeros; \
             copy 4 bytes from &value.1 to &a",
        ),
        ("u8[4] a = { 0 };", "clear 4 bytes at &a"),
        (
            "char[4] a = \"ab\";",
            "constant value.1, 4 bytes: \"ab\", 2 zeros; \
             copy 4 bytes from &value.1 to &a",
        ),
        // It never changes, so no copy is needed.
        (
            "const u8[2] a = { 1, 2 }; i = a[1];",
            "constant f.a, 2 bytes: u8 1, 2; i = load u8 at &f.a + 1",
        ),
        ("const A a = { 1 };", "constant f.a, 3 bytes: u8 1, 2 zeros"),
        // Something is calculated.
        (
            "u8[4] a = { i, 5 };",
            "store u8 i at &a; store u8 5 at &a + 1; clear 2 bytes at &a + 2",
        ),
        (
            "B a = { { i }, { 7, i } };",
            "store u8 i at &a; clear 2 bytes at &a + 1; \
             store u8 7 at &a + 3; store u8 i at &a + 4; \
             clear 2 bytes at &a + 5; clear 1 byte at &a + 7",
        ),
        (
            "B a = { n, { 1 }, i };",
            "constant value.1, 4 bytes: u8 1, 3 zeros; \
             copy 3 bytes from &n to &a; \
             copy 4 bytes from &value.1 to &a + 3; store u8 i at &a + 7",
        ),
        (
            "const u8[2] a = { i };",
            "store u8 i at &a; clear 1 byte at &a + 1",
        ),
    ]);
}

/// Verify start values of structs outside of functions.
#[test]
fn verify_data() {
    let source = "struct A { u8 x; u16 y; } struct B { A a; u8[4] c; u8 d; } \
        B[2] b = { { { 1, 2 }, { 3 }, 4 }, { { 5 } } };";
    let program = translate_file(source);
    let text = program.data[0].as_ref().unwrap().to_string();
    let expected = "variable b, 16 bytes: u8 1, u16 2, u8 3, 3 zeros, \
                    u8 4, 5, 7 zeros";
    assert_eq!(text, expected);
}

/// Verify that all parts of a list are read before the first is stored.
#[test]
fn verify_list_assignments() {
    verify_steps(&[
        (
            "n = { (u8)n.y, n.x };",
            "t1 = load u16 at &n + 1; t2 = (u8)t1; t3 = load u8 at &n; \
             t4 = (u16)t3; store u8 t2 at &n; store u16 t4 at &n + 1",
        ),
        // A variable that a later part changes is saved.
        (
            "n = { i, i++ };",
            "t1 = i; t2 = i; i = i + 1; t3 = (u16)t2; store u8 t1 at &n; \
             store u16 t3 at &n + 1",
        ),
        ("n = { i };", "store u8 i at &n; clear 2 bytes at &n + 1"),
        // With a struct in it, the whole is put together elsewhere.
        (
            "b = { n, { i } };",
            "copy 3 bytes from &n to &t1; store u8 i at &t1 + 3; \
             clear 3 bytes at &t1 + 4; clear 1 byte at &t1 + 7; \
             copy 8 bytes from &t1 to &b",
        ),
        (
            "n = { 1, 2 };",
            "constant value.1, 3 bytes: u8 1, u16 2; \
             copy 3 bytes from &value.1 to &n",
        ),
    ]);
}
