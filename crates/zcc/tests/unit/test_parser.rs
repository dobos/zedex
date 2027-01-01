//! Tests of the parser.

use super::*;
use crate::lexer::read_tokens;
use crate::tree::{ExpressionKind, StatementKind, TypeKind};

/// Parse an expression.
///
/// # Arguments
/// * `source` - The expression.
///
/// # Returns
/// The same with all brackets.
///
/// # Errors
/// Fails with the kind of mistake and its column.
fn parse_text(source: &str) -> Result<String, (MessageKind, usize)> {
    let (tokens, problems) = read_tokens(source.as_bytes());
    assert_eq!(problems, [], "{source}");
    parse_expression(&tokens)
        .map(|expression| expression.to_string())
        .map_err(|problem| (problem.kind, problem.place.column))
}

/// Verify how several expressions are understood.
///
/// # Arguments
/// * `cases` - Expressions, each with the same one with all brackets.
fn verify_cases(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        assert_eq!(parse_text(source).as_deref(), Ok(*expected), "{source}");
    }
}

/// Verify which operator is stronger.
#[test]
fn verify_strength() {
    verify_cases(&[
        ("a + b * c", "(a + (b * c))"),
        ("a * b + c", "((a * b) + c)"),
        ("(a + b) * c", "((a + b) * c)"),
        ("a - b - c", "((a - b) - c)"),
        ("a / b * c", "((a / b) * c)"),
        ("a << 1 + b", "(a << (1 + b))"),
        ("a & b == c", "(a & (b == c))"),
        ("a | b ^ c & d", "(a | (b ^ (c & d)))"),
        ("a || b && c", "(a || (b && c))"),
        ("a < b == c > d", "((a < b) == (c > d))"),
        ("a < 4 || b > 244", "((a < 4) || (b > 244))"),
        ("a - -b", "(a - (-b))"),
    ]);
}

/// Verify operators with one value and what stands behind a value.
#[test]
fn verify_single_values() {
    verify_cases(&[
        ("-a * b", "((-a) * b)"),
        ("!a && ~b != 0", "((!a) && ((~b) != 0))"),
        ("*p + 1", "((*p) + 1)"),
        ("*p[1]", "(*p[1])"),
        ("(*p)[1]", "(*p)[1]"),
        ("&ball.x", "(&ball.x)"),
        ("**p", "(*(*p))"),
        ("a[b[1]][2].c->d", "a[b[1]][2].c->d"),
        ("f(a, b + 1)(c)", "f(a, (b + 1))(c)"),
        ("-f().x", "(-f().x)"),
        ("true != false", "(true != false)"),
        ("'A' + 1.5", "('A' + 1.5)"),
        (r#"print("a\"b\n")"#, r#"print("a\"b\n")"#),
    ]);
}

/// Verify strings with values.
#[test]
fn verify_interpolated_strings() {
    verify_cases(&[
        (r#"$"n = {n}!""#, r#"$"n = {n}!""#),
        (r#"$"{a + b * c}{d}""#, r#"$"{(a + (b * c))}{d}""#),
        (r#"$"{{{a ? "x" : b}}}""#, r#"$"{{{(a ? "x" : b)}}}""#),
        (r#"$"abc" + 'd'"#, r#"("abc" + 'd')"#),
        (r#"(f5)$"{n}""#, r#"((f5)$"{n}")"#),
        (r#"f($"{$"{n}"}")"#, r#"f($"{$"{n}"}")"#),
        // A width and a format.
        (r#"$"{n,5}{n,-5}""#, r#"$"{n,5}{n,(-5)}""#),
        (
            r#"$"{n:X4}{time:T}{n:d255}""#,
            r#"$"{n:X4}{time:T}{n:d255}""#,
        ),
        (
            r#"$"{n + 1, SIZE * 2 : X4}""#,
            r#"$"{(n + 1),(SIZE * 2):X4}""#,
        ),
        (r#"$"{a ? b : c:X4}""#, r#"$"{(a ? b : c):X4}""#),
        (r#"$"{a ? b : X4}""#, r#"$"{(a ? b : X4)}""#),
        (r#"$"{f(a, b),5}""#, r#"$"{f(a, b),5}""#),
        (r#"$"{$"{n:D2}",5}""#, r#"$"{$"{n:D2}",5}""#),
    ]);
    for (source, column) in [
        ("$\"{}\"", 4),
        ("$\"{a b}\"", 6),
        ("$\"{a,}\"", 6),
        ("$\"{,5}\"", 4),
        ("$\"{a:}\"", 6),
        ("$\"{a:4}\"", 6),
        ("$\"{a:XX}\"", 6),
        ("$\"{a:_4}\"", 6),
        ("$\"{a:X256}\"", 6),
        ("$\"{a:X4x}\"", 6),
        ("$\"{a:X 4}\"", 8),
        // The width comes first.
        ("$\"{a:X4,5}\"", 8),
        ("$\"{a,5,6}\"", 7),
        ("$\"{while}\"", 4),
    ] {
        let expected = Err((MessageKind::UnexpectedToken, column));
        assert_eq!(parse_text(source), expected, "{source}");
    }
}

/// Verify assignments and steps inside of expressions.
#[test]
fn verify_assignments() {
    verify_cases(&[
        ("a = b = c", "(a = (b = c))"),
        ("a = b += c + 1", "(a = (b += (c + 1)))"),
        ("(a = b) + c", "((a = b) + c)"),
        ("(key = read()) == 0", "((key = read()) == 0)"),
        ("a = b == c", "(a = (b == c))"),
        ("a ? b : c = d", "(a ? b : (c = d))"),
        ("a = b ? c : d", "(a = (b ? c : d))"),
        ("t[i = 1]", "t[(i = 1)]"),
        ("*p++", "(*(p++))"),
        ("*++p", "(*(++p))"),
        ("(*p)++", "((*p)++)"),
        ("-a--", "(-(a--))"),
        ("a[i++].b--", "(a[(i++)].b--)"),
        ("a++ + ++b", "((a++) + (++b))"),
        ("a - --b", "(a - (--b))"),
        ("(u8)++a", "((u8)(++a))"),
        // As in C#, (name) in front of ++ is a value.
        ("(a)++", "(a++)"),
        ("f(a = 1, b++)", "f((a = 1), (b++))"),
    ]);
}

/// Verify `a ? b : c`.
#[test]
fn verify_conditional() {
    verify_cases(&[
        ("a > b ? a : b", "((a > b) ? a : b)"),
        ("a ? b : c ? d : e", "(a ? b : (c ? d : e))"),
        ("a ? b ? c : d : e", "(a ? (b ? c : d) : e)"),
        ("a || b ? c + 1 : d", "((a || b) ? (c + 1) : d)"),
    ]);
}

/// Verify casts, and brackets that look like one.
#[test]
fn verify_casts() {
    verify_cases(&[
        ("(u8)a + b", "(((u8)a) + b)"),
        ("(u8)-a", "((u8)(-a))"),
        ("(u8)(a >> 8)", "((u8)(a >> 8))"),
        ("(const u8*)a", "((const u8*)a)"),
        ("(f5)a", "((f5)a)"),
        ("(f5)(-a)", "((f5)(-a))"),
        ("(f5)!a", "((f5)(!a))"),
        ("(f5)5", "((f5)5)"),
        ("(f5)sin(a)", "((f5)sin(a))"),
        ("(Ball*)&a", "((Ball*)(&a))"),
        ("(Ball**)-a", "((Ball**)(-a))"),
        ("(u8)(i8)a", "((u8)((i8)a))"),
        // A value in brackets.
        ("(a)-b", "(a - b)"),
        ("(a)*b", "(a * b)"),
        ("(a) & b", "(a & b)"),
        ("(a)", "a"),
        ("(a)[1]", "a[1]"),
        ("(a * b)", "(a * b)"),
    ]);
}

/// Verify `sizeof` with types and values.
#[test]
fn verify_sizes() {
    verify_cases(&[
        ("sizeof(u8[5]) * 2", "(sizeof(u8[5]) * 2)"),
        ("sizeof(Ball*)", "sizeof(Ball*)"),
        ("sizeof(Ball*[3])", "sizeof(Ball*[3])"),
        ("sizeof(Ball[])", "sizeof(Ball[])"),
        ("sizeof(a[b * c])", "sizeof(a[(b * c)])"),
        ("sizeof(a * b)", "sizeof((a * b))"),
        ("sizeof(line)", "sizeof(line)"),
        ("sizeof(line.text)", "sizeof(line.text)"),
        ("sizeof(u8[2 + 1][4]*)", "sizeof(u8[(2 + 1)][4]*)"),
        ("sizeof(u8* const[3])", "sizeof(u8* const[3])"),
    ]);
}

/// Verify that the first size of an array is the outer one.
#[test]
fn verify_array_order() {
    let (tokens, _) = read_tokens(b"sizeof(u8[2][3])");
    let expression = parse_expression(&tokens).unwrap();
    let ExpressionKind::TypeSize(outer) = expression.kind else {
        panic!("no type");
    };
    let TypeKind::Array(_, Some(size)) = outer.kind else {
        panic!("no array");
    };
    assert_eq!(size.kind, ExpressionKind::Number(2));
}

/// Verify lists and all kinds of arguments.
#[test]
fn verify_arguments() {
    verify_cases(&[
        ("f()", "f()"),
        ("f({ 1, 2 }, {})", "f({1, 2}, {})"),
        ("{ 8, { a, b }, }", "{8, {a, b}}"),
        ("f(out a)", "f(out a)"),
        ("f(out a[i].b, out)", "f(out a[i].b, out)"),
        ("f(out, 1)", "f(out, 1)"),
        ("f(out *a)", "f(out (*a))"),
    ]);
}

/// Verify that mistakes are found at the right place.
#[test]
fn verify_mistakes() {
    use MessageKind as Kind;
    for (source, kind, column) in [
        ("", Kind::UnexpectedToken, 1),
        ("a +", Kind::UnexpectedToken, 3),
        ("a + * ;", Kind::UnexpectedToken, 7),
        ("(a + b", Kind::UnexpectedToken, 6),
        ("a b", Kind::UnexpectedToken, 3),
        ("a[1", Kind::UnexpectedToken, 3),
        ("f(a,)", Kind::UnexpectedToken, 5),
        ("a ? b", Kind::UnexpectedToken, 5),
        ("a.5", Kind::UnexpectedToken, 3),
        ("while", Kind::UnexpectedToken, 1),
        ("a + { 1 }", Kind::UnexpectedToken, 5),
        ("sizeof a", Kind::UnexpectedToken, 8),
        ("(u8)", Kind::UnexpectedToken, 4),
        ("a + b = c", Kind::WrongAssignment, 7),
        ("a & 1 = 0", Kind::WrongAssignment, 7),
        ("(a || b += c)", Kind::WrongAssignment, 9),
        ("a =", Kind::UnexpectedToken, 3),
        ("++", Kind::UnexpectedToken, 1),
        ("a++b", Kind::UnexpectedToken, 4),
    ] {
        assert_eq!(parse_text(source), Err((kind, column)), "{source}");
    }
}

/// Verify that very deep expressions are refused, but no sensible ones.
#[test]
fn verify_depth() {
    let build_brackets =
        |count: usize| "(".repeat(count) + "a" + &")".repeat(count);
    assert_eq!(parse_text(&build_brackets(60)).as_deref(), Ok("a"));
    for source in [
        build_brackets(1000),
        "- ".repeat(1000) + "a",
        "{".repeat(1000),
        "a ? ".repeat(1000),
        "f(".repeat(1000),
        "$\"{".repeat(1000) + "a" + &"}\"".repeat(1000),
    ] {
        let kind = parse_text(&source).map_err(|(kind, _)| kind);
        assert_eq!(kind, Err(MessageKind::DeepNesting));
    }
}

/// Verify the drawing of a tree.
#[test]
fn verify_drawing() {
    let (tokens, _) = read_tokens(b"f(a + 1, out b[2]) * -c");
    let expected = "\
*
├─ call f
│  ├─ +
│  │  ├─ a
│  │  └─ 1
│  └─ out
│     └─ [ ]
│        ├─ b
│        └─ 2
└─ - (one value)
   └─ c
";
    assert_eq!(parse_expression(&tokens).unwrap().draw_tree(), expected);
    let (tokens, _) = read_tokens(b"$\"n = {n + 1}\"");
    let expected = "\
$
├─ \"n = \"
└─ +
   ├─ n
   └─ 1
";
    assert_eq!(parse_expression(&tokens).unwrap().draw_tree(), expected);
    let (tokens, _) = read_tokens(b"$\"{n,8:X4}{m:T}\"");
    let expected = "\
$
├─ width
│  ├─ format X4
│  │  └─ n
│  └─ 8
└─ format T
   └─ m
";
    assert_eq!(parse_expression(&tokens).unwrap().draw_tree(), expected);
}

/// Parse statements.
///
/// # Arguments
/// * `source` - One or more statements.
///
/// # Returns
/// The same with all brackets, in one line.
///
/// # Errors
/// Fails with the kind of mistake and its column.
fn parse_statement_text(source: &str) -> Result<String, (MessageKind, usize)> {
    let (tokens, problems) = read_tokens(source.as_bytes());
    assert_eq!(problems, [], "{source}");
    match parse_statements(&tokens) {
        Ok(statements) => {
            let texts = statements.iter().map(ToString::to_string);
            Ok(texts.collect::<Vec<_>>().join(" "))
        }
        Err(problems) => Err(get_single_problem(source, &problems)),
    }
}

/// Get the only mistake that was found.
///
/// # Arguments
/// * `source` - The source with one mistake.
/// * `problems` - What the parser has found. More than one would be false.
///
/// # Returns
/// The kind of mistake and its column.
fn get_single_problem(
    source: &str,
    problems: &[Problem],
) -> (MessageKind, usize) {
    assert_eq!(problems.len(), 1, "{source}: {problems:?}");
    (problems[0].kind, problems[0].place.column)
}

/// Verify how several statements are understood.
///
/// # Arguments
/// * `cases` - Statements, each with the same one with all brackets.
fn verify_statement_cases(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        let result = parse_statement_text(source);
        assert_eq!(result.as_deref(), Ok(*expected), "{source}");
    }
}

/// Verify assignments, `++` and calls.
#[test]
fn verify_actions() {
    verify_statement_cases(&[
        ("x = a + b * c;", "x = (a + (b * c));"),
        ("x <<= n + 1;", "x <<= (n + 1);"),
        ("x += 1; x -= 1; x *= 1;", "x += 1; x -= 1; x *= 1;"),
        ("x /= 1; x %= 1; x >>= 1;", "x /= 1; x %= 1; x >>= 1;"),
        ("x &= 1; x |= 1; x ^= 1;", "x &= 1; x |= 1; x ^= 1;"),
        ("table[i + 1].x = 2;", "table[(i + 1)].x = 2;"),
        ("*p = 5;", "(*p) = 5;"),
        ("*p += 1;", "(*p) += 1;"),
        ("*p++ = *q++;", "(*(p++)) = (*(q++));"),
        ("a = b = c;", "a = (b = c);"),
        ("++*p;", "++(*p);"),
        ("f(a)(b);", "f(a)(b);"),
        ("ball = { 1, 2 };", "ball = {1, 2};"),
        ("x++; b->y--;", "x++; b->y--;"),
        ("(*p)++;", "(*p)++;"),
        ("table[i]++;", "table[i]++;"),
        ("print(\"a\");", "print(\"a\");"),
        ("handlers[2](out x);", "handlers[2](out x);"),
    ]);
}

/// Verify new variables, and what only looks like one.
#[test]
fn verify_variables() {
    verify_statement_cases(&[
        ("u8 a = 1, b, c = f(1, 2);", "u8 a = 1, b, c = f(1, 2);"),
        ("static u16 count = 0;", "static u16 count = 0;"),
        ("static Ball ball;", "static Ball ball;"),
        ("[register(B)] u8 a, b;", "[register(B)] u8 a, b;"),
        (
            "[register(B)] [x] static f5 a;",
            "[register(B), x] static f5 a;",
        ),
        (
            "for ([register(B)] u8 i = 8; i != 0; i--) { }",
            "for ([register(B)] u8 i = 8; i != 0; i--) { }",
        ),
        ("Ball ball = { 1, 2 };", "Ball ball = {1, 2};"),
        ("Ball* b;", "Ball* b;"),
        ("Ball*[n * 2] b, c;", "Ball*[(n * 2)] b, c;"),
        ("Ball[2][3] b;", "Ball[2][3] b;"),
        ("Ball* const b = &c;", "Ball* const b = (&c);"),
        ("const Ball* b;", "const Ball* b;"),
        ("a * b;", "a* b;"),
        ("a[i] = b;", "a[i] = b;"),
        ("a[i * j][k]++;", "a[(i * j)][k]++;"),
        ("a.b = c;", "a.b = c;"),
    ]);
}

/// Verify blocks and `return`.
#[test]
fn verify_blocks() {
    verify_statement_cases(&[
        ("", ""),
        ("{}", "{ }"),
        ("{ u8 x; { x = 1; } x++; }", "{ u8 x; { x = 1; } x++; }"),
        ("return;", "return;"),
        ("return a + 1;", "return (a + 1);"),
        ("return { 1, 2 };", "return {1, 2};"),
    ]);
}

/// Verify `if`, and to which one an `else` belongs.
#[test]
fn verify_branches() {
    verify_statement_cases(&[
        ("if (a) b();", "if (a) b();"),
        ("if (a == b && c) { d(); }", "if ((a == b) && c) { d(); }"),
        ("if (a) b(); else { c(); }", "if (a) b(); else { c(); }"),
        // (a) is no cast here.
        ("if (a) (*b)++;", "if (a) (*b)++;"),
        ("if (a) ++b;", "if (a) ++b;"),
        (
            "if (a) { } else if (b) c(); else if (d) { } else e();",
            "if (a) { } else if (b) c(); else if (d) { } else e();",
        ),
    ]);
    let count_branches = |source: &str| {
        let (tokens, _) = read_tokens(source.as_bytes());
        match &parse_statements(&tokens).unwrap()[0].kind {
            StatementKind::If(branches, other) => {
                (branches.len(), other.is_some())
            }
            _ => panic!("no if"),
        }
    };
    let source = "if (a) if (b) c(); else d();";
    assert_eq!(count_branches(source), (1, false));
    let source = "if (a) { if (b) c(); } else d();";
    assert_eq!(count_branches(source), (1, true));
    // A long chain is not deep.
    let source = "if (a) b(); else ".repeat(1000) + "c();";
    assert_eq!(count_branches(&source), (1000, true));
}

/// Verify all loops.
#[test]
fn verify_loops() {
    verify_statement_cases(&[
        ("while (a != 0) a--;", "while (a != 0) a--;"),
        ("while (true) {}", "while (true) { }"),
        ("do a++; while (a < 5);", "do a++; while (a < 5);"),
        ("do { a++; } while (b());", "do { a++; } while (b());"),
        ("for (;;) { break; }", "for (;;) { break; }"),
        (
            "for (u8 i = 0, j = 7; i < j; i++, j--) { continue; }",
            "for (u8 i = 0, j = 7; i < j; i++, j--) { continue; }",
        ),
        (
            "for (i = 0, p = &a; ; f(i, 1)) *p++ = i;",
            "for (i = 0, p = (&a);; f(i, 1)) (*(p++)) = i;",
        ),
    ]);
}

/// Verify `switch`, `goto` and `asm`.
#[test]
fn verify_switch() {
    verify_statement_cases(&[
        ("switch (a) { }", "switch (a) { }"),
        (
            "switch (a) { case 'h', 'H': b(); break; default: return; }",
            "switch (a) { case 'h', 'H': b(); break; default: return; }",
        ),
        (
            "switch (a) { case 1: case b ? 2 : 3: goto case 1 + 1; }",
            "switch (a) { case 1: case (b ? 2 : 3): goto case (1 + 1); }",
        ),
        (
            "switch (a) { default: u8 x; goto default; }",
            "switch (a) { default: u8 x; goto default; }",
        ),
        ("asm { LD A,'}' }", "asm { LD A,'}' }"),
        ("asm {}", "asm {}"),
        ("[destroys(A)] asm { RET }", "[destroys(A)] asm { RET }"),
    ]);
}

/// Verify that mistakes in statements are found at the right place.
#[test]
fn verify_statement_mistakes() {
    use MessageKind as Kind;
    for (source, kind, column) in [
        ("x = 5", Kind::MissingSemicolon, 5),
        ("x = 5 y = 6;", Kind::UnexpectedToken, 7),
        (";", Kind::UnexpectedToken, 1),
        ("{ x = 5;", Kind::OpenBlock, 1),
        ("}", Kind::UnexpectedToken, 1),
        ("u8 = 5;", Kind::UnexpectedToken, 4),
        ("u8 a, u8 b;", Kind::UnexpectedToken, 7),
        ("u8 a b;", Kind::UnexpectedToken, 6),
        ("u8 a, ;", Kind::UnexpectedToken, 7),
        ("static x = 5;", Kind::UnexpectedToken, 10),
        ("a, b = 1;", Kind::UnexpectedToken, 2),
        ("else x = 1;", Kind::UnexpectedToken, 1),
        ("case 1:", Kind::UnexpectedToken, 1),
        ("if a) b++;", Kind::UnexpectedToken, 4),
        ("if (a);", Kind::UnexpectedToken, 7),
        ("if (a) u8 b;", Kind::UnexpectedToken, 8),
        ("if (a) b++ else c++;", Kind::UnexpectedToken, 12),
        ("if (a & 1 = 0) b++;", Kind::WrongAssignment, 11),
        ("while (a)", Kind::UnexpectedToken, 9),
        ("do a++; until (b);", Kind::UnexpectedToken, 9),
        ("do a++; while (b)", Kind::MissingSemicolon, 17),
        ("for (a; b; c++) {}", Kind::UnusedValue, 6),
        ("for (a = 0, b < 5; c++) {}", Kind::UnusedValue, 13),
        ("for (a = 0; b) {}", Kind::UnexpectedToken, 14),
        ("for (;; a++;) {}", Kind::UnexpectedToken, 12),
        ("switch (a) { b++; }", Kind::UnexpectedToken, 14),
        ("switch (a) { case: }", Kind::UnexpectedToken, 18),
        ("switch (a) { case 1 b++; }", Kind::UnexpectedToken, 21),
        ("switch (a) { default:", Kind::OpenBlock, 12),
        ("goto end;", Kind::UnexpectedToken, 6),
        ("[fast] a++;", Kind::UnexpectedToken, 8),
        ("[] u8 a;", Kind::UnexpectedToken, 2),
        ("[at()] u8 a;", Kind::UnexpectedToken, 5),
        ("[at(1) u8 a;", Kind::UnexpectedToken, 8),
        ("if (a) [register(B)] u8 b;", Kind::UnexpectedToken, 8),
        ("for ([fast] a = 1;;) {}", Kind::UnexpectedToken, 15),
        ("u8 a[4];", Kind::UnexpectedToken, 5),
        ("break", Kind::MissingSemicolon, 1),
        ("a + b = 1;", Kind::WrongAssignment, 7),
        ("a == 5;", Kind::UnusedValue, 1),
        ("a + 5;", Kind::UnusedValue, 1),
        ("f() + 5;", Kind::UnusedValue, 1),
        ("f() ? a : b;", Kind::UnusedValue, 1),
        ("f;", Kind::UnusedValue, 1),
        ("*p;", Kind::UnusedValue, 1),
        ("*p++;", Kind::UnusedValue, 1),
        ("a ? b++ : c++;", Kind::UnusedValue, 1),
    ] {
        let result = parse_statement_text(source);
        assert_eq!(result, Err((kind, column)), "{source}");
    }
}

/// Verify that very deep blocks are refused.
#[test]
fn verify_block_depth() {
    let build_blocks =
        |count: usize| "{".repeat(count) + "a++;" + &"}".repeat(count);
    assert!(parse_statement_text(&build_blocks(60)).is_ok());
    let kind = parse_statement_text(&build_blocks(1000)).unwrap_err().0;
    assert_eq!(kind, MessageKind::DeepNesting);
    for start in [
        "if (a) ",
        "while (a) { ",
        "do ",
        "for (;;) ",
        "switch (a) { case 1: ",
    ] {
        let result = parse_statement_text(&start.repeat(1000));
        assert_eq!(result.unwrap_err().0, MessageKind::DeepNesting, "{start}");
    }
}

/// Verify the drawing of statements.
#[test]
fn verify_statement_drawing() {
    let (tokens, _) = read_tokens(b"{ static u8* a = b, c; *a += 2; return; }");
    let expected = "\
block
├─ new static u8*
│  ├─ a
│  │  └─ b
│  └─ c
├─ +=
│  ├─ * (one value)
│  │  └─ a
│  └─ 2
└─ return
";
    assert_eq!(parse_statements(&tokens).unwrap()[0].draw_tree(), expected);
}

/// Verify the drawing of statements inside of others.
#[test]
fn verify_control_flow_drawing() {
    let source = b"for (;; i++) { if (a) b(); else if (c) break; else {} \
        switch (d) { case 1, 2: goto default; default: asm { RET } } }";
    let (tokens, _) = read_tokens(source);
    let expected = "\
for
├─ start
├─ condition
├─ step
│  └─ x++
│     └─ i
└─ repeat
   ├─ if
   │  ├─ a
   │  ├─ then
   │  │  └─ call b
   │  ├─ else if
   │  │  ├─ c
   │  │  └─ then
   │  │     └─ break
   │  └─ else
   └─ switch
      ├─ d
      ├─ case 1, 2
      │  └─ goto default
      └─ default
         └─ asm
            └─ RET
";
    assert_eq!(parse_statements(&tokens).unwrap()[0].draw_tree(), expected);
}

/// Parse a file and write it with all brackets.
///
/// # Arguments
/// * `source` - The file.
///
/// # Returns
/// The declarations, in one line.
///
/// # Errors
/// Fails with the kind of mistake and its column.
fn parse_file_text(source: &str) -> Result<String, (MessageKind, usize)> {
    let (tokens, problems) = read_tokens(source.as_bytes());
    assert_eq!(problems, [], "{source}");
    match parse_file(&tokens, &Definitions::new()) {
        Ok(file) => Ok(file.to_string().trim_end().replace('\n', " ")),
        Err(problems) => Err(get_single_problem(source, &problems)),
    }
}

/// Verify functions, global variables and their attributes.
#[test]
fn verify_declarations() {
    // Each is written as it was read.
    for source in [
        "",
        "u8 a; const u16 PORT = 254;",
        "u8 a = 1, b;",
        "[at(16384)] extern u8[6144] display;",
        "const u8[2][3] table = {{1, 2, 3}, {4, 5, 6}};",
        "void main() { }",
        "u8* find(Ball* ball, u8 x) { return (&ball->x); }",
        "Ball make() { Ball b; return b; }",
        "inline u8 f(u8 a) { return a; }",
        "override u8 f(u8 a) { return a; }",
        "override inline void f() { }",
        "naked void f() { asm { RET } }",
        "override naked inline void f() { }",
        "override extern void f();",
        "[section(A)] override f;",
        "[size(9), !default] override section A;",
        "[!section, at(5)] override f;",
        "extern void clear();",
        "[at(5633), destroys(AF, BC_)] extern void f([register(A)] u8 a);",
        "extern bool read([register(A)] out u8 key, in Ball ball);",
        "[at(40)] extern void f([atreturnaddress] u8[] commands);",
        "[section(SLOW)] const Sprite SPRITE = {8, LINES};",
        "import \"a.zc\"; import <rom/b.zc>; u8 a;",
        "import \"a.zc\"; use section SLOW; u8 a;",
        "use section SLOW;",
        "[at(0), size((2 * 8)), readonly, default] section ROM;",
        "section empty;",
        "[at(0)] extern section RAM;",
        "override extern section RAM;",
        "enum { RED, GREEN = (1 << 2), BLUE }",
        "typedef const u8*[4] Lines;",
        "struct Ball { u8 x; u8[SIZE] line; Ball* next; }",
        "[packed] struct Ball { u8 x; }",
        "function void Handler(u8 key);",
        "function u8* Find(const u8*, u8, out u8 rest);",
        "[destroys(A)] function void Printer([register(A)] in char);",
        "function Handler[4]* Next();",
    ] {
        assert_eq!(parse_file_text(source).as_deref(), Ok(source));
    }
    assert_eq!(
        parse_file_text("[careful] [at(0)] void f() {}").as_deref(),
        Ok("[careful, at(0)] void f() { }")
    );
    assert_eq!(
        parse_file_text("struct A { u8* x, y; } enum { B, C, }").as_deref(),
        Ok("struct A { u8* x; u8* y; } enum { B, C }")
    );
}

/// Verify what is suggested for an array as in C. As a parameter, it is a
/// pointer there.
#[test]
fn verify_foreign_arrays() {
    for (source, expected) in [
        ("u8 a[4];", "as in u8[4] a"),
        ("void f(u8 a[4]) {}", "this is a pointer, u8* a;"),
        (
            "void f(const char a[]) {}",
            "this is a pointer, const char* a;",
        ),
    ] {
        let (tokens, _) = read_tokens(source.as_bytes());
        let problems = parse_file(&tokens, &Definitions::new());
        let problems = problems.unwrap_err();
        assert!(problems[0].text.contains(expected), "{problems:?}");
    }
}

/// Verify that mistakes in declarations are found at the right place.
#[test]
fn verify_declaration_mistakes() {
    for (source, column) in [
        ("main() {}", 1),
        ("extern main();", 8),
        ("static u8 a;", 1),
        ("x = 5;", 3),
        ("if (a) {}", 1),
        ("}", 1),
        ("[at(1)]", 7),
        ("void f();", 9),
        ("extern void f() {}", 17),
        ("extern inline void f();", 8),
        ("inline extern void f();", 8),
        ("naked extern void f();", 7),
        ("extern naked void f();", 8),
        ("naked inline naked void f() {}", 14),
        ("inline u8 a;", 11),
        ("naked u8 a;", 10),
        ("[naked] void f() {}", 2),
        ("[at(5), naked] void f() {}", 9),
        ("[!naked] override f;", 3),
        ("naked section A;", 7),
        ("extern extern section A;", 8),
        ("extern section { u8 a; }", 16),
        ("extern section A { u8 a; }", 18),
        ("override u8 a;", 13),
        ("override override void f() {}", 10),
        ("void f(void) {}", 8),
        ("void f(u8) {}", 10),
        ("void f(u8 a,) {}", 13),
        ("void f(u8 a b) {}", 13),
        ("void f(u8 a[4]) {}", 12),
        ("void f(in out u8 a) {}", 11),
        ("void f(out in u8 a) {}", 12),
        ("void f(u8 a = 1) {}", 13),
        ("void f() {};", 12),
        ("u8 a[4];", 5),
        ("u8 a, f();", 8),
        (";", 1),
        ("import a;", 8),
        ("u8 a; import \"a.zc\";", 7),
        ("use section a; import \"a.zc\";", 16),
        ("use a;", 5),
        ("u8 a; use section b;", 7),
        ("use section a; use section b;", 16),
        ("section 5;", 9),
        ("section a { start = 0; }", 11),
        ("override section a { }", 20),
        ("[at(0)] section;", 16),
        ("[!] section a;", 3),
        ("[!!at] section a;", 3),
        ("enum Color { RED }", 6),
        ("enum { }", 8),
        ("enum { RED GREEN }", 12),
        ("enum { RED, , }", 13),
        ("enum { RED };", 13),
        ("[x] enum { RED }", 5),
        ("typedef u8;", 11),
        ("typedef u8 Line[4];", 16),
        ("typedef struct A { } B;", 9),
        ("struct { u8 a; }", 8),
        ("struct Ball ball;", 13),
        ("struct A { u8 x }", 17),
        ("struct A { u8 x = 1; }", 17),
        ("struct A { u8 x[4]; }", 16),
        ("struct A { u8 x; };", 19),
        ("function void A() {}", 19),
        ("function A();", 11),
        ("function void (u8);", 15),
        ("function void A(u8,);", 20),
        ("function void A(u8 a b);", 22),
        ("function void A(void);", 17),
        ("extern function void A();", 8),
        ("u8 function;", 4),
    ] {
        let result = parse_file_text(source);
        let expected = Err((MessageKind::UnexpectedToken, column));
        assert_eq!(result, expected, "{source}");
    }
}

/// Verify the drawing of declarations.
#[test]
fn verify_declaration_drawing() {
    let source = b"[at(0)] naked inline u8 f([register(A)] in u8 a, out u8 b) \
        { [destroys(A)] asm { RET } } extern u8 c;";
    let (tokens, _) = read_tokens(source);
    let declarations = parse_file(&tokens, &Definitions::new())
        .unwrap()
        .declarations;
    let expected = "\
naked inline function f
├─ attribute at(0)
├─ result u8
├─ parameter in u8 a
│  └─ attribute register(A)
├─ parameter out u8 b
└─ body
   └─ asm
      ├─ attribute destroys(A)
      └─ RET
";
    assert_eq!(declarations[0].draw_tree(), expected);
    assert_eq!(declarations[1].draw_tree(), "new extern u8\n└─ c\n");
    let source =
        b"import <a.zc>; use section ROM; [packed] struct A { u8 x, y; } \
        enum { RED, GREEN = 4 } typedef f5 float; [default] section ROM; \
        function u8 F(u8, out u8 b);";
    let (tokens, _) = read_tokens(source);
    let expected = [
        "import <a.zc>;",
        "use section ROM;",
        "",
        "struct A",
        "├─ attribute packed",
        "├─ field u8 x",
        "└─ field u8 y",
        "",
        "enum",
        "├─ RED",
        "└─ GREEN",
        "   └─ 4",
        "",
        "typedef float = f5",
        "",
        "section ROM",
        "└─ attribute default",
        "",
        "type of a function pointer F",
        "├─ result u8",
        "├─ parameter u8",
        "└─ parameter out u8 b",
    ];
    let tree = parse_file(&tokens, &Definitions::new())
        .unwrap()
        .draw_tree();
    assert_eq!(tree.lines().collect::<Vec<_>>(), expected);
}

/// Find all mistakes in a file.
///
/// # Arguments
/// * `source` - The file.
///
/// # Returns
/// The number and line of each mistake.
fn find_problems(source: &str) -> Vec<(u16, usize)> {
    let (tokens, problems) = read_tokens(source.as_bytes());
    assert_eq!(problems, [], "{source}");
    let problems = parse_file(&tokens, &Definitions::new())
        .err()
        .unwrap_or_default();
    let get_entry =
        |problem: &Problem| (problem.kind as u16, problem.place.line);
    problems.iter().map(get_entry).collect()
}

/// Verify that several mistakes are found in one run.
#[test]
fn verify_several_mistakes() {
    let source = "\
import a;
u8 line[4];
void f() {
    x = 5
    y == 6;
    if x) {
        z = ;
    } else {
        return
    }
    for (i = 0; i < 5) { w + 1; }
    y = 1;
}
void g(u8 a[4]) {
    b c d;
}
struct s {
    start: 0;
    size 5;
}
";
    let expected = [
        (109, 1),
        (109, 2),
        (110, 4),
        (405, 5),
        (109, 6),
        (109, 7),
        (110, 9),
        (109, 11),
        (405, 11),
        (109, 14),
        (109, 15),
        (109, 18),
        (109, 19),
    ];
    assert_eq!(find_problems(source), expected);
}

/// Verify that a missing `}` is reported once, at the right `{`.
#[test]
fn verify_missing_braces() {
    let start = "void f() {\n    if (a) {\n        b++;\n";
    let end = "    c++;\n}\nvoid g() {\n    d == 1;\n}\n";
    let source = format!("{start}{end}");
    assert_eq!(find_problems(&source), [(111, 2), (405, 7)]);
    // The } of the function itself.
    let source = "void f() {\n    a++;\n[fast]\nvoid g() {\n    b++;\n}\n";
    assert_eq!(find_problems(source), [(111, 1)]);
    // At the end of the file.
    assert_eq!(find_problems("void f() {\n    a++;\n"), [(111, 1)]);
    assert_eq!(find_problems("struct A {\n    u8 a;\n"), [(111, 1)]);
    // In front of something that cannot be a field, or a case.
    let source = "struct A {\n    u8 a;\nconst u8 B = 1;\n";
    assert_eq!(find_problems(source), [(111, 1)]);
    let source = "void f() {\n    switch (a) {\n        case 1:\n            \
                  if (b) {\n                c++;\n        case 2:\n            \
                  break;\n    }\n}\n";
    assert_eq!(find_problems(source), [(111, 4)]);
}

/// Verify that a `}` or `{` too many or too few is reported once.
#[test]
fn verify_extra_braces() {
    let source = "void f() {\n    a++;\n    }\n    b++;\n    \
                  if (c) { d++; }\n}\nvoid g() {}\n";
    assert_eq!(find_problems(source), [(109, 4)]);
    assert_eq!(find_problems("void f() {}\n}\nu8 a;\n"), [(109, 2)]);
    let source = "void f()\n    a++;\n    b++;\n}\nu8 c;\n";
    assert_eq!(find_problems(source), [(109, 2)]);
    let source = "void f() {\n    switch a) {\n        case 1:\n            \
                  break;\n        default:\n            break;\n    }\n}\n";
    assert_eq!(find_problems(source), [(109, 2)]);
}

/// Verify that a function inside of another one is read, but not allowed.
#[test]
fn verify_inner_function() {
    let source = "void f() {\n    u8 g(u8 a) {\n        return a;\n    }\n    \
                  b++;\n}\n";
    assert_eq!(find_problems(source), [(109, 2)]);
}

/// Verify that words for later types are neither types nor names.
#[test]
fn verify_reserved_words() {
    for word in ["u32", "i32", "f4"] {
        for source in [
            format!("{word} a;"),
            format!("{word}* a;"),
            format!("a = ({word})b;"),
            format!("u8 {word};"),
        ] {
            let (tokens, _) = read_tokens(source.as_bytes());
            let problems = parse_statements(&tokens).expect_err(&source);
            assert_eq!(problems.len(), 1, "{source}");
            assert!(problems[0].text.contains(word), "{}", problems[0]);
        }
    }
}

/// Verify that a call cannot declare a variable, and that the message names it.
#[test]
fn verify_no_new_results() {
    for wanted in ["u8", "f5", "Ball*", "Ball[n + 1]", "const u8*"] {
        let source = format!("if (get(1, out {wanted} key)) {{}}");
        let (tokens, _) = read_tokens(source.as_bytes());
        let problems = parse_statements(&tokens).expect_err(&source);
        assert_eq!(problems.len(), 1, "{source}");
        assert_eq!(problems[0].place.column, 16, "{source}");
        assert!(problems[0].text.contains("write out key"), "{source}");
    }
}
