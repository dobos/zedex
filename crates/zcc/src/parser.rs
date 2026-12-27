//! Building trees from tokens.
//!
//! This is the second stage. So far it knows expressions and the types in
//! them; statements and declarations follow.
//!
//! The parser goes through the tokens once. For each rule of the language
//! there is a function that reads one thing, such as a call, and leaves the
//! next token to its caller. The functions call each other as the rules
//! contain each other, which is called *recursive descent*.
//!
//! The first mistake ends an expression.

use crate::lexer::{Token, TokenKind};
use crate::messages::{MessageKind, Place, Problem};
use crate::tree::Expression;
use crate::words::{Keyword, Sign};

mod expressions;
mod types;

/// How deep brackets and signs can be nested. More would be no program, but
/// could use up the stack of the compiler: a level needs up to 20 KB when it
/// is built without optimization, and threads have 2 MB.
const MAXIMUM_DEPTH: usize = 64;

/// A parser goes through the tokens from start to end.
struct Parser<'a> {
    tokens: &'a [Token],
    /// Index of the next token.
    position: usize,
    /// How many expressions around the current one are not finished.
    depth: usize,
}

/// Parse a single expression.
///
/// # Arguments
/// * `tokens` - Its tokens, and nothing else.
///
/// # Returns
/// The expression.
///
/// # Errors
/// Fails at the first mistake.
pub fn parse_expression(tokens: &[Token]) -> Result<Expression, Problem> {
    let mut parser = Parser {
        tokens,
        position: 0,
        depth: 0,
    };
    let expression = parser.parse_value()?;
    if parser.position < tokens.len() {
        return Err(parser.report_unexpected("the end"));
    }
    Ok(expression)
}

impl<'a> Parser<'a> {
    /// Get a token without taking it.
    ///
    /// # Arguments
    /// * `offset` - 0 for the next token, 1 for the one behind it.
    ///
    /// # Returns
    /// The token, or nothing at the end.
    fn peek(&self, offset: usize) -> Option<&'a TokenKind> {
        let token = self.tokens.get(self.position + offset);
        token.map(|token| &token.kind)
    }

    /// Check whether a sign is there, without taking it.
    ///
    /// # Arguments
    /// * `offset` - 0 for the next token, 1 for the one behind it.
    /// * `sign` - The sign.
    ///
    /// # Returns
    /// True if it is this sign.
    fn has_sign(&self, offset: usize, sign: Sign) -> bool {
        self.peek(offset) == Some(&TokenKind::Sign(sign))
    }

    /// Take a sign if it is the next token.
    ///
    /// # Arguments
    /// * `sign` - The sign.
    ///
    /// # Returns
    /// True if it was there.
    fn take_sign(&mut self, sign: Sign) -> bool {
        let is_there = self.has_sign(0, sign);
        self.position += usize::from(is_there);
        is_there
    }

    /// Take a keyword if it is the next token.
    ///
    /// # Arguments
    /// * `keyword` - The keyword.
    ///
    /// # Returns
    /// True if it was there.
    fn take_keyword(&mut self, keyword: Keyword) -> bool {
        let is_there = self.peek(0) == Some(&TokenKind::Keyword(keyword));
        self.position += usize::from(is_there);
        is_there
    }

    /// Take a sign that has to be there.
    ///
    /// # Arguments
    /// * `sign` - The sign.
    ///
    /// # Errors
    /// Fails if there is something else.
    fn take_required_sign(&mut self, sign: Sign) -> Result<(), Problem> {
        if self.take_sign(sign) {
            return Ok(());
        }
        Err(self.report_unexpected(&sign.to_string()))
    }

    /// Take a name that has to be there.
    ///
    /// # Returns
    /// The name.
    ///
    /// # Errors
    /// Fails if there is something else.
    fn take_required_name(&mut self) -> Result<String, Problem> {
        let Some(TokenKind::Name(name)) = self.peek(0) else {
            return Err(self.report_unexpected("a name"));
        };
        self.position += 1;
        Ok(name.clone())
    }

    /// Find the place of the next token.
    ///
    /// # Returns
    /// The place. At the end it is that of the last token.
    fn find_place(&self) -> Place {
        let token = self.tokens.get(self.position).or(self.tokens.last());
        token.map_or(Place { line: 1, column: 1 }, |token| token.place)
    }

    /// Describe the mistake that the next token is a wrong one.
    ///
    /// # Arguments
    /// * `expected` - What should be there.
    ///
    /// # Returns
    /// The problem.
    fn report_unexpected(&self, expected: &str) -> Problem {
        let place = self.find_place();
        if let Some(TokenKind::Sign(sign)) = self.peek(0)
            && let Some(text) = explain_assignment(*sign)
        {
            let kind = MessageKind::AssignmentInExpression;
            return Problem { place, kind, text };
        }
        let text = match self.tokens.get(self.position) {
            Some(token) => {
                let found = describe_token(&token.kind);
                format!("{expected} is expected here, not {found}")
            }
            None => format!("{expected} is expected at the end"),
        };
        let kind = MessageKind::UnexpectedToken;
        Problem { place, kind, text }
    }
}

/// Explain why an assignment cannot be part of an expression.
///
/// # Arguments
/// * `sign` - A sign.
///
/// # Returns
/// The text of a message, or nothing if the sign does not assign.
fn explain_assignment(sign: Sign) -> Option<String> {
    let text = match sign {
        Sign::Assign => {
            "= assigns, which is a statement of its own; == compares"
        }
        Sign::Increment | Sign::Decrement => {
            return Some(format!(
                "{sign} is a statement of its own, as in x{sign};"
            ));
        }
        Sign::AddAssign
        | Sign::SubtractAssign
        | Sign::MultiplyAssign
        | Sign::DivideAssign
        | Sign::RemainderAssign
        | Sign::ShiftLeftAssign
        | Sign::ShiftRightAssign
        | Sign::AndAssign
        | Sign::OrAssign
        | Sign::ExclusiveOrAssign => {
            return Some(format!("{sign} is a statement of its own"));
        }
        _ => return None,
    };
    Some(text.to_string())
}

/// Describe a token for a message.
///
/// # Arguments
/// * `kind` - The token.
///
/// # Returns
/// The token as it is written, or what it is.
fn describe_token(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Name(text) | TokenKind::Fraction(text) => text.clone(),
        TokenKind::Keyword(word) => word.to_string(),
        TokenKind::Number(value) => value.to_string(),
        TokenKind::Sign(sign) => sign.to_string(),
        TokenKind::Character(_) => "a character".to_string(),
        TokenKind::Text(_) => "a text".to_string(),
        TokenKind::Directive(word) => format!("#{word}"),
        TokenKind::DirectiveEnd => "the end of the line".to_string(),
        TokenKind::Assembly(_) => "assembly".to_string(),
        TokenKind::LibraryPath(_) => "a path".to_string(),
    }
}

#[cfg(test)]
mod tests;
