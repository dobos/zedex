//! Tests of steps with texts.

use crate::lowering::tests::translate_text;

/// What the statements below can use.
const NAMES: &str = "#pragma warning(C1010, off)\n\
    str[20] line; struct Entry { str[8] name; u8 score; } struct P { u8 x; } \
    str[8] other; Entry entry; bool t; P one; P two; P[3] l; \
    P add_P(in P a, in P b) { return a; } \
    str[9] make(const str text) { return make(text); } \
    void show(const str text) {} ";

/// List the steps of the last function.
///
/// # Arguments
/// * `source` - The functions.
///
/// # Returns
/// The steps with ` / ` between them, without the last `return`.
fn list_steps(source: &str) -> String {
    let functions = translate_text(&format!("{NAMES}{source}"));
    let text = functions.last().unwrap().as_ref().unwrap().to_string();
    let (_, steps) = text.split_once("start:\n").unwrap();
    let steps = steps.lines().map(|line| line.trim());
    let steps = steps.map(|line| line.split("  ").next().unwrap());
    let steps = steps.filter(|line| *line != "return");
    steps.collect::<Vec<_>>().join(" / ")
}

/// Verify the steps of statements.
///
/// # Arguments
/// * `pairs` - Statements, and their steps.
fn verify_steps(pairs: &[(&str, &str)]) {
    for (body, expected) in pairs {
        let source = format!("void f(const str a, str b, char c) {{ {body} }}");
        assert_eq!(list_steps(&source), *expected, "{body}");
    }
}

/// Verify how a text is copied.
#[test]
fn verify_copies() {
    verify_steps(&[
        ("line = other;", "append_str(&line, 20, &other)"),
        ("line = a;", "append_str(&line, 20, a)"),
        ("b = a;", "append_str(b, b.size, a)"),
        ("line = \"ab\";", "copy 3 bytes from &text.1 to &line"),
        ("line = \"\";", "clear 1 byte at &line"),
        ("b = \"\";", "clear 1 byte at b"),
        ("b = \"ab\";", "append_str(b, b.size, &text.1)"),
        ("line = line;", ""),
        ("str[6] d = a;", "append_str(&d, 6, a)"),
        ("str[6] d = \"ab\";", "copy 3 bytes from &text.1 to &d"),
        (
            "show(line = other);",
            "append_str(&line, 20, &other) / call show(&line)",
        ),
        (
            "Entry new = { a, 5 };",
            "append_str(&new, 8, a) / store u8 5 at &new + 8",
        ),
    ]);
    // The result goes where the caller wants it.
    for (source, expected) in [
        (
            "str[9] f(const str a) { return a; }",
            "append_str(result, result.size, a)",
        ),
        (
            "str[9] f() { return make(other); }",
            "call make(&t1, 9, &other) / append_str(result, result.size, &t1)",
        ),
        (
            "str[9] f(const str a) { return make(a); }",
            "call make(result, result.size, a)",
        ),
    ] {
        assert_eq!(list_steps(source), expected, "{source}");
    }
}

/// Verify how pieces follow each other.
#[test]
fn verify_joins() {
    verify_steps(&[
        (
            "line = a + other + c;",
            "t1, t2 = append_str(&line, 20, a) / \
             t3, t4 = append_str(t1, t2, &other) / append_char(t3, t4, c)",
        ),
        // The length of a constant is known. The last piece brings the 0.
        (
            "str[9] d; d = \"ab\" + a;",
            "copy 2 bytes from &text.1 to &d / append_str(&d + 2, 7, a)",
        ),
        (
            "str[9] d; d = 'x' + a;",
            "t1, t2 = append_char(&d, 9, 120) / append_str(t1, t2, a)",
        ),
        (
            "str[9] d; d = \"x\" + a + \"y\";",
            "store u8 120 at &d / \
             t1, t2 = append_str(&d + 1, 8, a) / append_char(t1, t2, 121)",
        ),
        // The text is there already.
        (
            "line = line + other;",
            "t1, t2 = find_end(&line, 20) / append_str(t1, t2, &other)",
        ),
        (
            "line += other;",
            "t1, t2 = find_end(&line, 20) / append_str(t1, t2, &other)",
        ),
        (
            "b += c;",
            "t1, t2 = find_end(b, b.size) / append_char(t1, t2, c)",
        ),
        ("line += \"\";", ""),
        // All calls come first, each with a place of its own.
        (
            "line = make(a) + make(b);",
            "call make(&t1, 9, a) / call make(&t2, 9, b) / \
             t3, t4 = append_str(&line, 20, &t1) / append_str(t3, t4, &t2)",
        ),
    ]);
    verify_steps(&[(
        "line = a + (c = 'x') + c;",
        "c = 120 / t1, t2 = append_str(&line, 20, a) / \
         t3, t4 = append_char(t1, t2, c) / append_char(t3, t4, c)",
    )]);
}

/// Verify the hidden places.
#[test]
fn verify_hidden_places() {
    verify_steps(&[
        (
            "line = a + line;",
            "t2, t3 = append_str(&t1, 20, a) / append_str(t2, t3, &line) / \
             copy 20 bytes from &t1 to &line",
        ),
        (
            "line += line;",
            "append_str(&t1, 20, &line) / t2, t3 = find_end(&line, 20) / \
             append_str(t2, t3, &t1)",
        ),
        // How large b is, only the running program knows.
        (
            "b = make(b);",
            "call make(&t1, 9, b) / append_str(b, b.size, &t1)",
        ),
        (
            "show(other + c);",
            "t2, t3 = append_str(&t1, 9, &other) / append_char(t2, t3, c) / \
             call show(&t1)",
        ),
        ("show((str[5])a);", "append_str(&t1, 5, a) / call show(&t1)"),
        (
            "show((str[5])make(a));",
            "call make(&t1, 5, a) / call show(&t1)",
        ),
    ]);
    // A global text could be the place of the result.
    let steps = list_steps("str[9] f(const str a) { return a + other; }");
    let expected = "t2, t3 = append_str(&t1, 9, a) / \
                    append_str(t2, t3, &other) / \
                    append_str(result, result.size, &t1)";
    assert_eq!(steps, expected);
}

/// Verify comparisons, as a value and as a condition.
#[test]
fn verify_comparisons() {
    verify_steps(&[
        (
            "t = line == a;",
            "t1 = is_equal_str(&line, a) / store u8 t1 at &t",
        ),
        (
            "t = line != a;",
            "t1 = is_equal_str(&line, a) / t2 = t1 == 0 / store u8 t2 at &t",
        ),
        ("bool d = a == \"x\";", "d = is_equal_str(a, &text.1)"),
        (
            "if (a != b) { c = 'x'; }",
            "t1 = is_equal_str(a, b) / if t1 != 0 go to end, else then / \
             then: / c = 120 / go to end / end:",
        ),
    ]);
}

/// Verify that `+=` with structs calls the function, and not only copies.
#[test]
fn verify_structures() {
    verify_steps(&[
        ("one += two;", "call add_P(&one, &one, &two)"),
        ("one = two;", "copy 1 byte from &two to &one"),
        ("l[1] += two;", "call add_P(&l + 1, &l + 1, &two)"),
    ]);
}
