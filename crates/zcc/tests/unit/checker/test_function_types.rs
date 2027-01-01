//! Tests of function pointers and their types.

use crate::checker::Checker;
use crate::checker::tests::{build_program, list_mistakes};

/// What all tests here can use. It is one line.
const DECLARATIONS: &str = "function void H(u8 key); function u8 G(); \
    function void A([register(A)] u8); function void O(out u8 a, u8); \
    [destroys(AF, BC)] function void D(); [noreturn] function void N(); \
    [returns(DE)] function u16 R(); function void Same(u8); \
    void on(u8 key) {} struct S { u8 x; H h; } void on16(u16 key) {} \
    void none() {} u8 get() { return 1; } bool ready() { return true; } \
    void outer(out u8 a, u8 b) { a = b; } \
    [destroys(A)] naked void small() { asm { RET } } \
    [destroys(HL)] naked void big() { asm { RET } } \
    [noreturn] void stop() { while (true) {} } extern u16 usual(); \
    [returns(DE)] extern u16 other(); [interrupt] void frame() {} \
    extern void letter([register(A)] u8 a); \
    [restores(BC)] naked void keep() { asm { RET } } \
    [restores] naked void wait() { asm { RET } } \
    [destroys(AF, BC), restores(DE)] naked void both() { asm { RET } } \
    [restores(B)] function void P(); function void All(); P p; All all; \
    H pick() { return on; } H h; G g; D d; N n; O o; R r; A l; Same t; \
    S s; H* hp; H[4] hs; void* v; u16 w; u8 x; bool y;";

/// Collect the messages for statements.
///
/// # Arguments
/// * `body` - The statements. They can use what is in `DECLARATIONS`.
///
/// # Returns
/// The texts of all messages.
fn list_messages(body: &str) -> Vec<String> {
    let source = format!("{DECLARATIONS}\nvoid f(bool c) {{ {body} }}");
    let program = build_program(&[&source]);
    let problems = Checker::check(&program).collect_problems(0);
    problems
        .iter()
        .map(|problem| problem.text.clone())
        .collect()
}

/// Verify what is possible with function pointers.
#[test]
fn verify_correct_uses() {
    for body in [
        "h = on; h = pick(); o = outer; g = get; l = letter;",
        "h = 0; h = 0x0D6B; h = (H)w; h = (H)get; h = (H)v;",
        "w = (u16)h; v = (void*)h; w = (u16)on;",
        // Only what is in a type counts, not its name.
        "t = h; h = t; y = t == h;",
        // A function can promise more than its type, but not less.
        "d = small; n = stop; r = other;",
        "d = wait; p = wait; p = small; p = keep; all = none; all = keep;",
        "y = h == on; y = on == h; y = h != 0; y = on != h;",
        "h = c ? on : h; h = c ? h : t; h = c ? on : 0;",
        "h(1); hs[1](2); s.h(3); hp = &h; (*hp)(4); hp[0](5); pick()(7);",
        "x = g(); o(out x, 2); o(out, 2);",
        "h = s.h; hs[0] = on; s = { 1, on }; H[2] m = { on, 0 }; m[1](1);",
        // As in C.
        "h = &on; h = *on; h = &*on; hs[0] = &on; y = h == &on;",
        "(*h)(1); (**h)(1); (*on)(1); (&on)(1); (*hs[1])(2); (*s.h)(3);",
        "hp = &h; h = *hp; h = *h; static H k = &on; k(1);",
        "w = sizeof(H) + sizeof(h) + sizeof(hs);",
    ] {
        assert_eq!(list_messages(body), [""; 0], "{body}");
    }
}

/// Verify the reason why a function does not fit.
#[test]
fn verify_differences() {
    for (body, expected) in [
        (
            "h = on16;",
            "on16 does not fit H: its parameter 1 is u16, not u8",
        ),
        (
            "h = none;",
            "none does not fit H: it has 0 parameters, not 1",
        ),
        ("o = on;", "on does not fit O: it has 1 parameter, not 2"),
        ("d = big;", "big does not fit D: it can also destroy HL"),
        // Without naming it, and the largest one: not A.
        ("d = keep;", "keep does not fit D: it can also destroy DE"),
        ("d = both;", "both does not fit D: it can also destroy HL"),
        ("p = both;", "both does not fit P: it can also destroy B"),
        (
            "p = none;",
            "none does not fit P: it promises nothing, so it can destroy \
             every register",
        ),
        (
            "d = none;",
            "none does not fit D: it promises nothing, so it can destroy \
             every register",
        ),
        (
            "n = none;",
            "none does not fit N: it can come back, it is not noreturn",
        ),
        (
            "r = usual;",
            "usual does not fit R: its result is in the usual register, not \
             in DE",
        ),
        (
            "h = frame;",
            "frame does not fit H: it is an interrupt function, only the \
             hardware calls it",
        ),
        (
            "l = on;",
            "on does not fit A: its parameter 1 is u8, not [register(A)] u8",
        ),
        (
            "y = h == get;",
            "get does not fit H: it has 0 parameters, not 1",
        ),
        (
            "h = c ? on : get;",
            "get does not fit on: it has 0 parameters, not 1",
        ),
    ] {
        assert_eq!(list_messages(body), [expected], "{body}");
    }
}

/// Verify that messages help with brackets that were forgotten.
#[test]
fn verify_help() {
    let missing = "the name alone is the address of the function, a call has \
        brackets, even if they are empty";
    for (body, expected) in [
        ("x = get;", missing),
        ("if (ready) {}", missing),
        ("x = 1 + get;", missing),
        ("if (&ready) {}", missing),
    ] {
        let messages = list_messages(body);
        assert_eq!(messages.len(), 1, "{body}");
        assert!(messages[0].ends_with(expected), "{body} {messages:?}");
    }
}

/// Verify the numbers of all other mistakes.
#[test]
fn verify_wrong_uses() {
    for (body, number) in [
        ("h(1, 2);", 606),
        ("h();", 606),
        ("o(x, 2);", 606),
        ("h(300);", 408),
        ("on = h;", 403),
        ("h++;", 601),
        ("*h = on;", 403),
        ("*on = h;", 403),
        ("h = &on16;", 601),
        ("(*h)();", 606),
        ("h = &pick();", 601),
        ("h = h + 1;", 601),
        ("y = h < on;", 601),
        ("y = !h;", 601),
        ("if (h) {}", 601),
        ("w = h;", 603),
        ("h = w;", 603),
        ("h = v;", 603),
        ("hs = 0;", 601),
        ("w = sizeof(on);", 503),
        ("H k; k(1);", 706),
        ("x(5);", 503),
        ("H(5);", 503),
        ("w = 5(3);", 503),
        ("static u8 k = g();", 406),
    ] {
        let source = format!("{DECLARATIONS}\nvoid f() {{ {body} }}");
        assert_eq!(list_mistakes(&source), [(number, 2)], "{body}");
    }
}

/// Verify what can stand in the declaration of a type.
#[test]
fn verify_type_declarations() {
    for source in [
        "function void X(u8, u8 b, out u8);",
        "[destroys(A), noreturn] function void X();",
        "[returns(HL)] function u8* X([stack] u8, [register(DE)] u16);",
        "function void X([atreturnaddress] u8[] b);",
        // A type can stand in itself, and behind its use.
        "X q; function X X(X);",
    ] {
        assert_eq!(list_mistakes(source), [], "{source}");
    }
    for (source, number) in [
        ("[careful] function void X();", 802),
        ("[interrupt] function void X();", 802),
        ("[at(5)] function void X();", 802),
        ("function u8[4] X();", 601),
        ("function void X(u8 a, u8 a);", 502),
        ("function void X(missing);", 501),
        ("function void X(); u8 X;", 502),
    ] {
        assert_eq!(list_mistakes(source), [(number, 1)], "{source}");
    }
}
