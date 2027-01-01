//! Tests of strings that are given piece by piece.

use crate::intermediate::{Route, StepKind};
use crate::lowering::tests::translate_file;

/// What the statements below can use. Nobody knows how long `NAME` is, so a
/// string with it always comes in pieces. It needs nothing in the block.
const NAMES: &str = "\
    function bool str_callback(u8 number, out const char* text); \
    void print(u8 row, str_callback p) {} str[8] g; str[2][4] rows; \
    const str NAME = \"Ada\"; struct Entry { u8 n; str[9] name; } Entry entry; \
    str[4] format_u8(u8 value) { return \"\"; } \
    str[6] format_u16_D(u16 value, [register(B)] u8 digits) { return \"\"; } \
    str[6] format_bool(bool value) { return \"\"; } \
    str[12] format_Entry(in Entry value) { return \"\"; } \
    str[6] make(u8 n) { return \"\"; } u8 read(str text) { return 1; } \
    str[7] format_i16(i16 value) { return \"\"; } \
    bool get_str_ptr(const str a, u8 k, out const char* b) \
    { b = a; return k == 0; } ";

/// List the last functions of a program.
///
/// # Arguments
/// * `source` - The function `f`, behind the names from above.
///
/// # Returns
/// All functions from `f` on, as text, without the lines of the source.
fn list_functions(source: &str) -> Vec<String> {
    let program = translate_file(&format!("{NAMES}{source}"));
    let functions = program.functions.iter().map(|f| f.as_ref().unwrap());
    let functions = functions.skip_while(|function| function.name != "f");
    let functions = functions.map(|function| {
        let text = function.to_string();
        let lines = text.lines().map(|line| {
            line.split(" line ").next().unwrap().trim().to_string()
        });
        lines.collect::<Vec<_>>().join(" / ")
    });
    functions.collect()
}

/// Verify the block and the function for all kinds of pieces.
#[test]
fn verify_pieces() {
    let source = "void f(const str a, u16 w, char c) \
        { print(5, $\"{a}: {w:D3}{c}{g}\"); }";
    let functions = list_functions(source);
    assert_eq!(
        functions[0],
        "void f(u16 a, u16 w, u8 c) / bytes in memory: t1 (18) / start: / \
         store u16 a at &t1 + 6 / store u16 w at &t1 + 8 / store u8 c at &t1 + \
         10 / store u8 0 at &t1 + 11 / callback f.1.pieces(&t1, ...) at &t1 / \
         call print(5, &t1) / return"
    );
    assert_eq!(
        functions[1],
        "u8 f.1.pieces(u16 block, u8 number, out u16 text) / variables: u16 \
         t1, u16 t2, u16 t3, u16 t4, u16 t5, u16 t6 / start: / switch number / \
         0: go to piece / 1: go to piece.2 / 2: go to piece.3 / 3: go to \
         piece.4 / 4: go to piece.5 / else go to none / piece: / t1 = block + \
         6 / t2 = load u16 at t1 / return 1, t2 / piece.2: / return 1, \
         &string.2 / piece.3: / t3 = block + 12 / t4 = \
         block + 8 / t5 = load u16 at t4 / call format_u16_D(t3, 6, t5, 3) / \
         return 1, t3 / \
         piece.4: / t6 = block + 10 / return 1, t6 / piece.5: / return 1, &g / \
         none: / return 0, 0"
    );
    assert_eq!(functions.len(), 2);
}

/// Verify that the attributes of a function that makes a string count, too.
#[test]
fn verify_conventions() {
    let source = "void f(u16 w) { print(5, $\"{NAME}{w:D3}\"); }";
    let program = translate_file(&format!("{NAMES}{source}"));
    let function = program.functions.last().unwrap().as_ref().unwrap();
    let steps = function.blocks.iter().flat_map(|block| &block.steps);
    let calls = steps.filter_map(|step| match &step.kind {
        StepKind::Call(call) => call.convention.arguments.last(),
        _ => None,
    });
    let names = calls.map(|route| match route {
        Route::Register(register) => register.get_name(),
        _ => "none",
    });
    assert_eq!(names.collect::<Vec<_>>(), ["B"]);
}

/// Verify how many bytes a block has: 6 for the code, then the values, and one
/// place for all numbers.
#[test]
fn verify_blocks() {
    for (string, size) in [
        ("$\"{rows[n]}!\"", 8),
        ("$\"{NAME}{l}{'x'}\"", 8),
        ("$\"{c}\"", 8),
        ("$\"{n}\"", 11),
        ("$\"{n}{n}{n}\"", 13),
        // The longest one counts, wherever it is.
        ("$\"{n}{i}{n}\"", 17),
        ("$\"{i}{n}\"", 16),
        ("$\"{n}{5}!\"", 11),
        // A width only counts in the place for all.
        ("$\"{n,9}\"", 17),
        ("$\"{n,2}{l,-4}\"", 14),
        ("$\"{g,9}\"", 16),
        ("$\"{$\"{n}{c}\",6}\"", 15),
        // The address of a struct, or nothing if this never changes. The place
        // is for the result of its function.
        ("$\"{e}{entry}\"", 20),
        ("$\"{n == 1}\"", 13),
        // All bytes of a result and of a copy.
        ("$\"{make(n)}{n}\"", 17),
        ("$\"{(str[5])g}!\"", 11),
        ("$\"{read(l)}{l}\"", 13),
        ("$\"{l}{read(l)}\"", 15),
        ("$\"{e}{e.n++}\"", 29),
        ("$\"{(n == 1 ? l : g)}!\"", 8),
    ] {
        let string = string.replacen("$\"", "$\"{NAME}", 1);
        let source = format!(
            "void f(u8 n, i16 i, char c) {{ str[4] l = \"\"; \
             Entry e; print(5, {string}); }}"
        );
        let functions = list_functions(&source);
        let found = functions[0].split_once(" (").and_then(|_| {
            let (_, text) = functions[0].split_once("bytes in memory: ")?;
            let text = text.split(" / ").next()?;
            let mut items = text.split(", ").filter(|t| t.starts_with('t'));
            items.next()?.split(['(', ')']).nth(1).map(str::to_string)
        });
        assert_eq!(found, Some(size.to_string()), "{string}: {functions:?}");
    }
}

/// Verify a string without a block: everything in it has an address that never
/// changes. Its function is called directly.
#[test]
fn verify_missing_block() {
    let source = "void f() { print(5, $\"{NAME}{g}b{rows[1]}{entry.name}\"); }";
    let functions = list_functions(source);
    assert_eq!(
        functions[0],
        "void f() / start: / call print(5, &f.1.pieces) / return"
    );
    assert!(
        functions[1].starts_with(
            "u8 f.1.pieces(u8 number, out u16 text) / variables: u16 t1 / \
             start: / switch number / 0: go to piece / "
        ),
        "{}",
        functions[1]
    );
    for text in ["return 1, &g", "return 1, &rows + 4", "return 0, 0"] {
        assert!(functions[1].contains(text), "{text}: {}", functions[1]);
    }
    assert_eq!(functions.len(), 2);
}

/// Verify that a block that is not needed leaves no gap between the buffers of
/// a statement. Each one goes below the one before it.
#[test]
fn verify_order_without_block() {
    let source = "void three(const str a, str_callback p, str_callback q) {} \
        void f(const str a) { three(make(1), $\"{NAME}{g}\", a); }";
    let program = translate_file(&format!("{NAMES}{source}"));
    let functions = program.functions.iter().map(|f| f.as_ref().unwrap());
    let function = functions.into_iter().find(|f| f.name == "f").unwrap();
    let items = function.items.iter().filter(|item| item.is_temporary);
    let previous: Vec<_> = items.map(|item| item.previous).collect();
    assert_eq!(previous, [None, Some(0)]);
}

/// Verify that each string has a function of its own, also in one statement
/// and one inside of another. Its name depends on the function with it.
#[test]
fn verify_names() {
    let source = "void f(u8 n) { print(1, $\"{NAME}{n}\"); \
        print(2, $\"{n}{NAME}\"); } \
        void g2(u8 n) { print(1, $\"{NAME}{n}\"); }";
    let functions = list_functions(source);
    let names = functions.iter().map(|text| text.split('(').next().unwrap());
    let names: Vec<_> = names.collect();
    assert_eq!(
        names,
        [
            "void f",
            "u8 f.1.pieces",
            "u8 f.2.pieces",
            "void g2",
            "u8 g2.1.pieces"
        ]
    );
}

/// Verify which strings need no function of their own.
#[test]
fn verify_single_pieces() {
    for (body, count) in [
        ("print(5, $\"{g}\");", 1),
        ("print(5, $\"{make(1)}\");", 1),
        ("print(read(g), $\"{g}\");", 1),
        ("print(5, $\"{NAME}{read(g)}\");", 2),
        ("print(5, NAME + g);", 2),
        ("print(5, \"a\" + g);", 2),
        // A buffer is smaller here.
        ("print(5, $\"{g}{read(g)}\");", 1),
        ("print(5, $\"{g,5}\");", 1),
    ] {
        let functions = list_functions(&format!("void f() {{ {body} }}"));
        assert_eq!(functions.len(), count, "{body}");
        let is_whole = functions[0].contains("callback get_str_ptr(")
            || functions[0].contains("&callback.1)");
        assert_eq!(is_whole, count == 1, "{body}");
    }
}

/// Verify that stars still take the place of a value that is behind a `?`,
/// where the block only has the address of its characters.
#[test]
fn verify_stars() {
    let body = "print(5, $\"{NAME}{(w == 1 ? $\"{w:D3}\" : \"ab\"),3}\");";
    for (pragma, step) in [
        (
            "#pragma stroverflow(stars)\n",
            "append_str_or_stars(t2, 4, t4)",
        ),
        ("", "append_str(t2, 4, t4)"),
    ] {
        let source = format!("{pragma}void f(u16 w) {{ {body} }}");
        let functions = list_functions(&format!("\n{source}"));
        assert!(functions[1].contains(step), "{step}: {}", functions[1]);
    }
}
