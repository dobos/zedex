//! Splitting a line into tokens.

use crate::messages::{MessageKind, Problem};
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
    let mut lexer = Lexer { rest: line };
    let mut tokens = Vec::new();
    while let Some(token) = lexer.read_token()? {
        let is_af = matches!(
            &token,
            Token::Name(name) if name.eq_ignore_ascii_case("AF")
        );
        if is_af && lexer.rest.first() == Some(&b'\'') {
            lexer.rest = &lexer.rest[1..];
            tokens.push(Token::Name("AF'".to_string()));
        } else {
            tokens.push(token);
        }
    }
    Ok(tokens)
}

impl Lexer<'_> {
    /// Read the next token.
    ///
    /// # Returns
    /// The token, or nothing at the end of the line or at a comment.
    ///
    /// # Errors
    /// Fails if a character has no meaning or a text does not end.
    fn read_token(&mut self) -> Result<Option<Token>, Problem> {
        let is_space = |byte: &u8| byte.is_ascii_whitespace() || *byte == 0x0B;
        let spaces = self.rest.iter().take_while(|byte| is_space(byte)).count();
        self.rest = &self.rest[spaces..];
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
            .ok_or_else(|| describe_character(self.rest))?;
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
            [b'\\', b'n', ..] => (b'\r', 2),
            [b'\\', sign @ (b'"' | b'\'' | b'\\'), ..] => (*sign, 2),
            [b'\\', b'x', high, low, ..]
                if high.is_ascii_hexdigit() && low.is_ascii_hexdigit() =>
            {
                let digit = |byte: &u8| char::from(*byte).to_digit(16);
                let value = digit(high).zip(digit(low));
                let value = value.map_or(0, |(high, low)| high * 16 + low);
                (value as u8, 4)
            }
            [b'\\', ..] => {
                return Err(MessageKind::WrongEscape.describe(
                    "behind a \\ only n, \", ', \\ and x with two \
                     hexadecimal digits have a meaning",
                ));
            }
            [byte, ..] if byte.is_ascii() => (*byte, 1),
            _ => return Err(describe_character(self.rest)),
        };
        self.rest = &self.rest[size..];
        Ok(Some(byte))
    }
}

/// Describe a character that is not allowed.
///
/// # Arguments
/// * `rest` - The line from this character on.
///
/// # Returns
/// The message.
fn describe_character(rest: &[u8]) -> Problem {
    let text = String::from_utf8_lossy(&rest[..rest.len().min(4)]);
    let text = match text.chars().next() {
        Some(char::REPLACEMENT_CHARACTER) | None => format!(
            "the byte 0x{:02X} is only allowed in comments",
            rest.first().copied().unwrap_or_default()
        ),
        Some(character) if character.is_ascii_graphic() => {
            format!("{character} has no meaning here")
        }
        Some(character) => format!(
            "the character {character} (Unicode {:04X}) is only allowed in \
             comments",
            u32::from(character)
        ),
    };
    MessageKind::WrongCharacter.describe(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify the tokens of a line with everything in it.
    #[test]
    fn verify_tokens() {
        let name = |text: &str| Token::Name(text.to_string());
        let line = b"\tstart: LD\tA , ( .x+0FFh )<<2;\xE2\x98\xBA \xFF";
        assert_eq!(
            read_tokens(line).unwrap(),
            [
                name("start"),
                Token::Sign(":"),
                name("LD"),
                name("A"),
                Token::Sign(","),
                Token::Sign("("),
                name(".x"),
                Token::Sign("+"),
                Token::Number("0FFh".to_string()),
                Token::Sign(")"),
                Token::Sign("<<"),
                Token::Number("2".to_string()),
            ]
        );
        assert_eq!(
            read_tokens(b"$ $-1 $1f").unwrap(),
            [
                Token::CurrentAddress,
                Token::CurrentAddress,
                Token::Sign("-"),
                Token::Number("1".to_string()),
                Token::HexadecimalNumber("1f".to_string()),
            ]
        );
    }

    /// Verify quotes in all their uses.
    #[test]
    fn verify_quotes() {
        let tokens = read_tokens(b"ex af,af' ';' '\\'' \"a;\\n\\x7F\\\"\"");
        assert_eq!(
            tokens.unwrap()[3..],
            [
                Token::Name("AF'".to_string()),
                Token::Character(b';'),
                Token::Character(b'\''),
                Token::Text(None, vec![b'a', b';', 13, 0x7F, b'"']),
            ]
        );
        for line in ["\"abc", "'ab'", "''", "'a", "\"\\q\"", "\"\\x1\""] {
            assert!(read_tokens(line.as_bytes()).is_err(), "{line}");
        }
    }

    /// Verify that special characters are described.
    #[test]
    fn verify_special_characters() {
        let error = read_tokens("LD A,\u{201C}".as_bytes()).unwrap_err();
        assert!(error.text.contains("201C"), "{error}");
        let error = read_tokens(b"DB \"\xA3\"").unwrap_err();
        assert!(error.text.contains("0xA3"), "{error}");
        assert!(read_tokens(b"LD A,#5").unwrap_err().text.contains('#'));
    }
}
