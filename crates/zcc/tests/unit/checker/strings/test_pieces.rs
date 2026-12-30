//! Tests of strings that a function asks for piece by piece.

use crate::checker::Checker;
use crate::checker::tests::{build_program, list_mistakes};

/// What the statements below can use. It is one line.
const NAMES: &str = "function bool Piece(u8 number, out const char* text); \
    function bool Other(u8 a, out const char* b); \
    function void Handler(u8 key); \
    function bool Wrong(u8 number, out char* text); \
    function bool Longer(u8 number, out const char* text, u8 rest); \
    function u8 Number(u8 number, out const char* text); \
    [changes(AF)] function bool Fast(u8 number, out const char* text); \
    void show(Piece p) {} void other(u8 row, Other p) {} \
    void handle(Handler p) {} void wrong(Wrong p) {} \
    void longer(Longer p) {} void count(Number p) {} void fast(Fast p) {} \
    str[10] wrap(const str a) { return \"\"; } \
    bool give(u8 a, out const char* b) { b = \"\"; return false; } \
    const str NAME = \"Ada\"; str[9] line; char c; char* q; u8 n; ";

/// The function of the library.
const PRODUCER: &str = "bool produce_str(const str a, u8 k, \
    out const char* b) { b = a; return k == 0; } ";

/// List the mistakes in statements.
///
/// # Arguments
/// * `producer` - The function of the library, or something else.
/// * `body` - The statements.
///
/// # Returns
/// The number and text of each.
fn list_problems(producer: &str, body: &str) -> Vec<(u16, String)> {
    let source = format!("{NAMES}{producer}\nvoid f() {{ {body} }}");
    let program = build_program(&[&source]);
    let problems = Checker::check(&program).collect_problems(0);
    let problems = problems.into_iter();
    problems
        .map(|problem| (problem.kind as u16, problem.text))
        .collect()
}

/// Verify what can be an argument.
#[test]
fn verify_arguments() {
    for body in [
        "show(\"hello\");",
        "show(\"\");",
        "show(\"a\" + \"b\");",
        "show(line); show(NAME); show((const str)q);",
        "show(wrap(line));",
        "show(n == 1 ? \"a\" : line);",
        "show($\"{line}{c}\"); show((str[9])(NAME + line));",
        // The names do not matter.
        "other(1, \"hello\");",
        // A function is still possible.
        "show(give);",
        "Piece p = give; show(p); other(1, p);",
    ] {
        assert_eq!(list_problems(PRODUCER, body), [], "{body}");
    }
    // Without a string, nothing is needed from the library.
    assert_eq!(list_problems("", "show(give);"), []);
}

/// Verify the messages for what is not possible.
#[test]
fn verify_mistakes() {
    let only = "a string only becomes Piece as the argument of a call, \
                because it ends with the call";
    let other = |name: &str| {
        format!(
            "{name} is no function that gives the pieces of a string; this \
             would be function bool {name}(u8 number, out const char* text);"
        )
    };
    for (body, number, expected) in [
        ("Piece p = \"a\";", 601, only.to_string()),
        ("Piece p = line;", 601, only.to_string()),
        ("Piece p; p = NAME;", 601, only.to_string()),
        ("handle(\"a\");", 601, other("Handler")),
        ("wrong(line);", 601, other("Wrong")),
        ("longer(line);", 601, other("Longer")),
        ("fast(\"a\");", 601, other("Fast")),
        ("count(\"a\");", 601, other("Number")),
        (
            "show('a');",
            601,
            "a char is no string; $\"{c}\" makes one".to_string(),
        ),
        (
            "show(q);",
            601,
            "a char* can also lead to a single character; the cast (const \
             str) says that there is a string with a 0 at its end"
                .to_string(),
        ),
        (
            "show(NAME + line);",
            602,
            "only the running program knows how long this string is, so its \
             hidden place needs a size; a cast gives it one, as in \
             (str[20])(a + b)"
                .to_string(),
        ),
    ] {
        let found = list_problems(PRODUCER, body);
        assert_eq!(found, [(number, expected)], "{body}");
    }
    let source = format!("{NAMES}{PRODUCER} Piece f() {{ return line; }}");
    assert_eq!(list_mistakes(&source).len(), 1);
}

/// Verify the message for a program without the library.
#[test]
fn verify_missing_function() {
    let start = "a string for Piece needs the function bool produce_str(const \
                 str text, u8 number, out const char* piece)";
    for (producer, end) in [
        (
            "",
            "; import <strings.zc>; has it, with the option -L library",
        ),
        (
            "bool produce_str(const str a, u8 k) { return true; }",
            ", but the function with this name has other types",
        ),
    ] {
        let found = list_problems(producer, "show(\"a\");");
        assert_eq!(found, [(601, format!("{start}{end}"))], "{producer}");
    }
}
