//! Tests of calls.

use crate::lowering::tests::translate_file;

/// What all tests here can use.
const DECLARATIONS: &str = "struct P { u8 x; u8 y; } struct Q { P one; \
    P two; } P s; Q t; u8[4] a; u8 n; u8* place; \
    extern P far(in P p); [careful] extern P safe(in P p); \
    extern void send(u8[] p); extern void show(const char[] p); \
    extern void say([atreturnaddress] char[] p); \
    extern void run(u8 q, [atreturnaddress] u8[] p); \
    extern void jump([atreturnaddress] u8 p, [atreturnaddress] u16 q); \
    extern void look([atreturnaddress] const u8* p); \
    P add_P(in P p, in P q) { return p; } \
    bool is_less_P(in P p, in P q) { return p.x < q.x; } \
    [noreturn] extern void fail(u8 code); \
    extern u8 get(u8 p, u8 q); extern void both(out u8 p, out u8 q); \
    extern u8 move(out u8* p, out u8 q); extern u8 sum(P p, in P q); \
    extern u8 count(const u8[3] p); extern u8 change(u8[3] p); \
    P make(u8 p) { return { p, 5 }; } P swap(in P p) { return p; } \
    P split(out u8 rest) { rest = 9; return s; }\n";

/// Translate a function.
///
/// # Arguments
/// * `source` - The function. It can use what is in `DECLARATIONS`.
///
/// # Returns
/// Its lines without those with variables, with a semicolon between them.
fn list_lines(source: &str) -> String {
    let program = translate_file(&format!("{DECLARATIONS} {source}"));
    let function = program.functions.last().unwrap().as_ref().unwrap();
    let text = function.to_string();
    let lines = text.lines().map(|line| {
        let text = line.split("  line ").next();
        text.unwrap_or_default().trim()
    });
    let lines = lines.filter(|line| {
        *line != "start:"
            && !line.starts_with("variables:")
            && !line.starts_with("bytes in memory:")
    });
    lines.collect::<Vec<_>>().join("; ")
}

/// Verify functions.
///
/// # Arguments
/// * `cases` - Functions, and what they become.
fn verify_functions(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        assert_eq!(list_lines(source), *expected, "{source}");
    }
}

/// Verify that arguments are calculated from left to right, and saved if a
/// later one changes them.
#[test]
fn verify_arguments() {
    verify_functions(&[
        (
            "void f(u8 i) { get(i, i++); }",
            "void f(u8 i); t1 = i; t2 = i; i = i + 1; call get(t1, t2); return",
        ),
        // No copy: a call does not change what is only passed to it.
        (
            "u8 f(u8 i) { return i + get(i, 1); }",
            "u8 f(u8 i); t1 = call get(i, 1); t2 = i + t1; return t2",
        ),
        (
            "u8 f(u8 i) { i = get(1, 2); return i; }",
            "u8 f(u8 i); i = call get(1, 2); return i",
        ),
    ]);
}

/// Verify where further results go.
#[test]
fn verify_results() {
    verify_functions(&[
        (
            "void f(u8 i) { both(out i, out n); }",
            "void f(u8 i); i, t1 = call both(); store u8 t1 at &n; return",
        ),
        // The last one counts.
        (
            "void f(u8 i) { both(out i, out i); }",
            "void f(u8 i); i, t1 = call both(); i = t1; return",
        ),
        (
            "void f(u8 i) { both(out, out a[i]); }",
            "void f(u8 i); t1 = (u16)i; t2 = &a + t1; -, t3 = call both(); \
             store u8 t3 at t2; return",
        ),
        // The assignment comes after the call.
        (
            "u8 f(u8 i) { i = move(out place, out i); return i; }",
            "u8 f(u8 i); t1, t2, i = call move(); store u16 t2 at &place; \
             i = t1; return i",
        ),
        // The second result goes to where p pointed before the call.
        (
            "void f(u8* p) { move(out p, out *p); }",
            "void f(u16 p); t1 = p; -, p, t2 = call move(); \
             store u8 t2 at t1; return",
        ),
    ]);
}

/// Verify what the function itself does with its further results.
#[test]
fn verify_outputs() {
    verify_functions(&[
        (
            "u8 f(u8 i, out u8 p) { p = i; if (i == 0) { return 1; } p++; \
             return p; }",
            "u8 f(u8 i, out u8 p); p = i; if i == 0 go to then, else end; \
             then:; return 1, p; end:; p = p + 1; return p, p",
        ),
        (
            "void f(out u8 p) { u8* q = &p; *q = 4; }",
            "void f(out u8 p); q = &p; store u8 4 at q; t1 = load u8 at &p; \
             return t1",
        ),
    ]);
}

/// Verify how structs and arrays go into a function.
#[test]
fn verify_structures() {
    verify_functions(&[
        (
            "u8 f() { return sum(s, s); }",
            "u8 f(); t1 = call sum(2 bytes at &s, &s); return t1",
        ),
        // The first argument is the old s.
        (
            "u8 f() { return sum(s, (s = t.one)); }",
            "u8 f(); copy 2 bytes from &s to &t1; \
             copy 2 bytes from &t to &s; copy 2 bytes from &s to &t2; \
             t3 = call sum(2 bytes at &t1, &t2); return t3",
        ),
        (
            "u8 f(u8 i) { return sum({ 1, 2 }, { i, 2 }); }",
            "u8 f(u8 i); store u8 i at &t1; store u8 2 at &t1 + 1; \
             t2 = call sum(2 bytes at &value.1, &t1); return t2",
        ),
        // The result of a call has a place of its own already.
        (
            "u8 f() { return sum(make(1), swap(s)); }",
            "u8 f(); call make(&t1, 1); call swap(&t2, &s); \
             t3 = call sum(2 bytes at &t1, &t2); return t3",
        ),
        // Only what can be changed needs a copy.
        (
            "u8 f() { return count({ 1, 2, 3 }); }",
            "u8 f(); t1 = call count(&value.1); return t1",
        ),
        (
            "u8 f() { return change({ 1, 2, 3 }); }",
            "u8 f(); copy 3 bytes from &value.1 to &t1; \
             t2 = call change(&t1); return t2",
        ),
        (
            "u8 f(P p, in P q) { p.y = 1; return q.y; }",
            "u8 f(2 bytes p, u16 q); store u8 1 at &p + 1; t1 = q + 1; \
             t2 = load u8 at t1; return t2",
        ),
    ]);
}

/// Verify where a struct goes that is the result.
#[test]
fn verify_structure_results() {
    verify_functions(&[
        (
            "void f() { s = swap(s); }",
            "void f(); call swap(&s, &s); return",
        ),
        // The stored value must not be the last one.
        (
            "void f() { s = split(out s.x); }",
            "void f(); t2 = call split(&t1); store u8 t2 at &s; \
             copy 2 bytes from &t1 to &s; return",
        ),
        (
            "void f(u8 i) { s = split(out i); }",
            "void f(u8 i); i = call split(&s); return",
        ),
        // It is expected to read all before it writes, except if it is
        // careful.
        (
            "void f() { s = far(s); }",
            "void f(); call far(&s, &s); return",
        ),
        (
            "void f() { s = safe(s); }",
            "void f(); call safe(&t1, &s); copy 2 bytes from &t1 to &s; return",
        ),
        // Nobody else knows a new variable.
        (
            "void f() { P p = safe(s); }",
            "void f(); call safe(&p, &s); return",
        ),
        (
            "void f() { P p = make(1); make(2); }",
            "void f(); call make(&p, 1); call make(&t1, 2); return",
        ),
        (
            "u8 f() { return swap(s).y; }",
            "u8 f(); call swap(&t1, &s); t2 = load u8 at &t1 + 1; return t2",
        ),
        (
            "P f(in P result) { return swap(result); }",
            "void f(result at u16 result.0, u16 result); \
             call swap(result.0, result); return",
        ),
        (
            "Q f(in P p) { return { p, make(3) }; }",
            "void f(result at u16 result, u16 p); copy 2 bytes from p to &t1; \
             call make(&t1 + 2, 3); copy 4 bytes from &t1 to result; return",
        ),
    ]);
}

/// Verify that nothing follows a function that never comes back.
#[test]
fn verify_endless_function() {
    verify_functions(&[(
        "u8 f(u8 i) { if (i > 3) { return 1; } fail(i); }",
        "u8 f(u8 i); if i > 3 go to then, else end; then:; return 1; end:; \
         call fail(i); never comes here",
    )]);
}

/// Verify that a list or text says how many elements there are if the
/// parameter does not.
#[test]
fn verify_open_arrays() {
    verify_functions(&[
        (
            "void f() { send({ 1, 2, 3 }); }",
            "void f(); copy 3 bytes from &value.1 to &t1; call send(&t1); \
             return",
        ),
        (
            "void f(u8 i) { send({ i, 2 }); }",
            "void f(u8 i); store u8 i at &t1; store u8 2 at &t1 + 1; \
             call send(&t1); return",
        ),
    ]);
    let program = translate_file(
        "extern void show(const char[] p); \
         void f() { show(\"abc\"); }",
    );
    let data = program.data[0].as_ref().unwrap().to_string();
    assert_eq!(data.trim(), "constant value.1, 4 bytes: \"abc\", 1 zero");
}

/// Verify the arguments that stand in the program behind the call.
#[test]
fn verify_trailing_arguments() {
    verify_functions(&[
        (
            "void f(u8 i) { run(i, { 4, 0x38 }); }",
            "void f(u8 i); call run(i), then u8 4, 56; return",
        ),
        (
            "void f() { say(\"Hi\"); }",
            "void f(); call say(), then \"Hi\", 1 zero; return",
        ),
        (
            "void f() { jump(7, 600); }",
            "void f(); call jump(), then u8 7, u16 600; return",
        ),
        (
            "void f() { look(&a[1]); }",
            "void f(); call look(), then &a + 1; return",
        ),
    ]);
}

/// Verify that the left side of an operator is always calculated first, and
/// that both sides are values.
#[test]
fn verify_operators() {
    verify_functions(&[
        (
            "void f() { s = s + t.one; }",
            "void f(); call add_P(&s, &s, &t); return",
        ),
        (
            "bool f() { return s > t.one; }",
            "u8 f(); t1 = call is_less_P(&t, &s); return t1",
        ),
        (
            "bool f() { return make(1) > make(2); }",
            "u8 f(); call make(&t1, 1); call make(&t2, 2); \
             t3 = call is_less_P(&t2, &t1); return t3",
        ),
        // The left side is the old s.
        (
            "bool f() { return s < (s = t.one); }",
            "u8 f(); copy 2 bytes from &s to &t1; \
             copy 2 bytes from &t to &s; copy 2 bytes from &s to &t2; \
             t3 = call is_less_P(&t1, &t2); return t3",
        ),
    ]);
}

/// Verify calls through pointers. The pointer is read before the arguments are
/// calculated, so it is saved if one of them changes it.
#[test]
fn verify_pointers() {
    let types = "function u8 F(u8, u8); function P M(in P); \
        function void T([atreturnaddress] u8[] b); F g; F[2] l = { get }; \
        F pick(u8 i) { return l[i]; }";
    for (source, expected) in [
        (
            "u8 f(F p) { return p(1, 2); }",
            "u8 f(u16 p); t1 = call *p(1, 2); return t1",
        ),
        (
            "u8 f(F p) { return p(1, (p = get) == get ? 1 : 2); }",
            "u8 f(u16 p); t1 = p; p = &get; if p == &get go to then, \
             else else; then:; t2 = 1; go to end; else:; t2 = 2; go to end; \
             end:; t3 = call *t1(1, t2); return t3",
        ),
        (
            "u8 f() { return g(1, 2); }",
            "u8 f(); t1 = load u16 at &g; t2 = call *t1(1, 2); return t2",
        ),
        (
            "u8 f() { return pick(1)(2, 3); }",
            "u8 f(); t1 = call pick(1); t2 = call *t1(2, 3); return t2",
        ),
        (
            "u8 f(F p) { p = &get; return (*p)(1, 2); }",
            "u8 f(u16 p); p = &get; t1 = call *p(1, 2); return t1",
        ),
        // Nobody knows what the function reads, so the result is copied.
        (
            "void f(M m) { s = m(s); }",
            "void f(u16 m); call *m(&t1, &s); copy 2 bytes from &t1 to &s; \
             return",
        ),
        (
            "void f(T p) { p({ 1, 2 }); }",
            "void f(u16 p); call *p(), then u8 1, 2; return",
        ),
        (
            "bool f(F p) { return p != 0; }",
            "u8 f(u16 p); t1 = p != 0; return t1",
        ),
    ] {
        assert_eq!(list_lines(&format!("{types} {source}")), expected);
    }
}
