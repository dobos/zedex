//! Tests of joined and compared strings.

use crate::checker::tests::{NO_NUMBERS, list_mistakes, list_names};

/// What the statements below can use. It is one line.
const NAMES: &str = "struct Entry { str[8] name; u8 score; } str[20] line; \
    str[8] other; char* p; const char* q; u8 n; u8 i; bool t; char c; \
    Entry entry; const str GREETING = \"hello\"; \
    void show(const str text) {} void read(const char* text) {} \
    void change(str text) {} str[10] make() { return \"a\"; }";

/// List the mistakes in statements with strings.
///
/// # Arguments
/// * `body` - The statements.
///
/// # Returns
/// Their numbers.
fn list_numbers(body: &str) -> Vec<u16> {
    let source = format!("{NAMES}\nvoid f() {{ {body} }}");
    let found = list_mistakes(&source).into_iter();
    found.map(|(number, _)| number).collect()
}

/// Verify what is possible.
#[test]
fn verify_concatenations() {
    for body in [
        "line = other;",
        "line = other + GREETING;",
        "line = 'a' + other + c;",
        "line = \"a\" + make() + GREETING;",
        "line = \"\" + c;",
        "line += other;",
        "line += c;",
        "line += 'a';",
        "line += other + c;",
        "entry.name = other + 'a';",
        "Entry new = { other + 'a', 5 };",
        "show(line + other);",
        "read(line + other);",
        "show((str[9])(GREETING + other));",
        "change((str[9])GREETING);",
        "change((str[9])(line + c));",
        "c = (line + other)[2];",
        "show(line += c);",
        "str a = line + other; show(a);",
        "t = line == \"a\";",
        "t = \"a\" != GREETING;",
        "t = \"a\" == \"b\";",
        "t = line + other == GREETING;",
        "if (line == other || GREETING != line) { n = 1; }",
    ] {
        assert_eq!(list_numbers(body), NO_NUMBERS, "{body}");
    }
}

/// Verify the size of a variable that gets it from its start value.
#[test]
fn verify_sizes() {
    for (value, size) in [
        ("line", 20),
        ("line + other", 27),
        ("line + 'a' + other", 28),
        ("\"ab\" + line + \"c\" + 'd'", 24),
        ("\"ab\" + \"\"", 3),
        ("(line + 'a') + (other + 'b')", 29),
        ("(i == 0 ? line : other) + 'a'", 21),
        ("(i == 0 ? \"abc\" : \"a\") + 'a'", 5),
        ("(str[9])(GREETING + line)", 9),
        ("make() + '!'", 11),
    ] {
        let source = format!(
            "{NAMES}\nvoid f() {{ str a = {value}; \
             u8[sizeof(a) == {size} ? 1 : -1] b; }}"
        );
        assert_eq!(list_mistakes(&source), [], "{value}");
    }
    let names = list_names("str a = \"ab\" + \"c\" + 'd';");
    assert_eq!(names[0], "variable str[5] a");
}

/// Verify the message if nobody knows how large a hidden place has to be.
#[test]
fn verify_unknown_sizes() {
    for body in [
        "show(GREETING + c);",
        "read(GREETING + c);",
        "c = (GREETING + c)[1];",
        "c = *(GREETING + c);",
        "t = GREETING + c == line;",
        "str a = GREETING;",
        "str a = GREETING + c;",
        "const str a = GREETING + c;",
        "q = GREETING + c;",
        "q = (const char*)(GREETING + c);",
        // 13 * 19 characters fit, 14 * 19 do not.
        "show(line + line + line + line + line + line + line + line + line + \
         line + line + line + line + line);",
    ] {
        assert_eq!(list_numbers(body), [602], "{body}");
    }
    let body = "show(line + line + line + line + line + line + line + line + \
                line + line + line + line + line);";
    assert_eq!(list_numbers(body), NO_NUMBERS);
}

/// Verify that a string that surely does not fit is an error.
#[test]
fn verify_long_strings() {
    for (body, is_right) in [
        ("other = \"1234567\";", true),
        ("other = \"12345678\";", false),
        ("other = \"123\" + line + \"4567\";", true),
        ("other = \"123\" + line + \"45678\";", false),
        ("other = \"1234567\" + 'a' + GREETING;", false),
        ("other += \"1234567\";", true),
        ("other += \"12345678\";", false),
        ("str[4] a = 'x' + line + \"yzw\";", false),
        ("change((str[4])\"abcd\");", false),
        ("change((str[4])(\"abcd\" + line));", false),
        ("entry = { \"12345678\", 1 };", false),
    ] {
        let expected: &[u16] = if is_right { &[] } else { &[602] };
        assert_eq!(list_numbers(body), expected, "{body}");
    }
}

/// Verify what cannot be joined, and what cannot be written.
#[test]
fn verify_mistakes() {
    for (body, number) in [
        ("line = other + 5;", 601),
        ("line = other + n;", 601),
        ("line = other + q;", 601),
        ("line += n;", 601),
        ("line = 'a';", 601),
        ("line = q;", 601),
        ("change(line + other);", 601),
        ("change(make());", 601),
        ("(line + other)[0] = 'a';", 403),
    ] {
        assert_eq!(list_numbers(body), [number], "{body}");
    }
}

/// Verify `+=` with structs, which calls the function for `+`.
#[test]
fn verify_structures() {
    let names = "struct P { u8 x; } P one; P[3] l; u8 i; \
                 P add_P(in P a, in P b) { return a; }";
    for (body, expected) in [
        ("one += one;", &[][..]),
        ("l[i] += one;", &[]),
        ("l[i++] += one;", &[(403, 2)]),
        ("one -= one;", &[(601, 2)]),
    ] {
        let found = list_mistakes(&format!("{names}\nvoid f() {{ {body} }}"));
        assert_eq!(found, expected, "{body}");
    }
}
