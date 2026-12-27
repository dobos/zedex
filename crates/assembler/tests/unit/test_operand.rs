//! Tests of the module `operand`.

use super::*;
use crate::lexer::read_tokens;

/// Parse an operand.
///
/// # Arguments
/// * `text` - The operand.
///
/// # Returns
/// The operand.
///
/// # Errors
/// Fails if it is wrong.
fn parse(text: &str) -> Result<Operand, Problem> {
    Operand::parse(&read_tokens(text.as_bytes()).unwrap())
}

/// Verify the difference between memory and values.
#[test]
fn verify_brackets() {
    assert!(matches!(parse("(5+3)"), Ok(Operand::Memory(_))));
    assert!(matches!(parse("((5+3))"), Ok(Operand::Memory(_))));
    assert!(matches!(parse("(5+3)*2"), Ok(Operand::Value(_))));
    assert!(matches!(parse("(5)+(3)"), Ok(Operand::Value(_))));
    assert_eq!(parse("( hl )"), Ok(Operand::PairMemory(RegisterPair::Hl)));
    assert_eq!(parse("(c)"), Ok(Operand::PortC));
    for text in ["(HL+1)", "(A)", "(AF)", "(IX*2)", "()", "HL+1"] {
        assert!(parse(text).is_err(), "{text}");
    }
}

/// Verify reserved names.
#[test]
fn verify_reserved_names() {
    for name in ["hl", "NZ", "c", "Low", "ixh"] {
        assert!(is_reserved(name), "{name}");
    }
    for name in ["byte", "text", "hlx", "pc", "set"] {
        assert!(!is_reserved(name), "{name}");
    }
}
