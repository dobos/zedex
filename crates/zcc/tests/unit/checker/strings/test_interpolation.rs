//! Tests of strings with values.

use crate::checker::Checker;
use crate::checker::tests::{build_program, list_mistakes, list_names};

/// What the statements below can use. It is one line.
const NAMES: &str = "struct Point { u8 x; } struct Entry { u8 x; } \
    str[4] format_u8(u8 value) { return \"\"; } \
    str[6] format_u16(u16 value) { return \"\"; } \
    str[7] format_i16(i16 value) { return \"\"; } \
    str[9] format_Point(in Point value) { return $\"({value.x})\"; } \
    void format_Entry(in Entry value) {} \
    str[20] line; const str NAME = \"Ada\"; u8 b; u16 w; i16 i; bool t; \
    char c; char* p; char[4] a; Point point; Entry entry; \
    void nothing() {} void show(const str text) {}";

/// List the mistakes in statements.
///
/// # Arguments
/// * `body` - The statements.
///
/// # Returns
/// The number and text of each.
fn list_problems(body: &str) -> Vec<(u16, String)> {
    let source = format!("{NAMES}\nvoid f() {{ {body} }}");
    let program = build_program(&[&source]);
    let problems = Checker::check(&program).collect_problems(0);
    let problems = problems.into_iter();
    problems
        .map(|problem| (problem.kind as u16, problem.text))
        .collect()
}

/// Verify what can be a value in a string.
#[test]
fn verify_values() {
    for body in [
        "line = $\"{b} {w} {i}\";",
        "line = $\"{line}{NAME}{c}\";",
        "line = $\"{b + 1} {b > 3 ? 1 : w}\";",
        "line = $\"{point}\";",
        "line = $\"{(const str)p}{(u16)p}\";",
        "line = $\"{\"a\" + NAME} {$\"{b}\"}\";",
        "line = $\"text\";",
        "line += $\"{b}\";",
        "line = \"a\" + $\"{b}\" + 'c';",
        "t = line == $\"{b}\";",
        "show($\"{b}\");",
    ] {
        assert_eq!(list_problems(body), [], "{body}");
    }
}

/// Verify the size, which comes from the type of the function.
#[test]
fn verify_sizes() {
    for (text, size) in [
        ("{b}", 4),
        ("n = {w}!", 11),
        ("{i}{w}", 12),
        ("{point}{c}", 10),
        // A constant is written by the compiler.
        ("{5}{-300}", 6),
        ("{{{b}}}", 6),
        ("{line}", 20),
        ("", 1),
    ] {
        let source = format!(
            "{NAMES}\nvoid f() {{ str text = $\"{text}\"; \
             u8[sizeof(text) == {size} ? 1 : -1] check; }}"
        );
        assert_eq!(list_mistakes(&source), [], "{text}");
    }
    let names = list_names("const str a = $\"{2 + 3}{'x'}\";");
    assert!(names[0].contains("const str a"), "{names:?}");
}

/// Verify the warning for values that can be cut off. It is off by default.
#[test]
fn verify_truncated_values() {
    let find = |pragma: &str, body: &str| {
        let source = format!("{NAMES}\n{pragma}\nvoid f(str s) {{ {body} }}");
        let program = build_program(&[&source]);
        let problems = Checker::check(&program).collect_problems(0);
        let problems = problems.into_iter();
        let problems = problems.filter(|p| p.kind as u16 == 1012);
        problems.map(|problem| problem.text).collect::<Vec<_>>()
    };
    let on = "#pragma warning(C1012, on)";
    let end = "so it can be cut off; #pragma stroverflow(stars) shows \
               stars instead";
    for (body, most, space) in [
        ("str[3] d = $\"{b}\";", 3, "there is space for 2"),
        ("str[6] d = $\"{b}{b}\";", 3, "there is space for 2"),
        ("line = $\"{line}{w}\";", 5, "there is space for 0"),
        ("show((str[4])$\"a{b}\");", 3, "there is space for 2"),
        (
            "line = $\"{NAME}{w}\";",
            5,
            "only the running program knows how much space is left",
        ),
        (
            "s = $\"{w}\";",
            5,
            "only the running program knows how much space is left",
        ),
        (
            "line += $\"{w}\";",
            5,
            "only the running program knows how much space is left",
        ),
    ] {
        let expected = format!(
            "this value can have {most} characters, but {space}, {end}"
        );
        assert_eq!(find(on, body), [expected], "{body}");
        assert_eq!(find("", body), [""; 0], "{body}");
        let stars = "#pragma warning(C1012, on)\n\
                     #pragma stroverflow(stars)";
        assert_eq!(find(stars, body), [""; 0], "{body}");
    }
    for body in [
        "str[4] d = $\"{b}\";",
        "str d = $\"{line}{w}\";",
        "line = $\"{w}{NAME}\";",
        "line = $\"{line}{5}\";",
        "line = NAME;",
    ] {
        assert_eq!(find(on, body), [""; 0], "{body}");
    }
}

/// Verify the messages for what has no string.
#[test]
fn verify_mistakes() {
    for (body, number, expected) in [
        (
            "line = $\"{(i8)b}\";",
            601,
            "this needs a function str[SIZE] format_i8(i8 value); import \
             <strings.zc>; has it, with the option -L library",
        ),
        (
            "line = $\"{t}\";",
            601,
            "this needs a function str[SIZE] format_bool(bool value)",
        ),
        (
            "line = $\"{entry}\";",
            606,
            "this needs str[SIZE] format_Entry(in Entry value), but the \
             function with this name has other types",
        ),
        (
            "line = $\"{nothing()}\";",
            601,
            "a value is needed here, but this is void",
        ),
        (
            "line = $\"{p}\";",
            601,
            "char* is an address, not a string; the cast (const str) says \
             that there is a string with a 0 at its end, and (u16) gives the \
             number",
        ),
        (
            "line = $\"{a}\";",
            601,
            "char[4] is an address, not a string; the cast (const str) says \
             that there is a string with a 0 at its end, and (u16) gives the \
             number",
        ),
        (
            "show($\"{NAME}{b}\");",
            602,
            "only the running program knows how long this string is, so its \
             hidden place needs a size; a cast gives it one, as in \
             (str[20])(a + b)",
        ),
    ] {
        let found = list_problems(body);
        assert_eq!(found, [(number, expected.to_string())], "{body}");
    }
    // One parameter of the right type, and a string of a known size.
    for (head, is_right) in [
        ("str[5] format_Size(in Size value)", true),
        ("str[5] format_Size(Size value)", true),
        ("str[5] format_Size(u16 value)", false),
        ("str[5] format_Size(in Point value)", false),
        ("str[5] format_Size(in Size value, u8 other)", false),
        ("str[5] format_Size()", false),
        ("const str format_Size(in Size value)", false),
    ] {
        let source = format!(
            "{NAMES} struct Size {{ u8 x; }} Size size; \
             {head} {{ return \"\"; }} \
             void f() {{ line = $\"{{size}}\"; }}"
        );
        let found = list_mistakes(&source);
        assert_eq!(found.is_empty(), is_right, "{head}: {found:?}");
        assert!(is_right || found.len() == 1, "{head}: {found:?}");
    }
    // All values are looked at.
    let found = list_problems("line = $\"{t}{entry}{b}{nothing()}\";");
    assert_eq!(found.len(), 3, "{found:?}");
}
