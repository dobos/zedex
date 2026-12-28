//! Tests of sections and of where everything goes.

use crate::checker::tests::{list_mistakes, list_names};

/// Three sections as in a ROM.
const SECTIONS: &str = "section ROM { start = 0; size = 0x4000; readonly; \
     default; variables = RAM; } section RAM { start = 0x5C00; size = 256; \
     noload; } section SLOW { start = 0x6000; size = BIG; } \
     const u16 BIG = 0x1000; ";

/// List the mistakes in a program.
///
/// # Arguments
/// * `source` - The program.
///
/// # Returns
/// Their numbers.
fn check(source: &str) -> Vec<u16> {
    let found = list_mistakes(source).into_iter();
    found.map(|(number, _)| number).collect()
}

/// Verify where functions and variables go.
#[test]
fn verify_placements() {
    let source = format!(
        "{SECTIONS} void f() {{}} u8 a; const u8[2] LIST = {{1, 2}}; \
         [section(SLOW)] void g() {{}} [section(SLOW)] u8 b = 1; \
         [at(0x4000)] extern u8 c; [at(56)] void h() {{}} extern void i(); \
         [at(BIG), section(RAM)] u8 d = 1; const u8* e; const u8 N = 1;"
    );
    let names = list_names(&source);
    for name in [
        "section ROM: 0x0000 to 0x3FFF",
        "section RAM: 0x5C00 to 0x5CFF",
        "function void f in ROM",
        "variable u8 a in RAM",
        "const u8[2] LIST in ROM",
        "function void g in SLOW",
        "variable u8 b in SLOW",
        "extern u8 c at 0x4000",
        "function void h at 0x0038",
        "extern void i",
        "variable u8 d at 0x1000",
        "variable const u8* e in RAM",
        "const u8 N = 1",
    ] {
        assert!(names.iter().any(|found| found == name), "{name}: {names:?}");
    }
    let source = format!("use section SLOW; {SECTIONS} void f() {{}} u8 a;");
    let names = list_names(&source);
    assert!(names.contains(&"function void f in SLOW".to_string()));
    assert!(names.contains(&"variable u8 a in SLOW".to_string()));
    // Without a default, nobody says where. That is a question for later.
    let source = "section A { start = 0; size = 1; } u8 a; void f() {}";
    assert_eq!(
        list_names(source)[1..],
        ["variable u8 a", "function void f"]
    );
}

/// Verify mistakes in the entries of a section.
#[test]
fn verify_wrong_entries() {
    for (entries, number) in [
        ("size = 5;", 805),
        ("start = 5;", 805),
        ("start = 0; size = 5; start = 0;", 805),
        ("start = 0; size = 5; apples = 4;", 805),
        ("start = 0; size = 5; read_only;", 805),
        ("start; size = 5;", 805),
        ("start = 0; size = 5; default = 1;", 805),
        ("start = 0; size = 5; readonly = true;", 805),
        ("start = 0; size = 5; variables;", 805),
        ("start = 0; size = 5; variables = 5;", 805),
        ("start = 0; size = 5; file = FILE;", 805),
        ("start = 0; size = 5; file = \"\";", 805),
        ("start = 0; size = 5; variables = RAM;", 501),
        ("start = 0x10000; size = 5;", 408),
        ("start = -1; size = 5;", 408),
        ("start = 0; size = 0;", 408),
        ("start = 0; size = 0x10001;", 408),
        ("start = 0xC000; size = 0x4001;", 806),
        ("start = 0; size = 5; noload; file = \"a.bin\";", 806),
    ] {
        let source = format!("section A {{ {entries} }}");
        assert_eq!(check(&source), [number], "{source}");
    }
    let whole = "section A { start = 0; size = 0x10000; file = \"a.bin\"; }";
    assert_eq!(check(whole), []);
}

/// Verify sections that do not go together.
#[test]
fn verify_section_pairs() {
    for (first, second, count) in [
        ("start = 0; size = 5;", "start = 5; size = 5;", 0),
        ("start = 0; size = 6;", "start = 5; size = 5;", 1),
        ("start = 5; size = 1;", "start = 0; size = 9;", 1),
        ("start = 0; size = 5; noload;", "start = 0; size = 5;", 1),
        (
            "start = 0; size = 5; file = \"a\";",
            "start = 0; size = 5; file = \"b\";",
            0,
        ),
        (
            "start = 0; size = 5; file = \"a\";",
            "start = 0; size = 5;",
            0,
        ),
        (
            "start = 0; size = 5; default;",
            "start = 5; size = 5; default;",
            1,
        ),
    ] {
        let source =
            format!("section A {{ {first} }} section B {{ {second} }}");
        assert_eq!(check(&source), vec![806; count], "{source}");
    }
}

/// Verify what cannot be in a section, and names of sections that do not
/// exist.
#[test]
fn verify_wrong_contents() {
    for (text, number) in [
        ("u8 a = 1;", 807),
        ("[section(ROM)] u8 a;", 807),
        ("[section(RAM)] void f() {}", 807),
        ("[section(RAM)] const u8[1] A = {1};", 807),
        ("void f() { static u8 a = 1; }", 807),
        ("void f() { [section(ROM)] static u8 a; }", 807),
        ("[section(FAST)] void f() {}", 501),
        ("void f() { [section(FAST)] static u8 a; }", 501),
    ] {
        let source = format!("{SECTIONS} {text}");
        assert_eq!(check(&source), [number], "{text}");
    }
    let source = format!("use section FAST; {SECTIONS} void f() {{}} u8 a;");
    assert_eq!(check(&source), [501]);
    for text in [
        "void f() { static u8 a; }",
        "[section(SLOW)] void f() { static u8 a = 1; }",
        "[at(0)] u8 a = 1;",
    ] {
        assert_eq!(check(&format!("{SECTIONS} {text}")), [], "{text}");
    }
}
