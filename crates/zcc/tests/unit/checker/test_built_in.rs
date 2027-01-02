//! Tests of the functions that the compiler supplies.

use crate::checker::Checker;
use crate::checker::tests::{
    NO_NUMBERS, build_program, list_mistakes, list_names,
};

/// A program on tape with memory that is not stored.
const SECTIONS: &str = "[at(0x8000), size(0x1000), default] \
     section PROGRAM; [at(0xC000), size(256)] extern section RAM; ";

/// List the numbers of the messages for a program with the sections.
///
/// # Arguments
/// * `source` - The rest of the program.
///
/// # Returns
/// Their numbers.
fn check(source: &str) -> Vec<u16> {
    let found = list_mistakes(&format!("{SECTIONS}{source}")).into_iter();
    found.map(|(number, _)| number).collect()
}

/// List the texts of all messages for a program.
///
/// # Arguments
/// * `source` - The program.
///
/// # Returns
/// The texts.
fn list_texts(source: &str) -> Vec<String> {
    let program = build_program(&[source]);
    let problems = Checker::check(&program).collect_problems(0);
    problems.into_iter().map(|problem| problem.text).collect()
}

/// Verify that a program can call `init` without declaring it.
#[test]
fn verify_call() {
    assert_eq!(check("void main() { init(); }"), NO_NUMBERS);
    assert_eq!(check("void main() { init(1); }"), [606]);
    assert_eq!(check("void main() { u8 x = init(); }").len(), 1);
    // It has no address, as all naked inline functions.
    assert_eq!(
        check("function void action(); action a = init; void main() { }"),
        [817]
    );
    assert_eq!(check("naked void f() { asm { CALL init } }"), [817]);
    // No local name can hide it, as with any other function.
    assert_eq!(check("void main() { u8 init = 1; init++; }"), [502]);
    // The sections of the program do not matter for it.
    let source = "[at(0), size(9), default] extern section RAM;";
    assert_eq!(list_mistakes(source), []);
    // The program did not declare it.
    let names = list_names("void main() { init(); }");
    assert_eq!(names, ["function void main"]);
}

/// Verify that nobody else can have the name, as a file that describes a ROM.
#[test]
fn verify_taken_name() {
    for source in [
        "[at(0x1234)] extern void init();",
        "void init() { }",
        "u8 init;",
        "struct init { u8 a; }",
    ] {
        assert_eq!(check(source), [502], "{source}");
        let source = format!("{SECTIONS}{source}");
        let text = &list_texts(&source)[0];
        assert!(text.contains("of the compiler"), "{text}");
    }
}

/// Verify that an `override` can take its place.
#[test]
fn verify_override() {
    let variable = "[section(RAM)] u8 a;";
    for (source, expected) in [
        (
            "override void init() { a = 1; } void main() { init(); }",
            &[][..],
        ),
        ("override void init() { a = 1; } void main() { }", &[1016]),
        (
            "override u8 init() { return 1; } void main() { init(); }",
            &[601],
        ),
    ] {
        assert_eq!(check(&format!("{variable}{source}")), expected, "{source}");
    }
}

/// Verify the warning for variables that nobody sets.
#[test]
fn verify_unset_variables() {
    for (source, expected) in [
        ("[section(RAM)] u8 a;", &[1016][..]),
        ("[section(RAM)] u8 a; void f() { init(); }", &[]),
        (
            "[section(RAM)] u8 a; void g() { } void f() { g(); }",
            &[1016],
        ),
        ("void f() { [section(RAM)] static u8 a; a++; }", &[1016]),
        ("[at(0xC001)] u8 a; [section(RAM)] u8 b;", &[1016]),
        // Something else has chosen this address, and sets it.
        ("[at(0xC000)] extern u8 a;", &[]),
        ("u8 a;", &[]),
        ("const u8 A = 1;", &[]),
    ] {
        assert_eq!(check(source), expected, "{source}");
    }
    // The pragma counts where the section is.
    let pragma = "#pragma warning(C1016, off)\n";
    let source = format!("{pragma}{SECTIONS}[section(RAM)] u8 a;");
    assert_eq!(list_mistakes(&source), []);
}

/// Verify that the warning knows whether the program is a ROM.
#[test]
fn verify_rom() {
    for (start, kind, is_rom) in [
        ("0", "", true),
        ("0x8000", "", false),
        ("1", "", false),
        // It is only described, and something else is there.
        ("0", "extern", false),
    ] {
        let source = format!(
            "[at({start}), size(256)] {kind} section FIRST; \
             [at(0xC000), size(256)] extern section RAM; \
             [section(RAM)] u8 lives;"
        );
        let texts = list_texts(&source);
        assert_eq!(texts.len(), 1, "{source}: {texts:?}");
        let text = &texts[0];
        assert!(text.contains("lives"), "{text}");
        assert_eq!(text.contains("this is a ROM"), is_rom, "{text}");
    }
}
