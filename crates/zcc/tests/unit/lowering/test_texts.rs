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
    // Behind the step is the line of the source.
    let steps = steps.map(|line| line.split(" line ").next().unwrap().trim());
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
            "call make(&t1, result.size, &other) / \
             append_str(result, result.size, &t1)",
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

/// Verify values. Each one has a hidden place, and is only written as a whole.
#[test]
fn verify_values() {
    let names = "str[4] format_u8(u8 value) { return \"\"; } \
        str[9] format_P(in P value) { return \"\"; } u8 n; ";
    for (body, expected) in [
        (
            "line = $\"n = {n}!\";",
            "t2 = load u8 at &n / call format_u8(&t1, 4, t2) / \
             copy 4 bytes from &text.1 to &line / \
             t3, t4 = append_value(&line + 4, 16, &t1) / \
             append_char(t3, t4, 33)",
        ),
        (
            "line = $\"{one}\";",
            "call format_P(&t1, 9, &one) / append_value(&line, 20, &t1)",
        ),
        (
            "line = $\"{5}{'x'}\";",
            "copy 3 bytes from &text.1 to &line",
        ),
        // The value has to know the place that there really is.
        (
            "line += $\"{n}\" + line;",
            "t3 = load u8 at &n / call format_u8(&t2, 4, t3) / \
             t4, t5 = find_end(&line, 20) / \
             t6, t7 = append_value(&t1, t5, &t2) / \
             append_str(t6, t7, &line) / append_str(t4, t5, &t1)",
        ),
        // From left to right, before anything is written.
        (
            "line = $\"{n++}{n}\";",
            "t2 = load u8 at &n / t3 = t2 + 1 / store u8 t3 at &n / \
             call format_u8(&t1, 4, t2) / t5 = load u8 at &n / \
             call format_u8(&t4, 4, t5) / \
             t6, t7 = append_value(&line, 20, &t1) / \
             append_value(t6, t7, &t4)",
        ),
    ] {
        let source = format!("{names}void f() {{ {body} }}");
        assert_eq!(list_steps(&source), expected, "{body}");
    }
}

/// Verify the hidden places.
#[test]
fn verify_hidden_places() {
    verify_steps(&[
        (
            "line = a + line;",
            "t2, t3 = append_str(&t1, 20, a) / \
             -, t4 = append_str(t2, t3, &line) / \
             copy text of 20 bytes, t4 left, from &t1 to &line",
        ),
        (
            "line = \"x\" + (str[9])a + line + '.';",
            "append_str(&t2, 9, a) / store u8 120 at &t1 / \
             t3, t4 = append_str(&t1 + 1, 19, &t2) / \
             t5, t6 = append_str(t3, t4, &line) / \
             -, t7 = append_char(t5, t6, 46) / \
             copy text of 20 bytes, t7 left, from &t1 to &line",
        ),
        (
            "line += line;",
            "t2, t3 = find_end(&line, 20) / append_str(&t1, t3, &line) / \
             append_str(t2, t3, &t1)",
        ),
        // How large b is, only the running program knows.
        (
            "b = make(b);",
            "t2 = 9 / if b.size < 9 go to then, else end / \
             then: / t2 = b.size / go to end / end: / \
             call make(&t1, t2, b) / append_str(b, b.size, &t1)",
        ),
        // Only the function knows where its text ends.
        (
            "line = make(line);",
            "call make(&t1, 9, &line) / copy 9 bytes from &t1 to &line",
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
    let expected = "t2, t3 = append_str(&t1, result.size, a) / \
                    append_str(t2, t3, &other) / \
                    append_str(result, result.size, &t1)";
    assert_eq!(steps, expected);
}

/// Verify that a function gets the smaller size, that of the place or that of
/// its result type.
#[test]
fn verify_limits() {
    verify_steps(&[
        ("line = make(other);", "call make(&line, 9, &other)"),
        ("str[6] d = make(a);", "call make(&d, 6, a)"),
        // Only the running program knows the size of b.
        (
            "b = make(a);",
            "t1 = 9 / if b.size < 9 go to then, else end / \
             then: / t1 = b.size / go to end / end: / call make(b, t1, a)",
        ),
    ]);
    // The own size is never more than the own type says.
    for (size, expected) in [
        (8, "call make(result, result.size, a)"),
        (9, "call make(result, result.size, a)"),
        (
            10,
            "t1 = 9 / if result.size < 9 go to then, else end / \
             then: / t1 = result.size / go to end / end: / \
             call make(result, t1, a)",
        ),
    ] {
        let source =
            format!("str[{size}] f(const str a) {{ return make(a); }}");
        assert_eq!(list_steps(&source), expected, "{source}");
    }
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
