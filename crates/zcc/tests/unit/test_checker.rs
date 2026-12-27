//! Tests of the checker as a whole, and helpers for its modules.

use super::*;
use crate::directives::Definitions;
use crate::lexer::read_tokens;
use crate::parser::parse_partly;
use crate::program::Source;

/// Build a program without files.
///
/// # Arguments
/// * `texts` - The source of each file. Their names are 0.zc, 1.zc and so on.
///
/// # Returns
/// The program.
pub(super) fn build_program(texts: &[&str]) -> Program {
    let sources = texts.iter().enumerate().map(|(index, text)| {
        let (tokens, problems) = read_tokens(text.as_bytes());
        assert_eq!(problems, [], "{text}");
        let (file, problems) = parse_partly(&tokens, &Definitions::new());
        assert_eq!(problems, [], "{text}");
        let path = format!("{index}.zc").into();
        Source {
            path,
            file,
            problems,
        }
    });
    let sources = sources.collect();
    Program { sources }
}

/// Check a program with one file.
///
/// # Arguments
/// * `text` - Its source.
///
/// # Returns
/// The number of each mistake, and the line where it is.
pub(super) fn list_mistakes(text: &str) -> Vec<(u16, usize)> {
    let program = build_program(&[text]);
    let problems = Checker::check(&program).collect_problems(0);
    let problems = problems.iter();
    let problems = problems.map(|p| (p.kind as u16, p.place.line));
    problems.collect()
}

/// Draw the names of a program with one file and without mistakes.
///
/// # Arguments
/// * `text` - Its source.
///
/// # Returns
/// The lines with one space between their words, without the path.
pub(super) fn list_names(text: &str) -> Vec<String> {
    let program = build_program(&[text]);
    let checker = Checker::check(&program);
    assert_eq!(checker.collect_problems(0), [], "{text}");
    let names = checker.draw_names();
    let lines = names.lines().skip(2);
    let lines = lines.map(|line| line.split_whitespace().collect::<Vec<_>>());
    lines.map(|words| words.join(" ")).collect()
}

/// Verify that files see the names of each other in any order, and that a
/// mistake is noted in the file where it is.
#[test]
fn verify_files() {
    let program = build_program(&[
        "u8[SIZE] line; void f() { g(BIG); }",
        "const u8 SIZE = LINES * 2;\nu8 BIG;\nconst u8 WRONG = 300;",
        "enum { LINES = 4, BIG }\nvoid g(u8 size) { line[0] = wrong; }",
    ]);
    let checker = Checker::check(&program);
    let list = |source| {
        let problems = checker.collect_problems(source).into_iter();
        problems.map(|found| (found.kind, found.place.line, found.text))
    };
    assert_eq!(list(0).count(), 0);
    let found: Vec<_> = list(1).map(|(kind, line, _)| (kind, line)).collect();
    assert_eq!(found, [(MessageKind::ValueTooLarge, 3)]);
    let found: Vec<_> = list(2).collect();
    assert_eq!(found[0].0, MessageKind::TakenName);
    assert!(found[0].2.contains("in 1.zc:2"), "{}", found[0].2);
    assert_eq!(found[1].0, MessageKind::UnknownName);
    assert_eq!(found.len(), 2);
    let names = checker.draw_names();
    assert!(names.contains("=== 0.zc ===\n\nvariable  u8[8] line\n"));
}

/// Verify which names can be the same: those of sections and fields have
/// nothing to do with the others.
#[test]
fn verify_taken_names() {
    let right = "section code { default; } u8 code; struct S { u8 code; } \
                 extern void f(u8 code, u8 S); void g(u8 a) {} void h(u8 a) {}";
    assert_eq!(list_mistakes(right), []);
    for source in [
        "u8 a; u8 a;",
        "u8 a, a;",
        "void a() {} u8 a;",
        "struct a { u8 b; } typedef u8 a;",
        "enum { a, a }",
        "section a { default; } section a { default; }",
        "struct S { u8 a; u16 a; }",
        "extern void f(u8 a, u8 a);",
        "void f(u8 a, u8 a) {}",
    ] {
        assert_eq!(list_mistakes(source), [(502, 1)], "{source}");
    }
}

/// Verify that a circle is found and reported once, however it is built.
#[test]
fn verify_circles() {
    for source in [
        "const u8 A = A;",
        "const u8 A = B; const u8 B = C; const u8 C = A;",
        "const u8 X = A; const u8 A = B; const u8 B = A; const u8 Y = X;",
        "struct S { S s; }",
        "struct S { S[2] s; }",
        "struct S { T t; } struct T { S s; } S s;",
        "struct S { u8[sizeof(S)] a; }",
        "typedef A B; typedef B A; A a;",
        "typedef A* A;",
        "enum { A = B, B }",
        "u8[sizeof(b)] a; u8[sizeof(a)] b;",
        "const u8 N = sizeof(a); u8[N] a;",
    ] {
        assert_eq!(list_mistakes(source), [(504, 1)], "{source}");
    }
}

/// Verify what looks like a circle, but has an end.
#[test]
fn verify_ends() {
    for source in [
        "struct S { S* next; }",
        "struct S { T* t; } struct T { S s; }",
        "typedef S* P; struct S { P next; }",
        "struct S { T[4]* t; } struct T { S s; }",
        "const u16 A = sizeof(A);",
        "struct S { u8[sizeof(S*)] a; }",
        "void f() { g(); } void g() { f(); }",
    ] {
        assert_eq!(list_mistakes(source), [], "{source}");
    }
}

/// Verify that long lists need no long path, and that a chain that is too
/// long ends with a message.
#[test]
fn verify_long_chains() {
    let values: Vec<_> = (0..2000).map(|n| format!("E{n}")).collect();
    let values = values.join(",\n");
    let source = format!("u8[E1999] a; enum {{ {values} }}");
    assert_eq!(list_names(&source)[0], "variable u8[1999] a");

    let chain = |count: usize| {
        let lines =
            (0..count).map(|n| format!("const u8 A{n} = A{};\n", n + 1));
        lines.collect::<String>() + &format!("const u8 A{count} = 1;")
    };
    assert_eq!(list_mistakes(&chain(MAXIMUM_STEPS - 1)), []);
    let mistakes = list_mistakes(&chain(MAXIMUM_STEPS));
    assert_eq!(mistakes, [(404, MAXIMUM_STEPS + 1)]);
}
