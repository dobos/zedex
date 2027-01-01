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

/// Verify both ways to write the second set. Only `AF'` can be an operand.
#[test]
fn verify_second_set() {
    for text in ["AF'", "af'", "AF_", "af_"] {
        assert_eq!(parse(text), Ok(Operand::SecondAccumulator), "{text}");
    }
    for name in ["AF_", "bc_", "HL_", "A_", "L_", "F_", "IX", "I", "SP"] {
        assert!(is_register(name), "{name}");
    }
    for name in ["SP_", "IX_", "IXH_", "I_", "NZ_", "BC__", "_", "NZ", "X"] {
        assert!(!is_register(name), "{name}");
    }
    // It is still free for a label.
    assert!(!is_named_operand("BC_") && is_named_operand("AF_"));
}
