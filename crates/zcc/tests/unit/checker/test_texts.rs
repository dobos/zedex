//! Tests of the type `str`.

use crate::checker::tests::{list_mistakes, list_names};

/// What the statements below can use.
const NAMES: &str = "struct Entry { str[8] name; u8 score; } str[20] line; \
    str[4][20] lines; const str[2] WORDS = { \"one\", \"two\" }; \
    char* p; const char* q; char[8] list; u8 n; bool t; Entry entry; \
    const str GREETING = \"hello\"; void show(const str text) {} \
    void fill(char* text) {} void change(str text) {} \
    void make(out str text) { fill(text); } const str get() { return \"a\"; }";

/// List the mistakes in statements with texts.
///
/// # Arguments
/// * `body` - The statements.
///
/// # Returns
/// Their numbers.
fn list_numbers(body: &str) -> Vec<u16> {
    let source = format!("{NAMES} void f() {{ {body} }}");
    let found = list_mistakes(&source).into_iter();
    found.map(|(number, _)| number).collect()
}

/// Verify how the types are resolved and written.
#[test]
fn verify_types() {
    for (source, expected) in [
        ("str[20] a;", "variable str[20] a"),
        ("str a = \"hello\";", "variable str[6] a"),
        ("str[SIZE] a; const u8 SIZE = 5;", "variable str[5] a"),
        ("str[255] a;", "variable str[255] a"),
        ("str[4][20] a;", "variable str[4][20] a"),
        ("str[][4] a = { \"a\", \"b\" };", "variable str[2][4] a"),
        ("str[20]* a;", "variable str[20]* a"),
        ("const str a = \"hello\";", "const str a"),
        ("const str[2] a = { \"a\", \"b\" };", "const str[2] a"),
        ("T a; typedef str[9] T;", "variable str[9] a"),
        ("T[2] a; typedef str[9] T;", "variable str[2][9] a"),
        ("const T a = \"a\"; typedef str[9] T;", "const str[9] a"),
    ] {
        assert_eq!(list_names(source)[0], expected, "{source}");
    }
}

/// Verify what a declaration cannot say.
#[test]
fn verify_declarations() {
    for (source, number) in [
        ("str a;", 602),
        ("str[] a = \"a\";", 602),
        ("str[0] a;", 602),
        ("str[256] a;", 602),
        ("str* a;", 602),
        ("typedef str T;", 602),
        ("struct S { str a; }", 602),
        ("str[4] a = \"hello\";", 602),
        ("str[2][4] a = { \"ada\", \"alan\" };", 602),
        ("const str a;", 409),
        ("void f(str[20] a) {}", 601),
        ("void f(in str a) {}", 601),
        ("extern void f(str a);", 601),
        ("extern void f(out str a);", 601),
        ("extern void f(out const str a);", 601),
        ("extern str[20] f();", 601),
        ("str f() { return \"a\"; }", 601),
    ] {
        let found = list_mistakes(source);
        assert_eq!(found, [(number, 1)], "{source}");
    }
    for source in [
        "str[3] a = \"ab\";",
        "void f(str a) {}",
        "void f(const str a) {}",
        "void f(in const str a) {}",
        "void f(out const char* a) { a = \"a\"; }",
        "extern void f(const str a);",
        "extern const str f();",
        "function void F(str a);",
        "function bool F(u8 a, out const char* b);",
        "[at(0x5C00)] extern str[10] a;",
    ] {
        assert_eq!(list_mistakes(source), [], "{source}");
    }
}

/// Verify `sizeof`, by a `switch` that has two cases for the same value.
#[test]
fn verify_sizes() {
    for (value, size) in [
        ("line", 20),
        ("lines", 80),
        ("lines[1]", 20),
        ("entry", 9),
        ("entry.name", 8),
        ("WORDS", 4),
        ("str[7]", 7),
        ("line[0]", 1),
    ] {
        let body = format!(
            "switch (n) {{ case sizeof({value}): case {size}: break; \
             default: break; }}"
        );
        assert_eq!(list_numbers(&body), [701], "{value}");
    }
    for value in ["GREETING", "WORDS[0]", "const str"] {
        let body = format!("n = (u8)sizeof({value});");
        assert_eq!(list_numbers(&body), [602], "{value}");
    }
}

/// Verify the size of a parameter, which the caller passes.
#[test]
fn verify_received_sizes() {
    for body in [
        "u8 a = sizeof(text);",
        "u16 a = sizeof(text) - 1;",
        "text[sizeof(text) - 1] = 'x';",
        "if (sizeof(text) < 5) { n = 1; }",
    ] {
        let source = format!("{NAMES} void f(str text) {{ {body} }}");
        assert_eq!(list_mistakes(&source), [], "{body}");
        // It is known, although the text has no value yet.
        let source =
            format!("{NAMES} void f(out str text) {{ {body} fill(text); }}");
        assert_eq!(list_mistakes(&source), [], "{body}");
    }
    for (body, number) in [
        ("u8[sizeof(text)] own;", 406),
        ("const u8 SIZE = sizeof(text);", 406),
        (
            "switch (n) { case sizeof(text): break; default: break; }",
            406,
        ),
        ("p = (char*)&text;", 601),
        ("str copy = text;", 602),
    ] {
        let source = format!("{NAMES} void f(str text) {{ {body} }}");
        assert_eq!(list_mistakes(&source), [(number, 1)], "{body}");
    }
}

/// Verify a `str` whose size comes from the result of a function.
#[test]
fn verify_result_sizes() {
    let create = "str[9] create(u8 a) { return create(a); }";
    let source = "void f() { str a = create(5); }";
    let names = list_names(&format!("{create} {source}"));
    assert!(
        names.contains(&"variable str[9] a".to_string()),
        "{names:?}"
    );
    for (source, number) in [
        ("void f() { str a = get(); }", 602),
        ("void f() { str a = create(q); }", 601),
        ("void f() { str a = nothing(); }", 501),
        ("str b = create(5);", 406),
    ] {
        let source = format!("{NAMES} {create} {source}");
        assert_eq!(list_mistakes(&source), [(number, 1)], "{source}");
    }
}

/// Verify which types become a text, and what a text becomes.
#[test]
fn verify_conversions() {
    for body in [
        "show(\"a\"); show(line); show(lines[1]); show(entry.name);",
        "show(WORDS[1]); show(GREETING); show(get());",
        "show(t ? \"on\" : \"off\"); show(t ? line : GREETING);",
        "show((const str)p); show((const str)q); show((const str)list);",
        "p = line; q = line; q = GREETING; q = get(); fill(line);",
        "show((str[20])p); fill((str[20])p); show((str[8])list);",
        "((str[20])p)[1] = 'x'; show((str[20])0x5B00);",
        "str[20]* place = &line; show(*place); (*place)[0] = 'x';",
        "change(line); change(entry.name); change((str[20])p);",
        "make(out line); make(out lines[2]); make(out);",
        "const str a = line; show(a); str b = \"b\"; show(b);",
        "char c = line[1]; c = GREETING[n]; line[n] = c; c = *line;",
    ] {
        assert_eq!(list_numbers(body), [], "{body}");
    }
    for (body, number) in [
        ("show(q);", 603),
        ("show(p);", 603),
        ("show(list);", 603),
        ("show(n);", 603),
        ("p = GREETING;", 603),
        ("p = \"a\";", 603),
        ("u8* u = line;", 603),
        ("line = q;", 601),
        ("line = 5;", 601),
        ("show((str)p);", 602),
        ("change(\"a\");", 601),
        ("change(GREETING);", 601),
        ("change(p);", 601),
        ("make(out q);", 606),
        ("fill((str[20])q);", 603),
    ] {
        assert_eq!(list_numbers(body), [number], "{body}");
    }
}

/// Verify what can be changed.
#[test]
fn verify_changes() {
    for (body, number) in [
        ("const str a = \"a\"; a = \"b\";", 605),
        ("GREETING[0] = 'a';", 605),
        ("WORDS[0] = \"a\";", 605),
        ("line = \"this is much too long for it\";", 602),
        ("line++;", 601),
        ("line[20] = 'a';", 1007),
        ("line[-1] = 'a';", 1007),
    ] {
        assert_eq!(list_numbers(body), [number], "{body}");
    }
    assert_eq!(list_numbers("line = \"19 characters fit..\";"), []);
}

/// Verify that a text needs a value before it is read, unlike an array.
#[test]
fn verify_values() {
    for body in [
        "str[9] a; fill(a); show(a);",
        "str[9] a; a[0] = 'x'; show(a);",
        "str[9] a; make(out a); show(a);",
        "str[9] a = \"\"; show(a);",
        "str[9] a; n = (u8)sizeof(a);",
        "char[9] a; show((const str)a);",
        "static str[9] a; show(a);",
    ] {
        assert_eq!(list_numbers(body), [], "{body}");
    }
    for body in [
        "str[9] a; show(a);",
        "str[9] a; q = a;",
        "str[9] a; char c = a[0];",
        "str[9] a; change(a);",
        "str[9] a; if (t) { a[0] = 'x'; } show(a);",
        "str[9] a; show(t ? a : line);",
    ] {
        assert_eq!(list_numbers(body), [706], "{body}");
    }
    let source = "void f(out str a) {}";
    assert_eq!(list_mistakes(source), [(706, 1)]);
}

/// Verify the operators. Some are not possible yet, others never will be.
#[test]
fn verify_operators() {
    for body in [
        "t = line == \"a\";",
        "t = line != GREETING;",
        "t = line == q;",
        "t = list == GREETING;",
        "t = line < GREETING;",
        "q = line + 5;",
        "show(line + \"a\");",
        "show(\"a\" + line);",
        "line += \"a\";",
        "line += 5;",
        "show((str[9])line);",
    ] {
        assert_eq!(list_numbers(body), [601], "{body}");
    }
    // Without a str, all is as in C.
    for body in ["q = \"abc\" + 1;", "t = q == \"abc\";", "q = &line[5];"] {
        assert_eq!(list_numbers(body), [], "{body}");
    }
}
