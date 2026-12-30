//! Tests of strings with values.

use super::*;
use crate::checker::tests::{build_program, list_mistakes, list_names};

/// What the statements below can use. It is one line.
const NAMES: &str = "struct Point { u8 x; } struct Entry { u8 x; } \
    str[4] format_u8(u8 value) { return \"\"; } \
    str[6] format_u16(u16 value) { return \"\"; } \
    str[7] format_i16(i16 value) { return \"\"; } \
    str[6] format_u16_D(u16 value, u8 digits) { return \"\"; } \
    str[5] format_u16_X(u16 value, u8 digits) { return \"\"; } \
    str[7] format_i16_D(i16 value, u8 digits) { return \"\"; } \
    str[5] format_i16_X(i16 value, u8 digits) { return \"\"; } \
    str[4] format_Point_x(in Point value, u8 digits) { return \"\"; } \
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
        "line = $\"{w,5:X4}{c,-3}{\"ab\",2}\";",
        "const u8 WIDTH = 3; line = $\"{b,WIDTH + 2}{b,-WIDTH}\";",
        "line = $\"{w:D5}{w:X4}{i:D5}{i:X4}\";",
        "line = $\"{w:D}{w:X}{point:x}{point:x3}\";",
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
        ("{w:D2}{w:X2}", 10),
        ("{point:x}", 4),
        // The width says it, whatever the value is.
        ("{w,3}", 4),
        ("{w,-9}{b,2}", 12),
        ("{NAME,10}", 11),
        ("{c,3}{c,-1}", 5),
        ("{42,5}{\"ab\",-4}", 10),
        // Without a function, a constant can have any number of digits.
        ("{5:D8}", 9),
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

/// Verify the characters of constant numbers, which the compiler writes.
#[test]
fn verify_constant_formats() {
    for (number, size, format, expected) in [
        (42, 1, "D", "42"),
        (42, 1, "D5", "00042"),
        (-42, 1, "D3", "-042"),
        (0, 1, "D", "0"),
        (0, 1, "D2", "00"),
        (42, 1, "X", "2A"),
        (42, 1, "X4", "002A"),
        (0xBEEF, 2, "X2", "BEEF"),
        // The bits of its type, and before them only more ones.
        (-42, 1, "X", "D6"),
        (-42, 1, "X4", "FFD6"),
        (-300, 2, "X", "FED4"),
        (-1, 1, "X", "FF"),
        (-16, 1, "X3", "FF0"),
        (-128, 1, "X", "80"),
    ] {
        let format = Format {
            letter: format.chars().next().unwrap(),
            number: format[1..].parse().ok(),
            place: Place { line: 1, column: 1 },
        };
        let found = format_constant(number, size, Some(format));
        assert_eq!(found.as_deref(), Some(expected), "{number}, {format:?}");
    }
    assert_eq!(format_constant(-5, 1, None).as_deref(), Some("-5"));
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
        ("line = $\"{w,4}\";", 5, "its width is 4"),
        (
            "line = $\"{NAME}{b,6}\";",
            6,
            "only the running program knows how much space is left",
        ),
        // One warning is enough.
        ("line = $\"{NAME}{w,3}\";", 5, "its width is 3"),
        // Values further inside.
        ("line = $\"{$\"{w}!\",3}\";", 5, "there is space for 3"),
        ("line = $\"{$\"{b}{b}\",5}\";", 3, "there is space for 2"),
        (
            "line = $\"{t ? $\"{w}\" : \"x\",3}\";",
            5,
            "there is space for 3",
        ),
        (
            "str[3] d = t ? \"x\" : $\"{w}\";",
            5,
            "there is space for 2",
        ),
        (
            "line = $\"{NAME}{$\"{b}!\",6}\";",
            6,
            "only the running program knows how much space is left",
        ),
        (
            "line = NAME + (t ? $\"{b}\" : \"x\");",
            3,
            "only the running program knows how much space is left",
        ),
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
        "line = $\"{w,5}{w,14}\";",
        "line = $\"{NAME,5}\";",
        "line = $\"{$\"{w}!\",6}\";",
        "line = $\"{t ? $\"{w}\" : \"x\",5}\";",
        // A cast gives a finished string.
        "line = $\"{NAME}{(str[6])$\"{w}\"}\";",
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
        (
            "str[8] d = $\"n = {w,5}\";",
            602,
            "this string needs at least 10 bytes with the 0 at its end, but \
             str[8] has only 8",
        ),
        (
            "line += $\"{b,-10}{w,10}\";",
            602,
            "this string needs at least 21 bytes with the 0 at its end, but \
             str[20] has only 20",
        ),
        (
            "str[3] d = $\"{c}{c}{c}\";",
            602,
            "this string needs at least 4 bytes with the 0 at its end, but \
             str[3] has only 3",
        ),
        (
            "line = $\"{12345,3}\";",
            602,
            "this always has 5 characters, but its width is 3",
        ),
        (
            "line = $\"{\"abc\",-2}\";",
            602,
            "this always has 3 characters, but its width is 2",
        ),
        (
            "line = $\"{w,0}\";",
            602,
            "a width is a number from 1 to 254, with a - for the left side, \
             but this is 0",
        ),
        (
            "line = $\"{w,-255}\";",
            602,
            "a width is a number from 1 to 254, with a - for the left side, \
             but this is -255",
        ),
        (
            "line = $\"{w,b}\";",
            406,
            "b is a variable, but this has to be known when compiling",
        ),
        (
            "line = $\"{b:X2}\";",
            601,
            "this needs a function str[SIZE] format_u8_X(u8 value, u8 \
             digits); import <strings.zc>; has it, with the option -L library",
        ),
        (
            "line = $\"{w:x4}\";",
            601,
            "this needs a function str[SIZE] format_u16_x(u16 value, u8 \
             digits); <strings.zc> only has D, as in {n:D5}, and X, as in \
             {n:X4}",
        ),
        (
            "line = $\"{entry:T}\";",
            601,
            "this needs a function str[SIZE] format_Entry_T(in Entry value, \
             u8 digits)",
        ),
        (
            "line = $\"{w:D6}\";",
            602,
            "format_u16_D has space for 5 digits in its result str[6], but 6 \
             are wanted; a 0 in front of the value does the same, as in \
             0{n:D5}",
        ),
        (
            "line = $\"{w:X5}\";",
            602,
            "format_u16_X has space for 4 digits in its result str[5], but 5 \
             are wanted; a 0 in front of the value does the same, as in \
             0{n:D5}",
        ),
        (
            "line = $\"{i:D6}\";",
            602,
            "format_i16_D has space for 5 digits in its result str[7], but 6 \
             are wanted",
        ),
        (
            "line = $\"{c:X2}\";",
            601,
            "a char has no format; (u8) gives its number",
        ),
        (
            "line = $\"{line:X2}\";",
            601,
            "a string has no format, it is written as it is",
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
    // With a format, a number follows.
    for (head, is_right) in [
        ("str[5] format_Size_T(in Size value, u8 digits)", true),
        ("str[5] format_Size_T(in Size value)", false),
        ("str[5] format_Size_T(in Size value, u16 digits)", false),
        ("str[5] format_Size_T(in Size value, out u8 digits)", false),
        ("str[5] format_Size(in Size value, u8 digits)", false),
    ] {
        let source = format!(
            "{NAMES} struct Size {{ u8 x; }} Size size; \
             {head} {{ digits = 1; return \"\"; }} \
             void f() {{ line = $\"{{size:T}}\"; }}"
        );
        let source = match head.contains("digits") {
            true => source,
            false => source.replace("digits = 1; ", ""),
        };
        let found = list_mistakes(&source);
        assert_eq!(found.is_empty(), is_right, "{head}: {found:?}");
    }
    // All values are looked at.
    let found = list_problems("line = $\"{t}{entry}{b}{nothing()}\";");
    assert_eq!(found.len(), 3, "{found:?}");
}
