//! Tests of operators that become calls.

use super::*;
use crate::lowering::tests::translate_file;

/// The heads of all functions, without what they do.
const FUNCTIONS: &str = "extern u8 multiply_u8(u8 a, u8 b); \
    extern u16 multiply_u16(u16 a, u16 b); \
    extern u8 divide_u8(u8 a, u8 b, out u8 c); \
    extern i8 divide_i8(i8 a, i8 b, out i8 c); \
    extern u16 divide_u16(u16 a, u16 b, out u16 c); \
    extern i16 divide_i16(i16 a, i16 b, out i16 c); ";

/// Verify which function each operator calls.
#[test]
fn verify_calls() {
    for (kind, operator, expected) in [
        ("u8", "*", "t1 = call multiply_u8(a, b)"),
        ("i8", "*", "t1 = call multiply_u8(a, b)"),
        ("u16", "*", "t1 = call multiply_u16(a, b)"),
        ("i16", "*", "t1 = call multiply_u16(a, b)"),
        ("u8", "/", "t1, - = call divide_u8(a, b)"),
        ("i8", "%", "-, t1 = call divide_i8(a, b)"),
        ("u16", "%", "-, t1 = call divide_u16(a, b)"),
        ("i16", "/", "t1, - = call divide_i16(a, b)"),
        // These stay as they are.
        ("u8", "+", "t1 = a + b"),
    ] {
        let source = format!(
            "{FUNCTIONS} {kind} f({kind} a, {kind} b) \
             {{ return a {operator} b; }}"
        );
        let functions = prepare_functions(&translate_file(&source));
        let function = functions[0].as_ref().unwrap();
        let step = &function.blocks[0].steps[0];
        assert_eq!(function.describe_step(step), expected, "{source}");
    }
}

/// Verify the messages if there is no function that fits.
#[test]
fn verify_missing() {
    for (source, expected) in [
        ("u8 f(u8 a) { return a * 3; }", ""),
        (
            "u8 f(u8 a) { return a * a; }",
            "* needs the function multiply_u8; import <arithmetic.zc>; has \
             it, with the option -L library",
        ),
        (
            "u8 f(u8 a) { return a % 3; } u8 divide_u8(u8 a, u8 b) \
             { return a; }",
            "% needs the function divide_u8 with other types: \
             u8 divide_u8(u8, u8, out u8)",
        ),
    ] {
        let functions = prepare_functions(&translate_file(source));
        let text = match &functions[0] {
            Ok(_) => "",
            Err(Fault::Mistake(0, problem)) => &problem.text,
            Err(fault) => panic!("{fault:?}"),
        };
        assert_eq!(text, expected, "{source}");
    }
}

/// Verify the function that writes callbacks. It is only used if there are at
/// least two, and if it has the right types.
#[test]
fn verify_callbacks() {
    let names = "function bool Piece(u8 k, out const char* b); \
        void show(Piece p) {} bool produce_str(const str a, u8 k, \
        out const char* b) { b = a; return k == 0; } ";
    let writer = "extern void store_str_callback([register(HL)] char* a, \
        [register(DE)] const str b); ";
    let direct = "callback produce_str(b, ...) at &t1";
    for (writer, body, expected) in [
        (
            writer,
            "show(b); show(b);",
            "call store_str_callback(&t1, b)",
        ),
        (writer, "show(b);", direct),
        ("", "show(b); show(b);", direct),
        (
            "extern void store_str_callback(u16 a, const str b); ",
            "show(b); show(b);",
            direct,
        ),
    ] {
        let source = format!("{names}{writer}void f(const str b) {{ {body} }}");
        let functions = prepare_functions(&translate_file(&source));
        let Some(Ok(function)) = functions.into_iter().last() else {
            panic!("{body}");
        };
        let step = function.describe_step(&function.blocks[0].steps[0]);
        assert_eq!(step, expected, "{writer}{body}");
    }
}

/// Verify the functions for steps with strings.
#[test]
fn verify_strings() {
    let functions = "extern char* append_str([register(HL)] char* a, \
        [register(A)] u8 b, [register(DE)] const str c, \
        [register(A)] out u8 d); ";
    let program = "str[9] a; void f(const str b) { a = b; }";
    let prepare = |source: &str| {
        let functions = prepare_functions(&translate_file(source));
        match functions.into_iter().next().unwrap() {
            Ok(function) => {
                function.describe_step(&function.blocks[0].steps[0])
            }
            Err(Fault::Mistake(0, problem)) => problem.text,
            Err(fault) => panic!("{fault:?}"),
        }
    };
    assert_eq!(
        prepare(&format!("{functions}{program}")),
        "call append_str(&a, 9, b)"
    );
    assert_eq!(
        prepare(program),
        "writing a string needs the function append_str; import \
         <strings.zc>; has it, with the option -L library"
    );
    let source = "bool f(const str a, const str b) { return a == b; } \
                  bool is_equal_str(char* a, const str b) { return true; }";
    assert_eq!(
        prepare(source),
        "comparing strings needs the function is_equal_str with other \
         types: bool is_equal_str(const str, const str)"
    );
    let source = "#pragma strbuffer(library)\n#pragma warning(C1010, off)\n\
                  str[9] a; void f(const str b) { a = b + a; }";
    assert_eq!(
        prepare(source),
        "#pragma strbuffer(library) needs the function reserve_str; import \
         <strbuffer.zc>; has it, with the option -L library"
    );
    let descriptions = StringOperation::ALL.map(describe_string_function);
    assert_eq!(
        descriptions,
        [
            "char* append_str(char*, u8, const str, out u8)",
            "char* append_char(char*, u8, char, out u8)",
            "char* append_value(char*, u8, const str, out u8)",
            "char* align_right(char*, u8, u8, out u8)",
            "char* align_left(char*, u8, out u8)",
            "char* find_end(char*, u8, out u8)",
            "bool is_equal_str(const str, const str)",
            "char* reserve_str(u8)",
            "void release_str(char*)",
        ]
    );
}
