//! The registers that a routine uses.

use std::fmt;

use crate::lexer::Token;
use crate::operand::is_register;

/// An interface describes how a routine is called.
///
/// It is information for people and other programs. The assembler does not
/// load or save any registers because of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Interface {
    /// Each register with the meaning of its value, or nothing if this is
    /// not known.
    arguments: Option<Vec<(String, String)>>,
    /// The registers that change, or nothing if this is not known.
    changes: Option<Vec<String>>,
}

impl Interface {
    /// Parse the interface of a routine.
    ///
    /// # Arguments
    /// * `tokens` - For example `(HL text, A colour) changes AF, HL`. Both
    ///   parts can be missing.
    ///
    /// # Returns
    /// The interface.
    ///
    /// # Errors
    /// Fails if something else is written there.
    pub fn parse(tokens: &[Token]) -> Result<Self, String> {
        let mut interface = Self::default();
        let mut rest = tokens;
        if let [Token::Sign("("), inside @ ..] = rest {
            let end = inside
                .iter()
                .position(|token| *token == Token::Sign(")"))
                .ok_or("a closing bracket is missing")?;
            interface.arguments = Some(parse_arguments(&inside[..end])?);
            rest = &inside[end + 1..];
        }
        match rest {
            [] => {}
            [Token::Name(word), registers @ ..]
                if word.eq_ignore_ascii_case("changes") =>
            {
                let names: Result<Vec<_>, _> = registers
                    .split(|token| *token == Token::Sign(","))
                    .map(parse_register)
                    .collect();
                interface.changes = Some(names?);
            }
            _ => {
                return Err("only registers are possible here, such as \
                            (HL text) changes AF, HL"
                    .to_string());
            }
        }
        Ok(interface)
    }
}

impl fmt::Display for Interface {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(arguments) = &self.arguments {
            let texts: Vec<String> = arguments
                .iter()
                .map(|(register, meaning)| format!("{register} {meaning}"))
                .collect();
            write!(formatter, " ({})", texts.join(", "))?;
        }
        if let Some(changes) = &self.changes {
            write!(formatter, " changes {}", changes.join(", "))?;
        }
        Ok(())
    }
}

/// Parse the registers that a routine expects.
///
/// # Arguments
/// * `tokens` - The tokens between the brackets.
///
/// # Returns
/// Each register with its meaning.
///
/// # Errors
/// Fails if a register or a meaning is missing.
fn parse_arguments(tokens: &[Token]) -> Result<Vec<(String, String)>, String> {
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    tokens
        .split(|token| *token == Token::Sign(","))
        .map(|argument| match argument {
            [register, Token::Name(meaning)] => {
                let register = std::slice::from_ref(register);
                Ok((parse_register(register)?, meaning.clone()))
            }
            _ => Err("each argument needs a register and one word for its \
                      meaning"
                .to_string()),
        })
        .collect()
}

/// Parse the name of a register.
///
/// # Arguments
/// * `tokens` - A single token.
///
/// # Returns
/// The name in upper case.
///
/// # Errors
/// Fails if it is not a register.
fn parse_register(tokens: &[Token]) -> Result<String, String> {
    match tokens {
        [Token::Name(name)] if is_register(name) => {
            Ok(name.to_ascii_uppercase())
        }
        _ => Err("the name of a register is expected here".to_string()),
    }
}
