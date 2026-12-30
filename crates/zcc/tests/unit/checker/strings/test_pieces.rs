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
            "show(NAME + wrap(line));",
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

/// Verify which strings are given in their pieces.
///
/// # Details
/// Nobody knows how long the parameter `name` is. So a string with it cannot
/// go to a buffer, and each one that needs it is a mistake.
#[test]
fn verify_split_strings() {
    let names = "str[6] format_u16(u16 value) { return \"\"; } \
        str[4] format_u8(u8 value) { return \"\"; } \
        str[4] format_bool(bool value) { return \"\"; } \
        str[6] format_u16_D(u16 value, u8 digits) { return \"\"; } struct \
        Entry { str[8] title; u16 score; u8[4] list; } \
        str[9] format_Entry(in Entry e) { return \"\"; } \
        Entry entry; Entry* way; u16 w; char* write; u16 read() { return 1; } \
        void fill(str target, Piece p) {} void two(Piece p, u16 k) {} \
        void store(char* target, Piece p) {} \
        void look(const char* text, Piece p) {} ";
    for (is_split, arguments) in [
        (true, "show($\"{name}!\")"),
        (true, "show(name + ' ' + line + \"!\")"),
        (true, "show($\"{name}{n}{w:D3}{c}{'x'}{12}{NAME}\")"),
        (true, "show($\"{name}{way->title}{(const str)q}\")"),
        // Without a buffer, the only piece is the variable itself.
        (true, "show($\"{name}\")"),
        // What is in front of it is finished.
        (true, "show($\"{read()}{q[0] = 'x'}{name}\")"),
        // These change a number, not a string.
        (true, "show($\"{name}{n++}{w = 5}{entry.score++}\")"),
        (true, "show($\"{name}{entry.list[1]++}\")"),
        (true, "two($\"{name}!\", w++)"),
        // A call can change it, and so can a pointer.
        (false, "show($\"{name}{read()}\")"),
        (false, "show($\"{name}{w + read()}\")"),
        (false, "show($\"{name}{line[0] = 'x'}\")"),
        (false, "show($\"{name}{*q = 'x'}\")"),
        (false, "show($\"{name}{way->list[1]++}\")"),
        (false, "two($\"{name}!\", read())"),
        (false, "two($\"{name}\", read())"),
        // The function writes to it.
        (false, "fill(name, $\"{name}!\")"),
        (false, "store(name, $\"{name}!\")"),
        (true, "fill(line, $\"{name}!\")"),
        (true, "look(name, $\"{name}!\")"),
        (true, "fill(entry.title, $\"{name}{entry.score}\")"),
        // They have no place in the block yet.
        (false, "show($\"{name}{n,5}\")"),
        (false, "show($\"{name}{entry}\")"),
        (false, "show($\"{name}{n == 1}\")"),
        (false, "show($\"{name}{wrap(NAME)}\")"),
        (false, "show($\"{name}{(str[5])line}\")"),
        // Only an address travels, so nobody expects a copy.
        (true, "show($\"{NAME}: {read()}\")"),
        (true, "two($\"{NAME}: \" + name, w)"),
        (true, "two($\"{NAME}: {n}\", read())"),
    ] {
        let source = format!(
            "{NAMES}{PRODUCER}{names}\nvoid f(str name) {{ {arguments}; }}"
        );
        let program = build_program(&[&source]);
        let problems = Checker::check(&program).collect_problems(0);
        let numbers = problems.into_iter().map(|problem| problem.kind as u16);
        let numbers: Vec<_> = numbers.collect();
        let expected = if is_split { vec![] } else { vec![602] };
        assert_eq!(numbers, expected, "{arguments}");
    }
}

/// Verify when the function of the library is needed: for a string that is one
/// piece, but not for others.
#[test]
fn verify_needed_function() {
    for (body, count) in [
        ("show($\"{line}!\");", 0),
        ("show(line + NAME);", 0),
        ("show($\"{c}\");", 0),
        ("show($\"{line}\");", 1),
        ("show(\"a\" + \"b\");", 1),
        ("show($\"{line}{wrap(line)}\");", 1),
    ] {
        assert_eq!(list_problems("", body).len(), count, "{body}");
    }
}
