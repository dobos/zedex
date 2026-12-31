//! Tests of the types of expressions.

use crate::checker::tests::{
    NO_NUMBERS, describe_types, list_mistakes, list_names, list_numbers,
};

/// Verify the types of all kinds of expressions.
#[test]
fn verify_expressions() {
    for (text, expected) in [
        ("a", "0 a: u8"),
        ("SIZE", "0 4: u8"),
        ("ONE", "0 1: u8"),
        ("'x'", "0 'x': char"),
        ("true", "0 true: bool"),
        ("300", "0 300: i16"),
        ("40000", "0 40000: u16"),
        ("-300", "0 -300: i16"),
        ("SIZE * 100", "0 400: i16"),
        ("&a", "0 & (one value): u8*; 1 a: u8"),
        ("*r", "0 * (one value): const u8; 1 r: const u8*"),
        ("*place", "0 * (one value): Ball; 1 place: Ball*"),
        ("ball.y", "0 .y: u16; 1 ball: Ball"),
        (
            "place->x",
            "0 .x: u8; 1 * (one value): Ball; 2 place: Ball*",
        ),
        ("still.y", "0 .y: const u16; 1 still: const Ball"),
        (
            "list[a]",
            "0 [ ]: u8; 1 list: u8[4]; 1 convert: u16; 2 a: u8",
        ),
        ("p[1]", "0 [ ]: u8; 1 p: u8*; 1 1: u16"),
        ("p[-1]", "0 [ ]: u8; 1 p: u8*; 1 -1: i16"),
        ("a = b", "0 =: u8; 1 a: u8; 1 b: u8"),
        ("w = b", "0 =: u16; 1 w: u16; 1 convert: u16; 2 b: u8"),
        ("w += 1", "0 +=: u16; 1 w: u16; 1 1: u16"),
        ("a <<= w", "0 <<=: u8; 1 a: u8; 1 w: u16"),
        ("p += a", "0 +=: u8*; 1 p: u8*; 1 convert: u16; 2 a: u8"),
        ("a++", "0 x++: u8; 1 a: u8"),
        ("get(5)", "0 call get: u8; 1 5: u8"),
        ("sizeof(ball)", "0 7: u8"),
        ("sizeof(ball.z)", "0 2: u8"),
        ("sizeof(place->next->y)", "0 2: u8"),
        ("sizeof(large)", "0 300: i16"),
        ("p = 5", "0 =: u8*; 1 p: u8*; 1 convert: u8*; 2 5: u16"),
        ("t ? a : 1", "0 ? :: u8; 1 t: bool; 1 a: u8; 1 1: u8"),
        (
            "t ? a : s",
            "0 ? :: i16; 1 t: bool; 1 convert: i16; 2 a: u8; 1 convert: \
             i16; 2 s: i8",
        ),
        (
            "t ? p : r",
            "0 ? :: const u8*; 1 t: bool; 1 convert: const u8*; 2 p: u8*; 1 \
             r: const u8*",
        ),
        ("true ? a : 1 / 0", "0 a: u8"),
        ("true ? 7 : w", "0 7: u16"),
        ("false && 1 / 0 > 1", "0 false: bool"),
        ("t && true", "0 &&: bool; 1 t: bool; 1 true: bool"),
    ] {
        assert_eq!(describe_types(text), expected, "{text}");
    }
}

/// Verify what is possible in statements without a message.
#[test]
fn verify_right_statements() {
    for body in [
        "run(); get(1); a = get(b);",
        "if (a != 0 && !t || c == 'x') { return; }",
        "p = &a; p = list; p = &list[2]; p = &ball.x; r = p; any = p;",
        "place = &ball; place = place->next; ball = *place; *place = still;",
        "p++; --p; c++; w--; r += w; r = r - 1; r = 1 + r;",
        "w = (u16)(p - &a); t = p == r && any != p && p < r;",
        "place->z[1] = 5; (*place).z[a] = a; t = TABLE[1] == 2;",
        "t = t & true | false ^ t; t &= t; t = t == t;",
        "a = 5; a = SIZE; a += 5; s = -5; w = 'A'; a = c; v = s; v = a;",
        "u8[3] m = {1, 2}; char[4] n = \"abc\"; Ball q = {1, 2, &ball, {3}};",
        "static const char* text = \"abc\"; const char* other = text + 1;",
    ] {
        assert_eq!(list_numbers(body), NO_NUMBERS, "{body}");
    }
}

/// Verify that each mistake gives a single message.
#[test]
fn verify_wrong_statements() {
    for (body, number) in [
        ("a = 1 - 0 / 0;", 407),
        ("if (a) {}", 601),
        ("while (p) {}", 601),
        ("do {} while (1);", 601),
        ("for (; a;) {}", 601),
        ("t = !a;", 601),
        ("t = a && t;", 601),
        ("t = t < t;", 601),
        ("a = t + 1;", 601),
        ("a = t ? p : 1;", 601),
        ("a = run();", 601),
        ("a = run() + 1;", 601),
        ("a = -p;", 601),
        ("t++;", 601),
        ("any++;", 601),
        ("*a = 1;", 601),
        ("a = *any;", 601),
        ("a[1] = 1;", 601),
        ("list[t] = 1;", 601),
        ("a.x = 1;", 601),
        ("place.x = 1;", 601),
        ("ball->x = 1;", 601),
        ("ball.q = 1;", 501),
        ("p = p * 2;", 601),
        ("p = p + p;", 601),
        ("w = (u16)(p - place);", 601),
        ("p = &5;", 601),
        ("p = &SIZE;", 601),
        ("p = &(a + b);", 601),
        ("list = p;", 601),
        ("ball = still + ball;", 601),
        ("return 1;", 601),
        ("a = 1.5;", 601),
        ("a = run;", 601),
        ("a = Ball;", 503),
        ("SIZE = 1;", 605),
        ("ONE++;", 605),
        ("*r = 1;", 605),
        ("still.x = 1;", 605),
        ("TABLE[0] = 1;", 605),
        ("a = 1 / 0;", 407),
        ("a = b / 0;", 407),
        ("a /= 0;", 407),
        ("a = b << 16;", 407),
        ("a = b << -1;", 407),
        ("a >>= 16;", 407),
        ("a = 300;", 408),
        ("a += 300;", 408),
        ("a = -1;", 408),
        ("w = 0x10000;", 408),
        ("w = b + 0x10000;", 604),
        ("u8[2] m = {1, 2, 3};", 602),
        ("char[3] m = \"abc\";", 602),
        ("Ball m = {1, 2, place, {1, 2, 3}};", 602),
        ("static u8 m = a;", 406),
    ] {
        assert_eq!(list_numbers(body), [number], "{body}");
    }
}

/// Verify what can be done with an `in` parameter.
#[test]
fn verify_inputs() {
    let check = |body: &str| {
        let source = format!(
            "struct S {{ u8 x; u8* p; }} void f(in S s, in u8* q, in u8 n) {{ \
             u8* p; u8 a; {body} }}"
        );
        list_mistakes(&source)
    };
    for body in [
        "a = s.x + n;",
        "*q = 1;",
        "*s.p = n;",
        "p = &q[1];",
        "p = q;",
    ] {
        assert_eq!(check(body), [], "{body}");
    }
    for body in ["s.x = 1;", "n++;", "q = p;", "s.p = p;", "p = &n;"] {
        assert_eq!(check(body), [(605, 1)], "{body}");
    }
}

/// Verify the warning about a constant index that is not in its array.
#[test]
fn verify_wrong_indexes() {
    for body in [
        "a = list[3]; a = list[0]; a = list[a]; a = large[299];",
        "p = &list[4]; p = &list[SIZE]; p = list + 9;",
        "p[9] = 1; p[-1] = 1;",
        "c = \"abc\"[3];",
        "a = ball.z[1]; p = &ball.z[2];",
        "a = sizeof(list[9]);",
    ] {
        assert_eq!(list_numbers(body), NO_NUMBERS, "{body}");
    }
    for body in [
        "a = list[4];",
        "a = list[SIZE];",
        "a = list[-1];",
        "list[1000] = 1;",
        "p = &list[5];",
        "p = &list[-1];",
        "p = &ball.z[2 * 2];",
        "a = *&list[5];",
        "p = &p[list[4]];",
        "c = \"abc\"[4];",
    ] {
        assert_eq!(list_numbers(body), [1007], "{body}");
    }
}

/// Verify casts between conditions and numbers: a number is true if it is not
/// 0, also if its lower 8 bits are, and true is 1.
#[test]
fn verify_condition_casts() {
    let source = "const u8 A = (u8)true; const u8 B = (u8)(bool)256; \
                  const i16 C = (i16)(bool)-5; const u8 D = (u8)(bool)0; \
                  u8 a; bool t; void f() { a = (u8)t; t = (bool)a; }";
    let names = list_names(source);
    for name in ["u8 A = 1", "u8 B = 1", "i16 C = 1", "u8 D = 0"] {
        assert!(
            names.contains(&format!("const {name}")),
            "{name}: {names:?}"
        );
    }
    assert_eq!(list_numbers("a = t;"), [603]);
    assert_eq!(list_numbers("t = a;"), [603]);
}
