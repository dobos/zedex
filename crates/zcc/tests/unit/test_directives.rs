//! Tests of the lines with `#`.

use super::*;
use crate::lexer::read_tokens;

/// Read the lines with `#` of a source. `DEBUG` is 1 from the command line.
///
/// # Arguments
/// * `source` - The source.
///
/// # Returns
/// What was found, and the tokens.
fn read_source(source: &str) -> (Directives, Vec<Token>) {
    let (tokens, problems) = read_tokens(source.as_bytes());
    assert_eq!(problems, [], "{source}");
    let definitions = Definitions::from([("DEBUG".to_string(), 1)]);
    (Directives::read(&tokens, &definitions), tokens)
}

/// Find out which names are compiled.
///
/// # Arguments
/// * `source` - Lines with `#`, and names between them.
///
/// # Returns
/// The names with spaces between them.
fn list_used(source: &str) -> String {
    let (found, tokens) = read_source(source);
    assert_eq!(found.problems, [], "{source}");
    let mut names = Vec::new();
    let mut position = 0;
    while let Some(token) = tokens.get(position) {
        match &token.kind {
            TokenKind::Name(name) if found.is_used(position) => {
                names.push(name.clone());
            }
            TokenKind::Directive(_) => {
                position = find_line_end(&tokens, position);
                continue;
            }
            _ => {}
        }
        position += 1;
    }
    names.join(" ")
}

/// Find all mistakes in lines with `#`.
///
/// # Arguments
/// * `source` - The source.
///
/// # Returns
/// Kind, line and column of each.
fn find_mistakes(source: &str) -> Vec<(MessageKind, usize, usize)> {
    let (found, _) = read_source(source);
    let problems = found.problems.iter();
    let get_key = |found: &Problem| {
        let place = found.place;
        (found.kind, place.line, place.column)
    };
    problems.map(get_key).collect()
}

/// Verify that a definition is a number that is calculated once.
#[test]
fn verify_definitions() {
    let (found, _) = read_source(
        "#define SIZE 2 + 3\n#define BIG SIZE * 2\n#define FLAG\n\
         #define LOW (-1)\n#define LONG 1 + \\\n 2\n",
    );
    assert_eq!(found.problems, []);
    let get_value = |name| found.get_definition(name).unwrap().value;
    assert_eq!(get_value("SIZE"), 5);
    assert_eq!(get_value("BIG"), 10);
    assert_eq!(get_value("FLAG"), 1);
    assert_eq!(get_value("LOW"), -1);
    assert_eq!(get_value("LONG"), 3);
    assert_eq!(get_value("DEBUG"), 1);
    assert_eq!(found.get_definition("OTHER"), None);
}

/// Verify which branch of a condition is used.
#[test]
fn verify_branches() {
    let source = |value: i32| {
        format!(
            "#define SIZE {value}\na\n#if SIZE == 1\nb\n#elif SIZE < 4\nc\n\
             #elif SIZE < 6\nd\n#else\ne\n#endif\nf"
        )
    };
    for (value, expected) in
        [(1, "a b f"), (3, "a c f"), (5, "a d f"), (6, "a e f")]
    {
        assert_eq!(list_used(&source(value)), expected, "{value}");
    }
    assert_eq!(list_used("#ifdef DEBUG\na\n#else\nb\n#endif"), "a");
    assert_eq!(list_used("#ifdef OTHER\na\n#else\nb\n#endif"), "b");
    assert_eq!(list_used("#ifdef OTHER\na\n#elif DEBUG\nb\n#endif"), "b");
}

/// Verify conditions inside of each other. Nothing is used in a branch that
/// is left out, not even an `#else`.
#[test]
fn verify_nested_conditions() {
    let inner = "b\n#if 1\nc\n#else\nd\n#endif\ne\n#if 0\nf\n#else\ng\n#endif";
    let source = |value| format!("#if {value}\n{inner}\n#else\nh\n#endif\ni");
    assert_eq!(list_used(&source(1)), "b c e g i");
    assert_eq!(list_used(&source(0)), "h i");
}

/// Verify that a part that is left out defines nothing and calculates
/// nothing.
#[test]
fn verify_unused_parts() {
    assert_eq!(
        list_used(
            "#if 0\n#define SIZE 1\n#if UNKNOWN\na\n#elif 1 / 0\nb\n#endif\n\
             #define BIG UNKNOWN\n#endif\n#ifdef SIZE\nc\n#endif\n\
             #define SIZE 2\n#if SIZE == 2\nd\n#endif"
        ),
        "d"
    );
    // Behind a branch that is used, no condition matters.
    assert_eq!(list_used("#if 1\na\n#elif UNKNOWN\nb\n#endif"), "a");
    // A default value.
    let source = "#ifdef SIZE\n#else\n#define SIZE 8\n#endif\n\
                  #if SIZE == 8\na\n#endif";
    assert_eq!(list_used(source), "a");
}

/// Verify mistakes in a single line.
#[test]
fn verify_wrong_lines() {
    for (line, kind, column) in [
        ("#define", MessageKind::UnexpectedToken, 1),
        ("#define 5", MessageKind::UnexpectedToken, 9),
        ("#define A 5;", MessageKind::UnexpectedToken, 12),
        ("#define A;", MessageKind::UnexpectedToken, 10),
        ("#define A 5 5", MessageKind::UnexpectedToken, 13),
        ("#define A(x) x", MessageKind::UnexpectedToken, 10),
        ("#define A A + 1", MessageKind::UnknownName, 11),
        ("#define A size()", MessageKind::NoConstant, 15),
        ("#define DEBUG 2", MessageKind::TakenName, 9),
        ("#define A 1 / 0", MessageKind::WrongCalculation, 13),
        ("#undef DEBUG", MessageKind::UnknownDirective, 1),
        ("#include \"a.zc\"", MessageKind::UnknownDirective, 1),
        ("#endif", MessageKind::WrongCondition, 1),
        ("#else", MessageKind::WrongCondition, 1),
        ("#elif 1", MessageKind::WrongCondition, 1),
        ("#if 1", MessageKind::OpenCondition, 1),
        ("#pragma once", MessageKind::UnknownPragma, 1),
        ("#pragma", MessageKind::UnknownPragma, 1),
        (
            "#pragma warning(C1999, off)",
            MessageKind::UnknownPragma,
            17,
        ),
        (
            "#pragma warning(C0109, off)",
            MessageKind::UnexpectedToken,
            17,
        ),
        (
            "#pragma warning(C1001, no)",
            MessageKind::UnexpectedToken,
            1,
        ),
        (
            "#pragma warning(1001, off)",
            MessageKind::UnexpectedToken,
            1,
        ),
        ("#pragma warning(C1001)", MessageKind::UnexpectedToken, 1),
        ("#pragma unassigned", MessageKind::UnexpectedToken, 1),
        ("#pragma fallthrough off", MessageKind::UnexpectedToken, 1),
        ("#pragma returned on", MessageKind::UnknownPragma, 1),
    ] {
        assert_eq!(find_mistakes(line), [(kind, 1, column)], "{line}");
    }
}

/// Verify mistakes in conditions, and that each is found only once.
#[test]
fn verify_wrong_conditions() {
    for (source, kind, line, column) in [
        ("#if\n#endif", MessageKind::UnexpectedToken, 1, 1),
        ("#if A\n#endif", MessageKind::UnknownName, 1, 5),
        ("#if 1 +\n#endif", MessageKind::UnexpectedToken, 1, 7),
        ("#ifdef 1\n#endif", MessageKind::UnexpectedToken, 1, 8),
        ("#ifdef A B\n#endif", MessageKind::UnexpectedToken, 1, 10),
        ("#if 0\n#elif\n#endif", MessageKind::UnexpectedToken, 2, 1),
        ("#if 1\n#else 1\n#endif", MessageKind::UnexpectedToken, 2, 7),
        ("#if 1\n#endif A", MessageKind::UnexpectedToken, 2, 8),
        (
            "#if 1\n#else\n#else\n#endif",
            MessageKind::WrongCondition,
            3,
            1,
        ),
        (
            "#if 0\n#else\n#elif 1\n#endif",
            MessageKind::WrongCondition,
            3,
            1,
        ),
        ("#if 1\n#if 1\n#endif", MessageKind::OpenCondition, 1, 1),
        // The lines that belong to a missing #if are no further mistakes.
        (
            "#elif 1\n#define A\n#else\n#define A\n#endif",
            MessageKind::WrongCondition,
            1,
            1,
        ),
        ("#ifndef A\n#endif", MessageKind::UnknownDirective, 1, 1),
        // Syntax is checked in a part that is left out, too.
        (
            "#if 0\n#define 5\n#endif",
            MessageKind::UnexpectedToken,
            2,
            9,
        ),
        (
            "#if 0\n#if 1 +\n#endif\n#endif",
            MessageKind::UnexpectedToken,
            2,
            7,
        ),
        // A wrong value is no reason to report each use of the name.
        (
            "#define A 1 / 0\n#if A\n#endif",
            MessageKind::WrongCalculation,
            1,
            13,
        ),
    ] {
        assert_eq!(find_mistakes(source), [(kind, line, column)], "{source}");
    }
}

/// Verify that levels are kept in their order, but not those left out.
#[test]
fn verify_levels() {
    let (found, _) = read_source(
        "#pragma warning(C1001, error)\n#if 0\n#pragma warning(C1001, on)\n\
         #endif\n#pragma warning(C1001, default)\n",
    );
    assert_eq!(found.problems, []);
    let levels = found.levels.iter();
    let levels = levels.map(|change| (change.level, change.place.line));
    assert_eq!(
        levels.collect::<Vec<_>>(),
        [(Level::Error, 1), (Level::Default, 5)]
    );
}
