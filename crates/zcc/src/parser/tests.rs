//! Tests of the parser.

use super::*;
use crate::lexer::read_tokens;
use crate::tree::{ExpressionKind, TypeKind};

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
        (r#"print("a\"b\n")"#, r#"print("a\"b\r")"#),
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
        ("f(out u8 a)", "f(out u8 a)"),
        ("f(out f5 a, out Ball* b)", "f(out f5 a, out Ball* b)"),
        ("f(out Ball[n + 1] a)", "f(out Ball[(n + 1)] a)"),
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
        ("(a = b)", Kind::AssignmentInExpression, 4),
        ("a + b++", Kind::AssignmentInExpression, 6),
        ("++a", Kind::AssignmentInExpression, 1),
        ("a += 1", Kind::AssignmentInExpression, 3),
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
    ] {
        let kind = parse_text(&source).map_err(|(kind, _)| kind);
        assert_eq!(kind, Err(MessageKind::DeepExpression));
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
}
