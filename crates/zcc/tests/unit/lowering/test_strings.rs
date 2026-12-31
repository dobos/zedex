//! Tests of steps with strings.

use crate::lowering::tests::translate_text;

/// What the statements below can use.
const NAMES: &str = "#pragma warning(C1010, off)\n\
    str[20] line; struct Entry { str[8] name; u8 score; } struct P { u8 x; } \
    str[8] other; Entry entry; bool t; P one; P two; P[3] l; \
    P add_P(in P a, in P b) { return a; } \
    str[9] make(const str text) { return make(text); } \
    str[9] cut(const str text) { return text; } \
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

/// Verify second buffers from the library. They are given back in the reverse
/// order, after the string was copied.
#[test]
fn verify_reserved_buffers() {
    for (body, expected) in [
        (
            "line = a + line;",
            "t1 = reserve_str(20) / t2, t3 = append_str(t1, 20, a) / -, t4 = \
             append_str(t2, t3, &line) / copy string of 20 bytes, t4 left, \
             from t1 to &line / release_str(t1)",
        ),
        // Only the running program knows the size.
        (
            "b = a + b;",
            "t1 = reserve_str(b.size) / t2, t3 = append_str(t1, b.size, a) / \
             append_str(t2, t3, b) / append_str(b, b.size, t1) / \
             release_str(t1)",
        ),
        (
            "other = \"x\" + (const str)&other[2];",
            "t1 = reserve_str(8) / store u8 120 at t1 / t2 = t1 + 1 / -, t3 = \
             append_str(t2, 7, &other + 2) / copy string of 8 bytes, t3 left, \
             from t1 to &other / release_str(t1)",
        ),
        // One needs no second buffer, so nothing is reserved.
        ("line = a;", "append_str(&line, 20, a)"),
        (
            "\n#pragma strbuffer(stack)\nline = a + line;",
            "t2, t3 = append_str(&t1, 20, a) / -, t4 = append_str(t2, t3, \
             &line) / copy string of 20 bytes, t4 left, from &t1 to &line",
        ),
    ] {
        let source = format!(
            "\n#pragma strbuffer(library)\n\
             void f(const str a, str b, char c) {{ {body} }}"
        );
        assert_eq!(list_steps(&source), expected, "{body}");
    }
}

/// Verify that one character is stored like any number, without a buffer.
#[test]
fn verify_characters() {
    verify_steps(&[
        ("line[0] = 'x';", "store u8 120 at &line"),
        (
            "line[0] = line[1];",
            "t1 = load u8 at &line + 1 / store u8 t1 at &line",
        ),
        ("line[1] = (char)sizeof(line);", "store u8 20 at &line + 1"),
    ]);
}

/// Verify how a string is copied.
#[test]
fn verify_copies() {
    verify_steps(&[
        ("line = other;", "append_str(&line, 20, &other)"),
        ("line = a;", "append_str(&line, 20, a)"),
        ("b = a;", "append_str(b, b.size, a)"),
        ("line = \"ab\";", "copy 3 bytes from &string.1 to &line"),
        ("line = \"\";", "clear 1 byte at &line"),
        ("b = \"\";", "clear 1 byte at b"),
        ("b = \"ab\";", "append_str(b, b.size, &string.1)"),
        ("line = line;", ""),
        ("str[6] d = a;", "append_str(&d, 6, a)"),
        ("str[6] d = \"ab\";", "copy 3 bytes from &string.1 to &d"),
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
            "str[9] f() { return \"ab\"; }",
            "t1, t2 = append_str(result, result.size, &string.1) / return t1, \
             t2",
        ),
        (
            "str[9] f() { return \"\"; }",
            "clear 1 byte at result / return result, result.size",
        ),
        (
            "str[9] f() { return make(other); }",
            "t1, t2 = call make(result, result.size, &other) / return t1, t2",
        ),
        (
            "str[9] f(const str a) { return make(a); }",
            "t1, t2 = call make(result, result.size, a) / return t1, t2",
        ),
        // The caller goes on at the end, so there has to be one.
        (
            "\n#pragma unreturned on\nstr[9] f(bool b) { \
             if (b) { return \"\"; } }",
            "if b != 0 go to then, else end / then: / \
             clear 1 byte at result / return result, result.size / end: / \
             clear 1 byte at result / return result, result.size",
        ),
    ] {
        assert_eq!(list_steps(source), expected, "{source}");
    }
}

/// Verify how pieces follow each other.
#[test]
fn verify_concatenations() {
    verify_steps(&[
        (
            "line = a + other + c;",
            "t1, t2 = append_str(&line, 20, a) / \
             t3, t4 = append_str(t1, t2, &other) / append_char(t3, t4, c)",
        ),
        // The length of a constant is known. The last piece brings the 0.
        (
            "str[9] d; d = \"ab\" + a;",
            "copy 2 bytes from &string.1 to &d / append_str(&d + 2, 7, a)",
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
        // The string is there already.
        (
            "line = line + other;",
            "t1, t2 = find_str_end(&line, 20) / append_str(t1, t2, &other)",
        ),
        (
            "line += other;",
            "t1, t2 = find_str_end(&line, 20) / append_str(t1, t2, &other)",
        ),
        (
            "b += c;",
            "t1, t2 = find_str_end(b, b.size) / append_char(t1, t2, c)",
        ),
        ("line += \"\";", ""),
        // The next piece goes on where the function has stopped.
        (
            "str[9] d; d = make(a) + make(b);",
            "t1, t2 = call make(&d, 9, a) / call make(t1, t2, b)",
        ),
        // What the caller has passed, the compiler does not know.
        (
            "line = make(a) + c;",
            "t1, t2 = call make(&line, 20, a) / append_char(t1, t2, c)",
        ),
        // Here, it would read what is written, so all goes to a second buffer.
        (
            "line = c + make(line);",
            "t2, t3 = append_char(&t1, 20, c) / -, t4 = call make(t2, t3, \
             &line) / copy string of 20 bytes, t4 left, from &t1 to &line",
        ),
        (
            "line += make(other);",
            "t1, t2 = find_str_end(&line, 20) / call make(t1, t2, &other)",
        ),
    ]);
    verify_steps(&[(
        "line = a + (c = 'x') + c;",
        "t1, t2 = append_str(&line, 20, a) / c = 120 / t3, t4 = \
         append_char(t1, t2, c) / append_char(t3, t4, c)",
    )]);
}

/// Verify strings for a function that asks for their pieces. A constant only
/// needs no step if the library has a function for all of them.
#[test]
fn verify_callbacks() {
    let names = "function bool str_callback(u8 number, out const char* text); \
        void print(u8 row, str_callback p) {} const str NAME = \"Ada\"; \
        bool get_str_ptr(const str a, u8 k, out const char* b) { \
        b = a; return k == 0; } ";
    let constant = "bool get_const_str_ptr(u8 k, out const char* b) { \
        b = \"\"; return false; } ";
    for (more, body, expected) in [
        (constant, "print(5, \"hello\");", "call print(5, &string.3)"),
        ("", "print(5, \"hello\");", "call print(5, &callback.1)"),
        // Always at the same address, so the callback is in the program. Two
        // for the same string share it.
        (constant, "print(5, line);", "call print(5, &callback.1)"),
        (
            constant,
            "print(5, line); print(6, line);",
            "call print(5, &callback.1) / call print(6, &callback.1)",
        ),
        (
            constant,
            "print(5, line); print(6, other); print(7, line);",
            "call print(5, &callback.1) / call print(6, &callback.2) / call \
             print(7, &callback.1)",
        ),
        (
            constant,
            "static str[4] kept; print(5, kept);",
            "call print(5, &callback.1)",
        ),
        (
            constant,
            "print(5, NAME);",
            "t1 = load u16 at &NAME / callback get_str_ptr(t1, ...) at &t2 / \
             call print(5, &t2)",
        ),
        // First the string is written, then the callback leads to it.
        (
            constant,
            "print(5, make(line));",
            "call make(&t1, 9, &line) / callback get_str_ptr(&t1, ...) at &t2 \
             / call print(5, &t2)",
        ),
    ] {
        let source = format!("{names}{more}void f() {{ {body} }}");
        assert_eq!(list_steps(&source), expected, "{body}");
    }
}

/// Verify values with stars. Each one has a hidden place, unless it always
/// fits, and is only written as a whole.
#[test]
fn verify_stars() {
    let names =
        "str[4] format_u8(u8 value) { return \"\"; } u8 n; bool is_on; ";
    for (body, expected) in [
        // At most 3 digits, and there are 16 bytes.
        (
            "line = $\"n = {n}!\";",
            "copy 4 bytes from &string.1 to &line / t3 = load u8 at &n / t1, \
             t2 = call format_u8(&line + 4, 16, t3) / append_char(t1, t2, 33)",
        ),
        (
            "str[4] d = $\"{n}\";",
            "t1 = load u8 at &n / call format_u8(&d, 4, t1)",
        ),
        (
            "str[3] d = $\"{n}\";",
            "t2 = load u8 at &n / call format_u8(&t1, 4, t2) / \
             append_str_or_stars(&d, 3, &t1)",
        ),
        (
            "str[7] d = $\"{n}{n}\";",
            "t3 = load u8 at &n / t1, t2 = call format_u8(&d, 7, t3) / t4 = \
             load u8 at &n / call format_u8(t1, t2, t4)",
        ),
        (
            "str[6] d = $\"{n}{n}\";",
            "t3 = load u8 at &n / t1, t2 = call format_u8(&d, 6, t3) / t5 = \
             load u8 at &n / call format_u8(&t4, 4, t5) / \
             append_str_or_stars(t1, \
             t2, &t4)",
        ),
        // A constant can also stand where nobody knows how much is left.
        (
            "line = $\"{5}{'x'}\";",
            "store u8 53 at &line / append_char(&line + 1, 19, 120)",
        ),
        (
            "line += $\"{12}\";",
            "t1, t2 = find_str_end(&line, 20) / \
             append_str_or_stars(t1, t2, &string.1)",
        ),
        // One of two strings, with a value in the first or the second.
        (
            "line += is_on ? $\"{n}\" : \"x\";",
            "t1, t2 = find_str_end(&line, 20) / t4 = load u8 at &is_on / if t4 \
             != 0 go to then, else else / then: / t6 = load u8 at &n / call \
             format_u8(&t5, 4, t6) / t3 = &t5 / go to end / else: / t3 = \
             &string.1 / go to end / end: / append_str_or_stars(t1, t2, t3)",
        ),
        (
            "line += is_on ? \"x\" : $\"{n}\";",
            "t1, t2 = find_str_end(&line, 20) / t4 = load u8 at &is_on / if t4 \
             != 0 go to then, else else / then: / t3 = &string.1 / go to end \
             / else: / t6 = load u8 at &n / call format_u8(&t5, 4, t6) / t3 = \
             &t5 / go to end / end: / append_str_or_stars(t1, t2, t3)",
        ),
        // The value has to know the place that there really is.
        (
            "line += $\"{n}\" + line;",
            "t2, t3 = append_str(&t1, 20, &line) / t5 = load u8 at &n / call \
             format_u8(&t4, 4, t5) / t6, t7 = \
             append_str_or_stars(t2, t3, &t4) / -, \
             t8 = append_str(t6, t7, &line) / copy string of 20 bytes, t8 \
             left, from &t1 to &line",
        ),
    ] {
        let source = format!(
            "{names}\n#pragma stroverflow(stars)\nvoid f() {{ {body} }}"
        );
        assert_eq!(list_steps(&source), expected, "{body}");
    }
}

/// Verify values with a width. Each one has a place of its own in the string,
/// or a hidden one if it may not fit.
#[test]
fn verify_widths() {
    let names = "str[4] format_u8(u8 value) { return \"\"; } u8 n; \
        [careful, naked, changes(AF)] str[6] outside() { asm { RET } } ";
    for (is_with_stars, body, expected) in [
        (
            false,
            "line = $\"{n,5}!\";",
            "t3 = load u8 at &n / t1, t2 = call format_u8(&line, 6, t3) / \
             align_str_right(t1, t2, 5) / append_char(&line + 5, 15, 33)",
        ),
        (
            false,
            "line = $\"{other,-5}\";",
            "t1, t2 = append_str(&line, 6, &other) / align_str_left(t1, t2)",
        ),
        // The compiler writes the spaces.
        (
            true,
            "line = $\"{5,3}\";",
            "copy 4 bytes from &string.1 to &line",
        ),
        (
            false,
            "line = $\"{'x',2}\";",
            "copy 3 bytes from &string.1 to &line",
        ),
        // Too long for its width: the stars have to see the whole value.
        (
            true,
            "line = $\"{n,2}\";",
            "t2 = load u8 at &n / call format_u8(&t1, 4, t2) / t3, t4 = \
             append_str_or_stars(&line, 3, &t1) / align_str_right(t3, t4, 2)",
        ),
        // Nobody knows how much is left.
        (
            false,
            "line += $\"{n,5}\";",
            "t1, t2 = find_str_end(&line, 20) / t6 = load u8 at &n / t4, t5 = \
             call format_u8(&t3, 6, t6) / align_str_right(t4, t5, 5) / \
             append_str(t1, t2, &t3)",
        ),
        (
            true,
            "line += $\"{n,5}\";",
            "t1, t2 = find_str_end(&line, 20) / t6 = load u8 at &n / t4, t5 = \
             call format_u8(&t3, 6, t6) / align_str_right(t4, t5, 5) / \
             append_str_or_stars(t1, t2, &t3)",
        ),
        // A value inside of the string makes stars of all of it.
        (
            true,
            "line += $\"{$\"{n}!\",5}\";",
            "t1, t2 = find_str_end(&line, 20) / t6 = load u8 at &n / t4, t5 = \
             call format_u8(&t3, 6, t6) / t7, t8 = append_char(t4, t5, 33) / \
             align_str_right(t7, t8, 5) / append_str_or_stars(t1, t2, &t3)",
        ),
        (
            true,
            "line += $\"{$\"a{n}\",5}\";",
            "t1, t2 = find_str_end(&line, 20) / store u8 97 at &t3 / t6 = load \
             u8 at &n / t4, t5 = call format_u8(&t3 + 1, 5, t6) / \
             align_str_right(t4, t5, 5) / append_str_or_stars(t1, t2, &t3)",
        ),
        // A careful function never writes into the string itself.
        (
            false,
            "line = $\"{outside(),-8}\";",
            "t2, t3 = call outside(&t1, 6) / t4 = t3 + 3 / align_str_left(t2, \
             t4) / append_str(&line, 20, &t1)",
        ),
    ] {
        let pragma = match is_with_stars {
            true => "\n#pragma stroverflow(stars)\n",
            false => "",
        };
        let source = format!("{names}{pragma}void f() {{ {body} }}");
        assert_eq!(list_steps(&source), expected, "{body}");
    }
}

/// Verify what usually happens with values: they are written directly.
#[test]
fn verify_values() {
    let names = "str[4] format_u8(u8 value) { return \"\"; } \
        str[9] format_P(in P value) { return \"\"; } u8 n; \
        str[3] change() { n++; return \"\"; } ";
    for (body, expected) in [
        ("line = $\"{one}\";", "call format_P(&line, 20, &one)"),
        (
            "line += $\"{n}\";",
            "t1, t2 = find_str_end(&line, 20) / t3 = load u8 at &n / call \
             format_u8(t1, t2, t3)",
        ),
        (
            "line = $\"{5}{'x'}\";",
            "copy 3 bytes from &string.1 to &line",
        ),
        // Each value is calculated when it is its turn.
        (
            "line = $\"{n++}{n}\";",
            "t3 = load u8 at &n / t4 = t3 + 1 / store u8 t4 at &n / t1, t2 = \
             call format_u8(&line, 20, t3) / t5 = load u8 at &n / call \
             format_u8(t1, t2, t5)",
        ),
        (
            "u8 i = 1; line = $\"{i}{i++}\";",
            "i = 1 / t1, t2 = call format_u8(&line, 20, i) / t3 = i / i = i + \
             1 / call format_u8(t1, t2, t3)",
        ),
        // So a function that changes something is no problem.
        (
            "line = $\"{change()}{n}\";",
            "t1, t2 = call change(&line, 20) / t3 = load u8 at &n / call \
             format_u8(t1, t2, t3)",
        ),
        (
            "line = $\"{one}{one.x++}\";",
            "t1, t2 = call format_P(&line, 20, &one) / t3 = load u8 at &one / \
             t4 = t3 + 1 / store u8 t4 at &one / call format_u8(t1, t2, t3)",
        ),
    ] {
        let source = format!("{names}void f() {{ {body} }}");
        assert_eq!(list_steps(&source), expected, "{body}");
    }
}

/// Verify the hidden places and the second buffers.
#[test]
fn verify_hidden_places() {
    verify_steps(&[
        (
            "line = a + line;",
            "t2, t3 = append_str(&t1, 20, a) / \
             -, t4 = append_str(t2, t3, &line) / \
             copy string of 20 bytes, t4 left, from &t1 to &line",
        ),
        (
            "line = \"x\" + (str[9])a + line + '.';",
            "store u8 120 at &t1 / append_str(&t2, 9, a) / t3, t4 = \
             append_str(&t1 + 1, 19, &t2) / t5, t6 = append_str(t3, t4, \
             &line) / -, t7 = append_char(t5, t6, 46) / copy string of 20 \
             bytes, t7 left, from &t1 to &line",
        ),
        (
            "line += line;",
            "t2, t3 = append_str(&t1, 20, &line) / -, t4 = append_str(t2, t3, \
             &line) / copy string of 20 bytes, t4 left, from &t1 to &line",
        ),
        // How large b is, only the running program knows.
        (
            "b = make(b);",
            "call make(&t1, 9, b) / append_str(b, b.size, &t1)",
        ),
        // The function says where its string ends.
        (
            "line = make(line);",
            "-, t2 = call make(&t1, 9, &line) / \
             copy string of 9 bytes, t2 left, from &t1 to &line",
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
    // The caller decides whether the place of the result needs one.
    let steps = list_steps("str[9] f(char c) { return c + other; }");
    let expected = "t1, t2 = append_char(result, result.size, c) / t3, t4 = \
                    append_str(t1, t2, &other) / return t3, t4";
    assert_eq!(steps, expected);
}

/// Verify that a function gets the smaller size, that of the place or that of
/// its result type, unless it never writes more.
#[test]
fn verify_limits() {
    verify_steps(&[
        ("line = make(other);", "call make(&line, 20, &other)"),
        ("line = cut(other);", "call cut(&line, 9, &other)"),
        ("str[6] d = cut(a);", "call cut(&d, 6, a)"),
        ("b = make(a);", "call make(b, b.size, a)"),
        // Only the running program knows the size of b.
        (
            "b = cut(a);",
            "t1 = 9 / if b.size < 9 go to then, else end / \
             then: / t1 = b.size / go to end / end: / call cut(b, t1, a)",
        ),
        // What it has not got is left, too.
        (
            "str[20] d; d = \"x\" + cut(a) + c;",
            "store u8 120 at &d / t1, t2 = call cut(&d + 1, 9, a) / \
             t3 = t2 + 10 / append_char(t1, t3, c)",
        ),
        (
            "str[9] d; d = cut(a) + c;",
            "t1, t2 = call cut(&d, 9, a) / append_char(t1, t2, c)",
        ),
        (
            "str[20] d; d = c + cut(a);",
            "t1, t2 = append_char(&d, 20, c) / t3 = 9 / if t2 < 9 go to then, \
             else end / then: / t3 = t2 / go to end / end: / call cut(t1, t3, \
             a)",
        ),
    ]);
    for (source, expected) in [
        (
            "str[9] f(const str a) { return a; }",
            "t1, t2 = append_str(result, result.size, a) / return t1, t2",
        ),
        // It is short, so it can get more than its type says. But cut must
        // not.
        (
            "str[9] f(const str a) { return \"\" + cut(a); }",
            "t1 = 9 / if result.size < 9 go to then, else end / \
             then: / t1 = result.size / go to end / end: / \
             t2, t3 = call cut(result, t1, a) / t4 = result.size - t1 / \
             t5 = t3 + t4 / return t2, t5",
        ),
        // Its own size is never more than its type says.
        (
            "str[8] f(const str a) { return cut(a); }",
            "t1, t2 = call cut(result, result.size, a) / return t1, t2",
        ),
        (
            "str[10] f(const str a) { return cut(a); }",
            "t1 = 9 / if result.size < 9 go to then, else end / \
             then: / t1 = result.size / go to end / end: / \
             t2, t3 = call cut(result, t1, a) / t4 = result.size - t1 / \
             t5 = t3 + t4 / return t2, t5",
        ),
    ] {
        assert_eq!(list_steps(source), expected, "{source}");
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
        ("bool d = a == \"x\";", "d = is_equal_str(a, &string.1)"),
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
