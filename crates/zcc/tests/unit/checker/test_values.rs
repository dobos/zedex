//! Tests of constants.

use crate::checker::tests::{list_mistakes, list_names};

/// Names for all calculations here.
const NAMES: &str = "const u8 SIZE = 4; enum { ZERO, ONE, NINE = 9, TEN } \
                     Ball ball; Ball*[2] balls; extern u8[] open; struct \
                     Ball { u8 x; u16[3] steps; Ball* next; }";

/// Verify the values of constants.
#[test]
fn verify_values() {
    for (value, expected) in [
        ("SIZE * 2 + TEN", "u16 A = 18"),
        ("(u16)(ONE == 1 && ZERO == 0)", "u16 A = 1"),
        ("SIZE > 3 ? 7 : 1 / 0", "u16 A = 7"),
        ("SIZE < 3 ? 1 / 0 : 8", "u16 A = 8"),
        ("(u8)~0x0F", "u16 A = 240"),
        ("(i8)200 + 60", "u16 A = 4"),
        ("(i16)0xFFFF + 2", "u16 A = 1"),
        ("(u16)-1", "u16 A = 65535"),
        ("(u16)(bool)5", "u16 A = 1"),
        ("(char)321", "u16 A = 65"),
        ("'A' + 1", "u16 A = 66"),
        ("(u8)200 + 100", "u16 A = 300"),
        ("true || 1 / 0 > 1 ? 3 : 4", "u16 A = 3"),
        ("true ? 55440 : -80", "u16 A = 55440"),
        ("200 * 300 - 200 * 299", "u16 A = 200"),
        ("sizeof(Ball)", "u16 A = 9"),
        ("sizeof(ball)", "u16 A = 9"),
        ("sizeof(ball.steps)", "u16 A = 6"),
        ("sizeof(ball.steps[0])", "u16 A = 2"),
        ("sizeof(ball.next->next->steps)", "u16 A = 6"),
        ("sizeof(*ball.next)", "u16 A = 9"),
        ("sizeof(balls)", "u16 A = 4"),
        ("sizeof(*balls[1])", "u16 A = 9"),
        ("sizeof(open[5])", "u16 A = 1"),
        ("sizeof(SIZE)", "u16 A = 1"),
        ("sizeof(\"abc\")", "u16 A = 4"),
        ("sizeof(u16[SIZE])", "u16 A = 8"),
    ] {
        let names = list_names(&format!("const u16 A = {value}; {NAMES}"));
        assert_eq!(names[0], format!("const {expected}"), "{value}");
    }
    let names = list_names("const bool A = 2 > 1; const char B = 'x';");
    assert_eq!(names, ["const bool A = true", "const char B = 'x'"]);
    let names = list_names("enum { A = 5, B, C = A * 2, D, E = -3, F, }");
    let expected = ["A = 5", "B = 6", "C = 10", "D = 11", "E = -3", "F = -2"];
    assert_eq!(names, expected.map(|text| format!("enum {text}")));
}

/// Verify what is no constant, and that one mistake gives one message.
#[test]
fn verify_wrong_values() {
    for (value, number) in [
        ("a", 406),
        ("(u16)SIZE + a", 406),
        ("T[0]", 406),
        ("e", 406),
        ("f", 503),
        ("f()", 406),
        ("(u16)&a", 406),
        ("&a", 603),
        ("1.5", 601),
        ("\"a\"", 603),
        ("true", 603),
        ("a = 1", 406),
        ("sizeof(1 + 1)", 406),
        ("1 / ZERO", 407),
        ("SIZE - 5", 408),
        ("0x10000", 408),
        ("missing", 501),
        ("true ? 1 : missing", 501),
        ("sizeof(missing)", 501),
        ("sizeof(ball.missing)", 501),
        ("sizeof(Missing*)", 501),
        ("(Missing)1", 501),
        ("Ball", 503),
        ("sizeof(f)", 503),
        ("sizeof(ONE)", 503),
        ("sizeof(ball[0])", 601),
        ("sizeof(ball->x)", 601),
        ("sizeof(a.x)", 601),
        ("sizeof(*a)", 601),
        ("(Ball)1", 601),
        ("sizeof(open)", 602),
    ] {
        let source = format!(
            "u8 a; const u8[2] T = {{1, 2}}; extern const u8 e; u8 f() \
             {{ a = 1; return a; }} {NAMES}\nconst u16 A = {value};\n\
             const u16 B = A; u8[A] c;"
        );
        assert_eq!(list_mistakes(&source), [(number, 2)], "{value}");
    }
    assert_eq!(list_mistakes("enum { A = 0xFFFF, B, C }"), [(408, 1)]);
}

/// Verify which values each type can have.
#[test]
fn verify_ranges() {
    for (name, least, largest) in [
        ("u8", 0, 255),
        ("i8", -128, 127),
        ("u16", 0, 65535),
        ("i16", -32768, 32767),
    ] {
        for (value, is_right) in [
            (least, true),
            (largest, true),
            (least - 1, false),
            (largest + 1, false),
        ] {
            let source = format!("const {name} A = {value};");
            let found = list_mistakes(&source);
            assert_eq!(found.is_empty(), is_right, "{source}");
        }
    }
}

/// Verify what needs a start value, and what cannot have one.
#[test]
fn verify_start_values() {
    for source in [
        "const u8 A;",
        "const u8[2] A;",
        "u8* const A;",
        "typedef const u8 T; T A;",
        "extern u8 A = 1;",
        "void f() { const u8 A; }",
    ] {
        assert_eq!(list_mistakes(source), [(409, 1)], "{source}");
    }
    let right = "extern const u8 A; const u8* B; u8 C; \
                 void f(const u8 a) { static u8 b; }";
    assert_eq!(list_mistakes(right), []);
}
