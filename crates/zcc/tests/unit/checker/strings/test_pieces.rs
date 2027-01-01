//! Tests of strings that a function asks for piece by piece.

use crate::checker::Checker;
use crate::checker::tests::{build_program, list_mistakes};

/// What the statements below can use. It is one line.
const NAMES: &str = "\
    function bool str_callback(u8 number, out const char* text); \
    function bool Other(u8 a, out const char* b); \
    function void Handler(u8 key); \
    function bool Wrong(u8 number, out char* text); \
    function bool Longer(u8 number, out const char* text, u8 rest); \
    function u8 Number(u8 number, out const char* text); \
    [destroys(AF)] function bool Fast(u8 number, out const char* text); \
    void show(str_callback p) {} void other(u8 row, Other p) {} \
    void handle(Handler p) {} void wrong(Wrong p) {} \
    void longer(Longer p) {} void count(Number p) {} void fast(Fast p) {} \
    str[10] wrap(const str a) { return \"\"; } \
    bool give(u8 a, out const char* b) { b = \"\"; return false; } \
    const str NAME = \"Ada\"; str[9] line; char c; char* q; u8 n; ";

/// The function of the library.
const GETTER: &str = "bool get_str_ptr(const str a, u8 k, \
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
        "str_callback p = give; show(p); other(1, p);",
    ] {
        assert_eq!(list_problems(GETTER, body), [], "{body}");
    }
    // Without a string, nothing is needed from the library.
    assert_eq!(list_problems("", "show(give);"), []);
}

/// Verify the messages for what is not possible.
#[test]
fn verify_mistakes() {
    let only = "a string only becomes str_callback as the argument of a call, \
                because it ends with the call";
    let other = |name: &str| {
        format!(
            "{name} is no function that gives the pieces of a string; this \
             would be function bool {name}(u8 number, out const char* text);"
        )
    };
    for (body, number, expected) in [
        ("str_callback p = \"a\";", 601, only.to_string()),
        ("str_callback p = line;", 601, only.to_string()),
        ("str_callback p; p = NAME;", 601, only.to_string()),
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
            "show(n == 1 ? NAME + line : \"a\");",
            602,
            "only the running program knows how long this string is, so its \
             hidden place needs a size; a cast gives it one, as in \
             (str[20])(a + b)"
                .to_string(),
        ),
    ] {
        let found = list_problems(GETTER, body);
        assert_eq!(found, [(number, expected)], "{body}");
    }
    let source = format!("{NAMES}{GETTER} str_callback f() {{ return line; }}");
    assert_eq!(list_mistakes(&source).len(), 1);
}

/// Verify the message for a program without the library.
#[test]
fn verify_missing_function() {
    let start = "a string for \
                 str_callback needs the function bool get_str_ptr(const str \
                 text, u8 number, out const char* piece)";
    for (producer, end) in [
        (
            "",
            "; import <strings.zc>; has it, with the option -L library",
        ),
        (
            "bool get_str_ptr(const str a, u8 k) { return true; }",
            ", but the function with this name has other types",
        ),
    ] {
        let found = list_problems(producer, "show(\"a\");");
        assert_eq!(found, [(601, format!("{start}{end}"))], "{producer}");
    }
}

/// Verify which strings can change before somebody asks for them.
///
/// # Details
/// Nobody knows how long the parameter `name` is. So it cannot be copied, and
/// where it has to be, this is a mistake.
#[test]
fn verify_split_strings() {
    let names = "str[6] format_u16(u16 value) { return \"\"; } \
        str[4] format_u8(u8 value) { return \"\"; } \
        str[4] format_bool(bool value) { return \"\"; } \
        str[6] format_u16_D(u16 value, u8 digits) { return \"\"; } struct \
        Entry { str[8] title; u16 score; u8[4] list; } \
        str[9] format_Entry(in Entry e) { return \"\"; } \
        Entry entry; Entry* way; u16 w; char* write; u16 read() { return 1; } \
        void fill(str target, str_callback p) {} \
        void two(str_callback p, u16 k) {} \
        void store(char* target, str_callback p) {} \
        void look(const char* text, str_callback p) {} ";
    for (is_kept, arguments) in [
        (true, "show($\"{name}!\")"),
        (true, "show(name + ' ' + line + \"!\")"),
        (true, "show($\"{name}{n}{w:D3}{c}{'x'}{12}{NAME}\")"),
        (true, "show($\"{name}{way->title}{(const str)q}\")"),
        // The only piece is the variable itself.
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
        // Everything can be a piece.
        (true, "show($\"{name}{n,5}{name,-5}\")"),
        (true, "show($\"{name}{entry}{n == 1}{(str[5])line}\")"),
        (true, "show($\"{wrap(NAME)}{name}{$\"{name}!\",5}\")"),
        (true, "show($\"{name}{(n == 1 ? name : NAME)}\")"),
        (true, "show($\"{(str[5])name}{read()}\")"),
        // It is also found further inside.
        (false, "show($\"{name}{wrap(NAME)}\")"),
        (false, "show($\"{name,5}{read()}\")"),
        (false, "show($\"{$\"{name}!\",5}{read()}\")"),
        (false, "show($\"{(n == 1 ? NAME : name)}{read()}\")"),
        (false, "show($\"{name}{read(),5}\")"),
        (false, "show($\"{name}{$\"{read()}!\",5}\")"),
        (false, "show($\"{name}{(n == 1 ? wrap(NAME) : NAME)}\")"),
        // Only an address travels, so nobody expects a copy.
        (true, "show($\"{NAME}: {read()}\")"),
        (true, "two($\"{NAME}: \" + name, w)"),
        (true, "two($\"{NAME}: {n}\", read())"),
    ] {
        let source = format!(
            "{NAMES}{GETTER}{names}\nvoid f(str name) {{ {arguments}; }}"
        );
        let program = build_program(&[&source]);
        let problems = Checker::check(&program).collect_problems(0);
        let numbers = problems.into_iter().map(|problem| problem.kind as u16);
        let numbers: Vec<_> = numbers.collect();
        let expected = if is_kept { vec![] } else { vec![602] };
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
        ("show($\"{line}{wrap(line)}\");", 0),
        ("show($\"{wrap(line)}\");", 1),
        ("show($\"{line,5}\");", 0),
    ] {
        assert_eq!(list_problems("", body).len(), count, "{body}");
    }
}

/// Verify which parts of a string are copied. The others only have their
/// address in the block.
///
/// # Details
/// Nobody knows how long `NAME` is, so none of them goes to a buffer.
#[test]
fn verify_copies() {
    let names = "struct Entry { str[8] title; u8 score; } Entry entry; \
        str[9] format_Entry(in Entry e) { return \"\"; } u8 read(str a) \
        { return 1; } str[4] format_u8(u8 value) { return \"\"; } \
        void fill(str target, str_callback p) {} ";
    for (count, arguments) in [
        (0, "show($\"{line}{entry}{n}\")"),
        (1, "show($\"{line}{read(line)}\")"),
        (2, "show($\"{line}{entry}{read(line)}{line}{entry}\")"),
        // A field of the struct can change, but no string.
        (1, "show($\"{line}{entry}{entry.score++}\")"),
        (0, "show($\"{line}{entry}{n++}\")"),
        (1, "show($\"{line,5}{line[0] = 'x'}{line}\")"),
        (1, "show($\"{$\"{line}!\",5}{read(line)}\")"),
        // Only what the function can write to.
        (1, "fill(line, $\"{line}{entry.title}{entry}\")"),
        (1, "fill(entry.title, $\"{line}{entry.title}!\")"),
        (2, "fill(line, $\"{line}{line,5}\")"),
        // This has a place of its own already.
        (1, "show($\"{(str[5])line}{read(line)}\")"),
        (0, "show($\"{wrap(line)}{read(line)}\")"),
        (0, "show($\"{NAME}{read(line)}\")"),
    ] {
        let arguments = arguments.replacen("$\"", "$\"{NAME}", 1);
        let source =
            format!("{NAMES}{GETTER}{names}\nvoid f() {{ {arguments}; }}");
        let program = build_program(&[&source]);
        let checker = Checker::check(&program);
        assert!(checker.collect_problems(0).is_empty(), "{arguments}");
        let functions = checker.list_functions();
        let statements = functions.last().unwrap().statements;
        let text = format!("{statements:?}");
        assert_eq!(text.matches("Copy(").count(), count, "{arguments}");
    }
}
