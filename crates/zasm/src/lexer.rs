//! Splitting a line into tokens.

use std::ops::Range;

use zedex::text::{ESCAPE_RULE, describe_character, read_escape};

use crate::messages::{MessageKind, Problem};
use crate::target::TEXT_LINE_END;
use crate::text::TextForm;

/// A token is the smallest unit of a line that has a meaning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Token {
    /// A name, also of an instruction or a register. Local labels begin with
    /// a dot.
    Name(String),
    /// A number as it was written, without a `$` in front.
    Number(String),
    /// Digits behind a `$`, a hexadecimal number.
    HexadecimalNumber(String),
    /// A `$` alone: the current address.
    CurrentAddress,
    /// A character in single quotes.
    Character(u8),
    /// A text in double quotes, with the form that its prefix selects.
    Text(Option<TextForm>, Vec<u8>),
    /// Any other sign.
    Sign(&'static str),
}

/// All signs. Those with two characters come first, so that `<<` is not
/// taken for `<`.
const SIGNS: [&str; 25] = [
    "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "(", ")", ",", ":", "+",
    "-", "*", "/", "%", "&", "|", "^", "~", "!", "<", ">", "=",
];

/// A lexer reads the bytes of a line one after the other.
struct Lexer<'a> {
    rest: &'a [u8],
}

/// Split a line into tokens.
///
/// # Arguments
/// * `line` - The line without its end.
///
/// # Returns
/// The tokens. Spaces and comments are left out.
///
/// # Errors
/// Fails if a character has no meaning or a text does not end.
pub fn read_tokens(line: &[u8]) -> Result<Vec<Token>, Problem> {
    let tokens = read_placed_tokens(line)?;
    Ok(tokens.into_iter().map(|(token, _)| token).collect())
}

/// Split a line into tokens, and say where they are. The compiler `zcc` needs
/// it to change names.
///
/// # Arguments
/// * `line` - The line without its end.
///
/// # Returns
/// The tokens, each with the bytes of the line that it consists of.
///
/// # Errors
/// Fails if a character has no meaning or a text does not end.
pub fn read_placed_tokens(
    line: &[u8],
) -> Result<Vec<(Token, Range<usize>)>, Problem> {
    let mut lexer = Lexer { rest: line };
    let mut tokens = Vec::new();
    loop {
        lexer.skip_spaces();
        let start = line.len() - lexer.rest.len();
        let Some(mut token) = lexer.read_token()? else {
            return Ok(tokens);
        };
        let is_af = matches!(
            &token,
            Token::Name(name) if name.eq_ignore_ascii_case("AF")
        );
        if is_af && lexer.rest.first() == Some(&b'\'') {
            lexer.rest = &lexer.rest[1..];
            token = Token::Name("AF'".to_string());
        }
        tokens.push((token, start..line.len() - lexer.rest.len()));
    }
}

impl Lexer<'_> {
    /// Skip spaces.
    fn skip_spaces(&mut self) {
        let is_space = |byte: &u8| byte.is_ascii_whitespace() || *byte == 0x0B;
        let spaces = self.rest.iter().take_while(|byte| is_space(byte)).count();
        self.rest = &self.rest[spaces..];
    }

    /// Read the token that begins here.
    ///
    /// # Returns
    /// The token, or nothing at the end of the line or at a comment.
    ///
    /// # Errors
    /// Fails if a character has no meaning or a text does not end.
    fn read_token(&mut self) -> Result<Option<Token>, Problem> {
        let Some(&first) = self.rest.first() else {
            return Ok(None);
        };
        if self.rest.get(1) == Some(&b'"')
            && let Some(form) = TextForm::from_prefix(first)
        {
            self.rest = &self.rest[1..];
            return Ok(Some(Token::Text(Some(form), self.read_text()?)));
        }
        let token = match first {
            b';' => return Ok(None),
            b'"' => Token::Text(None, self.read_text()?),
            b'\'' => self.read_character()?,
            b'0'..=b'9' => Token::Number(self.read_word()),
            b'$' => {
                self.rest = &self.rest[1..];
                match self.rest.first() {
                    Some(next) if next.is_ascii_hexdigit() => {
                        Token::HexadecimalNumber(self.read_word())
                    }
                    _ => Token::CurrentAddress,
                }
            }
            b'.' | b'_' | b'A'..=b'Z' | b'a'..=b'z' => {
                Token::Name(self.read_name())
            }
            _ => self.read_sign()?,
        };
        Ok(Some(token))
    }

    /// Read a name, which can have a second part, as in `Note.pitch`.
    ///
    /// # Returns
    /// The name.
    fn read_name(&mut self) -> String {
        let mut name = self.read_word();
        if let [b'.', next, ..] = self.rest
            && (next.is_ascii_alphabetic() || *next == b'_')
        {
            name += &self.read_word();
        }
        name
    }

    /// Read one part of a name, or a number.
    ///
    /// # Returns
    /// The first character and all letters, digits and `_` behind it.
    fn read_word(&mut self) -> String {
        let is_part =
            |byte: &&u8| byte.is_ascii_alphanumeric() || **byte == b'_';
        let size = 1 + self.rest[1..].iter().take_while(is_part).count();
        let (word, rest) = self.rest.split_at(size);
        self.rest = rest;
        word.iter().map(|byte| char::from(*byte)).collect()
    }

    /// Read a sign.
    ///
    /// # Returns
    /// The token.
    ///
    /// # Errors
    /// Fails if there is no such sign.
    fn read_sign(&mut self) -> Result<Token, Problem> {
        let sign = SIGNS
            .iter()
            .find(|sign| self.rest.starts_with(sign.as_bytes()))
            .ok_or_else(|| report_character(self.rest))?;
        self.rest = &self.rest[sign.len()..];
        Ok(Token::Sign(sign))
    }

    /// Read a character in single quotes.
    ///
    /// # Returns
    /// The token.
    ///
    /// # Errors
    /// Fails if there is not exactly one character.
    fn read_character(&mut self) -> Result<Token, Problem> {
        self.rest = &self.rest[1..];
        let character = self.read_text_byte()?;
        match (character, self.rest.first()) {
            (Some(character), Some(b'\'')) => {
                self.rest = &self.rest[1..];
                Ok(Token::Character(character))
            }
            _ => Err(MessageKind::WrongCharacterValue.describe(
                "single quotes need exactly one character; \
                 a text has double quotes",
            )),
        }
    }

    /// Read a text in double quotes.
    ///
    /// # Returns
    /// The characters.
    ///
    /// # Errors
    /// Fails if the text does not end or has a wrong character.
    fn read_text(&mut self) -> Result<Vec<u8>, Problem> {
        self.rest = &self.rest[1..];
        let mut text = Vec::new();
        while self.rest.first() != Some(&b'"') {
            let byte = self.read_text_byte()?.ok_or_else(|| {
                MessageKind::OpenText.describe("the text has no \" at its end")
            })?;
            text.push(byte);
        }
        self.rest = &self.rest[1..];
        Ok(text)
    }

    /// Read one character of a text.
    ///
    /// # Returns
    /// The character, or nothing at the end of the line.
    ///
    /// # Errors
    /// Fails if it is not ASCII or if a backslash has no meaning.
    fn read_text_byte(&mut self) -> Result<Option<u8>, Problem> {
        let (byte, size) = match self.rest {
            [] => return Ok(None),
            [b'\\', ..] => {
                read_escape(self.rest, TEXT_LINE_END).ok_or_else(|| {
                    MessageKind::WrongEscape.describe(ESCAPE_RULE)
                })?
            }
            [byte, ..] if byte.is_ascii() => (*byte, 1),
            _ => return Err(report_character(self.rest)),
        };
        self.rest = &self.rest[size..];
        Ok(Some(byte))
    }
}

/// Report a character that is not allowed.
///
/// # Arguments
/// * `rest` - The line from this character on.
///
/// # Returns
/// The message.
fn report_character(rest: &[u8]) -> Problem {
    MessageKind::WrongCharacter.describe(describe_character(rest).0)
}

/// Split a list at its commas.
///
/// # Arguments
/// * `tokens` - Tokens of the list.
///
/// # Returns
/// The tokens of each item. Commas inside brackets do not count.
pub fn split_list(tokens: &[Token]) -> Vec<&[Token]> {
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut depth = 0;
    tokens
        .split(|token| {
            match token {
                Token::Sign("(") => depth += 1,
                Token::Sign(")") => depth -= 1,
                _ => {}
            }
            depth == 0 && *token == Token::Sign(",")
        })
        .collect()
}

#[cfg(test)]
#[path = "../tests/unit/test_lexer.rs"]
mod tests;
