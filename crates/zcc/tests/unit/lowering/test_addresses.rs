//! Tests of addresses.

use crate::lowering::tests::translate_text;

/// What all tests here can use.
const VARIABLES: &str = "u8 g; u8[4] a; u16[2][3] t; u16 h; u8*[2] q; \
    u8[16][16] s; u8[30][10] l; u8[4][1] o;\n";

/// List the steps of a function.
///
/// # Arguments
/// * `body` - Its statements. They can use `i`, `k`, `p` and `w`, and all of
///   `VARIABLES`.
///
/// # Returns
/// The steps with a semicolon between them, without the last `return`.
fn list_steps(body: &str) -> String {
    let source =
        format!("{VARIABLES} void f(u8 i, i8 k, u8* p, u16* w) {{ {body} }}");
    let functions = translate_text(&source);
    let text = functions[0].as_ref().unwrap().to_string();
    let (_, steps) = text.split_once("start:\n").unwrap();
    let steps = steps.lines().map(|line| {
        let step = line.split("  line ").next();
        step.unwrap_or_default().trim()
    });
    let steps = steps.collect::<Vec<_>>().join("; ");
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

/// Verify how elements are found.
#[test]
fn verify_elements() {
    verify_steps(&[
        ("g = 1;", "store u8 1 at &g"),
        ("i = g;", "i = load u8 at &g"),
        ("i = a[3];", "i = load u8 at &a + 3"),
        ("t[1][2] = 5;", "store u16 5 at &t + 10"),
        ("i = a[i];", "t1 = (u16)i; t2 = &a + t1; i = load u8 at t2"),
        // Both indexes are multiplied by the size of what they count.
        (
            "t[i][1] = 5;",
            "t1 = i * 6; t2 = (u16)t1; t3 = &t + 2 + t2; store u16 5 at t3",
        ),
        // An index can have a sign.
        ("i = p[k];", "t1 = (i16)k; t2 = p + t1; i = load u8 at t2"),
        ("i = p[0];", "i = load u8 at p"),
        ("i = p[-1];", "t1 = p - 1; i = load u8 at t1"),
        ("w[3] = 1;", "t1 = w + 6; store u16 1 at t1"),
    ]);
}

/// Verify that distances in small arrays are calculated with 8 bits.
#[test]
fn verify_small_arrays() {
    verify_steps(&[
        (
            "i = s[i][i];",
            "t1 = i * 16; t2 = t1 + i; t3 = (u16)t2; t4 = &s + t3; \
             i = load u8 at t4",
        ),
        // With a sign, a part can be larger than the whole distance. So the
        // constant stays in it.
        (
            "t[1][k] = 5;",
            "t1 = k * 2; t2 = t1 + 6; t3 = (u16)t2; t4 = &t + t3; \
             store u16 5 at t4",
        ),
        (
            "t[h][0] = 5;",
            "t1 = load u16 at &h; t2 = (u8)t1; t3 = t2 * 6; t4 = (u16)t3; \
             t5 = &t + t4; store u16 5 at t5",
        ),
        // The address behind the last element of 256 needs more bits.
        (
            "p = &s[i][0];",
            "t1 = (u16)i; t2 = t1 * 16; t3 = &s + t2; p = t3",
        ),
        // So do 300 elements.
        (
            "i = l[i][0];",
            "t1 = (u16)i; t2 = t1 * 10; t3 = &l + t2; i = load u8 at t3",
        ),
        // The first index is saved before the second one changes it.
        (
            "i = o[i][i = 0];",
            "t1 = i; i = 0; t2 = t1 + i; t3 = (u16)t2; t4 = &o + t3; \
             i = load u8 at t4",
        ),
    ]);
}

/// Verify arrays as parameters: only their address is there.
#[test]
fn verify_array_parameters() {
    let source = "u8 f(u16[2][3] a, u8 i) { u16* p = a[1]; a[i][0] = 1; \
        return sizeof(a); }";
    let functions = translate_text(source);
    let text = functions[0].as_ref().unwrap().to_string();
    let expected = "\
u8 f(u16 a, u8 i)
  variables: u16 p, u16 t1, u8 t2, u16 t3, u16 t4
start:
  t1 = a + 6                              line 1
  p = t1
  t2 = i * 6
  t3 = (u16)t2
  t4 = a + t3
  store u16 1 at t4
  return 12
";
    assert_eq!(text, expected);
}

/// Verify calculations with pointers: they count elements, not bytes.
#[test]
fn verify_pointers() {
    verify_steps(&[
        ("p = &a[1];", "p = &a + 1"),
        ("p = a;", "p = &a"),
        ("p = (u8*)0x4000;", "p = 16384"),
        ("w = (u16*)0x4000 + 2;", "w = 16388"),
        ("w++;", "w = w + 2"),
        ("w -= 3;", "w = w - 6"),
        ("w = 2 + w;", "w = w + 4"),
        ("w += i;", "t1 = (u16)i; t2 = t1 * 2; w = w + t2"),
        ("i = *p++;", "t1 = p; p = p + 1; i = load u8 at t1"),
        ("*++p = 2;", "p = p + 1; store u8 2 at p"),
        // A distance is also counted in elements.
        (
            "h = (u16)(p - a);",
            "t1 = p - &a; t2 = (u16)t1; store u16 t2 at &h",
        ),
        (
            "h = (u16)(w - &h);",
            "t1 = w - &h; t2 = t1 >> 1; t3 = (u16)t2; store u16 t3 at &h",
        ),
        ("bool c = p == a;", "c = p == &a"),
        ("q[1] = p;", "store u16 p at &q + 2"),
        ("i = *q[1];", "t1 = load u16 at &q + 2; i = load u8 at t1"),
    ]);
}

/// Verify that an address is calculated once and at the right time.
#[test]
fn verify_order() {
    verify_steps(&[
        (
            "a[i++] += 2;",
            "t1 = i; i = i + 1; t2 = (u16)t1; t3 = &a + t2; \
             t4 = load u8 at t3; t5 = t4 + 2; store u8 t5 at t3",
        ),
        ("g++;", "t1 = load u8 at &g; t2 = t1 + 1; store u8 t2 at &g"),
        (
            "i = g++;",
            "t1 = load u8 at &g; t2 = t1 + 1; store u8 t2 at &g; i = t1",
        ),
        // The left side is finished before the right one changes p.
        (
            "*p = *(p = a);",
            "t1 = p; p = &a; t2 = load u8 at p; store u8 t2 at t1",
        ),
        (
            "i = p[*(p = a)];",
            "t1 = p; p = &a; t2 = load u8 at p; t3 = (u16)t2; \
             t4 = t1 + t3; i = load u8 at t4",
        ),
        // Memory is read at once, since the right side can change it.
        (
            "i = g + (g = 1);",
            "t1 = load u8 at &g; store u8 1 at &g; i = t1 + 1",
        ),
    ]);
}

/// Verify which variables are in memory.
#[test]
fn verify_memory() {
    let source = "void f(u8 a, u8 b) { u8* p = &a; { u8 c = b; b = c; } \
        u8 d; p = &d; u8[3] c; c[0] = *p; static u8 e; e = b; }";
    let functions = translate_text(source);
    let expected = "\
void f(u8 a, u8 b)
  variables: u16 p, u8 c, u8 t1
  bytes in memory: a (1), d (1), c.2 (3)
start:
  store u8 a at &a                        line 1
  p = &a
  c = b
  b = c
  p = &d
  t1 = load u8 at p
  store u8 t1 at &c.2
  store u8 b at &f.e
  return
";
    assert_eq!(functions[0].as_ref().unwrap().to_string(), expected);
}
