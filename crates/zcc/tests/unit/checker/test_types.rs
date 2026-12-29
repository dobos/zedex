//! Tests of types and sizes.

use crate::checker::Checker;
use crate::checker::tests::{build_program, list_mistakes, list_names};

/// Verify how types are resolved and written.
#[test]
fn verify_types() {
    for (source, expected) in [
        ("char a;", "variable char a"),
        ("u8[2][3] a;", "variable u8[2][3] a"),
        ("u8*[2]* a;", "variable u8*[2]* a"),
        ("const void* a;", "variable const void* a"),
        ("u8* const a = (u8*)0;", "const u8* const a"),
        ("const u8*[2] a;", "variable const u8*[2] a"),
        ("const u8[2] a = {1, 2};", "const u8[2] a"),
        ("u8[] a = {1, 2, 3};", "variable u8[3] a"),
        ("u8[][2] a = {{1, 2}};", "variable u8[1][2] a"),
        ("const char[] a = \"abc\";", "const char[4] a"),
        ("extern u8[] a;", "extern u8[] a"),
        ("T a; typedef u8* T;", "variable u8* a"),
        ("T[2] a; typedef u8[3] T;", "variable u8[2][3] a"),
        ("const T a = {}; typedef u8[3] T;", "const u8[3] a"),
        ("const T a = (T)1; typedef u8* T;", "const u8* const a"),
        ("const T* a; typedef u8[3] T;", "variable const u8[3]* a"),
    ] {
        assert_eq!(list_names(source)[0], expected, "{source}");
    }
}

/// Verify the places of fields. There are no gaps between them.
#[test]
fn verify_layouts() {
    let source = "struct S { u8 a; u16 b; T c; T* d; bool e; i8[3] f; } struct \
                  T { char x, y; i16 z; }";
    let expected = [
        "struct S: 13 bytes",
        "0 u8 a",
        "1 u16 b",
        "3 T c",
        "7 T* d",
        "9 bool e",
        "10 i8[3] f",
        "struct T: 4 bytes",
        "0 char x",
        "1 char y",
        "2 i16 z",
    ];
    assert_eq!(list_names(source), expected);
}

/// Verify what is suggested instead of an array without a size.
#[test]
fn verify_open_parameters() {
    for (source, pointer) in [
        ("void f(u8[] a) {}", "const u8* takes"),
        ("extern void f(const char[] a);", "const char* takes"),
    ] {
        let program = build_program(&[source]);
        let mistakes = Checker::check(&program).collect_problems(0);
        assert_eq!(mistakes.len(), 1, "{mistakes:?}");
        assert!(mistakes[0].text.contains(pointer), "{mistakes:?}");
    }
    let source = "extern void f([atreturnaddress] u8[] a); \
                  void g() { f({ 1, 2 }); }";
    assert!(list_mistakes(source).is_empty());
}

/// Verify types and sizes that are not possible.
#[test]
fn verify_wrong_types() {
    for (source, number) in [
        ("void a;", 601),
        ("void[2] a;", 601),
        ("struct S { void a; }", 601),
        ("void f(void* a, void b) {}", 601),
        ("u8[2] f() { while (true) {} }", 601),
        ("void f() { void a; }", 601),
        ("u16 a = sizeof(void); const u16 B = sizeof(void);", 601),
        ("u8[] a;", 602),
        ("u8[2][] a;", 602),
        ("u8[]* a;", 602),
        ("typedef u8[] T;", 602),
        ("void f() { u8[] a; }", 602),
        ("void f(u8[] a) {}", 602),
        ("void f(in char[] a) {}", 602),
        ("extern void f(const u8[] a);", 602),
        ("function void F(u8[] a);", 602),
        ("typedef u8[2][] T;", 602),
        ("struct S { u8[] a; }", 602),
        ("struct S {}", 602),
        ("u8[0] a;", 602),
        ("u8[-1] a;", 602),
        ("u8[0x10000] a;", 602),
        ("u16[0x8000] a;", 602),
        ("struct S { u8[0x8000] a, b; } S s;", 602),
        ("T a;", 501),
        ("T a, b;", 501),
        ("void f(T a) { T* b; }", 501),
        ("u8 a = (T)1;", 501),
        ("f a; void f() {}", 503),
        ("A a; enum { A }", 503),
    ] {
        let found = list_mistakes(source);
        let is_expected = !found.is_empty()
            && found.iter().all(|(found, _)| *found == number);
        assert!(is_expected, "{source}: {found:?}");
    }
    assert_eq!(list_mistakes("u8[0xFFFF] a;"), []);
    assert_eq!(list_mistakes("T a, b;").len(), 1);
}
