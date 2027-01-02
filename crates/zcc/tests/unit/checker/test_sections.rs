//! Tests of sections and of where everything goes.

use crate::checker::tests::{NO_NUMBERS, list_mistakes, list_names};

/// Three sections as in a ROM, and a function that sets the variables.
const SECTIONS: &str = "[at(0), size(0x4000), readonly, default, \
     variables(RAM)] section ROM; [at(0x5C00), size(256)] \
     extern section RAM; [at(0x6000), size(BIG)] section SLOW; \
     const u16 BIG = 0x1000; void begin() { init(); } ";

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
         [at(0x6001)] u8 d = 1; const u8* e; const u8 N = 1;"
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
        "function void h in ROM at 0x0038",
        "extern void i",
        "variable u8 d in SLOW at 0x6001",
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
    let source = "[at(0), size(1)] section A; u8 a; void f() {}";
    assert_eq!(
        list_names(source)[1..],
        ["variable u8 a", "function void f"]
    );
}

/// Verify mistakes in the attributes of a section.
#[test]
fn verify_wrong_attributes() {
    for (attributes, number) in [
        ("size(5)", 804),
        ("at(5)", 804),
        ("at(0), size(5), at(0)", 803),
        ("at(0), size(5), apples(4)", 801),
        ("at(0), size(5), read_only", 801),
        ("at, size(5)", 804),
        ("at(0), size(5), default(1)", 804),
        ("at(0), size(5), readonly(true)", 804),
        ("at(0), size(5), variables", 804),
        ("at(0), size(5), variables(5)", 804),
        ("at(0), size(5), file(FILE)", 804),
        ("at(0), size(5), file(\"\")", 804),
        ("at(0), size(5), variables(\"RAM\")", 804),
        ("at(0), size(5), file(\"a\", \"b\")", 804),
        ("at(0), size(5, 6)", 804),
        ("at(0), size(5), careful", 802),
        ("at(0), size(5), section(B)", 802),
        // There is nothing to take away.
        ("at(0), size(5), !default", 804),
        ("at(0), size(5), variables(RAM)", 501),
        ("at(0x10000), size(5)", 408),
        ("at(-1), size(5)", 408),
        ("at(0), size(0)", 408),
        ("at(0), size(0x10001)", 408),
        ("at(0xC000), size(0x4001)", 806),
        ("at(0), size(5), noload", 801),
    ] {
        let source = format!("[{attributes}] section A;");
        assert_eq!(check(&source), [number], "{source}");
    }
    let whole = "[at(0), size(0x10000), file(\"a.bin\")] section A;";
    assert_eq!(check(whole), NO_NUMBERS);
    let external = "[at(0), size(5), file(\"a.bin\")] extern section A;";
    assert_eq!(check(external), [806]);
}

/// Verify sections that do not go together.
#[test]
fn verify_section_pairs() {
    for (first, second, count) in [
        ("at(0), size(5)", "at(5), size(5)", 0),
        ("at(0), size(6)", "at(5), size(5)", 1),
        ("at(5), size(1)", "at(0), size(9)", 1),
        (
            "at(0), size(5), file(\"a\")",
            "at(0), size(5), file(\"b\")",
            0,
        ),
        ("at(0), size(5), file(\"a\")", "at(0), size(5)", 0),
        ("at(0), size(5), default", "at(5), size(5), default", 1),
    ] {
        let source = format!("[{first}] section A; [{second}] section B;");
        assert_eq!(check(&source), vec![806; count], "{source}");
    }
    // What is not stored needs its memory, too.
    let source = "[at(0), size(5)] extern section A; \
                  [at(0), size(5)] section B;";
    assert_eq!(check(source), [806]);
}

/// Verify what cannot be in a section, and names of sections that do not
/// exist.
#[test]
fn verify_wrong_contents() {
    for (text, number) in [
        ("[section(ROM)] u8 a;", 807),
        ("[section(RAM)] void f() {}", 807),
        ("[section(RAM)] const u8[1] A = {1};", 807),
        ("void f() { [section(ROM)] static u8 a; }", 807),
        ("[section(FAST)] void f() {}", 501),
        ("void f() { [section(FAST)] static u8 a; }", 501),
        ("[at(0)] u8 a;", 807),
        ("void f() { [at(0)] static u8 a; }", 807),
        ("[at(0x5C00)] void f() {}", 807),
        ("[at(0x7000), section(SLOW)] u8 a;", 807),
        ("[at(0x5FFF), section(SLOW)] u8 a;", 807),
    ] {
        let source = format!("{SECTIONS} {text}");
        assert_eq!(check(&source), [number], "{text}");
    }
    let source = format!("use section FAST; {SECTIONS} void f() {{}} u8 a;");
    assert_eq!(check(&source), [501]);
    for text in [
        "void f() { static u8 a; }",
        "[section(SLOW)] void f() { static u8 a = 1; }",
        "[at(0x6000)] u8 a = 1;",
        "void f() { [at(0x6000)] static u8 a; }",
        // Nobody stores it, but this is only said when code is written.
        "[at(0x9000)] u8 a = 1;",
    ] {
        assert_eq!(check(&format!("{SECTIONS} {text}")), NO_NUMBERS, "{text}");
    }
}

/// Verify which section an address belongs to if several have it.
#[test]
fn verify_sections_around() {
    let sections = "[at(0), size(9)] section A; \
                    [at(20), size(9), file(\"b\")] section B; \
                    [at(20), size(9), file(\"c\")] section C; ";
    for (text, expected) in [
        ("[at(8)] u8 a;", Some("variable u8 a in A at 0x0008")),
        ("[at(9)] u8 a;", Some("variable u8 a at 0x0009")),
        ("[at(20)] u8 a;", None),
        (
            "[at(20), section(C)] u8 a;",
            Some("variable u8 a in C at 0x0014"),
        ),
        // An override says both again.
        (
            "[section(A)] u8 a; [at(28), section(B)] override a;",
            Some("variable u8 a in B at 0x001C"),
        ),
        (
            "[at(28), section(B)] u8 a; [at(27), section(C)] override a;",
            Some("variable u8 a in C at 0x001B"),
        ),
    ] {
        let source = format!("{sections}{text}");
        let Some(expected) = expected else {
            assert_eq!(check(&source), [807], "{text}");
            continue;
        };
        let names = list_names(&source);
        assert!(names.iter().any(|n| n == expected), "{text}: {names:?}");
    }
    // The section of the file is the right one of several.
    let source = format!("use section C; {sections} [at(20)] u8 a;");
    let names = list_names(&source);
    let expected = "variable u8 a in C at 0x0014".to_string();
    assert!(names.contains(&expected), "{names:?}");
}
