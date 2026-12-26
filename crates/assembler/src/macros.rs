//! Lines that are kept and inserted later: macros and repetitions.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::lexer::Token;
use crate::messages::{MessageKind, Problem};

/// A source line is a line that has been split into tokens.
#[derive(Clone)]
pub struct SourceLine {
    /// The file.
    pub path: PathBuf,
    /// The line, counted from 1.
    pub number: usize,
    /// The line as it was written.
    pub text: Vec<u8>,
    /// The tokens, or what is wrong with them.
    pub tokens: Result<Vec<Token>, Problem>,
}

/// A macro is a list of lines with a name.
pub struct Macro {
    /// Names of the parameters.
    pub parameters: Vec<String>,
    /// The lines between `macro` and `end`.
    pub lines: Vec<SourceLine>,
}

/// Values that take the place of parameters. Each is a whole operand.
pub type MacroValues = BTreeMap<String, Vec<Token>>;

impl Macro {
    /// Give the parameters their values.
    ///
    /// # Arguments
    /// * `name` - Name of the macro, for the message.
    /// * `values` - The operands behind the name.
    /// * `scope` - Label or routine around the use.
    ///
    /// # Returns
    /// The value of each parameter.
    ///
    /// # Errors
    /// Fails if there are too many or too few, or if one is empty.
    ///
    /// # Details
    /// A local label in a value belongs to the place of the use. It gets its
    /// full name, because the macro can have a label with the same name.
    pub fn assign_values(
        &self,
        name: &str,
        values: Vec<Vec<Token>>,
        scope: &str,
    ) -> Result<MacroValues, Problem> {
        if values.len() != self.parameters.len() {
            return Err(match self.parameters.len() {
                0 => MessageKind::WrongValueCount
                    .describe(format!("macro {name} has no parameters")),
                _ => MessageKind::WrongValueCount.describe(format!(
                    "macro {name} needs a value for each of: {}",
                    self.parameters.join(", ")
                )),
            });
        }
        if values.iter().any(Vec::is_empty) {
            return Err(MessageKind::MissingValue
                .describe("a value is missing between the commas"));
        }
        let add_scope = |token| match token {
            Token::Name(local) if local.starts_with('.') => {
                Token::Name(format!("{scope}{local}"))
            }
            other => other,
        };
        let values = values
            .into_iter()
            .map(|value| value.into_iter().map(add_scope).collect());
        Ok(self.parameters.iter().cloned().zip(values).collect())
    }
}

/// Put values in the place of parameters.
///
/// # Arguments
/// * `tokens` - A line of the macro.
/// * `values` - The values.
///
/// # Returns
/// The new line.
///
/// # Details
/// A value that becomes part of a calculation gets brackets, so that
/// `size * 2` with `1 + 2` is 6. A value that is the whole operand does not,
/// because brackets there mean memory.
pub fn insert_values(tokens: &[Token], values: &MacroValues) -> Vec<Token> {
    let mut result = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let value = match token {
            Token::Name(name) => values.get(name),
            _ => None,
        };
        let Some(value) = value else {
            result.push(token.clone());
            continue;
        };
        let is_first = match index.checked_sub(1).map(|index| &tokens[index]) {
            None | Some(Token::Name(_)) => true,
            Some(Token::Sign(sign)) => ["(", ",", ":", "="].contains(sign),
            Some(_) => false,
        };
        let is_last = match tokens.get(index + 1) {
            None => true,
            Some(Token::Sign(sign)) => [")", ",", ":"].contains(sign),
            Some(_) => false,
        };
        if value.len() == 1 || (is_first && is_last) {
            result.extend_from_slice(value);
        } else {
            result.push(Token::Sign("("));
            result.extend_from_slice(value);
            result.push(Token::Sign(")"));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::read_tokens;

    /// Verify where values get brackets.
    #[test]
    fn verify_brackets() {
        let read = |text: &str| read_tokens(text.as_bytes()).unwrap();
        let values = MacroValues::from([
            ("x".to_string(), read("1+2")),
            ("y".to_string(), read("(HL)")),
            ("z".to_string(), read("5")),
        ]);
        for (line, expected) in [
            ("LD A,x", "LD A,1+2"),
            ("LD A,(x)", "LD A,(1+2)"),
            ("LD A,x*2", "LD A,(1+2)*2"),
            ("LD A,(IX+x)", "LD A,(IX+(1+2))"),
            ("LD A,-x", "LD A,-(1+2)"),
            ("LD y,B", "LD (HL),B"),
            ("LD A,z*2", "LD A,5*2"),
            ("byte \"x\", 'x', low(x)", "byte \"x\", 'x', low(1+2)"),
            ("const X = x", "const X = 1+2"),
        ] {
            let result = insert_values(&read(line), &values);
            assert_eq!(result, read(expected), "{line}");
        }
    }
}
