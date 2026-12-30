//! Tests of the code for structs and lists.

use super::super::generator::tests::{list_instructions, verify_results};
use crate::lowering::tests::translate_file;
use crate::operators::prepare_functions;
use crate::target::generate_function;

/// Write a program with a struct of a certain size.
///
/// # Arguments
/// * `size` - Its size in bytes.
/// * `text` - The functions. The struct is `S`, its bytes are `b`.
///
/// # Returns
/// The source.
fn write_source(size: i64, text: &str) -> String {
    format!("struct S {{ u8[{size}] b; }} S x; S y; {text}")
}

/// Verify how bytes are copied and cleared.
#[test]
fn verify_instructions() {
    for (size, text, expected) in [
        (2, "void f() { x = y; }", "LD DE,x; LD HL,y; LDI; LDI; RET"),
        (
            5,
            "void f() { x = y; }",
            "LD DE,x; LD HL,y; LDI; LDI; LDI; LDI; LDI; RET",
        ),
        (
            6,
            "void f() { x = y; }",
            "LD DE,x; LD HL,y; LD BC,6; LDIR; RET",
        ),
        // Behind a pointer.
        (
            1,
            "void f(S* p, S* q) { *p = *q; }",
            "PUSH IX; LD IX,0; ADD IX,SP; PUSH HL; PUSH DE; LD E,(IX-2); \
             LD D,(IX-1); LD L,(IX-4); LD H,(IX-3); LDI; LD SP,IX; POP IX; \
             RET",
        ),
    ] {
        let source = write_source(size, text);
        let found = list_instructions(&source);
        assert_eq!(found.as_deref(), Ok(expected), "{source}");
    }
    // The last bytes of a list that is calculated are 0.
    for (size, expected) in [
        (3, "LD A,0; LD (HL),A; INC HL; LD (HL),A; "),
        (11, "LD D,H; LD E,L; INC DE; LD (HL),0; LD BC,9; LDIR; "),
    ] {
        let text = format!("void f(u8 a) {{ u8[{size}] b = {{ a }}; }}");
        let found = list_instructions(&text).unwrap();
        assert!(found.contains(expected), "{found}");
    }
}

/// Verify how a string is copied up to its 0. For 255 bytes, the calculation
/// has only 8 bits.
#[test]
fn verify_strings() {
    for (size, first) in [(20, 21), (255, 0)] {
        let text = format!(
            "#pragma warning(C1010, off)\n\
             str[{size}] line; void f(char c) {{ line = \"\" + c + line; }} \
             extern char* append_str([register(HL)] char* position, \
             [register(A)] u8 size, [register(DE)] const str text, \
             [register(A)] out u8 left); \
             extern char* append_char([register(HL)] char* position, \
             [register(A)] u8 size, [register(E)] char character, \
             [register(A)] out u8 left);"
        );
        let functions = prepare_functions(&translate_file(&text));
        let code = generate_function(functions[0].as_ref().unwrap()).unwrap();
        let found = code.to_string();
        let lines = found.lines().map(str::trim);
        let lines = lines.filter(|line| !line.starts_with(';'));
        let expected = format!("LD A,{first}; SUB B; LD C,A; LD B,0; LDIR;");
        let lines = lines.collect::<Vec<_>>().join("; ");
        assert!(lines.contains(&expected), "{found}");
    }
}

/// Verify how a struct goes to the stack, and comes away from it.
#[test]
fn verify_arguments() {
    for (size, expected) in [
        (1, "LD HL,x; LD E,(HL); PUSH DE; CALL g; POP BC; RET"),
        (
            3,
            "LD HL,x+2; LD E,(HL); PUSH DE; DEC HL; LD D,(HL); DEC HL; \
             LD E,(HL); PUSH DE; CALL g; POP BC; POP BC; RET",
        ),
        (
            9,
            "LD HL,-10; ADD HL,SP; LD SP,HL; EX DE,HL; LD HL,x; LD BC,9; \
             LDIR; CALL g; LD HL,10; ADD HL,SP; LD SP,HL; RET",
        ),
    ] {
        let source =
            write_source(size, "void f() { g(x); } extern void g(S s);");
        let found = list_instructions(&source);
        assert_eq!(found.as_deref(), Ok(expected), "{source}");
    }
    // DE keeps the result while SP is calculated.
    let text = "u16 f() { return g(x); } extern u16 g(S s);";
    let found = list_instructions(&write_source(20, text)).unwrap();
    let expected = "CALL g; EX DE,HL; LD HL,20; ADD HL,SP; LD SP,HL; \
                    EX DE,HL; LD (IX-2),L; ";
    assert!(found.contains(expected), "{found}");
    // ADD would change the flag with the result.
    let text = "bool f() { return g(x); } [returns(CARRY)] extern bool g(S s);";
    let found = list_instructions(&write_source(10, text)).unwrap();
    let expected = "CALL g; POP BC; POP BC; POP BC; POP BC; POP BC; ";
    assert!(found.contains(expected), "{found}");
}

/// Verify the bytes of all ways, for sizes around each limit.
#[test]
fn verify_sizes() {
    for size in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 20, 127, 128, 300] {
        // What stands before and behind must stay, so the sum has all of it.
        let source = format!(
            "struct S {{ u8 a; u8[{size}] b; u8 c; }} \
             u16 add(u8* p, u16 count) {{ u16 sum = 0; \
                 for (u16 i = 0; i < count; i++) {{ \
                 sum = (sum << 1) + (sum >> 15) + p[i]; }} return sum; }} \
             void fill(u8* p, u16 count) {{ \
                 for (u16 i = 0; i < count; i++) {{ p[i] = (u8)(i + 7); }} }} \
             u16 copy() {{ S[3] s; fill((u8*)s, {all}); s[1] = s[2]; \
                 return add((u8*)s, {all}); }} \
             u16 clear(u8 n) {{ S[3] s; fill((u8*)s, {all}); \
                 s[1] = {{ n }}; return add((u8*)s, {all}); }} \
             u16 change(u16 k, S s, u8 n) {{ s.b[{size} - 1] += n; s.c++; \
                 return add((u8*)&s, {one}) + k; }} \
             u16 pass(u8 n) {{ S[3] s; fill((u8*)s, {all}); \
                 u16 r = change(n, s[1], 5); \
                 return add((u8*)s, {all}) ^ r; }} \
             S make(in S s, u8 n) {{ S r = s; r.a = n; return r; }} \
             u16 give(u8 n) {{ S[3] s; fill((u8*)s, {all}); \
                 s[1] = make(s[2], n); return add((u8*)s, {all}); }}",
            one = size + 2,
            all = 3 * (size + 2),
        );
        verify_results(
            &source,
            &[
                ("copy", &[]),
                ("clear", &[9]),
                ("pass", &[3]),
                ("give", &[8]),
            ],
        );
    }
}

/// Verify several structs beside values on the stack, and recursion.
#[test]
fn verify_mixed_arguments() {
    let source = "struct P { u8 x; u8 y; u8 z; } struct W { u16 a; P p; } \
        u16 mix(u16 a, P p, u16 b, u8 c, W w, u16 d, u16 e, u8 g) { \
            p.x += (u8)w.a; w.p.y -= c; \
            return a + b * 3 + d * 5 + e * 7 + g + p.x + p.y * 2 \
                + p.z * 4 + w.p.x + w.p.y + w.p.z + c; } \
        u16 call(u8 n) { P p = { n, 2, 3 }; W w = { 500, p }; \
            u16 r = mix(1, p, 2, 3, w, 4, 5, 6); \
            return r + p.x + w.p.y; } \
        u8 sink(P p, u8 n) { if (n == 0) { return p.x + p.y + p.z; } \
            p.x++; return sink(p, n - 1) + p.y; } \
        u8 start(u8 n) { return sink({ n, 2, 3 }, n); } \
        P turn(P p) { return { p.z, p.x, p.y }; } \
        u16 chain(u8 n) { P p = { n, 7, 9 }; p = turn(turn(p)); \
            return p.x * 100 + p.y * 10 + p.z; } \
        function u8 Reader(P p, u8 n); \
        u8 point(u8 n) { Reader reader = sink; \
            return reader({ n, 5, 6 }, n); }";
    verify_results(
        source,
        &[
            ("call", &[200]),
            ("start", &[4]),
            ("chain", &[3]),
            ("point", &[2]),
        ],
    );
}
