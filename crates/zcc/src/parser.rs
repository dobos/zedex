//! Building trees from tokens.
//!
//! This is the third stage. It works on one file. What the lines with `#` say
//! is known already, see `directives`.
//!
//! The parser goes through the tokens once. For each rule of the language
//! there is a function that reads one thing, such as a call, and leaves the
//! next token to its caller. The functions call each other as the rules
//! contain each other, which is called *recursive descent*.
//!
//! What an `#if` leaves out is read like everything else, so that its mistakes
//! are found, and then dropped. For this, a line with `#` may only stand where
//! a list goes on: between declarations, statements, fields and so on.
//! `conditions` has the rules for it.
//!
//! The first mistake ends an expression. In statements and files the parser
//! goes on behind it, see `recovery`.

use crate::directives::{Definitions, Directives};
use crate::lexer::{Token, TokenKind};
use crate::messages::{MessageKind, Place, Problem, has_errors};
use crate::tree::{Expression, File, Statement};
use crate::words::{Keyword, Sign};

mod conditions;
mod control_flow;
mod declarations;
mod expressions;
mod files;
mod recovery;
mod statements;
mod types;

/// How deep brackets, signs and blocks can be nested. More would be no
/// program, but could use up the stack of the compiler: a level needs up to 20
/// KB when it is built without optimization, and threads have 2 MB.
const MAXIMUM_DEPTH: usize = 64;

/// A parser goes through the tokens from start to end.
struct Parser<'a> {
    tokens: &'a [Token],
    /// What the lines with `#` say.
    directives: Directives,
    /// Index of the next token.
    position: usize,
    /// How many expressions and blocks around the next token are open.
    depth: usize,
    /// All mistakes so far.
    problems: Vec<Problem>,
    /// Index of the first token of the current declaration.
    outer_start: Option<usize>,
    /// Index of a `{` whose `}` stands too far to the left. It could be that
    /// of another block.
    suspect: Option<usize>,
    /// Whether all open blocks are given up, because a `}` is missing.
    is_leaving: bool,
    /// How many `switch` are open around the current statement.
    open_switches: usize,
    /// The last `case` or `default` in front of which a `}` was missing.
    reported_case: Option<usize>,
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
    let mut parser = Parser::new(tokens, Directives::default());
    let expression = parser.parse_value()?;
    if parser.position < tokens.len() {
        return Err(parser.report_unexpected("the end"));
    }
    Ok(expression)
}

/// Parse statements that stand alone, without a function around them.
///
/// # Arguments
/// * `tokens` - Their tokens, and nothing else.
///
/// # Returns
/// The statements.
///
/// # Errors
/// Fails with all mistakes.
pub fn parse_statements(
    tokens: &[Token],
) -> Result<Vec<Statement>, Vec<Problem>> {
    let directives = Directives::read(tokens, &Definitions::new());
    let mut parser = Parser::new(tokens, directives);
    let statements = parser.parse_all_statements();
    let problems = parser.collect_problems();
    if has_errors(&problems) {
        return Err(problems);
    }
    Ok(statements)
}

/// Parse a whole file.
///
/// # Arguments
/// * `tokens` - Its tokens.
/// * `definitions` - Names from the command line.
///
/// # Returns
/// The file, also if there are warnings. Those that it imports are not opened.
///
/// # Errors
/// Fails with all mistakes and warnings if there is at least one mistake.
pub fn parse_file(
    tokens: &[Token],
    definitions: &Definitions,
) -> Result<File, Vec<Problem>> {
    let (mut file, problems) = parse_partly(tokens, definitions);
    if has_errors(&problems) {
        return Err(problems);
    }
    file.warnings = problems;
    Ok(file)
}

/// Parse a file, and keep what could be read if there are mistakes.
///
/// # Arguments
/// * `tokens` - Its tokens.
/// * `definitions` - Names from the command line.
///
/// # Returns
/// The file without the parts that have a mistake, and all mistakes and
/// warnings in the order of the source.
pub fn parse_partly(
    tokens: &[Token],
    definitions: &Definitions,
) -> (File, Vec<Problem>) {
    let directives = Directives::read(tokens, definitions);
    let mut parser = Parser::new(tokens, directives);
    let file = parser.parse_file();
    (file, parser.collect_problems())
}

impl<'a> Parser<'a> {
    /// Create a parser that begins with the first token.
    ///
    /// # Arguments
    /// * `tokens` - All tokens.
    /// * `directives` - What the lines with `#` between them say.
    ///
    /// # Returns
    /// The parser.
    fn new(tokens: &'a [Token], directives: Directives) -> Self {
        Self {
            tokens,
            directives,
            position: 0,
            depth: 0,
            problems: vec![],
            outer_start: None,
            suspect: None,
            is_leaving: false,
            open_switches: 0,
            reported_case: None,
        }
    }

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

    /// Check whether a keyword is the next token, without taking it.
    ///
    /// # Arguments
    /// * `keyword` - The keyword.
    ///
    /// # Returns
    /// True if it is this keyword.
    fn has_keyword(&self, keyword: Keyword) -> bool {
        self.peek(0) == Some(&TokenKind::Keyword(keyword))
    }

    /// Take a keyword if it is the next token.
    ///
    /// # Arguments
    /// * `keyword` - The keyword.
    ///
    /// # Returns
    /// True if it was there.
    fn take_keyword(&mut self, keyword: Keyword) -> bool {
        let is_there = self.has_keyword(keyword);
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

    /// Take the name of a new variable, parameter, field or type.
    ///
    /// # Returns
    /// The name.
    ///
    /// # Errors
    /// Fails if there is something else, if the name is taken, or if a size
    /// stands behind it as in C.
    fn take_new_name(&mut self) -> Result<String, Problem> {
        let name = self.take_free_name()?;
        if self.has_sign(0, Sign::OpenSquare) {
            let text = format!(
                "the size belongs to the type, in front of {name}, as in \
                 u8[4] {name}"
            );
            return Err(self.report_text(&text));
        }
        Ok(name)
    }

    /// Find the place of the next token.
    ///
    /// # Returns
    /// The place. At the end it is that of the last token.
    fn find_place(&self) -> Place {
        let token = self.tokens.get(self.position).or(self.tokens.last());
        token.map_or(Place { line: 1, column: 1 }, |token| token.place)
    }

    /// Describe a wrong token with a text of its own.
    ///
    /// # Arguments
    /// * `text` - What is wrong.
    ///
    /// # Returns
    /// The problem.
    fn report_text(&self, text: &str) -> Problem {
        Problem::new(
            self.find_place(),
            MessageKind::UnexpectedToken,
            text.to_string(),
        )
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
        let text = match self.tokens.get(self.position) {
            Some(Token {
                kind: TokenKind::Directive(word),
                ..
            }) => format!(
                "{expected} is expected here; #{word} can only stand between \
                 whole declarations, statements and the like"
            ),
            Some(token) => {
                let found = describe_token(&token.kind);
                format!("{expected} is expected here, not {found}")
            }
            None => format!("{expected} is expected at the end"),
        };
        let kind = MessageKind::UnexpectedToken;
        Problem::new(place, kind, text)
    }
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
        TokenKind::String(_) | TokenKind::StringStart(_) => {
            "a string".to_string()
        }
        TokenKind::StringMiddle(_) | TokenKind::StringEnd(_) => {
            "the } behind a value in a string".to_string()
        }
        TokenKind::Directive(word) => format!("#{word}"),
        TokenKind::DirectiveEnd => "the end of the line".to_string(),
        TokenKind::Assembly(_) => "assembly".to_string(),
        TokenKind::LibraryPath(_) => "a path".to_string(),
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_parser.rs"]
mod tests;
