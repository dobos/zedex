//! Tests of conversions, silent ones and casts.

use crate::checker::tests::{
    NO_NUMBERS, describe_types, list_mistakes, list_numbers,
};

/// The variables of each type, as in the tests of expressions.
const VARIABLES: [(&str, &str); 6] = [
    ("u8", "a"),
    ("i8", "s"),
    ("u16", "w"),
    ("i16", "v"),
    ("char", "c"),
    ("bool", "t"),
];

/// Verify which types become another one silently: those whose values all fit.
/// With a cast, all do.
#[test]
fn verify_numbers() {
    let silent = [
        "u8 u16", "u8 i16", "i8 i16", "char u8", "char u16", "char i16",
    ];
    for (from, value) in VARIABLES {
        for (to, target) in VARIABLES {
            let is_silent =
                from == to || silent.contains(&&*format!("{from} {to}"));
            let found = list_numbers(&format!("{target} = {value};"));
            let expected: &[u16] = if is_silent { &[] } else { &[603] };
            assert_eq!(found, expected, "{from} to {to}");
            let found = list_numbers(&format!("{target} = ({to}){value};"));
            assert_eq!(found, NO_NUMBERS, "({to}) {from}");
        }
    }
}

/// Verify that the values of an `enum` also become characters, but nothing
/// that is calculated with them.
#[test]
fn verify_enum_values() {
    let check = |body: &str| {
        let source = format!(
            "enum {{ LEFT = 'o', FIRE = ' ', BIG = 300, LOW = -1 }} char c; \
             u8 a; i8 s; bool t; const u8 KEY = LEFT; const char FIRST = LEFT; \
             char[2] keys = {{ LEFT, FIRE }}; extern void print(char c); \
             char get() {{ return FIRE; }} void f() {{ {body} }}"
        );
        let found = list_mistakes(&source).into_iter();
        found.map(|(number, _)| number).collect::<Vec<_>>()
    };
    for body in [
        "c = LEFT; a = LEFT; c = (LEFT);",
        "print(FIRE);",
        "t = c == LEFT; t = LEFT < c;",
        "c = t ? LEFT : FIRE; a = t ? LEFT : FIRE;",
        "c = t ? LEFT : 'x'; c = t ? c : FIRE; c = true ? LEFT : FIRE;",
        "switch (c) { case LEFT, FIRE: break; case 'x': goto case LEFT; \
         default: break; }",
        "switch (c) { case FIRST: break; default: break; }",
    ] {
        assert_eq!(check(body), NO_NUMBERS, "{body}");
    }
    for (body, number) in [
        ("c = LEFT + 1;", 603),
        ("c = -LOW;", 603),
        ("c = KEY;", 603),
        ("c = t ? LEFT : 65;", 603),
        ("c = t ? LEFT : a;", 603),
        ("c = BIG;", 408),
        ("c = LOW;", 408),
        ("c = t ? c : BIG;", 408),
        ("c = t ? LEFT : BIG;", 603),
        ("switch (c) { case ' ', FIRE: break; default: break; }", 701),
        ("switch (c) { case BIG: break; default: break; }", 408),
    ] {
        assert_eq!(check(body), [number], "{body}");
    }
}

/// Verify conversions of constants: only the value counts.
#[test]
fn verify_constants() {
    for (body, number) in [
        ("a = 255;", 0),
        ("a = 256;", 408),
        ("s = 127;", 0),
        ("s = 128;", 408),
        ("s = SIZE;", 0),
        ("s = (u8)5;", 0),
        ("a = (u16)5;", 0),
        ("a = (u8)300;", 0),
        ("c = 65;", 603),
        ("c = (char)65;", 0),
        ("t = 1;", 603),
        ("c += 1; c -= 32; c += a; c -= 'a';", 0),
        ("c += 300;", 408),
        ("c += s;", 603),
        ("c *= 2;", 603),
        ("c = c + 1;", 603),
        ("a = t ? 1 : 2;", 0),
        ("s = t ? 1 : -2;", 0),
        ("s = t ? 1 : 200;", 603),
    ] {
        let expected = if number == 0 { vec![] } else { vec![number] };
        assert_eq!(list_numbers(body), expected, "{body}");
    }
}

/// Verify conversions of addresses.
#[test]
fn verify_addresses() {
    for (body, number) in [
        ("p = r;", 603),
        ("p = (u8*)r;", 0),
        ("p = any;", 603),
        ("p = (u8*)any;", 0),
        ("p = place;", 603),
        ("p = (u8*)place;", 0),
        ("p = 0; p = 0x4000; r = 65535; any = 0x00FA;", 0),
        ("p = SIZE; p = t ? p : 0; place = 0x5B00;", 0),
        ("t = p == 0 || 0x5800 > p || any != 0;", 0),
        ("p = 0x10000;", 408),
        ("p = -1;", 408),
        ("t = p == 0x10000;", 408),
        ("p = 'a';", 603),
        ("p = w;", 603),
        ("t = p == w;", 601),
        ("p = 1.5;", 601),
        ("p = (u8*)0;", 0),
        ("p = (u8*)w;", 0),
        ("p = (u8*)a;", 0),
        ("w = p;", 603),
        ("w = (u16)p;", 0),
        ("w = (u16)list;", 0),
        ("a = (u8)p;", 601),
        ("t = (bool)p;", 601),
        ("any = r;", 603),
        ("p = TABLE;", 603),
        ("r = TABLE;", 0),
        ("p = \"abc\";", 603),
        ("const char* m = \"abc\";", 0),
        ("p = ball;", 601),
        ("p = (u8*)ball;", 601),
        ("ball = (Ball)1;", 601),
        ("a = (u8)ball;", 601),
        ("(u8)a = 1;", 403),
    ] {
        let expected = if number == 0 { vec![] } else { vec![number] };
        assert_eq!(list_numbers(body), expected, "{body}");
    }
}

/// Verify that a cast is a part of its own and has the right values.
#[test]
fn verify_casts() {
    for (text, expected) in [
        ("(u8)300", "0 44: u8"),
        ("(i8)200", "0 -56: i8"),
        ("(u8)w", "0 convert: u8; 1 w: u16"),
        ("(u8)a", "0 convert: u8; 1 a: u8"),
        ("(const u8)a", "0 convert: u8; 1 a: u8"),
        ("(u16)p", "0 convert: u16; 1 p: u8*"),
    ] {
        assert_eq!(describe_types(text), expected, "{text}");
    }
}

/// Verify conversions between numbers and a struct of a library.
#[test]
fn verify_structures() {
    let check = |body: &str| {
        let source = format!(
            "struct n {{ u8[5] b; }} n x, y; u8 a; u16 w; i8 s; i16 v; n \
             convert_u16_to_n(u16 a1) {{ return x; }} u16 \
             convert_n_to_u16(in n a1) {{ return w; }} n add_n(in n p, in n q) \
             {{ return p; }}\nvoid f() {{ {body} }}\nconst n HALF = 0.5; n[2] \
             both = {{ 1, -2.5 }};"
        );
        let found = list_mistakes(&source).into_iter();
        found.map(|(number, _)| number).collect::<Vec<_>>()
    };
    for (body, number) in [
        ("x = w;", 0),
        ("x = a;", 0),
        ("x = 5;", 0),
        ("x = -5;", 0),
        ("x = 1.5;", 0),
        ("x = -1.5;", 0),
        ("x += 1.5;", 0),
        ("x += a;", 0),
        ("x = x + 1.5 + a;", 0),
        ("x = s;", 601),
        ("x = v;", 601),
        ("w = x;", 603),
        ("w = (u16)x;", 0),
        ("a = (u8)x;", 0),
        ("s = (i8)x;", 601),
        ("x = 1.5 + 2;", 601),
        ("x = a + a;", 1002),
        ("x = w + a * a;", 1002),
    ] {
        let expected = if number == 0 { vec![] } else { vec![number] };
        assert_eq!(check(body), expected, "{body}");
    }
}
