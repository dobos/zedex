//! Tests of functions that replace others.

use crate::checker::Checker;
use crate::checker::tests::{NO_NUMBERS, build_program, list_names};

/// A library with a function that the others here replace.
const LIBRARY: &str = "u8 get([register(A)] u8 a, out u8 b) \
    { b = a; return 1; } u8 call() { u8 x; return get(5, out x); }";

/// Check a program with several files.
///
/// # Arguments
/// * `texts` - The source of each file.
///
/// # Returns
/// The file, the number and the text of each message.
fn check(texts: &[&str]) -> Vec<(usize, u16, String)> {
    let program = build_program(texts);
    let checker = Checker::check(&program);
    let problems = (0..texts.len()).flat_map(|source| {
        let problems = checker.collect_problems(source).into_iter();
        problems.map(move |found| (source, found.kind as u16, found.text))
    });
    problems.collect()
}

/// List the numbers of the messages for a program with several files.
///
/// # Arguments
/// * `texts` - The source of each file.
///
/// # Returns
/// The numbers, file by file.
fn list_numbers(texts: &[&str]) -> Vec<u16> {
    check(texts).iter().map(|(_, number, _)| *number).collect()
}

/// Verify that a function is replaced in every order of the files.
#[test]
fn verify_order() {
    let new = "override u8 get([register(A)] u8 c, out u8 d) \
               { d = c; return 2; }";
    assert_eq!(check(&[LIBRARY, new]), []);
    assert_eq!(check(&[new, LIBRARY]), []);
    assert_eq!(check(&[&format!("{new}{LIBRARY}")]), []);
    assert_eq!(check(&[&format!("{LIBRARY}{new}")]), []);
    // Without the word, it is only a second one.
    let second = new.strip_prefix("override ").unwrap();
    assert_eq!(list_numbers(&[LIBRARY, second]), [502]);

    let program = build_program(&[new, LIBRARY]);
    let checker = Checker::check(&program);
    let functions = checker.list_functions().into_iter();
    let functions = functions.map(|function| function.name.to_string());
    assert_eq!(functions.collect::<Vec<_>>(), ["get", "call"]);
}

/// Verify which functions can replace others.
#[test]
fn verify_fitting_functions() {
    for source in [
        "extern void f(); override void f() {}",
        "void f() {} [at(5)] override extern void f();",
        "void f() {} override inline void f() {}",
        "void f() {} inline override void f() {}",
        // It can promise more, but not less.
        "void f() {} [noreturn] override void f() { while (true) {} }",
        "[naked, changes(A, B)] void f() { asm { RET } } \
         [naked, changes(A)] override void f() { asm { RET } }",
        "[interrupt] void f() {} [interrupt] override void f() {}",
        // Nobody looks into the old one.
        "void f() { missing(); } override void f() {}",
        // Nor does it count for a type.
        "u8 f() { return 2; } override u8 f() { return 3; } \
         u8[f()] list; const u8 SIZE = f(); u8[3] copy = {1, 2, 3}; \
         void g(u8[SIZE] a) {} void h() { g(copy); g(list); }",
    ] {
        assert_eq!(list_numbers(&[source]), NO_NUMBERS, "{source}");
    }
}

/// Verify functions that do not fit. There is a single message, as calls are
/// compared with the old one.
#[test]
fn verify_wrong_functions() {
    for (new, expected) in [
        (
            "override u8 get(u8 a, out u8 b) { b = a; return 1; }",
            "its parameter 1 is u8, not [register(A)] u8",
        ),
        (
            "override u8 get() { return 1; }",
            "it has 0 parameters, not 2",
        ),
        (
            "override void get([register(A)] u8 a, out u8 b) { b = a; }",
            "its result is void, not u8",
        ),
        (
            "[interrupt] override void get() {}",
            "it is an interrupt function",
        ),
    ] {
        let found = check(&[LIBRARY, new]);
        assert_eq!(found.len(), 1, "{new}: {found:?}");
        assert_eq!((found[0].0, found[0].1), (1, 601), "{new}");
        let text = &found[0].2;
        assert!(text.contains("the one in 0.zc:1"), "{text}");
        assert!(text.ends_with(expected), "{text}");
    }
    for (source, expected) in [
        (
            "[interrupt] void f() {} override void f() {}",
            "it is no interrupt function",
        ),
        (
            "void f() {} \
             [naked, changes(IX)] override void f() { asm { RET } }",
            "it also changes IX",
        ),
    ] {
        let found = check(&[source]);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert!(found[0].2.ends_with(expected), "{}", found[0].2);
    }
}

/// Verify that there has to be exactly one function of each kind.
#[test]
fn verify_counts() {
    for (source, number, expected) in [
        (
            "override void f() {} void g() { f(); }",
            505,
            "no other function f",
        ),
        ("u8 f; override void f() {}", 502, "f is a variable"),
        (
            "override void f() {} struct f { u8 a; }",
            502,
            "f is a type",
        ),
        (
            "void f() {} override void f() {} override void f() {}",
            502,
            "another override for f in line 1",
        ),
        (
            "override void f() {} override void f() {} void f() {}",
            502,
            "another override for f in line 1",
        ),
        (
            "void f() {} override void f() {} void f() {}",
            502,
            "f is a function already",
        ),
    ] {
        let found = check(&[source]);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert_eq!(found[0].1, number, "{source}");
        assert!(found[0].2.contains(expected), "{}", found[0].2);
    }
}

/// Verify what `--show names` says about both functions.
#[test]
fn verify_shown_names() {
    let names = list_names("void f() {} override void f() {}");
    assert_eq!(names, ["replaced void f", "function void f"]);
}
