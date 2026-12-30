//! Tests of the places where strings are written.

use crate::checker::Checker;
use crate::checker::tests::{build_program, list_mistakes};
use crate::messages::MessageKind;

/// What the functions below can use. It is one line.
const NAMES: &str = "struct Entry { str[8] first; str[8] last; u8 n; } \
    str[8] spare; struct Node { str[8] name; Node* next; } \
    str[20] line; str[8] other; str[4][8] lines; Entry entry; Entry[2] list; \
    char* p; Node* node; const str NAME = \"Ada\"; \
    str[20] make(const str text) { return \"<\" + text; } \
    str[20] number(u8 n, out char c) { c = 'x'; return \"\"; } \
    str[4] format_u8(u8 value) { return \"\"; } \
    str[8] format_Entry(in Entry value) { return \"\"; } \
    str[20] greet() { return \"I am \" + line; } \
    u8 measure(const str text) { return 0; } \
    const str pick(const str a, const str b) { return a; } \
    function str[20] Maker(const str text); ";

/// Verify which functions keep to the size of their type by themselves.
#[test]
fn verify_short_functions() {
    for (source, is_short) in [
        ("str[4] f() { return \"abc\"; }", true),
        ("str[4] f(char c) { return \"ab\" + c; }", true),
        (
            "str[4] f(char c) { return \"abc\" + (c == 'x' ? NAME : \"\"); }",
            false,
        ),
        ("str[4] f(const str text) { return text; }", false),
        (
            "str[4] f(bool b) { if (b) { return \"\"; } return line; }",
            false,
        ),
        ("str[4] f(bool b) { return b ? \"yes\" : \"no\"; }", true),
        (
            "str[4] cut() { return line; } str[4] f() { return cut(); }",
            false,
        ),
        (
            "str[4] cut() { return line; } str[5] f() { return \"\" + cut(); }",
            true,
        ),
        (
            "str[4] g() { return \"abc\"; } str[4] f() { return g(); }",
            true,
        ),
        (
            "str[4] g() { return \"abc\"; } str[3] f() { return g(); }",
            false,
        ),
        ("function str[3] G(); str[4] f(G g) { return g(); }", false),
        ("[naked] str[4] f() { asm { RET } }", false),
    ] {
        let source = format!("{NAMES}{source}");
        let program = build_program(&[&source]);
        let checker = Checker::check(&program);
        let found = checker.find_short_functions();
        assert_eq!(found.contains("f"), is_short, "{source}");
    }
}

/// Verify which strings go to a second buffer first. Only what the statement
/// names counts.
#[test]
fn verify_second_buffers() {
    let warning = [(MessageKind::HiddenCopy as u16, 2)];
    for (body, is_expected) in [
        // The target is not there.
        ("line = make(other);", false),
        ("line = \"a\" + make(other) + b;", false),
        ("line += make(other);", false),
        ("line = $\"{measure(other)}{i++}\";", false),
        // It is the very first piece.
        ("line = line;", false),
        ("line = line + '!';", false),
        ("line = $\"{line}!\";", false),
        ("line += '!';", false),
        ("lines[i] = lines[i] + 'x';", false),
        // It is named elsewhere.
        ("line = make(line);", true),
        ("line = make(line) + \"a\";", true),
        ("line = \"a\" + make(line);", true),
        ("line = \"a\" + make(make(line));", true),
        ("line = maker(line);", true),
        ("line = other + line;", true),
        ("line = line + line;", true),
        ("line += line;", true),
        ("line = $\"{measure(line)}\";", true),
        ("line = $\"{line}{measure(line)}\";", true),
        ("line = other + line[1];", true),
        ("line = line[0] + other;", true),
        ("line = other + (i == 0 ? NAME : line);", true),
        ("line = other + (line = other);", true),
        ("line = number(1, out line[0]);", true),
        ("line = \"a\" + pick(b, line);", true),
        ("line = \"a\" + (const str)&line[2];", true),
        // One character is a number, whatever it is made from.
        ("line[0] = 'x';", false),
        ("line[0] = line[1];", false),
        ("line[i] = line[i + 1];", false),
        ("line[0] = (char)measure(line);", false),
        ("line[measure(line)] = line[0];", false),
        ("lines[i][0] = lines[i][1];", false),
        ("entry.first[0] = entry.first[1];", false),
        // Its size is no part of the string.
        ("line = $\"{(u8)sizeof(line)}\";", false),
        // Other parts of the same variable.
        ("entry.first = \"a\" + entry.last;", false),
        ("entry.first = $\"{entry.n}\";", false),
        ("entry.first = \"a\" + entry.first;", true),
        ("entry.first = $\"{entry}\";", true),
        ("lines[0] = \"a\" + lines[1];", false),
        ("lines[0] = \"a\" + lines[0];", true),
        ("lines[0] = \"a\" + lines[i];", true),
        ("lines[i] = \"a\" + lines[i + 1];", true),
        ("lines[i] = $\"{i}\";", false),
        ("lines[0] = make((const str)&lines[1][0]);", false),
        ("list[0].first = \"a\" + list[1].first;", false),
        ("list[i].first = \"a\" + list[1].last;", false),
        ("list[i].first = \"a\" + list[1].first;", true),
        ("line = \"a\" + lines[measure(line)];", true),
        ("node->name = \"a\" + node->next->name;", false),
        ("node->name = \"a\" + node->name;", true),
        ("(str[20])p = \"a\" + (const str)p;", true),
        // A local variable can have the name of another one.
        ("str[8] own = \"\"; own = \"a\" + make(own);", true),
        ("str[20] new = make(line);", false),
        // The programmer has made a copy.
        ("line = (str[20])(\"a\" + line);", false),
        ("line += (str[20])line;", false),
        ("line = \"a\" + (str[20])line;", true),
        // Nobody sees this in the line. It is up to the programmer.
        ("line = greet();", false),
        ("line = \"a\" + (const str)p;", false),
        ("const str same = line; line = \"a\" + same;", false),
        ("a = \"a\" + b;", false),
    ] {
        let source = format!(
            "{NAMES}\nvoid f(str a, const str b, u8 i, Maker maker) \
             {{ {body} }}"
        );
        let expected = if is_expected { &warning[..] } else { &[] };
        assert_eq!(list_mistakes(&source), expected, "{body}");
    }
    // Only the caller knows where this goes.
    for value in ["\"a\" + line", "\"a\" + b", "make(line)", "greet()"] {
        let source =
            format!("{NAMES}\nstr[20] f(const str b) {{ return {value}; }}");
        assert_eq!(list_mistakes(&source), [], "{value}");
    }
}

/// Verify the error if a second buffer is needed and has no size.
#[test]
fn verify_buffers_without_size() {
    let error = [(MessageKind::WrongSize as u16, 2)];
    for (body, is_expected) in [
        ("a = b + a;", true),
        ("a += a;", true),
        ("a = (str[20])(b + a);", false),
        ("a += (str[20])a;", false),
        ("a = a + b;", false),
        ("a = b + line;", false),
    ] {
        let source =
            format!("{NAMES}\nvoid f(str a, const str b) {{ {body} }}");
        let expected = if is_expected { &error[..] } else { &[] };
        assert_eq!(list_mistakes(&source), expected, "{body}");
    }
    // The library can reserve any size, so it is only a warning there.
    let source = format!(
        "{NAMES}\nvoid f(str a, const str b) {{\n#pragma strbuffer(library)\n\
         a = b + a; a += a; }}"
    );
    let warning = (MessageKind::HiddenCopy as u16, 4);
    assert_eq!(list_mistakes(&source), [warning; 2]);
    // That of the result is enough.
    let source = format!("{NAMES}\nvoid f(str a) {{ a = make(a); }}");
    let expected = [(MessageKind::HiddenCopy as u16, 2)];
    assert_eq!(list_mistakes(&source), expected);
}
