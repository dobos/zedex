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
    let mut memory = Memory::new(&program);
    let definitions = Definitions::from([("FIVE".to_string(), 5)]);
    match run_call(call, &program, &definitions, &mut memory) {
        Ok(values) if values.is_empty() => "nothing".to_string(),
        Ok(values) => {
            let values = values.iter().map(ToString::to_string);
            values.collect::<Vec<_>>().join(", ")
        }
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
    let source = include_str!("../../../../examples/steps.zc");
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
    let source = include_str!("../../../../examples/memory.zc");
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
    let source = include_str!("../../../../examples/structures.zc");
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
    let source = "u8 f(u8 a) { return a; } void g() { asm { NOP } }";
    for (call, expected) in [
        ("f(256)", "256 does not fit into u8 a"),
        ("f(-1)", "-1 does not fit into u8 a"),
        ("f()", "f needs 1 argument, not 0"),
        ("f", "this is no call, as in f(1, 2)"),
        ("(f)(1) + 1", "this is no call, as in f(1, 2)"),
        ("f(out)", "only numbers are possible here"),
        ("h()", "there is no function h with code"),
        ("g()", "line 1: asm only runs on the Z80"),
    ] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
    assert!(run_text(source, "f(SIX)").contains("SIX is unknown"));
}

/// Verify the functions of the example with calls.
#[test]
fn verify_calls_example() {
    let source = include_str!("../../../../examples/calls.zc");
    for (call, expected) in [
        ("divide_by_ten(57, out)", "5, 7"),
        ("add_digits(1234)", "10"),
        ("drop_digit(1234)", "123"),
        ("count_ways(10)", "89"),
        ("turn_cursor()", "503"),
        ("measure_turned()", "11"),
    ] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
}

/// Verify the functions of the example with operators between structs.
#[test]
fn verify_operator_example() {
    let source = include_str!("../../../../examples/z80/foreign.zc");
    for (call, expected) in [
        ("add_points()", "46"),
        ("is_in_front()", "0"),
        (
            "show_square()",
            "line 84: there is no function calculate with code",
        ),
    ] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
}

/// Verify that each call has variables of its own, also in memory.
#[test]
fn verify_recursion() {
    let source = "struct P { u8 x; u8[2] y; } \
        u16 add(u8 n) { u8[2] a = { n, 1 }; if (n == 0) { return 0; } \
            u16 rest = add(n - 1); return rest + a[0]; } \
        u8 change(P p, u8 n) { p.x++; if (n != 0) { change(p, n - 1); } \
            return p.x; } \
        u8 keep() { P p = { 5 }; change(p, 3); return p.x; }";
    for (call, expected) in [("add(100)", "5050"), ("keep()", "5")] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
}

/// Verify what is reported for calls that cannot run.
#[test]
fn verify_impossible_calls() {
    let source = "struct P { u8 x; } extern void far(); \
        P make() { return { 1 }; } \
        u8 get(P p) { return p.x; } void split(out u8 a) { a = 1; } \
        void call() { far(); } \
        u8 sink(u8 n) { return sink(n + 1); } \
        u8 read() { P p; return get(p); }";
    for (call, expected) in [
        ("call()", "line 1: there is no function far with code"),
        (
            "sink(0)",
            "line 1: more than 500 calls inside of each other",
        ),
        (
            "make()",
            "make returns a struct or a string, which has no number",
        ),
        ("get(1)", "only numbers are possible here"),
        ("split(1)", "a is a result, so write out"),
        ("split(out)", "1"),
        ("read()", "line 1: nothing was stored at p yet"),
    ] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
}

/// Verify the example for function pointers.
#[test]
fn verify_pointer_example() {
    let source =
        include_str!("../../../../examples/z80/spectrum/basic48/pointers.zc");
    for (call, expected) in [
        ("calculate(0, 9, 5)", "14"),
        ("calculate(1, 9, 5)", "4"),
        ("calculate(2, 9, 5)", "9"),
        ("find_largest()", "9"),
        ("add_all()", "17"),
        ("press_twice()", "5"),
    ] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
    let message = run_text(source, "start_again()");
    assert!(message.ends_with(": this calls the address 0"), "{message}");
}

/// Verify which function a pointer calls, and when it is read.
#[test]
fn verify_pointers() {
    let source = "function void H(u8); function H C(H, H*); struct S { u8 x; \
            u8 y; } function S M(in S); function u8 F(u8); \
        S make(in S v) { return { v.y, v.x }; } S s = { 1, 2 }; \
        void on(u8 key) { s.x = key; } void off(u8 key) { s.y = key; } \
        u8 add(u8 a) { return a + 10; } u8 same(u8 a) { return a; } \
        H pick(H a, H* b) { return *b; } H h = on; H[2] hs = { on, off }; \
        u8 sum() { return s.x * 10 + s.y; } \
        u8 table() { h(5); h = hs[1]; h(6); return sum(); } \
        u8 swap() { M m = make; s = m(s); return sum(); } \
        u8 chain() { C c = pick; c(on, &hs[1])(9); return s.y; } \
        u8 choose(bool c) { (c ? on : off)(8); return sum(); } \
        u8 local() { H[2] u = { h, off }; u[1](7); return sum(); } \
        u8 old(F p) { return p((p = same) == same ? 1 : 2); } \
        u8 save() { return old(add); } \
        u8 follow(F p) { return (*p)((p = &same) == same ? 1 : 2); } \
        u8 convert() { h = &on; (*h)(3); (*hs[1])(4); \
            return (*add)(sum()) + follow(&add); } \
        void lose() { H t = (H)(&s); t(1); }";
    for (call, expected) in [
        ("table()", "56"),
        ("swap()", "21"),
        ("chain()", "9"),
        ("choose(true)", "82"),
        ("choose(false)", "18"),
        ("local()", "17"),
        ("save()", "11"),
        ("convert()", "55"),
        ("lose()", "line 1: there is no function at s"),
    ] {
        assert_eq!(run_text(source, call), expected, "{call}");
    }
}

/// Verify that the routine of the library sets only what is in an `extern`
/// section.
#[test]
fn verify_memory_table() {
    let library = [
        include_str!("../../../../library/generic/memory_table.zc"),
        include_str!("../../../../library/generic/memory.zc"),
    ];
    let library = library.concat().replace("import <memory_table.zc>;", "");
    let source = "[at(0), size(100), default] section ROM; \
        [at(200), size(100)] extern section RAM; u8 stored = 1; \
        [section(RAM)] u8 a = 5; [section(RAM)] u8[3] b; \
        [section(RAM)] u8 c = 6; [at(210)] u8 d = 7; \
        u16 get() { return a + b[1] + c + d + (u16)stored * 100; } \
        u16 test() { a = 2; b[1] = 3; c = 1; d = 1; stored = 4; \
            set_memory(MEMORY_TABLE); return get(); }";
    let source = format!("{source}\n{library}");
    assert_eq!(run_text(&source, "get()"), "118");
    assert_eq!(run_text(&source, "test()"), "418");
}
