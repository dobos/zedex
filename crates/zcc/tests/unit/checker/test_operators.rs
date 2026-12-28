//! Tests of the types of calculations.

use crate::checker::tests::{describe_types, list_mistakes, list_numbers};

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
    ] {
        for text in [format!("{left} + {right}"), format!("{right} + {left}")] {
            let found = describe_types(&text);
            let known = found.split(';').next().unwrap();
            assert_eq!(known, format!("0 +: {expected}"), "{text}");
        }
    }
    assert_eq!(list_numbers("v = a - 1000; w = w - 1000;"), []);
    for body in ["w = w + s;", "w = w + v;", "t = w < s;", "w = w + -1;"] {
        assert_eq!(list_numbers(body), [604], "{body}");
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
        assert_eq!(list_numbers(body), [], "{body}");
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
        "t = a + 1 > b;",
        "t = a - b == 0;",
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
    assert_eq!(list_numbers("w = w + a;"), []);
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
    assert_eq!(check("w = w + s;"), [(604, 2)]);
    let before = "u16 w; u8 a; void f() { w = a + a; }\n#pragma wide on\n\
                  void g() { i16 v = a + a; }";
    assert_eq!(list_mistakes(before), [(1002, 1)]);
}
