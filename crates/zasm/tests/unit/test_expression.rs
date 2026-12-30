//! Tests of the module `expression`.

use super::*;
use crate::lexer::read_tokens;

/// A test name source knows a single name.
struct TestNames;

impl NameSource for TestNames {
    fn find_value(&self, name: &str) -> Result<i32, Problem> {
        match name {
            "table" => Ok(0x1234),
            _ => Err(MessageKind::UndefinedName
                .describe(format!("{name} is not defined"))),
        }
    }

    fn find_size(&self, name: &str) -> Result<i32, Problem> {
        Err(MessageKind::NameWithoutSize
            .describe(format!("{name} has no size")))
    }

    fn find_text(&self, _bytes: &[u8]) -> Result<i32, Problem> {
        Err(MessageKind::UnsettledAddresses.describe("there are no texts"))
    }
}

/// Calculate an expression at address 0x8000.
///
/// # Arguments
/// * `text` - The expression.
///
/// # Returns
/// The value.
///
/// # Errors
/// Fails if the expression is wrong.
fn calculate(text: &str) -> Result<i32, Problem> {
    let tokens = read_tokens(text.as_bytes())?;
    Expression::parse(&tokens)?.calculate(&TestNames, 0x8000)
}

/// Verify all notations of numbers.
#[test]
fn verify_numbers() {
    for text in ["26", "0x1A", "$1a", "1Ah", "01AH", "0b11010", "%11010"] {
        assert_eq!(calculate(text), Ok(26), "{text}");
    }
    assert_eq!(calculate("0b1h"), Ok(0xB1));
    assert_eq!(calculate("'A'"), Ok(65));
    for text in ["12a", "0x", "0xG", "%12", "0b2", "4294967296", "1010b"] {
        assert!(calculate(text).is_err(), "{text}");
    }
}

/// Verify the order of calculation.
#[test]
fn verify_order() {
    for (text, value) in [
        ("1 + 2 * 3", 7),
        ("(1 + 2) * 3", 9),
        ("10 - 3 - 2", 5),
        ("-2 + 1", -1),
        ("- - 2", 2),
        ("7 % 4", 3),
        ("207 %101", 207 % 101),
        ("7 + %101", 12),
        ("1 << 2 + 1", 8),
        ("6 & 3 | 8 ^ 1", 11),
        ("20 & 15 == 4", 1),
        ("1 < 2 && 3 >= 4", 0),
        ("0 || 2 != 1", 1),
        ("~0 & 0xFF", 255),
        ("!5 + !0", 1),
        ("low(table) + high(table)", 0x34 + 0x12),
        ("$ + 1", 0x8001),
        ("$-table", 0x8000 - 0x1234),
        ("437500 / 440 - 30", 964),
        ("low(-2)", 0xFE),
    ] {
        assert_eq!(calculate(text), Ok(value), "{text}");
    }
}

/// Verify that wrong expressions are refused.
#[test]
fn verify_wrong_expressions() {
    for text in [
        "",
        "1 +",
        "(1",
        "1)",
        "1 2",
        "HL + 1",
        "low 5",
        "1 / 0",
        "1 << 40",
        "0x7FFFFFFF + 1",
        "unknown",
        "\"a\"",
    ] {
        assert!(calculate(text).is_err(), "{text}");
    }
}
