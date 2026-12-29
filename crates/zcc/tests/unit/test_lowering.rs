//! Tests of lowering.

use super::*;
use crate::directives::Definitions;
use crate::lexer::read_tokens;
use crate::parser::parse_partly;
use crate::program::{Program, Source};

/// Translate the functions of a program with one file.
///
/// # Arguments
/// * `text` - Its source, without mistakes.
///
/// # Returns
/// Each function, or its gap.
pub(crate) fn translate_text(text: &str) -> Vec<Result<Function, Gap>> {
    translate_file(text).functions
}

/// Translate a program with one file.
///
/// # Arguments
/// * `text` - Its source, without mistakes.
///
/// # Returns
/// Its data and functions.
pub(crate) fn translate_file(text: &str) -> Translation {
    let (tokens, problems) = read_tokens(text.as_bytes());
    assert_eq!(problems, [], "{text}");
    let (file, problems) = parse_partly(&tokens, &Definitions::new());
    assert_eq!(problems, [], "{text}");
    let path = "0.zc".into();
    let source = Source {
        path,
        file,
        problems,
        is_library: false,
        importer: None,
    };
    let program = Program {
        sources: vec![source],
    };
    let checker = Checker::check(&program);
    let problems = checker.collect_problems(0);
    let mut errors = problems.iter();
    assert!(errors.all(|found| found.kind.is_warning()), "{problems:?}");
    translate_program(&checker)
}

/// List the steps of a function.
///
/// # Arguments
/// * `body` - Its statements. They can use `a`, `b`, `s` and `w`.
///
/// # Returns
/// The steps with a semicolon between them.
fn list_steps(body: &str) -> String {
    let source = format!("u16 f(u8 a, u8 b, i8 s, u16 w) {{ {body} }}");
    let functions = translate_text(&source);
    let text = functions[0].as_ref().unwrap().to_string();
    let (_, steps) = text.split_once("start:\n").unwrap();
    let steps = steps.lines().map(|line| match line.split_once("   ") {
        Some((step, _)) => step.trim(),
        None => line.trim(),
    });
    steps.collect::<Vec<_>>().join("; ")
}

/// Verify the order of steps, and where values go.
#[test]
fn verify_expressions() {
    for (body, expected) in [
        ("return w;", "return w"),
        ("return 5;", "return 5"),
        ("return w * 2 + 1;", "t1 = w * 2; t2 = t1 + 1; return t2"),
        ("w = w - 1; return w;", "w = w - 1; return w"),
        // The first conversion belongs to the source, the second is silent.
        ("return (u8)w;", "t1 = (u8)w; t2 = (u16)t1; return t2"),
        ("s = (i8)a; return w;", "s = (i8)a; return w"),
        ("return (u16)-s;", "t1 = -s; t2 = (u16)t1; return t2"),
        ("return ~w;", "t1 = ~w; return t1"),
        ("u8 c = 'A'; return c;", "c = 65; t1 = (u16)c; return t1"),
    ] {
        assert_eq!(list_steps(body), expected, "{body}");
    }
}

/// Verify that a value is saved if something changes it before it is used.
#[test]
fn verify_saved_values() {
    for (body, expected) in [
        (
            "a = a + b++; return w;",
            "t1 = b; b = b + 1; a = a + t1; return w",
        ),
        (
            "b = a + a++; return w;",
            "t1 = a; t2 = a; a = a + 1; b = t1 + t2; return w",
        ),
        (
            "b = ++a + (a = 3); return w;",
            "a = a + 1; t1 = a; a = 3; b = t1 + a; return w",
        ),
        (
            "a += a--; return w;",
            "t1 = a; t2 = a; a = a - 1; a = t1 + t2; return w",
        ),
        ("a = a++; return w;", "t1 = a; a = a + 1; a = t1; return w"),
        ("a = b = 1; return w;", "b = 1; a = b; return w"),
        ("a++; --b; return w;", "a = a + 1; b = b - 1; return w"),
    ] {
        assert_eq!(list_steps(body), expected, "{body}");
    }
}

/// Verify that comparisons and conditions are numbers.
#[test]
fn verify_conditions() {
    for (body, expected) in [
        ("bool c = a < b; return w;", "c = a < b; return w"),
        (
            "bool c = !(a < b); return w;",
            "t1 = a < b; c = t1 == 0; return w",
        ),
        ("bool c = (bool)w; return w;", "c = w != 0; return w"),
        ("a = (u8)(a == b); return w;", "a = a == b; return w"),
    ] {
        assert_eq!(list_steps(body), expected, "{body}");
    }
}

/// Verify the names of variables: each has its own.
#[test]
fn verify_names() {
    let source = "void f(u8 t1) { { u8 i = t1; } { i8 i = 2; } \
                  t1 = t1 * t1 * t1; }";
    let functions = translate_text(source);
    let expected = "\
void f(u8 t1)
  variables: u8 i, i8 i.2, u8 t2
start:
  i = t1                                  line 1
  i.2 = 2
  t2 = t1 * t1
  t1 = t2 * t1
  return
";
    assert_eq!(functions[0].as_ref().unwrap().to_string(), expected);
}

/// Verify that nothing is translated behind a `return`.
#[test]
fn verify_dead_code() {
    let steps = list_steps("{ return w; } w = 1; while (true) {} return 2;");
    assert_eq!(steps, "return w");
}

/// Verify that an `asm` block is one step, and says what it changes.
#[test]
fn verify_assembly() {
    let source = "[changes(AF)] void f(u8 a) { asm { NOP } a++; \
                  [changes(AF, B)] asm { LD B,1 } }\n\
                  [naked] void g() { asm { RET } }";
    let functions = translate_text(source);
    let expected = "\
void f(u8 a)
start:
  asm, changes AF                         line 1
    NOP
  a = a + 1
  asm, changes AF, B
    LD B,1
  return
";
    assert_eq!(functions[0].as_ref().unwrap().to_string(), expected);
    // Nothing is added to a naked function.
    let text = functions[1].as_ref().unwrap().to_string();
    assert!(text.starts_with("naked void g()\n"), "{text}");
    assert!(text.ends_with("RET\n  never comes here\n"), "{text}");
}

/// Verify that a gap is reported with its function and line.
#[test]
fn verify_gaps() {
    let source = "struct f5 { u8[5] bytes; } \
                  f5 convert_u16_to_f5(u16 a) { return { { (u8)a } }; } \
                  void f() {\nf5 a = 1.5; }";
    let functions = translate_text(source);
    let gap = functions.last().unwrap().as_ref().unwrap_err();
    let expected = ("f", "numbers with a fraction");
    assert_eq!((gap.name.as_str(), gap.text), expected);
}

/// Verify that a `str` lies in memory as an array of characters, and that a
/// `const str` is a pointer to one: both programs have the same steps.
#[test]
fn verify_texts() {
    let texts = "struct Entry { str[8] name; u8 score; } str[20] line; \
        str[3][10] names = { \"Ada\", \"Grace\" }; \
        const str[2] WORDS = { \"one\", \"two\" }; \
        const str HELLO = \"hello\"; \
        u8 count(const str text) { u8 i = 0; \
        while (text[i] != '\\x00') { i++; } return i; } \
        const str get(u8 i) { return i == 0 ? WORDS[i] : \"none\"; } \
        void fill(char* text) { *text = 'x'; } \
        void f(u8 i, Entry entry) { str own = \"own\"; str[9] other; \
        fill(other); fill(line); own[i] = names[i][2]; names[1][i] = own[0]; \
        count(own); count(names[i]); count(HELLO); count(get(i)); \
        count(entry.name); count(\"abc\"); const char* q = other; \
        Entry copy = entry; copy.name[i] = q[sizeof(line)]; }";
    let arrays = [
        ("str own =", "char[] own ="),
        ("const str[2]", "const char* const[2]"),
        ("const str HELLO", "const char* const HELLO"),
        ("const str", "const char*"),
        ("str[", "char["),
    ];
    let arrays = arrays.iter().fold(texts.to_string(), |text, (from, to)| {
        assert!(text.contains(from), "{from}");
        text.replace(from, to)
    });
    let describe = |source: &str| {
        let found = translate_file(source);
        let data = found.data.iter().map(|d| d.as_ref().unwrap().to_string());
        let functions = found.functions.iter();
        let functions = functions.map(|f| f.as_ref().unwrap().to_string());
        data.chain(functions).collect::<Vec<_>>()
    };
    assert_eq!(describe(texts), describe(&arrays));
}

/// Verify that everything that writes a text is a gap, and never steps that do
/// something else.
#[test]
fn verify_text_gaps() {
    let names = "struct E { str[8] name; u8 score; } \
        str[20] a; str[20] b; E e; void show(const str text) {}";
    for source in [
        "void f() { a = \"x\"; }",
        "void f() { a = b; }",
        "void f() { str[9] c = b; }",
        "void f() { show(a = b); }",
        "void f() { e.name = b; }",
        "void f() { e = { b, 1 }; }",
        "void f() { E c = { b, 1 }; }",
        "void f() { str[2][9] c = { b, \"x\" }; }",
        "void f(str c) { c = b; }",
        "void f(out str c) { c = \"x\"; }",
        "str[9] f() { return \"x\"; }",
        "str[9] f() { str[9] c; c[0] = 'x'; return c; }",
        // The size of the hidden place is not known.
        "str[9] make(const str c) { return make(c); } \
         void f(str c) { c = make(c); }",
    ] {
        let functions = translate_text(&format!("{names} {source}"));
        let gap = functions.last().unwrap().as_ref().unwrap_err();
        assert_eq!(gap.text, "writing a str", "{source}");
    }
}

/// Verify that the size of a text travels as if the source had a parameter for
/// it: both programs have the same steps.
#[test]
fn verify_text_sizes() {
    let texts = "struct Entry { str[8] name; u8 score; } str[20] line; \
        Entry entry; const str[2] WORDS = { \"one\", \"two\" }; \
        function str[9] Maker(u16 n); \
        extern void read_line(char* buffer, u8 size); \
        void show(const str text) {} \
        void ask(out str answer) { read_line(answer, sizeof(answer)); } \
        void change(str text, char c) { text[sizeof(text) - 2] = c; } \
        void split(const str text, out str a, out str b) \
        { ask(out a); ask(out b); change(a, text[0]); } \
        str[9] make(u16 n) { if (n > 5) { return make(n - 1); } \
        return make(n); } \
        void f(str own, u8 i, Maker maker) { str[5] small; \
        ask(out line); ask(out own); ask(out entry.name); ask(out); \
        split(WORDS[i], out line, out small); change((str[7])0x5B00, 'x'); \
        line = make(1); entry.name = make(2); own = make(sizeof(own)); \
        str[6] start = make(3); show(make(4)); make(5); line = maker(6); }";
    let numbers = "struct Entry { char[8] name; u8 score; } char[20] line; \
        Entry entry; const char* const[2] WORDS = { \"one\", \"two\" }; \
        function void Maker(char* result, u8 size, u16 n); \
        extern void read_line(char* buffer, u8 size); \
        void show(const char* text) {} \
        void ask(char* answer, u8 answer_size) \
        { read_line(answer, answer_size); } \
        void change(char* text, u8 text_size, char c) \
        { text[text_size - 2] = c; } \
        void split(const char* text, char* a, u8 a_size, char* b, u8 b_size) \
        { ask(a, a_size); ask(b, b_size); change(a, a_size, text[0]); } \
        void make(char* result, u8 result_size, u16 n) { if (n > 5) \
        { make(result, result_size, n - 1); return; } \
        make(result, result_size, n); } \
        void f(char* own, u8 own_size, u8 i, Maker maker) { char[5] small; \
        char[1] t1; ask(line, 20); ask(own, own_size); ask(entry.name, 8); \
        ask(t1, 1); split(WORDS[i], line, 20, small, 5); \
        change((char*)0x5B00, 7, 'x'); make(line, 20, 1); \
        make(entry.name, 8, 2); make(own, own_size, own_size); \
        char[6] start; make(start, 6, 3); char[9] t7; make(t7, 9, 4); \
        show(t7); char[1] t8; make(t8, 1, 5); maker(line, 20, 6); }";
    let describe = |source: &str| {
        let found = translate_file(source).functions.into_iter();
        let found = found.map(|function| {
            let text = function.unwrap().to_string();
            // Behind the first line are the names of what is in memory, which
            // come in another order.
            let lines = text.lines();
            let lines = lines.filter(|line| !line.contains(" in memory: "));
            let text = lines.collect::<Vec<_>>().join("\n");
            text.replace("_size", ".size").replace("result at ", "")
        });
        found.collect::<Vec<_>>()
    };
    let (found, expected) = (describe(texts), describe(numbers));
    assert_eq!(found.len(), expected.len());
    for (found, expected) in found.iter().zip(&expected) {
        assert_eq!(found, expected);
    }
}

/// Verify the hidden place for a text whose function reads the same place.
#[test]
fn verify_hidden_places() {
    let names = "#pragma warning(C1010, off)\nstr[20] line; \
        str[9] make(const str text) { return make(text); } \
        [careful] [naked] str[9] copy([register(DE)] const str text) \
        { asm { RET } } void set(str text, char c) {}";
    for (statement, expected) in [
        (
            "line = make(line);",
            "call make(&t1, 20, &line)\ncopy 20 bytes from &t1 to &line",
        ),
        ("line = make(other);", "call make(&line, 20, &other)"),
        (
            "line = copy(other);",
            "call copy(&t1, 20, &other)\ncopy 20 bytes from &t1 to &line",
        ),
        (
            "line = make(make(line));",
            "call make(&t1, 9, &line)\ncall make(&line, 20, &t1)",
        ),
        // The address is that of before the call, for the text and the result.
        (
            "char* p = other; set((str[9])p, *p++);",
            "p = &other\nt1 = p\nt2 = p\np = p + 1\nt3 = load u8 at t2\n\
             call set(t1, 9, t3)",
        ),
        (
            "char* p = other; (str[9])p = make((const str)p++);",
            "p = &other\nt1 = p\nt3 = p\np = p + 1\ncall make(&t2, 9, t3)\n\
             copy 9 bytes from &t2 to t1",
        ),
    ] {
        let source =
            format!("{names} str[7] other; void f() {{ {statement} }}");
        let functions = translate_text(&source);
        let text = functions.last().unwrap().as_ref().unwrap().to_string();
        let (_, steps) = text.split_once("start:\n").unwrap();
        let steps = steps.lines().map(|line| line.trim());
        let steps = steps.map(|line| line.split("  ").next().unwrap());
        let steps: Vec<_> = steps.collect();
        assert_eq!(steps.join("\n"), format!("{expected}\nreturn"));
    }
}
