//! Tests of the interpreter.

use super::*;
use crate::lowering::tests::translate_file;

/// Run a call.
///
/// # Arguments
/// * `source` - The program.
/// * `call` - The call.
///
/// # Returns
/// The result as text, or what is wrong.
fn run_text(source: &str, call: &str) -> String {
    let program = translate_file(source);
    let mut memory = Memory::new(&program.data);
    let definitions = Definitions::from([("FIVE".to_string(), 5)]);
    match run_call(call, &program, &definitions, &mut memory) {
        Ok(Some(value)) => value.to_string(),
        Ok(None) => "nothing".to_string(),
        Err(text) => text,
    }
}

/// Verify that results have the bits and the sign of their type.
#[test]
fn verify_results() {
    let source = "u8 add(u8 a, u8 b) { return a + b; } \
        i8 negate(i8 a) { return -a; } \
        u16 widen(i8 a) { return (u16)a; } \
        i16 shift(i16 a, u8 b) { return a >> b; } \
        u8 raise(u8 a, u8 b) { return a << b; } \
        bool compare(u16 a, u16 b) { return a > b; } \
        void rest(u8 a) { a++; }";
    for (call, expected) in [
        ("add(200, 100)", "44"),
        ("add(FIVE, 'A')", "70"),
        ("negate(-128)", "-128"),
        ("widen(-1)", "65535"),
        ("shift(-300, 4)", "-19"),
        ("shift(-300, 200)", "-1"),
        ("raise(1, 7)", "128"),
        ("raise(1, 8)", "0"),
        ("compare(40000, 5)", "1"),
        ("rest(1)", "nothing"),
    ] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
}

/// Verify the functions of the example.
#[test]
fn verify_example() {
    let source = include_str!("../../../../examples/zc/steps.zc");
    for (call, expected) in [
        ("mix(1, 6)", "49"),
        ("add(200, 100)", "300"),
        ("count_twice(5)", "10"),
        ("share(9)", "40"),
        ("reuse(-3)", "303"),
        ("is_between(100, 50)", "1"),
        ("is_between(201, 50)", "0"),
        ("count_bits(255)", "8"),
        ("count_bits(0)", "0"),
        ("add_odd(9)", "25"),
        ("add_odd(255)", "10000"),
        ("get_days(2, 1)", "29"),
        ("get_days(9, 0)", "30"),
        ("get_days(12, 0)", "31"),
    ] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
}

/// Verify the functions of the example with arrays and pointers.
#[test]
fn verify_memory_example() {
    let source = include_str!("../../../../examples/zc/memory.zc");
    for (call, expected) in [
        ("find_largest()", "9"),
        ("get_entry(1, 0)", "400"),
        ("get_entry(0, 2)", "300"),
        ("get_entry(1, 2)", "0"),
        ("add_entries()", "1000"),
        ("change_once(3)", "4"),
        ("exchange(3, 10)", "7"),
        ("mirror(1)", "128"),
        ("mirror(0x35)", "172"),
        ("get_length(0)", "4"),
        ("get_length(4)", "0"),
    ] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
}

/// Verify the functions of the example with structs.
#[test]
fn verify_structure_example() {
    let source = include_str!("../../../../examples/zc/structures.zc");
    for (call, expected) in [
        ("get_column(1)", "30"),
        ("move_all(3)", "37"),
        ("exchange()", "500"),
        ("get_days(2)", "28"),
        ("count_down(1)", "7"),
        ("add_corners(5)", "15"),
    ] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
}

/// Verify what goes wrong while a function runs.
#[test]
fn verify_faults() {
    let source = "#pragma unassigned on\n#pragma unreturned on\n\
        u8 divide(u8 a) {\nreturn 10 / a; }\n\
        u8 read() { u8 a;\nreturn a; }\nu8 forget() {}\n\
        void hang() { while (true) {} }";
    for (call, expected) in [
        ("divide(3)", "3"),
        ("divide(0)", "line 4: this divides by 0"),
        ("read()", "line 6: a has no value yet"),
        ("forget()", "line 7: forget ends without a result"),
        ("hang()", "line 8: no end after 10000000 steps"),
    ] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
}

/// Verify calls that are not possible.
#[test]
fn verify_wrong_calls() {
    let source = "u8 f(u8 a) { return a; } void g() { g(); }";
    for (call, expected) in [
        ("f(256)", "256 does not fit into u8 a"),
        ("f(-1)", "-1 does not fit into u8 a"),
        ("f()", "f needs 1 argument, not 0"),
        ("f", "this is no call, as in f(1, 2)"),
        ("(f)(1) + 1", "this is no call, as in f(1, 2)"),
        ("f(out)", "only numbers are possible here"),
        ("h()", "there is no function h with code"),
        ("g()", "g, line 1: calls and asm cannot be translated yet"),
    ] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
    assert!(run_text(source, "f(SIX)").contains("SIX is unknown"));
}
