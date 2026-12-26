//! The registers that a routine uses.

use std::fmt;

use crate::lexer::Token;
use crate::messages::{MessageKind, Problem};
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
    /// Each register that holds a result, with the meaning of its value.
    results: Vec<(String, String)>,
    /// The other registers that change, or nothing if this is not known.
    changes: Option<Vec<String>>,
}

impl Interface {
    /// Parse the interface of a routine.
    ///
    /// # Arguments
    /// * `tokens` - For example `(HL text) returns BC length changes AF, HL`.
    ///   All three parts can be missing.
    ///
    /// # Returns
    /// The interface.
    ///
    /// # Errors
    /// Fails if something else is written there.
    pub fn parse(tokens: &[Token]) -> Result<Self, Problem> {
        let mut interface = Self::default();
        let mut rest = tokens;
        if let [Token::Sign("("), inside @ ..] = rest {
            let end = inside
                .iter()
                .position(|token| *token == Token::Sign(")"))
                .ok_or_else(|| {
                    MessageKind::MissingBracket
                        .describe("a closing bracket is missing")
                })?;
            interface.arguments = Some(if end == 0 {
                Vec::new()
            } else {
                parse_values(&inside[..end])?
            });
            rest = &inside[end + 1..];
        }
        if let [Token::Name(word), values @ ..] = rest
            && word.eq_ignore_ascii_case("returns")
        {
            let end = values
                .iter()
                .position(|token| is_word(token, "changes"))
                .unwrap_or(values.len());
            interface.results = parse_values(&values[..end])?;
            rest = &values[end..];
        }
        match rest {
            [] => {}
            [word, registers @ ..] if is_word(word, "changes") => {
                let names: Result<Vec<_>, _> = registers
                    .split(|token| *token == Token::Sign(","))
                    .map(parse_register)
                    .collect();
                interface.changes = Some(names?);
            }
            _ => {
                return Err(MessageKind::WrongRegisterList.describe(
                    "only registers are possible here, such as \
                     (HL text) returns BC length changes AF, HL",
                ));
            }
        }
        Ok(interface)
    }
}

impl fmt::Display for Interface {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(arguments) = &self.arguments {
            write!(formatter, " ({})", format_values(arguments))?;
        }
        if !self.results.is_empty() {
            write!(formatter, " returns {}", format_values(&self.results))?;
        }
        if let Some(changes) = &self.changes {
            write!(formatter, " changes {}", changes.join(", "))?;
        }
        Ok(())
    }
}

/// Check whether a token begins the interface of a routine.
///
/// # Arguments
/// * `token` - The token.
///
/// # Returns
/// True for a bracket, `returns` and `changes`.
pub fn is_interface_start(token: &Token) -> bool {
    *token == Token::Sign("(")
        || is_word(token, "returns")
        || is_word(token, "changes")
}

/// Check whether a token is a certain word.
///
/// # Arguments
/// * `token` - The token.
/// * `word` - The word, in upper or lower case.
///
/// # Returns
/// True if it is.
fn is_word(token: &Token, word: &str) -> bool {
    matches!(token, Token::Name(name) if name.eq_ignore_ascii_case(word))
}

/// Format registers with their meanings.
///
/// # Arguments
/// * `values` - Each register with its meaning.
///
/// # Returns
/// A text such as `HL text, A colour`.
fn format_values(values: &[(String, String)]) -> String {
    let texts: Vec<String> = values
        .iter()
        .map(|(register, meaning)| format!("{register} {meaning}"))
        .collect();
    texts.join(", ")
}

/// Parse registers with their meanings.
///
/// # Arguments
/// * `tokens` - A list such as `HL text, A colour`.
///
/// # Returns
/// Each register with its meaning.
///
/// # Errors
/// Fails if a register or a meaning is missing.
fn parse_values(tokens: &[Token]) -> Result<Vec<(String, String)>, Problem> {
    tokens
        .split(|token| *token == Token::Sign(","))
        .map(|value| match value {
            [register, Token::Name(meaning)] => {
                let register = std::slice::from_ref(register);
                Ok((parse_register(register)?, meaning.clone()))
            }
            _ => Err(MessageKind::WrongRegisterList.describe(
                "each value needs a register and one word for its \
                 meaning",
            )),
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
fn parse_register(tokens: &[Token]) -> Result<String, Problem> {
    match tokens {
        [Token::Name(name)] if is_register(name) => {
            Ok(name.to_ascii_uppercase())
        }
        _ => Err(MessageKind::WrongRegisterList
            .describe("the name of a register is expected here")),
    }
}
