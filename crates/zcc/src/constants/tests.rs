//! Tests of calculations.

use super::*;
use crate::lexer::read_tokens;
use crate::parser::parse_expression;

/// Calculate a text. `SIZE` is 4 and `ZERO` is 0.
///
/// # Arguments
/// * `source` - The expression.
///
/// # Returns
/// Its value.
///
/// # Errors
/// Fails with the kind of mistake and its column.
fn calculate_text(source: &str) -> Result<i64, (MessageKind, usize)> {
    let (tokens, problems) = read_tokens(source.as_bytes());
    assert_eq!(problems, [], "{source}");
    let expression = parse_expression(&tokens).expect(source);
    let find_value = |name: &str| match name {
        "SIZE" => Some(4),
        "ZERO" => Some(0),
        _ => None,
    };
    calculate_value(&expression, &find_value)
        .map_err(|problem| (problem.kind, problem.place.column))
}

/// Verify all operators.
#[test]
fn verify_operators() {
    for (source, expected) in [
        ("SIZE * 2 + 1", 9),
        ("(SIZE + 1) * -2", -10),
        ("7 / 2", 3),
        ("-7 / 2", -3),
        ("-7 % 2", -1),
        ("7 % -2", 1),
        ("10 - 3 - 2", 5),
        ("1 << 4 | 1", 17),
        ("-16 >> 2", -4),
        ("1 << 62", 1 << 62),
        ("6 & 3", 2),
        ("6 ^ 3", 5),
        ("~0", -1),
        ("!SIZE", 0),
        ("!ZERO", 1),
        ("SIZE == 4", 1),
        ("SIZE != 4", 0),
        ("SIZE < 4", 0),
        ("SIZE <= 4", 1),
        ("SIZE > 3", 1),
        ("SIZE >= 5", 0),
        ("SIZE && 2", 1),
        ("ZERO || ZERO", 0),
        ("true + false", 1),
        ("'A' + 1", 66),
    ] {
        assert_eq!(calculate_text(source), Ok(expected), "{source}");
    }
}

/// Verify that a side that does not matter can have no result, but no
/// unknown name.
#[test]
fn verify_decided() {
    assert_eq!(calculate_text("ZERO != 0 && 8 / ZERO > 1"), Ok(0));
    assert_eq!(calculate_text("ZERO == 0 || 8 / ZERO > 1"), Ok(1));
    let unknown = Err((MessageKind::UnknownName, 9));
    assert_eq!(calculate_text("ZERO && SPEED"), unknown);
}

/// Verify calculations without a result.
#[test]
fn verify_wrong_calculations() {
    for (source, column) in [
        ("SIZE / ZERO", 6),
        ("1 % 0", 3),
        ("1 << 64", 3),
        ("1 >> -1", 3),
        ("1 << 63", 3),
        ("3 << 62", 3),
        ("0x7FFFFFFFFFFFFFFF + 1", 20),
        ("-0x7FFFFFFFFFFFFFFF - 2", 21),
        ("0x7FFFFFFFFFFFFFFF * 2", 20),
        ("(-0x7FFFFFFFFFFFFFFF - 1) / -1", 27),
        ("-(-0x7FFFFFFFFFFFFFFF - 1)", 1),
    ] {
        let expected = Err((MessageKind::WrongCalculation, column));
        assert_eq!(calculate_text(source), expected, "{source}");
    }
}

/// Verify what is no constant here.
#[test]
fn verify_no_constants() {
    for source in [
        "1.5",
        "\"A\"",
        "SIZE = 5",
        "SIZE++",
        "SIZE ? 1 : 2",
        "(u8)SIZE",
        "sizeof(u8)",
        "sizeof(line)",
        "size()",
        "*line",
        "&line",
        "line[1]",
        "ball.x",
    ] {
        let (kind, _) = calculate_text(source).expect_err(source);
        assert_eq!(kind, MessageKind::NoConstant, "{source}");
    }
}
