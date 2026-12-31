//! Tests of the types of calculations.

use crate::checker::tests::{
    NO_NUMBERS, describe_types, list_mistakes, list_numbers,
};

/// Verify the type of a calculation with two types.
#[test]
fn verify_common_types() {
    for (left, right, expected) in [
        ("a", "b", "u8"),
        ("a", "s", "i16"),
        ("a", "w", "u16"),
        ("a", "v", "i16"),
        ("a", "c", "u8"),
        ("c", "c", "u8"),
        ("s", "s", "i8"),
        ("s", "v", "i16"),
        ("w", "w", "u16"),
        ("v", "v", "i16"),
        ("a", "255", "u8"),
        ("a", "256", "i16"),
        ("a", "32767", "i16"),
        ("a", "32768", "u16"),
        ("a", "-1", "i16"),
        ("s", "127", "i8"),
        ("s", "128", "i16"),
        ("s", "-1", "i8"),
        ("w", "1", "u16"),
        ("v", "300", "i16"),
        ("v", "SIZE", "i16"),
        ("a", "(u16)1", "u16"),
        ("s", "(u8)1", "i16"),
        ("w", "s", "u16"),
        ("w", "v", "u16"),
        ("w", "-1", "u16"),
        ("s", "40000", "u16"),
        ("v", "40000", "u16"),
    ] {
        for text in [format!("{left} + {right}"), format!("{right} + {left}")] {
            let found = describe_types(&text);
            let known = found.split(';').next().unwrap();
            assert_eq!(known, format!("0 +: {expected}"), "{text}");
        }
    }
    assert_eq!(list_numbers("v = a - 1000; w = w - 1000;"), NO_NUMBERS);
    let body = "w = w + s; t = w < v; w = t ? w : s; w += s; w -= v; w *= -1;";
    assert_eq!(list_numbers(body), NO_NUMBERS);
    for body in ["w = w + 0x10000;", "w = w - 40000 * 2;", "w = b + -40000;"] {
        assert_eq!(list_numbers(body), [604], "{body}");
    }
    for body in ["v = w + s;", "v += w;", "a += s;"] {
        assert_eq!(list_numbers(body), [603], "{body}");
    }
}

/// Verify that the warning about lost bits comes where C would have another
/// result, and only there.
#[test]
fn verify_lost_bits() {
    for body in [
        "a = a + b;",
        "a = a * b - 1;",
        "a = (a + b) << 1 | 1;",
        "a = ~a;",
        "a = -a;",
        "a += b;",
        "w = (u16)a + b;",
        "w = (u8)(a + b);",
        "w = (a & 7) + 1;",
        "w = (a & 15) * (b & 15);",
        "w = (a & 0x38) << 2;",
        "w = a / 2 + b / 3;",
        "w = a % 10 * 20;",
        "w = a >> 4 << 4;",
        "w = (a + b) & 7;",
        "w = a & b | a ^ b;",
        "t = (u8)(a + b) > 5;",
        "t = a > 5;",
        "a = (u8)(a + b) / 2;",
        "a = list[a + 1];",
        "get(a + b);",
        "s = -s;",
        "w += a;",
        "w = t ? a : b;",
        "w = a++;",
    ] {
        assert_eq!(list_numbers(body), NO_NUMBERS, "{body}");
    }
    for body in [
        "w = a + b;",
        "w = a - 1;",
        "w = a << 1;",
        "w = a << b;",
        "w = ~a;",
        "v = -s;",
        "v = -a;",
        "w = (u16)(a + b);",
        "w = w + a * b;",
        "w += a + b;",
        "w = (a + b) | 1;",
        "a = (a + b) / 2;",
        "a = (a + b) % 10;",
        "a = (a + b) >> 1;",
        "a /= b + 1;",
        "t = (bool)(a + b);",
        "a = large[a + b];",
        "a = p[a + b];",
        "a = *(p + (a + b));",
        "w = t ? a + b : 1;",
        "v = s / -1 * 2;",
    ] {
        assert_eq!(list_numbers(body), [1002], "{body}");
    }
}

/// Verify the same for comparisons. This warning is off by default.
#[test]
fn verify_lost_comparisons() {
    let check = |body: &str| {
        let source = format!(
            "#pragma warning(C1006, on)\nu8 a, b; u16 w; bool t; \
             void f() {{\n{body}\n}}"
        );
        list_mistakes(&source)
    };
    for body in [
        "t = a + 1 > b;",
        "t = a - b == 0;",
        "t = w < a + b;",
        "t = a != -b;",
        "switch (a + b) { default: break; }",
    ] {
        assert_eq!(check(body), [(1006, 3)], "{body}");
        assert_eq!(list_numbers(body), NO_NUMBERS, "{body}");
    }
    assert_eq!(check("t = (u8)(a + b) > 5;"), []);
    assert_eq!(check("t = (a & 7) + 1 > b;"), []);
    // What is calculated in it still counts as such.
    assert_eq!(check("t = (a + b) / 2 > 5;"), [(1002, 3)]);
}

/// Verify that a constant with a name counts with its declared type, and
/// numbers and values of an `enum` with their value.
#[test]
fn verify_constant_types() {
    for (text, expected) in [
        ("a + WIDE", "u16"),
        ("a + SIZE", "u8"),
        ("a + ONE", "u8"),
        ("a + 5", "u8"),
        ("s + SIZE", "i16"),
        ("s + ONE", "i8"),
        ("a + (ONE + 1)", "u8"),
    ] {
        let found = describe_types(text);
        let start = format!("0 +: {expected};");
        assert!(found.starts_with(&start), "{text}: {found}");
    }
    let source =
        "u16 w; u8 a; void f() { const u16 LOCAL = 5; a = a + LOCAL; }";
    assert_eq!(list_mistakes(source), [(603, 1)]);
    // If the value is known, only it has to fit.
    let source = "const u16 WIDE = 5; const u16 LARGE = 300; u8 a; u8* p; \
                  void f() { a = WIDE; a += WIDE; p = LARGE; a <<= WIDE; }";
    assert_eq!(list_mistakes(source), []);
    let source = "const u16 WIDE = 5; const u16 LARGE = 300; u8 a;\n\
                  void f() {\na = a + WIDE;\na = LARGE; }";
    assert_eq!(list_mistakes(source), [(603, 3), (408, 4)]);
}

/// Verify the warning about widened operands. It is off by default.
#[test]
fn verify_wide_operands() {
    let check = |body: &str| {
        let source = format!(
            "#pragma warning(C1003, on)\nu8 a; i8 s; u16 w; i16 v; \
             void f() {{\n{body}\n}}"
        );
        list_mistakes(&source)
    };
    for body in ["w = w + a;", "v = a + 300;", "s = (i8)(s + a);"] {
        let count = if body.contains("s + a") { 2 } else { 1 };
        assert_eq!(check(body), vec![(1003, 3); count], "{body}");
    }
    for body in ["w = a;", "w = w + (u16)a;", "w += a;", "w = w + 1;"] {
        assert_eq!(check(body), [], "{body}");
    }
    assert_eq!(list_numbers("w = w + a;"), NO_NUMBERS);
}

/// Verify the warning about comparisons with and without a sign. It is off by
/// default.
#[test]
fn verify_mixed_signs() {
    let check = |body: &str, pragma: &str| {
        let source = format!(
            "#pragma warning(C1004, on)\n{pragma}\nu8 a; i8 s; u16 w; i16 v; \
             bool t; void f() {{\n{body}\n}}"
        );
        list_mistakes(&source)
    };
    for body in ["t = w > s;", "t = v == w;", "t = w > -1;", "t = v < 40000;"] {
        assert_eq!(check(body, ""), [(1004, 4)], "{body}");
        assert_eq!(check(body, "#pragma wide on"), [(1004, 4)], "{body}");
        assert_eq!(list_numbers(body), NO_NUMBERS, "{body}");
    }
    for body in [
        "t = w > a;",
        "t = w > 5;",
        "t = w > (s & 7);",
        "t = w > (u16)s;",
        "t = (i16)w > s;",
        "t = a > s;",
        "t = v > s;",
        "w = w + s;",
    ] {
        assert_eq!(check(body, ""), [], "{body}");
    }
}

/// Verify `#pragma wide on`: 16 bits for each calculation behind it.
#[test]
fn verify_widened_files() {
    let check = |body: &str| {
        list_mistakes(&format!(
            "#pragma wide on\nu8 a, b; i8 s; u16 w; i16 v; bool t; \
             void f() {{ {body} }}"
        ))
    };
    for body in [
        "v = a + b;",
        "v = a - s;",
        "v = -s;",
        "a = (u8)(a + b);",
        "a += b;",
        "t = a + b > 255;",
        "w = w + a;",
        "a = (u8)((a + b) / 2);",
        "v = a << 1;",
        "a = b;",
    ] {
        assert_eq!(check(body), [], "{body}");
    }
    assert_eq!(check("a = a + b;"), [(603, 2)]);
    assert_eq!(check("w = w + s;"), []);
    let before = "u16 w; u8 a; void f() { w = a + a; }\n#pragma wide on\n\
                  void g() { i16 v = a + a; }";
    assert_eq!(list_mistakes(before), [(1002, 1)]);
}
