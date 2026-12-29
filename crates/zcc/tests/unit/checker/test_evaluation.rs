//! Tests of constant functions and of stored values.

use crate::checker::Checker;
use crate::checker::tests::{build_program, list_mistakes, list_names};

/// Verify what constant functions return.
#[test]
fn verify_functions() {
    let functions = "u8 mix(u8 ink, u8 paper) { return paper << 3 | ink; } u8 \
         add(u8 x, u8 y) { return x + y; } u16 wide(u8 x) { return \
         (u16)x * 2 ; } i8 invert(i8 x) { return -x; } bool is_big(u16 \
         x) { return x > LIMIT; } const u16 LIMIT = wide(100); u16 \
         multiply(u8 n) { return n < 2 ? 1 : n * multiply(n - 1); } \
         char next(char x) { return (char)(x + 1); } u16 mixed(u16 x, \
         i8 y) { return x + y; } u8 less(u16 x, i8 y) { return x < y ? \
         1 : 0; } inline u8 divide(u8 x, u8 y) { return y != 0 && x / \
         y > 1 ? 1 : 0; }";
    for (value, expected) in [
        ("mix(1, 6)", 49),
        ("(u16)mix(1, 6) + 300", 349),
        ("add(200, 100)", 44),
        ("add(add(1, 2), add(3, 4))", 10),
        ("wide(200)", 400),
        ("(u16)invert(-128)", 65408),
        ("is_big(200) ? 1 : 2", 2),
        ("is_big(201) ? 1 : 2", 1),
        ("multiply(5)", 120),
        ("multiply(9)", 35200),
        ("next('A')", 66),
        ("mixed(10, -1)", 9),
        ("less(10, -1)", 1),
        ("divide(5, 0)", 0),
        ("divide(5, 2)", 1),
    ] {
        let source = format!("const u16 A = {value}; {functions}");
        let names = list_names(&source);
        assert_eq!(names[0], format!("const u16 A = {expected}"), "{value}");
    }
    let names = list_names(&format!("u8[mix(1, 1)] a; {functions}"));
    assert_eq!(names[0], "variable u8[9] a");
}

/// Verify functions that cannot be a constant. The message is at the call.
#[test]
fn verify_wrong_functions() {
    for (function, number) in [
        ("u8 f(u8 x) { x++; return x; }", 406),
        ("u8 f(u8 x) { return x + v; } u8 v;", 406),
        (
            "u8 f(u8 x) { return g(x); } u8 g(u8 x) { return *(u8*)x; }",
            406,
        ),
        ("extern u8 f(u8 x);", 406),
        ("u8 f(u8 x) { return x++; }", 406),
        ("u8 f(u8 x) { return 1 / (x & 2); }", 407),
        ("u8 f(u8 x) { return f(x); }", 407),
        (
            "u8 f(u8 x) { return x == 200 ? 1 : f(x + 1) + f(x + 1); }",
            407,
        ),
    ] {
        let source = format!("{function}\nconst u8 A = f(1); u8[A] a;");
        assert_eq!(list_mistakes(&source), [(number, 2)], "{function}");
    }
    for source in [
        "const u8 A = f(); u8 f() { return A; }",
        "const u8 A = f(1); u8 f(u8[A]* x) { return 1; }",
    ] {
        assert_eq!(list_mistakes(source), [(504, 1)], "{source}");
    }
    let program = build_program(&["const u8 A = f(0); u8 f(u8 x) { return \
                                   g(x); } u8 g(u8 x) { return 1 / x; }"]);
    let problems = Checker::check(&program).collect_problems(0);
    assert_eq!(problems[0].text, "f: g: this divides by 0");
}

/// Verify which values can be stored with the program.
#[test]
fn verify_stored_values() {
    let check = |value: &str| {
        let source = format!(
            "u8 a; u8[9] list; const u8[2] TABLE = {{1}}; struct S {{ u8 x; \
             S* next; }} S s; extern u8[] rom; \
             u8 two() {{ return 2; }} u8* p; \
             u8 g() {{ a++; return a; }}\n{value}"
        );
        list_mistakes(&source)
    };
    for value in [
        "u8 v = 5;",
        "u8 v = two() + 1;",
        "u8* v = &a;",
        "u8* v = list;",
        "u8* v = list + 1;",
        "u8* v = &list[two()];",
        "u8* v = &s.x;",
        "const u8* v = TABLE;",
        "u8* v = rom;",
        "u8* v = 0x4000;",
        "u8*[2] v = {0x4000, 0};",
        "u16 v = (u16)&a;",
        "S v = {1, &s};",
        "S[2] v = {{1, &v[1]}, {2, v}};",
        "const char* v = \"abc\";",
        "const char*[2] v = {\"abc\", \"d\"};",
        "u8* v = true ? &a : list;",
        "void f() { static u8 b; static u8* v = &b; }",
    ] {
        assert_eq!(check(value), [], "{value}");
    }
    for value in [
        "u8 v = a;",
        "u8 v = g();",
        "u8 v = list[0];",
        "u8 v = TABLE[0];",
        "u8* v = p;",
        "u8* v = p + 1;",
        "u8* v = &p[1];",
        "u8* v = &list[a];",
        "S v = s;",
        "S v = {a};",
        "void f() { u8 b; static u8* v = &b; }",
    ] {
        assert_eq!(check(value), [(406, 2)], "{value}");
    }
}
