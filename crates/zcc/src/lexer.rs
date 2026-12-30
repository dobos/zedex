//! Splitting a file into tokens.
//!
//! This is the first stage. From
//!
//! ```text
//! lives -= 0x01;   // too slow
//! ```
//!
//! it makes the name `lives`, the sign `-=`, the number 1 and the sign `;`.
//! Spaces and comments are gone after it, and the next stage does not have to
//! care how a number was written. Only `1.5` stays a text: its value depends on
//! the type that it will get.
//!
//! The lexer does not know what makes sense: `; 5 while` are three good
//! tokens. After a mistake it goes on, so that all mistakes are found at once.
//!
//! Four things need more than one look at the next character:
//!
//! - A line with `#` in front ends with the line, unlike everything else in
//!   ZC. So the lexer puts a `DirectiveEnd` there.
//! - The inside of an `asm` block is another language. It becomes one token.
//! - So does the path in `import <rom/text.zc>`, where `<` is no comparison.
//! - `<<=` could be `<`, `<` and `=`. The longest sign always wins.
//!
//! **A string with values**, `$"n = {n}!"`, becomes several tokens: the start
//! `n = `, then those of the value, and the end `!`. With more values, there
//! is a middle between them. So a value can be any expression, also with a
//! string in it. The lexer only has to find the `}` that ends it, and counts
//! all other braces for that.

use std::fmt;
use std::num::IntErrorKind;

use crate::messages::{MessageKind, Place, Problem};
use crate::words::{Keyword, Sign};

/// The character for `\n`. It is 13 as in `zasm`, because the Spectrum ends
/// its lines with it.
const LINE_END: u8 = b'\r';

/// Bytes at the start of a file that only say that it is UTF-8.
const UTF_8_MARK: &[u8] = b"\xEF\xBB\xBF";

/// A token kind says what a token is, with its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// A name that the program gives to something.
    Name(String),
    /// A word with a fixed meaning.
    Keyword(Keyword),
    /// A whole number.
    Number(i64),
    /// A number with a fraction or an exponent, as it was written. Its bytes
    /// depend on the type that the program wants, which is not known yet.
    Fraction(String),
    /// A character in single quotes.
    Character(u8),
    /// A string in double quotes, without a 0 at its end.
    String(Vec<u8>),
    /// The start of a string with values, up to the first `{`.
    StringStart(Vec<u8>),
    /// What stands between two of its values.
    StringMiddle(Vec<u8>),
    /// What stands behind the last one.
    StringEnd(Vec<u8>),
    /// An operator, a bracket or the like.
    Sign(Sign),
    /// A `#` at the start of a line, with the word behind it.
    Directive(String),
    /// The end of a line that began with `#`.
    DirectiveEnd,
    /// Everything between the braces of an `asm` block.
    Assembly(Vec<u8>),
    /// The path of a library file, between `<` and `>` behind `import`.
    LibraryPath(Vec<u8>),
}

impl fmt::Display for TokenKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => write!(formatter, "name       {name}"),
            Self::Keyword(word) => write!(formatter, "keyword    {word}"),
            Self::Number(value) => write!(formatter, "number     {value}"),
            Self::Fraction(text) => write!(formatter, "fraction   {text}"),
            Self::Character(byte) => {
                write!(formatter, "character  {}", write_escaped(&[*byte]))
            }
            Self::String(characters) => {
                write!(formatter, "string     {}", write_escaped(characters))
            }
            Self::StringStart(characters) => {
                write!(formatter, "str start  {}", write_escaped(characters))
            }
            Self::StringMiddle(characters) => {
                write!(formatter, "str next   {}", write_escaped(characters))
            }
            Self::StringEnd(characters) => {
                write!(formatter, "str end    {}", write_escaped(characters))
            }
            Self::Sign(sign) => write!(formatter, "sign       {sign}"),
            Self::Directive(word) => write!(formatter, "directive  #{word}"),
            Self::DirectiveEnd => write!(formatter, "end of directive"),
            Self::Assembly(text) => {
                write!(formatter, "assembly   {} bytes", text.len())
            }
            Self::LibraryPath(path) => {
                write!(formatter, "library    {}", write_escaped(path))
            }
        }
    }
}

/// A token is the smallest unit of a source that has a meaning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    /// What it is.
    pub kind: TokenKind,
    /// Where it begins.
    pub place: Place,
}

/// A lexer goes through a source from start to end.
struct Lexer<'a> {
    /// The whole file.
    source: &'a [u8],
    /// Index of the next character.
    position: usize,
    /// The current line, counted from 1.
    line: usize,
    /// Index of the first character of this line.
    line_start: usize,
    /// Whether there was no token in this line yet.
    is_line_empty: bool,
    /// Whether this line began with `#`.
    is_in_directive: bool,
    /// The values in strings that are open here, the inner one last.
    holes: Vec<Hole>,
    tokens: Vec<Token>,
    problems: Vec<Problem>,
}

/// A hole is a value in a string, `{n}`.
struct Hole {
    /// Where the string begins.
    place: Place,
    /// How many other braces are open in it.
    braces: usize,
}

/// Split a file into tokens.
///
/// # Arguments
/// * `source` - Contents of the file.
///
/// # Returns
/// The tokens, and all mistakes that were found.
pub fn read_tokens(source: &[u8]) -> (Vec<Token>, Vec<Problem>) {
    let mark = source.starts_with(UTF_8_MARK);
    let start = if mark { UTF_8_MARK.len() } else { 0 };
    let mut lexer = Lexer {
        source,
        position: start,
        line: 1,
        line_start: start,
        is_line_empty: true,
        is_in_directive: false,
        holes: Vec::new(),
        tokens: Vec::new(),
        problems: Vec::new(),
    };
    while !lexer.get_rest().is_empty() {
        lexer.read_next();
    }
    lexer.close_holes();
    lexer.finish_directive();
    (lexer.tokens, lexer.problems)
}

impl<'a> Lexer<'a> {
    /// Get everything that was not read yet.
    ///
    /// # Returns
    /// The rest of the source.
    fn get_rest(&self) -> &'a [u8] {
        &self.source[self.position..]
    }

    /// Find the current place.
    ///
    /// # Returns
    /// Line and column of the next character.
    ///
    /// # Details
    /// In UTF-8, a character can have several bytes. All but the first have
    /// the bits `10` in front and are not counted.
    fn find_place(&self) -> Place {
        let before = &self.source[self.line_start..self.position];
        let is_start = |byte: &&u8| **byte & 0b1100_0000 != 0b1000_0000;
        Place {
            line: self.line,
            column: before.iter().filter(is_start).count() + 1,
        }
    }

    /// Report a mistake.
    ///
    /// # Arguments
    /// * `place` - Where it is.
    /// * `kind` - Which kind of mistake it is.
    /// * `text` - What is wrong.
    fn report(
        &mut self,
        place: Place,
        kind: MessageKind,
        text: impl Into<String>,
    ) {
        let text = text.into();
        self.problems.push(Problem::new(place, kind, text));
    }

    /// Add a token.
    ///
    /// # Arguments
    /// * `place` - Where it begins.
    /// * `kind` - What it is.
    fn add_token(&mut self, place: Place, kind: TokenKind) {
        self.tokens.push(Token { kind, place });
        self.is_line_empty = false;
    }

    /// Check which tokens were read last.
    ///
    /// # Arguments
    /// * `kinds` - The tokens, the last one at the end.
    ///
    /// # Returns
    /// True if the source up to here ends with them.
    fn is_after(&self, kinds: &[TokenKind]) -> bool {
        let last = self.tokens.iter().rev().map(|token| &token.kind);
        last.take(kinds.len()).eq(kinds.iter().rev())
    }

    /// Read one token, or skip something that is none.
    fn read_next(&mut self) {
        match self.get_rest() {
            [b'\r' | b'\n', ..] => {
                self.close_holes();
                self.finish_directive();
                self.skip_line_end();
            }
            [b' ' | b'\t' | 0x0B | 0x0C, ..] => self.position += 1,
            // The next line belongs to this one.
            [b'\\', b'\r' | b'\n', ..] => {
                let is_line_empty = self.is_line_empty;
                self.position += 1;
                self.skip_line_end();
                self.is_line_empty = is_line_empty;
            }
            [b'/', b'/', ..] => self.skip_line(),
            [b'/', b'*', ..] => self.skip_comment(),
            _ => self.read_token(),
        }
    }

    /// Read one token.
    fn read_token(&mut self) {
        let place = self.find_place();
        let kind = match self.get_rest() {
            [b'_' | b'A'..=b'Z' | b'a'..=b'z', ..] => {
                let word = self.read_word();
                match Keyword::from_word(&word) {
                    Some(keyword) => TokenKind::Keyword(keyword),
                    None => TokenKind::Name(word),
                }
            }
            [b'0'..=b'9', ..] => self.read_number(),
            [b'"', ..] => TokenKind::String(self.read_string()),
            [b'$', b'"', ..] => {
                self.position += 1;
                self.read_part(place, true)
            }
            [b'}', ..]
                if self.holes.last().is_some_and(|hole| hole.braces == 0) =>
            {
                let hole = self.holes.pop();
                self.read_part(hole.map_or(place, |hole| hole.place), false)
            }
            [b'\'', ..] => TokenKind::Character(self.read_character()),
            [b'#', ..] => return self.read_directive(),
            [b'<', ..]
                if self.is_after(&[TokenKind::Keyword(Keyword::Import)]) =>
            {
                TokenKind::LibraryPath(self.read_library_path())
            }
            rest => match Sign::from_start(rest) {
                Some((sign, size)) => {
                    self.position += size;
                    if let Some(hole) = self.holes.last_mut() {
                        match sign {
                            Sign::OpenBrace => hole.braces += 1,
                            Sign::CloseBrace => hole.braces -= 1,
                            _ => {}
                        }
                    }
                    TokenKind::Sign(sign)
                }
                None => return self.skip_character(),
            },
        };
        self.add_token(place, kind);
        if self.is_after(&[
            TokenKind::Keyword(Keyword::Asm),
            TokenKind::Sign(Sign::OpenBrace),
        ]) {
            self.read_assembly();
        }
    }

    /// Go to the next line.
    ///
    /// # Details
    /// Files from Windows have two characters at the end of a line.
    fn skip_line_end(&mut self) {
        let is_pair = self.get_rest().starts_with(b"\r\n");
        self.position += if is_pair { 2 } else { 1 };
        self.line += 1;
        self.line_start = self.position;
        self.is_line_empty = true;
    }

    /// Skip the rest of the line, but not its end.
    fn skip_line(&mut self) {
        let is_inside = |byte: &&u8| !matches!(byte, b'\r' | b'\n');
        self.position += self.get_rest().iter().take_while(is_inside).count();
    }

    /// Skip a comment that can have several lines.
    fn skip_comment(&mut self) {
        let place = self.find_place();
        // A # may stand behind a comment, but not behind a token.
        let is_line_empty = self.is_line_empty;
        self.position += 2;
        loop {
            match self.get_rest() {
                [] => {
                    let text = "the comment has no */ at its end";
                    self.report(place, MessageKind::OpenComment, text);
                    break;
                }
                [b'*', b'/', ..] => {
                    self.position += 2;
                    break;
                }
                [b'\r' | b'\n', ..] => self.skip_line_end(),
                _ => self.position += 1,
            }
        }
        self.is_line_empty = is_line_empty;
    }

    /// Skip a character that has no meaning in ZC, and report it.
    fn skip_character(&mut self) {
        let place = self.find_place();
        let (text, size) = describe_character(self.get_rest());
        self.position += size;
        self.report(place, MessageKind::WrongCharacter, text);
    }

    /// Read letters, digits and `_`.
    ///
    /// # Returns
    /// The word. It is empty if there is something else.
    fn read_word(&mut self) -> String {
        let is_part =
            |byte: &&u8| byte.is_ascii_alphanumeric() || **byte == b'_';
        let word = self.get_rest().iter().take_while(is_part);
        let word: String = word.map(|byte| char::from(*byte)).collect();
        self.position += word.len();
        word
    }

    /// Read a number.
    ///
    /// # Returns
    /// A whole number or one with a fraction. After a mistake it is 0.
    fn read_number(&mut self) -> TokenKind {
        let place = self.find_place();
        let mut word = self.read_word();
        while let [b'.', b'0'..=b'9', ..] = self.get_rest() {
            self.position += 1;
            word = format!("{word}.{}", self.read_word());
        }
        let is_hexadecimal = word.starts_with("0x") || word.starts_with("0X");
        let has_exponent = !is_hexadecimal && word.ends_with(['e', 'E']);
        if let [sign @ (b'+' | b'-'), b'0'..=b'9', ..] = self.get_rest()
            && has_exponent
        {
            word.push(char::from(*sign));
            self.position += 1;
            word.push_str(&self.read_word());
        }
        let result = if is_fraction(&word) {
            Ok(TokenKind::Fraction(word))
        } else {
            parse_number(&word).map(TokenKind::Number)
        };
        result.unwrap_or_else(|(kind, text)| {
            self.report(place, kind, text);
            TokenKind::Number(0)
        })
    }

    /// Read the path of a library file.
    ///
    /// # Returns
    /// The characters between `<` and `>`.
    fn read_library_path(&mut self) -> Vec<u8> {
        let place = self.find_place();
        self.position += 1;
        let is_part = |byte: &&u8| !matches!(byte, b'>' | b'\r' | b'\n');
        let path = self.get_rest().iter().take_while(is_part);
        let path: Vec<u8> = path.copied().collect();
        self.position += path.len();
        if self.get_rest().first() == Some(&b'>') {
            self.position += 1;
        } else {
            let text = "the path has no > at its end";
            self.report(place, MessageKind::OpenPath, text);
        }
        path
    }

    /// Read a character in single quotes.
    ///
    /// # Returns
    /// The character, or 0 after a mistake.
    fn read_character(&mut self) -> u8 {
        let place = self.find_place();
        let (text, is_closed) = self.read_quoted(b'\'');
        match text[..] {
            [character] if is_closed => character,
            _ => {
                let text = "single quotes need exactly one character; \
                            a string has double quotes";
                self.report(place, MessageKind::WrongCharacterValue, text);
                0
            }
        }
    }

    /// Read a string in double quotes.
    ///
    /// # Returns
    /// The characters.
    fn read_string(&mut self) -> Vec<u8> {
        let place = self.find_place();
        let (characters, is_closed) = self.read_quoted(b'"');
        if !is_closed {
            let text = "the string has no \" at its end";
            self.report(place, MessageKind::OpenString, text);
        }
        characters
    }

    /// Read a part of a string with values.
    ///
    /// # Arguments
    /// * `start` - Where the whole string begins.
    /// * `is_first` - Whether this is its first part.
    ///
    /// # Returns
    /// The characters up to the next value or up to the end. A string without a
    /// value is like any other.
    fn read_part(&mut self, start: Place, is_first: bool) -> TokenKind {
        let mut characters = Vec::new();
        // The quote, or the } behind a value.
        self.position += 1;
        let has_value = loop {
            match self.get_rest() {
                [] | [b'\r' | b'\n', ..] => {
                    let problem = "the string has no \" at its end";
                    self.report(start, MessageKind::OpenString, problem);
                    break false;
                }
                [b'"', ..] => {
                    self.position += 1;
                    break false;
                }
                [brace @ (b'{' | b'}'), second, ..] if brace == second => {
                    self.position += 2;
                    characters.push(*brace);
                }
                [b'{', ..] => {
                    self.position += 1;
                    break true;
                }
                [b'}', ..] => {
                    let problem = "a } in a string with $ is written as }}";
                    let place = self.find_place();
                    self.report(place, MessageKind::WrongEscape, problem);
                    self.position += 1;
                }
                _ => characters.extend(self.read_string_character()),
            }
        };
        if has_value {
            self.holes.push(Hole {
                place: start,
                braces: 0,
            });
        }
        match (is_first, has_value) {
            (true, true) => TokenKind::StringStart(characters),
            (true, false) => TokenKind::String(characters),
            (false, true) => TokenKind::StringMiddle(characters),
            (false, false) => TokenKind::StringEnd(characters),
        }
    }

    /// End all strings whose values are still open at the end of the line.
    fn close_holes(&mut self) {
        while let Some(hole) = self.holes.pop() {
            // The string inside is only open because of the one around it.
            if self.holes.is_empty() {
                let text = "a value in this string has no } in the same line";
                self.report(hole.place, MessageKind::OpenString, text);
            }
            self.add_token(self.find_place(), TokenKind::StringEnd(vec![]));
        }
    }

    /// Read one character of a string.
    ///
    /// # Returns
    /// The character, or nothing if it is not allowed, which is reported.
    fn read_string_character(&mut self) -> Option<u8> {
        match self.get_rest() {
            [b'\\', ..] => Some(self.read_escape()),
            [byte, ..] if byte.is_ascii() => {
                self.position += 1;
                Some(*byte)
            }
            _ => {
                self.skip_character();
                None
            }
        }
    }

    /// Read everything up to the next quote.
    ///
    /// # Arguments
    /// * `quote` - The quote at the start and the end.
    ///
    /// # Returns
    /// The characters, and whether there was a quote at the end. Without it,
    /// the string ends with the line.
    fn read_quoted(&mut self, quote: u8) -> (Vec<u8>, bool) {
        let mut text = Vec::new();
        self.position += 1;
        loop {
            match self.get_rest() {
                [] | [b'\r' | b'\n', ..] => return (text, false),
                [byte, ..] if *byte == quote => {
                    self.position += 1;
                    return (text, true);
                }
                _ => text.extend(self.read_string_character()),
            }
        }
    }

    /// Read a character that is written with a backslash.
    ///
    /// # Returns
    /// The character, or the backslash itself after a mistake.
    fn read_escape(&mut self) -> u8 {
        let (byte, size) = match self.get_rest() {
            [_, b'n', ..] => (LINE_END, 2),
            [_, sign @ (b'"' | b'\'' | b'\\'), ..] => (*sign, 2),
            [_, b'x', high, low, ..]
                if high.is_ascii_hexdigit() && low.is_ascii_hexdigit() =>
            {
                let digit = |byte: &u8| char::from(*byte).to_digit(16);
                let value = digit(high).zip(digit(low));
                let value = value.map_or(0, |(high, low)| high * 16 + low);
                (value as u8, 4)
            }
            _ => {
                let place = self.find_place();
                let text = "behind a \\ only n, \", ', \\ and x with two \
                            hexadecimal digits have a meaning";
                self.report(place, MessageKind::WrongEscape, text);
                (b'\\', 1)
            }
        };
        self.position += size;
        byte
    }

    /// Read a `#` and the word behind it.
    fn read_directive(&mut self) {
        let place = self.find_place();
        let is_first = self.is_line_empty && !self.is_in_directive;
        self.position += 1;
        if !is_first {
            let text = "a # can only be the first sign of a line";
            self.report(place, MessageKind::WrongDirective, text);
            return;
        }
        while let [b' ' | b'\t', ..] = self.get_rest() {
            self.position += 1;
        }
        let word = self.read_word();
        if word.is_empty() {
            let text = "behind a # there must be a word, such as define";
            self.report(place, MessageKind::WrongDirective, text);
        }
        self.is_in_directive = true;
        self.add_token(place, TokenKind::Directive(word));
    }

    /// Add the end of a line that began with `#`.
    fn finish_directive(&mut self) {
        if self.is_in_directive {
            self.is_in_directive = false;
            self.add_token(self.find_place(), TokenKind::DirectiveEnd);
        }
    }

    /// Read the inside of an `asm` block.
    ///
    /// # Details
    /// It ends at the first `}` that is not in a comment or in quotes of the
    /// assembler. The `}` itself becomes the next token.
    fn read_assembly(&mut self) {
        let place = self.find_place();
        let start = self.position;
        loop {
            match self.get_rest() {
                [] => {
                    let text = "the asm block has no } at its end";
                    self.report(place, MessageKind::OpenAssembly, text);
                    break;
                }
                [b'}', ..] => break,
                [b'\r' | b'\n', ..] => self.skip_line_end(),
                [b';', ..] => self.skip_line(),
                [b'"', ..] => self.skip_assembly_text(),
                // A single quote can also be alone, as in EX AF,AF'.
                [b'\'', b'\\', _, b'\'', ..] => self.position += 4,
                [b'\'', byte, b'\'', ..] if !matches!(byte, b'\r' | b'\n') => {
                    self.position += 3;
                }
                _ => self.position += 1,
            }
        }
        let text = self.source[start..self.position].to_vec();
        self.add_token(place, TokenKind::Assembly(text));
    }

    /// Skip a text of the assembler. It ends with the line at the latest.
    fn skip_assembly_text(&mut self) {
        self.position += 1;
        loop {
            match self.get_rest() {
                [] | [b'\r' | b'\n', ..] => return,
                [b'"', ..] => {
                    self.position += 1;
                    return;
                }
                [b'\\', b'"' | b'\\', ..] => self.position += 2,
                _ => self.position += 1,
            }
        }
    }
}

/// Check whether a word is a number with a fraction or an exponent.
///
/// # Arguments
/// * `word` - The number as it was written.
///
/// # Returns
/// True for `1.5`, `1.5e-3` and `1e6`, false for everything else.
fn is_fraction(word: &str) -> bool {
    let has_digits = |text: &str| {
        !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
    };
    let (number, exponent) = match word.split_once(['e', 'E']) {
        Some((number, exponent)) => (number, Some(exponent)),
        None => (word, None),
    };
    let (whole, part) = match number.split_once('.') {
        Some((whole, part)) => (whole, Some(part)),
        None => (number, None),
    };
    let is_exponent =
        |text: &str| has_digits(text.strip_prefix(['+', '-']).unwrap_or(text));
    has_digits(whole)
        && part.is_none_or(has_digits)
        && exponent.is_none_or(is_exponent)
        && (part.is_some() || exponent.is_some())
}

/// Find the value of a whole number.
///
/// # Arguments
/// * `word` - The number as it was written.
///
/// # Returns
/// The value.
///
/// # Errors
/// Fails if a digit is wrong or the number is too large.
fn parse_number(word: &str) -> Result<i64, (MessageKind, String)> {
    let lower = word.to_ascii_lowercase();
    let (digits, base) = if let Some(digits) = lower.strip_prefix("0x") {
        (digits, 16)
    } else if let Some(digits) = lower.strip_prefix("0b") {
        (digits, 2)
    } else {
        (lower.as_str(), 10)
    };
    if base == 10 && digits.len() > 1 && digits.starts_with('0') {
        let text = format!(
            "{word} would have the base 8 in C; write it without 0 in front"
        );
        return Err((MessageKind::WrongNumber, text));
    }
    i64::from_str_radix(digits, base).map_err(|error| {
        if *error.kind() == IntErrorKind::PosOverflow {
            let text = format!("{word} does not fit into 64 bits");
            (MessageKind::NumberTooLarge, text)
        } else {
            let text = format!("{word} is not a number with the base {base}");
            (MessageKind::WrongNumber, text)
        }
    })
}

/// Describe a character that is not allowed.
///
/// # Arguments
/// * `rest` - The source from this character on.
///
/// # Returns
/// The text of the message, and the number of bytes of the character.
fn describe_character(rest: &[u8]) -> (String, usize) {
    let text = String::from_utf8_lossy(&rest[..rest.len().min(4)]);
    match text.chars().next() {
        Some('\\') => {
            let text = "a \\ joins two lines and must be the last character \
                        of the first one";
            (text.to_string(), 1)
        }
        Some(char::REPLACEMENT_CHARACTER) | None => {
            let byte = rest.first().copied().unwrap_or_default();
            let text =
                format!("the byte 0x{byte:02X} is only allowed in comments");
            (text, 1)
        }
        Some(character) if character.is_ascii_graphic() => {
            (format!("{character} has no meaning here"), 1)
        }
        Some(character) => {
            let text = format!(
                "the character {} (Unicode {:04X}) is only allowed in \
                 comments",
                character.escape_debug(),
                u32::from(character)
            );
            (text, character.len_utf8())
        }
    }
}

/// Write characters as they can stand in quotes.
///
/// # Arguments
/// * `text` - The characters.
///
/// # Returns
/// The text without quotes. The lexer reads the same characters from it.
pub fn write_escaped(text: &[u8]) -> String {
    let mut escaped = String::new();
    for byte in text {
        match byte {
            b'"' | b'\'' | b'\\' => {
                escaped.push('\\');
                escaped.push(char::from(*byte));
            }
            &LINE_END => escaped += "\\n",
            b' '..=b'~' => escaped.push(char::from(*byte)),
            _ => escaped += &format!("\\x{byte:02X}"),
        }
    }
    escaped
}

#[cfg(test)]
#[path = "../tests/unit/test_lexer.rs"]
mod tests;
