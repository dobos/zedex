//! Tests of lowering.

use super::*;
use crate::directives::Definitions;
use crate::lexer::read_tokens;
use crate::parser::parse_partly;
use crate::program::{Program, Source};

/// Translate the functions of a program with one file.
///
/// # Arguments
/// * `text` - Its source, without mistakes.
///
/// # Returns
/// Each function, or its gap.
pub(crate) fn translate_text(text: &str) -> Vec<Result<Function, Gap>> {
    translate_file(text).functions
}

/// Translate a program with one file.
///
/// # Arguments
/// * `text` - Its source, without mistakes.
///
/// # Returns
/// Its data and functions.
pub(crate) fn translate_file(text: &str) -> Translation {
    let (tokens, problems) = read_tokens(text.as_bytes());
    assert_eq!(problems, [], "{text}");
    let (file, problems) = parse_partly(&tokens, &Definitions::new());
    assert_eq!(problems, [], "{text}");
    let path = "0.zc".into();
    let source = Source {
        path,
        file,
        problems,
        is_library: false,
        importer: None,
    };
    let program = Program {
        sources: vec![source],
    };
    let checker = Checker::check(&program);
    let problems = checker.collect_problems(0);
    let mut errors = problems.iter();
    assert!(errors.all(|found| found.kind.is_warning()), "{problems:?}");
    translate_program(&checker)
}

/// List the steps of a function.
///
/// # Arguments
/// * `body` - Its statements. They can use `a`, `b`, `s` and `w`.
///
/// # Returns
/// The steps with a semicolon between them.
fn list_steps(body: &str) -> String {
    let source = format!("u16 f(u8 a, u8 b, i8 s, u16 w) {{ {body} }}");
    let functions = translate_text(&source);
    let text = functions[0].as_ref().unwrap().to_string();
    let (_, steps) = text.split_once("start:\n").unwrap();
    let steps = steps.lines().map(|line| match line.split_once("   ") {
        Some((step, _)) => step.trim(),
        None => line.trim(),
    });
    steps.collect::<Vec<_>>().join("; ")
}

/// Verify the order of steps, and where values go.
#[test]
fn verify_expressions() {
    for (body, expected) in [
        ("return w;", "return w"),
        ("return 5;", "return 5"),
        ("return w * 2 + 1;", "t1 = w * 2; t2 = t1 + 1; return t2"),
        ("w = w - 1; return w;", "w = w - 1; return w"),
        // The first conversion belongs to the source, the second is silent.
        ("return (u8)w;", "t1 = (u8)w; t2 = (u16)t1; return t2"),
        ("s = (i8)a; return w;", "s = (i8)a; return w"),
        ("return (u16)-s;", "t1 = -s; t2 = (u16)t1; return t2"),
        ("return ~w;", "t1 = ~w; return t1"),
        ("u8 c = 'A'; return c;", "c = 65; t1 = (u16)c; return t1"),
    ] {
        assert_eq!(list_steps(body), expected, "{body}");
    }
}

/// Verify that a value is saved if something changes it before it is used.
#[test]
fn verify_saved_values() {
    for (body, expected) in [
        (
            "a = a + b++; return w;",
            "t1 = b; b = b + 1; a = a + t1; return w",
        ),
        (
            "b = a + a++; return w;",
            "t1 = a; t2 = a; a = a + 1; b = t1 + t2; return w",
        ),
        (
            "b = ++a + (a = 3); return w;",
            "a = a + 1; t1 = a; a = 3; b = t1 + a; return w",
        ),
        (
            "a += a--; return w;",
            "t1 = a; t2 = a; a = a - 1; a = t1 + t2; return w",
        ),
        ("a = a++; return w;", "t1 = a; a = a + 1; a = t1; return w"),
        ("a = b = 1; return w;", "b = 1; a = b; return w"),
        ("a++; --b; return w;", "a = a + 1; b = b - 1; return w"),
    ] {
        assert_eq!(list_steps(body), expected, "{body}");
    }
}

/// Verify that comparisons and conditions are numbers.
#[test]
fn verify_conditions() {
    for (body, expected) in [
        ("bool c = a < b; return w;", "c = a < b; return w"),
        (
            "bool c = !(a < b); return w;",
            "t1 = a < b; c = t1 == 0; return w",
        ),
        ("bool c = (bool)w; return w;", "c = w != 0; return w"),
        ("a = (u8)(a == b); return w;", "a = a == b; return w"),
    ] {
        assert_eq!(list_steps(body), expected, "{body}");
    }
}

/// Verify the names of variables: each has its own.
#[test]
fn verify_names() {
    let source = "void f(u8 t1) { { u8 i = t1; } { i8 i = 2; } \
                  t1 = t1 * t1 * t1; }";
    let functions = translate_text(source);
    let expected = "\
void f(u8 t1)
  variables: u8 i, i8 i.2, u8 t2
start:
  i = t1                                  line 1
  i.2 = 2
  t2 = t1 * t1
  t1 = t2 * t1
  return
";
    assert_eq!(functions[0].as_ref().unwrap().to_string(), expected);
}

/// Verify that nothing is translated behind a `return`.
#[test]
fn verify_dead_code() {
    let steps = list_steps("{ return w; } w = 1; while (true) {} return 2;");
    assert_eq!(steps, "return w");
}

/// Verify that an `asm` block is one step, and says what it changes.
#[test]
fn verify_assembly() {
    let source = "[changes(AF)] void f(u8 a) { asm { NOP } a++; \
                  [changes(AF, B)] asm { LD B,1 } }\n\
                  [naked] void g() { asm { RET } }";
    let functions = translate_text(source);
    let expected = "\
void f(u8 a)
start:
  asm, changes AF                         line 1
    NOP
  a = a + 1
  asm, changes AF, B
    LD B,1
  return
";
    assert_eq!(functions[0].as_ref().unwrap().to_string(), expected);
    // Nothing is added to a naked function.
    let text = functions[1].as_ref().unwrap().to_string();
    assert!(text.starts_with("naked void g()\n"), "{text}");
    assert!(text.ends_with("RET\n  never comes here\n"), "{text}");
}

/// Verify that a gap is reported with its function and line.
#[test]
fn verify_gaps() {
    let source = "struct f5 { u8[5] bytes; } \
                  f5 convert_u16_to_f5(u16 a) { return { { (u8)a } }; } \
                  void f() {\nf5 a = 1.5; }";
    let functions = translate_text(source);
    let gap = functions.last().unwrap().as_ref().unwrap_err();
    let expected = ("f", "numbers with a fraction");
    assert_eq!((gap.name.as_str(), gap.text), expected);
}
