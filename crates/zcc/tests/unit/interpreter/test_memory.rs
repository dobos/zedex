//! Tests of the memory of the interpreter.

use super::*;
use crate::directives::Definitions;
use crate::interpreter::run_call;
use crate::lowering::tests::translate_file;

/// Run calls one after the other.
///
/// # Arguments
/// * `source` - The program.
/// * `calls` - The calls.
///
/// # Returns
/// Their results or what is wrong, and at the end what memory was used.
fn run_calls(source: &str, calls: &[&str]) -> Vec<String> {
    let program = translate_file(source);
    let mut memory = Memory::new(&program);
    let mut results = Vec::new();
    for call in calls {
        let result = run_call(call, &program, &Definitions::new(), &mut memory);
        results.push(match result {
            Ok(values) if values.is_empty() => "nothing".to_string(),
            Ok(values) => values[0].to_string(),
            Err(text) => text,
        });
    }
    results.push(memory.describe_use());
    results
}

/// Verify that variables without a start value are 0, but no others.
#[test]
fn verify_zeros() {
    let source = "section ROM { start = 0; size = 100; default; \
        variables = RAM; } section RAM { start = 200; size = 100; noload; } \
        u16 a; u8[20] b; u8 f() { static u8 n; return n++; } \
        u16 get() { return a + b[19]; }";
    let results = run_calls(source, &["get()", "f()", "f()"]);
    assert_eq!(results[..3], ["0", "0", "1"]);
}

/// Verify that global and static variables keep their values.
#[test]
fn verify_kept_values() {
    let source = "u16 sum = 1000; u8 count() { static u8 n = 5; return ++n; } \
        u16 add(u8 a) { sum += a; return sum; }";
    let calls = ["count()", "count()", "add(50)", "add(1)"];
    let expected = [
        "6",
        "7",
        "1050",
        "1051",
        "memory used for variables: 3 bytes\n",
    ];
    assert_eq!(run_calls(source, &calls), expected);
}

/// Verify how much memory is reported: of the locals, only the most that a
/// function needs at the same time.
#[test]
fn verify_use() {
    let source = "const char[] t = \"ab\"; u8 g; [at(9)] extern u8 e; \
        void f() { u8[10] a; a[0] = 1; } void h() { u8[4] a; a[0] = 1; } \
        u8 k(u8 a) { return a; }";
    let expected = "memory used for variables: 11 bytes\n\
        memory used for constants and strings: 3 bytes\n";
    let results = run_calls(source, &["f()", "h()", "f()", "k(1)"]);
    assert_eq!(results.last().unwrap(), expected);
    assert_eq!(run_calls("u8 k(u8 a) { return a; }", &["k(1)"]), ["1", ""]);
}

/// Verify that reading without a value is noticed.
#[test]
fn verify_missing_values() {
    let source = "#pragma unassigned on\n u8[3] a = { 1, 2, 3 };\n\
        extern u8 e; [at(0x5C08)] extern u8 k; u8* kept;\n\
        u8 get(u8 i) { return a[i]; }\n\
        u16 half() { u16[1] b; *(u8*)b = 1; return b[0]; }\n\
        u8 outside() { return e; } u8 key() { return k; }\n\
        u8 lost() { u8[2] c; c[1] = 7; kept = c; return c[1]; }\n\
        u8 again() { return kept[1]; }";
    let calls = [
        "get(2)",
        "get(3)",
        "half()",
        "outside()",
        "key()",
        "lost()",
        "again()",
    ];
    let expected = [
        "3",
        "line 4: nothing was stored at the address 4 yet",
        "line 5: nothing was stored at b + 1 yet",
        "line 6: e is extern without [at], so nobody knows its address",
        "line 6: nothing was stored at k yet",
        "7",
        "line 8: nothing was stored at the address 21 yet",
        "memory used for variables: 7 bytes\n",
    ];
    assert_eq!(run_calls(source, &calls), expected);
}

/// Verify that other variables stay away from fixed addresses, and that
/// something too large is noticed.
#[test]
fn verify_places() {
    let source = "[at(3)] u8 a = 1; u8[2] b = { 2, 3 }; u8[60000] c; \
        u8[9000] d; u16 get() { return (u16)&b[0]; } \
        u8 far() { return d[0]; } \
        u8 fixed() { return *(u8*)3; }";
    let calls = ["get()", "far()", "fixed()"];
    let results = run_calls(source, &calls);
    let expected = ["5", "line 1: there is no memory left for d", "1"];
    assert_eq!(results[..3], expected);
}

/// Verify copying and clearing. Bytes without a value stay without one.
#[test]
fn verify_copies() {
    let mut memory = Memory::new(&translate_file(""));
    memory.store(NumberType::U8, 10, 1);
    memory.store(NumberType::U8, 12, 3);
    memory.store(NumberType::U8, 21, 9);
    memory.copy_bytes(3, 20, 10);
    assert_eq!(memory.load(NumberType::U8, 20), Ok(1));
    assert!(memory.load(NumberType::U8, 21).is_err());
    assert_eq!(memory.load(NumberType::U8, 22), Ok(3));
    memory.copy_bytes(3, 20, 20);
    assert_eq!(memory.load(NumberType::U8, 22), Ok(3));
    memory.write_zeros(3, 20);
    assert_eq!(memory.load(NumberType::U16, 21), Ok(0));
}

/// Verify the order of bytes, and what follows the last address.
#[test]
fn verify_bytes() {
    let mut memory = Memory::new(&translate_file(""));
    memory.store(NumberType::U16, 0xFFFF, 0x1234);
    assert_eq!(memory.load(NumberType::U8, 0xFFFF), Ok(0x34));
    assert_eq!(memory.load(NumberType::U8, 0), Ok(0x12));
    memory.store(NumberType::I16, 10, -2);
    assert_eq!(memory.load(NumberType::I16, 10), Ok(-2));
    assert_eq!(memory.load(NumberType::U16, 10), Ok(0xFFFE));
    assert_eq!(memory.load(NumberType::I8, 11), Ok(-1));
}

/// Verify that functions which call each other need their memory together.
#[test]
fn verify_use_of_calls() {
    let source = "u8 g(u8 n) { u8[10] a; a[0] = n; return a[0]; } \
        u8 f(u8 n) { u8[3] b; b[0] = g(n); return b[0] + g(n); }";
    let results = run_calls(source, &["f(4)", "g(4)"]);
    let expected = "memory used for variables: 13 bytes\n";
    assert_eq!(results, ["8", "4", expected]);
}

/// Verify second buffers from the library. The interpreter has its own memory
/// for them, so the program does not need the functions.
#[test]
fn verify_reserved_buffers() {
    let source = "#pragma strbuffer(library)\n#pragma warning(C1010, off)\n\
        str[6] a = \"xy\"; \
        void change(str text) { text = \"(\" + text + ')'; } \
        char get(u8 i) { a = \"<\" + a; change(a); return a[i]; }";
    let results = run_calls(source, &["get(0)", "get(2)", "get(4)"]);
    // (<xy) and then (<(<x and (<(<(
    assert_eq!(results[..3], ["40", "40", "40"]);
}

/// Verify the operations with strings, and that a missing 0 is noticed.
#[test]
fn verify_strings() {
    let source = "str[4] a = \"xy\"; char[2] b = { 'p', 'q' }; \
        u8 add(char c) { a += c; return sizeof(a); } \
        char get(u8 i) { return a[i]; } \
        bool compare() { return a == \"xyz\"; } \
        bool compare_open() { return (const str)b == \"pq\"; }";
    let calls = [
        "compare()",
        "add('z')",
        "compare()",
        "add('!')",
        "compare()",
        "get(3)",
        "compare_open()",
    ];
    let results = run_calls(source, &calls);
    let missing = "line 1: nothing was stored at the address";
    // A value that does not fit can become stars, as in the last two calls.
    let source = "#pragma stroverflow(stars)\n\
        str[5] a; str[5] format_u16(u16 n) { \
        return n > 99 ? \"100\" : \"9\"; } \
        char get(u8 i, u16 n) { a = $\"<{n}>\"; return a[i]; } \
        char get_last(u8 i, u16 n) { a = $\"<<{n}>\"; return a[i]; }";
    let calls = ["get(3, 100)", "get(4, 100)", "get(2, 9)", "get_last(2, 9)"];
    let mut found = run_calls(source, &calls);
    found.extend(run_calls(source, &["get_last(3, 100)", "get_last(2, 100)"]));
    found.retain(|text| !text.starts_with("memory"));
    assert_eq!(found, ["48", "0", "62", "57", "42", "42"]);
    // 9 as `_9` and `9_`, and 100 as `**`. The last one has no space.
    let source = "#pragma stroverflow(stars)\n\
        str[7] a; str[5] format_u16(u16 n) { \
        return n > 99 ? \"100\" : \"9\"; } \
        char get(u8 i, u16 n) { a = $\"{n,2}{n,-2}<\"; return a[i]; }";
    let calls = [0, 1, 2, 3, 4, 5].map(|i| format!("get({i}, 9)"));
    let calls = calls.iter().map(String::as_str).collect::<Vec<_>>();
    let mut found = run_calls(source, &calls);
    found.extend(run_calls(source, &["get(0, 100)", "get(3, 100)"]));
    found.retain(|text| !text.starts_with("memory"));
    assert_eq!(found, ["32", "57", "57", "32", "60", "0", "42", "42"]);
    assert_eq!(results[..6], ["0", "4", "1", "4", "1", "0"]);
    assert!(results[6].starts_with(missing), "{}", results[6]);
}

/// Verify callbacks for strings. Those of a function are gone when it ends, but
/// not those of strings that are always there.
#[test]
fn verify_callbacks() {
    let source = "function bool str_callback(u8 number, out const char* text); \
        bool get_str_ptr(const str a, u8 k, out const char* b) { \
        b = a; return false; } \
        bool get_const_str_ptr(u8 k, out const char* b) { \
        b = \"\"; return false; } \
        str[4] line = \"xyz\"; str_callback kept; \
        char get_own(u8 k) { str[4] own = \"uvw\"; return get(own, k); } \
        char get(str_callback p, u8 k) { const char* text; kept = p; \
        return p(k, out text) ? text[1] : '-'; } \
        char get_line(u8 k) { return get(line, k); } \
        char get_constant(u8 k) { return get(\"abc\", k); } \
        char get_kept() { const char* text; \
        return kept(0, out text) ? text[2] : '-'; }";
    // The library has nothing to do with it.
    let calls = ["get_line(0)", "get_line(1)", "get_kept()"];
    let results = run_calls(source, &calls);
    assert_eq!(results[..3], ["121", "45", "122"]);
    let calls = ["get_own(0)", "get_own(1)", "get_kept()"];
    let results = run_calls(source, &calls);
    assert_eq!(results[..2], ["118", "45"]);
    let missing = "line 1: there is no function at the address";
    assert!(results[2].starts_with(missing), "{}", results[2]);
    let calls = ["get_constant(0)", "get_constant(1)", "get_kept()"];
    let results = run_calls(source, &calls);
    assert_eq!(results[..3], ["98", "45", "99"]);
}

/// Verify callbacks for a string in pieces. Its function runs like any other,
/// and gets the values from before the call.
#[test]
fn verify_split_callbacks() {
    let source = "function bool str_callback(u8 number, out const char* text); \
        str[4] format_u8(u8 value) { return \"\" + (char)(value + '0'); } \
        u8 n; str[4] line = \"xyz\"; \
        u16 get(str_callback p, u8 k) { const char* text; n = 5; \
        return p(k, out text) ? (u8)text[0] : 0; } \
        u16 f(u8 k) { n = 3; return get($\"a{n}{line}{n++}\", k); }";
    let calls = ["f(0)", "f(1)", "f(2)", "f(3)", "f(4)", "f(255)"];
    let results = run_calls(source, &calls);
    assert_eq!(results[..6], ["97", "51", "120", "51", "0", "0"]);
}
