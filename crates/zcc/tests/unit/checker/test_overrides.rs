//! Tests of `override`: whole functions, attributes, and sections.

use crate::checker::Checker;
use crate::checker::tests::{NO_NUMBERS, build_program, list_names};

/// A library with a function that the others here override.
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

/// Verify that a function is overridden in every order of the files.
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

/// Verify which functions can override others.
#[test]
fn verify_fitting_functions() {
    for source in [
        "extern void f(); override void f() {}",
        "void f() {} [at(5)] override extern void f();",
        "void f() {} override inline void f() {}",
        "void f() {} inline override void f() {}",
        // It can promise more, but not less.
        "void f() {} [noreturn] override void f() { while (true) {} }",
        "[destroys(A, B)] naked void f() { asm { RET } } \
         [destroys(A)] override naked void f() { asm { RET } }",
        "[interrupt] void f() {} [interrupt] override void f() {}",
        // What callers rely on stays, without being repeated.
        "[interrupt] void f() {} override void f() {}",
        "[noreturn] void f() { while (true) {} } \
         override void f() { while (true) {} }",
        "[returns(BC)] extern u16 f([register(DE)] u16 a, [stack] u8 b); \
         override u16 f(u16 a, u8 b) { return a; }",
        "[returns(BC)] extern u16 f([register(DE)] u16 a); \
         override naked u16 f(u16 a) { asm { RET } }",
        // Nobody called this one.
        "[interrupt] void f() {} [!interrupt] override void f() {} \
         void g() { f(); }",
        // These describe the other block. With asm only, it could be wrong.
        "[destroys(A), restores(B), careful] naked void f() {} \
         override void f() {}",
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
            "override u8 get([register(C)] u8 a, out u8 b) \
             { b = a; return 1; }",
            "its parameter 1 is [register(C)] u8, not [register(A)] u8",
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
            "[noreturn] void f() { while (true) {} } \
             [!noreturn] override void f() {}",
            "it can come back, it is not noreturn",
        ),
        (
            "[returns(BC)] extern u16 f(); \
             [!returns] override u16 f() { return 1; }",
            "its result is in the usual register, not in BC",
        ),
    ] {
        let found = check(&[source]);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert!(found[0].2.ends_with(expected), "{}", found[0].2);
    }
}

/// Verify that an override counts as what it takes over.
#[test]
fn verify_inherited_attributes() {
    for (source, number, expected) in [
        (
            "[interrupt] void f() {} override void f() {} void g() { f(); }",
            808,
            "only the hardware calls it",
        ),
        (
            "[noreturn] void f() { while (true) {} } override void f() {}",
            705,
            "it can come to its end",
        ),
        (
            "[interrupt] void f() {} override naked inline void f() {}",
            802,
            "no address of its own for interrupt",
        ),
        (
            "[returns(BC_)] extern u16 f(); override u16 f() { return 1; }",
            810,
            "BC_ is only possible for extern and naked",
        ),
    ] {
        let found = check(&[source]);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert_eq!(found[0].1, number, "{source}: {}", found[0].2);
        assert!(found[0].2.contains(expected), "{}", found[0].2);
    }
    // The message is where the function is, in its own file.
    let old = "\n\n[returns(BC_)] extern u16 f();";
    let program = build_program(&[old, "\noverride u16 f() { return 1; }"]);
    let checker = Checker::check(&program);
    assert_eq!(checker.collect_problems(0), []);
    let problem = &checker.collect_problems(1)[0];
    assert_eq!((problem.place.line, problem.place.column), (2, 14));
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
    assert_eq!(names, ["overridden void f", "function void f"]);
}

/// Verify that a function can change other registers than the one before. Only
/// assembly with its name causes a warning.
#[test]
fn verify_changed_registers() {
    let old = "[destroys(A)] naked void f() { asm { RET } } void g() { f(); }";
    let new = "override void f() {}";
    assert_eq!(check(&[old, new]), []);
    let naked = "[restores(BC)] override naked void f() { asm { RET } }";
    assert_eq!(check(&[old, naked]), []);
    for (caller, is_found) in [
        ("naked void h() { asm { JP Z,f } }", true),
        ("naked void h() { asm {\n    CALL f ; twice\n RET } }", true),
        (
            "void h(u8 a) { while (a > 0) { if (a > 1) { asm { CALL f } } } }",
            true,
        ),
        // Another name, a place in the function itself, and a comment.
        ("naked void h() { asm { JP f2 } }", false),
        ("naked void h() { asm {\n .f:\n JP .f\n } }", false),
        ("naked void h() { asm {\n RET ; as f\n } }", false),
        // This one is gone as well.
        (
            "naked void h() { asm { JP f } } override void h() {}",
            false,
        ),
    ] {
        let found = check(&[old, caller, new]);
        let numbers: Vec<_> = found.iter().map(|f| (f.0, f.1)).collect();
        let expected: &[_] = if is_found { &[(2, 1013)] } else { &[] };
        assert_eq!(numbers, expected, "{caller}");
        if is_found {
            assert!(found[0].2.contains("of h, in 1.zc:1"), "{}", found[0].2);
        }
    }
    // It changes nothing that the old one kept.
    let caller = "naked void h() { asm { JP f } }";
    let same = "[destroys(A)] override naked void f() { asm { RET } }";
    assert_eq!(check(&[old, caller, same]), []);
    // If it does not fit at all, that is the only message.
    let found = check(&[old, caller, "override u8 f() { return 1; }"]);
    let numbers: Vec<_> = found.iter().map(|f| (f.0, f.1)).collect();
    assert_eq!(numbers, [(2, 601)]);
    // Its own assembly can have the name.
    let own = "override naked void f() { asm { JP f } }";
    assert_eq!(check(&[old, own]), []);
    // The program can say that it is right.
    let quiet = format!("#pragma warning(C1013, off)\n{new}");
    assert_eq!(check(&[old, caller, &quiet]), []);
}

/// Verify that functions, variables and constants get another place with their
/// name alone.
#[test]
fn verify_moved_functions() {
    let sections = "[at(0), size(9), default] section A; \
                    [at(9), size(9)] section B; ";
    for (source, expected) in [
        (
            "void f() {} [section(B)] override f;",
            "function void f in B",
        ),
        (
            "[section(B)] override f; void f() {}",
            "function void f in B",
        ),
        (
            "[section(B)] void f() {} [section(A)] override f;",
            "function void f in A",
        ),
        ("u8 a, b; [section(B)] override b;", "variable u8 b in B"),
        ("u8 a, b; [section(B)] override b;", "variable u8 a in A"),
        (
            "const u8[2] T = {1, 2}; [section(B)] override T;",
            "const u8[2] T in B",
        ),
        // An address is stronger, so it has to go.
        (
            "[at(5)] u8 a; [!at, section(B)] override a;",
            "variable u8 a in B",
        ),
        ("[at(5)] u8 a; [!at] override a;", "variable u8 a in A"),
        (
            "[at(5), section(B)] void f() {} [!at] override f;",
            "function void f in B",
        ),
        (
            "[section(B)] void f() {} [!section] override f;",
            "function void f in A",
        ),
        (
            "[at(5), section(B)] u8 a; [!section] override a;",
            "variable u8 a in A at 0x0005",
        ),
        (
            "[section(B)] u8 a; [at(0x20)] override a;",
            "variable u8 a at 0x0020",
        ),
        (
            "void f() {} [at(0x20)] override f;",
            "function void f at 0x0020",
        ),
        (
            "[at(5)] extern void f(); [at(6)] override f;",
            "extern void f at 0x0006",
        ),
        (
            "[at(5)] extern u8 a; [at(6)] override a;",
            "extern u8 a at 0x0006",
        ),
    ] {
        let names = list_names(&format!("{sections}{source}"));
        assert!(names.iter().any(|n| n == expected), "{source}: {names:?}");
    }
    for (source, number, expected) in [
        ("[section(B)] override f;", 505, "there is no f"),
        ("void f() {} override f;", 804, "this changes nothing"),
        (
            "[at(5)] u8 f; [section(B)] override f;",
            804,
            "[!at] takes it away",
        ),
        ("void f() {} [!at] override f;", 505, "has no at to take"),
        (
            "u8 f; [!section] override f;",
            505,
            "has no section to take",
        ),
        ("[at(5)] u8 f; [!at(5)] override f;", 804, "only [!at]"),
        ("[at(5)] u8 f; [!at, at(6)] override f;", 803, "at is here"),
        (
            "[interrupt] void f() {} [!interrupt] override f;",
            802,
            "an",
        ),
        ("[!section] void f() {}", 804, "needs override"),
        (
            "void f() {} [careful] override f;",
            802,
            "an override with only",
        ),
        ("void f() {} [section(C)] override f;", 501, "no section C"),
        (
            "[at(5)] extern void f(); [section(B)] override f;",
            804,
            "extern",
        ),
        (
            "[at(5)] extern u8 f; [section(B)] override f;",
            804,
            "extern",
        ),
        (
            "const u8 f = 5; [section(B)] override f;",
            503,
            "has no place",
        ),
        ("enum { f } [section(B)] override f;", 503, "has no place"),
        (
            "naked inline void f() {} [section(B)] override f;",
            503,
            "stands where it is called",
        ),
        (
            "struct f { u8 a; } [section(B)] override f;",
            503,
            "f is a type",
        ),
        ("[section(B)] override A;", 505, "there is no A"),
        (
            "void f() {} [section(B)] override f; [section(A)] override f;",
            502,
            "another override",
        ),
        (
            "void f() {} override void f() {} [section(B)] override f;",
            502,
            "an override already",
        ),
    ] {
        let found = check(&[&format!("{sections}{source}")]);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert_eq!(found[0].1, number, "{source}");
        assert!(found[0].2.contains(expected), "{}", found[0].2);
    }
    // The mistake is in the file that moves the function.
    let found = check(&[
        &format!("{sections} void f() {{}}"),
        "[section(C)] override f;",
    ]);
    assert_eq!((found.len(), found[0].0, found[0].1), (1, 1, 501));
}

/// Verify that a function with `override` is where the other one was, unless
/// it says something else.
#[test]
fn verify_kept_places() {
    let sections = "[at(0), size(0x40), default] section A; \
                    [at(0x40), size(0x40)] section B; ";
    for (old, new, expected) in [
        ("[at(5)]", "", "in A at 0x0005"),
        ("[at(0x45)]", "", "in B at 0x0045"),
        ("[at(5)]", "[at(0x46)]", "in B at 0x0046"),
        ("[at(5)]", "[!at]", "in A"),
        ("[section(B)]", "", "in B"),
        ("[section(B)]", "[section(A)]", "in A"),
        ("[section(B)]", "[!section]", "in A"),
        ("[section(B)]", "[at(5)]", "in A at 0x0005"),
        ("[at(5), section(A)]", "[!at]", "in A"),
        ("[at(0x45), section(B)]", "[!at]", "in B"),
        ("[at(0x45), section(B)]", "[!at, section(A)]", "in A"),
        ("[at(5)]", "[!at, section(B)]", "in B"),
    ] {
        for body in ["void f() {}", "extern void f();"] {
            let old = match body {
                "void f() {}" => format!("{old} {body}"),
                // What exists already has no section.
                _ if old.contains("section") => continue,
                _ => format!("{old} {body}"),
            };
            let new = format!("{new} override void f() {{}}");
            let source = format!("{sections}{old} {new}");
            let names = list_names(&source);
            let name = format!("function void f {expected}");
            assert!(names.contains(&name), "{source}: {names:?}");
            assert_eq!(check(&[&format!("{sections}{old}"), &new]), []);
        }
    }
    // An extern function stays one, with the old address or a new one.
    let old = "void f() {}";
    for (new, expected) in [("", "at 0x0005"), ("[at(6)]", "at 0x0006")] {
        let source = format!("[at(5)] {old} {new} override extern void f();");
        let names = list_names(&source);
        assert!(names.contains(&format!("extern void f {expected}")));
    }
    for (old, new, number, source, expected) in [
        ("[at(0x90)] extern void f();", "", 807, 1, "[!at] in front"),
        ("[at(N)] void f() {}", "", 501, 0, "N"),
        ("[section(C)] void f() {}", "", 501, 0, "no section C"),
        ("[at(5)] void f() {}", "[section(B)]", 804, 1, "[!at] takes"),
        ("void f() {}", "[!at]", 505, 1, "no at to take away"),
        ("void f() {}", "[!section]", 505, 1, "no section to take"),
        ("[at(5)] void f() {}", "[!at(5)]", 804, 1, "only [!at]"),
        ("void f() {}", "[!destroys]", 804, 1, "does not keep it"),
        (
            "void f() {}",
            "[!interrupt]",
            505,
            1,
            "no interrupt to take",
        ),
        ("void f() {}", "[!noreturn]", 505, 1, "no noreturn to take"),
        ("void f() {}", "[!default]", 802, 1, "not to a function"),
    ] {
        let old = format!("{sections}{old}");
        let found = check(&[&old, &format!("{new} override void f() {{}}")]);
        assert_eq!(found.len(), 1, "{old}, {new}: {found:?}");
        assert_eq!((found[0].0, found[0].1), (source, number), "{old}, {new}");
        assert!(found[0].2.contains(expected), "{}", found[0].2);
    }
    // A copy at each call has no address.
    let old = format!("{sections}[at(0x90)] extern void f();");
    let new = "override naked inline void f() { asm { NOP } }";
    assert_eq!(check(&[&old, new]), []);
}

/// Verify that an override changes single entries of a section.
#[test]
fn verify_sections() {
    let base = "[at(0x10), size(0x10), default] section A; ";
    for (source, expected) in [
        (
            "[size(8)] override section A;",
            "section A: 0x0010 to 0x0017",
        ),
        ("[at(0)] override section A;", "section A: 0x0000 to 0x000F"),
        (
            "const u8 N = 4; [size(N * 2)] override section A; \
             [at(0x18), size(8)] section B;",
            "section A: 0x0010 to 0x0017",
        ),
        // It is still the default.
        ("[size(8)] override section A; u8 a;", "variable u8 a in A"),
        (
            "[at(0), size(8)] section B; \
             [variables(B)] override section A; u8 a;",
            "variable u8 a in B",
        ),
        ("[!default] override section A; u8 a;", "variable u8 a"),
        (
            "[!default] override section A; u8 a; \
             [at(0), size(8), default] section B;",
            "variable u8 a in B",
        ),
    ] {
        for text in [format!("{base}{source}"), format!("{source}{base}")] {
            let names = list_names(&text);
            assert!(names.iter().any(|n| n == expected), "{text}: {names:?}");
        }
    }
    for (source, number, expected) in [
        ("[size(8)] override section B;", 505, "no other section B"),
        (
            "[size(8)] override section A; [size(9)] override section A;",
            502,
            "another override for A in line 1",
        ),
        ("[at(0), size(8)] section A;", 502, "override section A"),
        ("[size(0)] override section A;", 408, "0 is not possible"),
        ("[at(0xFFF8)] override section A;", 806, "behind the memory"),
        (
            "[size(8), size(9)] override section A;",
            803,
            "here already",
        ),
        ("[sise(8)] override section A;", 801, "no attribute sise"),
        ("override section A;", 804, "this changes nothing"),
        ("[!size] override section A;", 804, "A needs [size(...)]"),
        ("[!at] override section A;", 804, "A needs [at(...)]"),
        ("[!file] override section A;", 505, "has no file to take"),
        ("[!default(1)] override section A;", 804, "only [!default]"),
        ("[!file(1)] override section A;", 804, "only [!file]"),
        (
            "[default, !default] override section A;",
            803,
            "here already",
        ),
        ("[!sise] override section A;", 801, "no attribute sise"),
        ("[!careful] override section A;", 802, "not to the override"),
        (
            "[file(\"a\")] extern override section A;",
            806,
            "no bytes for a file",
        ),
        (
            "[at(0x28), size(8)] section B; \
             [size(0x20)] override section A;",
            806,
            "same memory",
        ),
    ] {
        let found = check(&[&format!("{base}{source}")]);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert_eq!(found[0].1, number, "{source}");
        assert!(found[0].2.contains(expected), "{}", found[0].2);
    }
}

/// Verify that each attribute of a section can be taken away.
#[test]
fn verify_removed_attributes() {
    let base = "[at(0), size(9), default, readonly, variables(B)] section A; \
                [at(9), size(9)] extern section B; ";
    for (source, expected) in [
        // Without a change, all is right.
        ("u8 a;", vec![]),
        ("[!variables] override section A; u8 a;", vec![807]),
        ("[!variables, !readonly] override section A; u8 a;", vec![]),
        ("[section(B)] void f() {}", vec![807]),
        ("override extern section A; void f() {}", vec![807]),
        ("[file(\"b\")] override section B;", vec![806]),
    ] {
        let found = check(&[&format!("{base}{source}")]);
        let numbers: Vec<_> = found.iter().map(|found| found.1).collect();
        assert_eq!(numbers, expected, "{source}: {found:?}");
    }
    // Sections with different files can be at the same place.
    let base = "[at(0), size(9), file(\"a\")] section A; \
                [at(0), size(9)] section B; ";
    assert_eq!(check(&[base]), []);
    let found = check(&[&format!("{base}[!file] override section A;")]);
    assert_eq!((found.len(), found[0].1), (1, 806));
}

/// Verify that a mistake is reported where it is, if the override keeps the
/// attribute.
#[test]
fn verify_kept_attributes() {
    let library = "[at(0), size(9), default] section A; \
                   [at(5), section(C)] void f() {}";
    let found = check(&[library, "[!at] override f;"]);
    assert_eq!((found.len(), found[0].0, found[0].1), (1, 0, 501));
}

/// Verify that a section of a library is right in a message about two: it is
/// for the program, and says how to change the other one.
#[test]
fn verify_library_sections() {
    let library = "[at(0), size(9), default] section A;";
    for (own, change) in [
        ("[at(5), size(9)] section B;", "[size(...)]"),
        ("[at(9), size(9), default] section B;", "[!default]"),
    ] {
        for texts in [[own, library], [library, own]] {
            let mut program = build_program(&texts);
            let source = usize::from(texts[1] == own);
            program.sources[1 - source].is_library = true;
            let checker = Checker::check(&program);
            assert_eq!(checker.collect_problems(1 - source), []);
            let found = checker.collect_problems(source);
            assert_eq!(found.len(), 1, "{own}: {found:?}");
            assert_eq!(found[0].kind as u16, 806);
            let text = &found[0].text;
            let expected = format!("; {change} override section A; can");
            assert!(text.contains(&expected), "{text}");
        }
    }
}
