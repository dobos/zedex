//! Tests of strings that are given piece by piece.

use crate::intermediate::{Route, StepKind};
use crate::lowering::tests::translate_file;

/// What the statements below can use.
const NAMES: &str = "function bool Piece(u8 number, out const char* text); \
    void print(u8 row, Piece p) {} str[8] g; str[2][4] rows; \
    const str NAME = \"Ada\"; struct Entry { u8 n; str[9] name; } Entry entry; \
    str[4] format_u8(u8 value) { return \"\"; } \
    str[6] format_u16_D(u16 value, [register(B)] u8 digits) { return \"\"; } \
    str[7] format_i16(i16 value) { return \"\"; } \
    bool produce_str(const str a, u8 k, out const char* b) \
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
         &string.2 / piece.3: / t3 = block + 8 / t4 = load u16 at t3 / t5 = \
         block + 12 / call format_u16_D(t5, 6, t4, 3) / return 1, t5 / \
         piece.4: / t6 = block + 10 / return 1, t6 / piece.5: / return 1, &g / \
         none: / return 0, 0"
    );
    assert_eq!(functions.len(), 2);
}

/// Verify that the attributes of a function that makes a string count, too.
#[test]
fn verify_conventions() {
    let source = "void f(u16 w) { print(5, $\"{w:D3}\"); }";
    let program = translate_file(&format!("{NAMES}{source}"));
    let function = program.functions.last().unwrap().as_ref().unwrap();
    let steps = function.blocks.iter().flat_map(|block| &block.steps);
    let calls = steps.filter_map(|step| match &step.kind {
        StepKind::Call(call) => call.convention.arguments.last(),
        _ => None,
    });
    let names = calls.map(|route| match route {
        Route::Register(register) => register.name,
        _ => "none",
    });
    assert_eq!(names.collect::<Vec<_>>(), ["B"]);
}

/// Verify how many bytes a block has: 6 for the code, then the values, and one
/// place for all numbers.
#[test]
fn verify_blocks() {
    for (string, size) in [
        // Everything has an address that never changes.
        ("$\"a{g}b{rows[1]}c{entry.name}\"", 6),
        ("$\"{rows[n]}!\"", 8),
        ("$\"{NAME}{l}\"", 10),
        ("$\"{c}\"", 8),
        ("$\"{n}\"", 11),
        ("$\"{n}{n}{n}\"", 13),
        // The longest one counts, wherever it is.
        ("$\"{n}{i}{n}\"", 17),
        ("$\"{i}{n}\"", 16),
        ("$\"{n}{5}!\"", 11),
    ] {
        let source = format!(
            "void f(u8 n, i16 i, char c) {{ str[4] l = \"\"; \
             print(5, {string}); }}"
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

/// Verify that each string has a function of its own, also in one statement
/// and one inside of another. Its name depends on the function with it.
#[test]
fn verify_names() {
    let source = "void f(u8 n) { print(1, $\"{n}!\"); print(2, $\"{n}?\"); } \
        void g2(u8 n) { print(1, $\"{n}!\"); }";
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

/// Verify that a string whose variable can change goes to a buffer first, and
/// that one with a single piece needs no function.
#[test]
fn verify_buffers() {
    let start = "u8 read(str text) { text = \"\"; return 1; } ";
    for (body, count) in [
        ("print(5, $\"{g}{read(g)}\");", 1),
        ("print(read(g), $\"{g}!\");", 2),
        ("print(5, $\"{g}\");", 1),
        ("print(5, \"a\" + g);", 2),
    ] {
        let functions =
            list_functions(&format!("{start}void f() {{ {body} }}"));
        assert_eq!(functions.len(), count, "{body}");
        let is_whole = functions[0].contains("callback produce_str(");
        assert_eq!(is_whole, count == 1, "{body}");
    }
}
