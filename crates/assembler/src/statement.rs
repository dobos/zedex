//! The meaning of a line.

use crate::expression::{Expression, describe_token};
use crate::instruction::{Part, ValueKind, encode, is_instruction};
use crate::lexer::Token;
use crate::operand::{Operand, is_reserved};
use crate::text::TextForm;

/// A statement is what a line asks the assembler to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statement {
    /// Nothing, or only a label.
    Empty,
    /// Instructions, more than one for `PUSH BC,HL`.
    Code(Vec<Vec<Part>>),
    /// Data.
    Data(Vec<Part>),
    /// Reserved bytes: how many, and their value.
    Space(Expression, Expression),
    /// A new address.
    Origin(Expression),
    /// A constant with its name.
    Constant(String, Expression),
    /// Another source file.
    Include(String),
    /// A file whose contents become data.
    IncludeBinary(String),
}

/// A line consists of a label and a statement.
pub struct Line {
    /// The label, also if the statement is wrong.
    pub label: Option<String>,
    /// The statement, or what is wrong with it.
    pub statement: Result<Statement, String>,
}

/// Statements that are described in the manual but not implemented yet.
const LATER_STATEMENTS: [&str; 19] = [
    "ALIGN",
    "ASSERT",
    "DEFAULT_TEXT",
    "ELSE",
    "END",
    "EXPORT",
    "EXTERN",
    "IF",
    "JUMP",
    "LINE",
    "MACRO",
    "OPTIONAL",
    "PAD_TO",
    "RELOCATE",
    "REPEAT",
    "ROUTINE",
    "SECTION",
    "STRINGS",
    "STRUCT",
];

/// Find out what a line means.
///
/// # Arguments
/// * `tokens` - Tokens of the line.
///
/// # Returns
/// The label and the statement.
pub fn parse_line(tokens: &[Token]) -> Line {
    if let [Token::Name(name), Token::Sign(":"), rest @ ..] = tokens {
        if let [Token::Name(word), value @ ..] = rest
            && word.eq_ignore_ascii_case("EQU")
        {
            return Line {
                label: None,
                statement: parse_constant(name, value),
            };
        }
        return match check_name(name) {
            Ok(()) => Line {
                label: Some(name.clone()),
                statement: parse_statement(rest),
            },
            Err(message) => Line {
                label: None,
                statement: Err(message),
            },
        };
    }
    Line {
        label: None,
        statement: parse_statement(tokens),
    }
}

/// Check whether a name can be given to a label or constant.
///
/// # Arguments
/// * `name` - The name.
///
/// # Errors
/// Fails if it has another meaning.
fn check_name(name: &str) -> Result<(), String> {
    if is_reserved(name) {
        return Err(format!("{name} has a meaning and cannot be a name"));
    }
    if name == "." {
        return Err("a name is missing behind the dot".to_string());
    }
    Ok(())
}

/// Parse a constant.
///
/// # Arguments
/// * `name` - Its name.
/// * `value` - Tokens of its value.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if the name or the value is wrong.
fn parse_constant(name: &str, value: &[Token]) -> Result<Statement, String> {
    check_name(name)?;
    let value = Expression::parse(value)?;
    Ok(Statement::Constant(name.to_string(), value))
}

/// Parse a statement without its label.
///
/// # Arguments
/// * `tokens` - Tokens of the statement.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if there is no such statement or its values are wrong.
fn parse_statement(tokens: &[Token]) -> Result<Statement, String> {
    let (word, rest) = match tokens {
        [] => return Ok(Statement::Empty),
        [Token::Name(word), rest @ ..] => (word, rest),
        [token, ..] => {
            return Err(format!(
                "a line cannot begin with {}",
                describe_token(token)
            ));
        }
    };
    if let [Token::Name(second), value @ ..] = rest
        && second.eq_ignore_ascii_case("EQU")
    {
        return parse_constant(word, value);
    }
    let name = word.to_ascii_uppercase();
    match name.as_str() {
        "CONST" => match rest {
            [Token::Name(name), Token::Sign("="), value @ ..] => {
                parse_constant(name, value)
            }
            _ => Err("const needs a name, = and a value".to_string()),
        },
        "ORG" => Expression::parse(rest).map(Statement::Origin),
        "INCLUDE" => parse_file_name(word, rest).map(Statement::Include),
        "INCLUDE_BINARY" | "INCBIN" => {
            parse_file_name(word, rest).map(Statement::IncludeBinary)
        }
        "BYTE" | "DB" | "DEFB" | "TEXT" | "DM" | "DEFM" | ".ASCII" => {
            parse_data(rest, ValueKind::Byte)
        }
        "WORD" | "DW" | "DEFW" => parse_data(rest, ValueKind::Word),
        "SPACE" | "DS" | "DEFS" => parse_space(rest),
        "ZERO_TEXT" | ".ASCIZ" => parse_texts(word, TextForm::Zero, rest),
        "COUNTED_TEXT" | ".ASCIC" => parse_texts(word, TextForm::Counted, rest),
        "MARKED_TEXT" | ".ASCIM" => parse_texts(word, TextForm::Marked, rest),
        _ if is_instruction(&name) => parse_instruction(&name, rest),
        _ if LATER_STATEMENTS.contains(&name.as_str()) => {
            Err(format!("{word} is not available yet"))
        }
        _ => Err(format!(
            "there is no instruction or statement {word}; a label needs a colon"
        )),
    }
}

/// Split a list at its commas.
///
/// # Arguments
/// * `tokens` - Tokens of the list.
///
/// # Returns
/// The tokens of each item. Commas inside brackets do not count.
fn split_list(tokens: &[Token]) -> Vec<&[Token]> {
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

/// Parse an instruction.
///
/// # Arguments
/// * `name` - Its name in upper case.
/// * `tokens` - Tokens of its operands.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if an operand is wrong or the Z80 has no such instruction.
fn parse_instruction(
    name: &str,
    tokens: &[Token],
) -> Result<Statement, String> {
    let operands = split_list(tokens)
        .into_iter()
        .map(Operand::parse)
        .collect::<Result<Vec<_>, _>>()?;
    let is_stack = matches!(name, "PUSH" | "POP");
    let instructions = if is_stack && operands.len() > 1 {
        operands
            .chunks(1)
            .map(|operand| encode(name, operand))
            .collect()
    } else {
        encode(name, &operands).map(|parts| vec![parts])
    };
    instructions
        .map(Statement::Code)
        .ok_or_else(|| format!("the Z80 has no {name} with these operands"))
}

/// Parse a list of values and texts.
///
/// # Arguments
/// * `tokens` - Tokens of the list.
/// * `kind` - How the values are stored.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if the list is empty or a value is wrong.
fn parse_data(tokens: &[Token], kind: ValueKind) -> Result<Statement, String> {
    if tokens.is_empty() {
        return Err("a value is missing".to_string());
    }
    let mut parts = Vec::new();
    for item in split_list(tokens) {
        match item {
            [Token::Text(form, text)] if kind == ValueKind::Byte => {
                let form = form.unwrap_or(TextForm::Plain);
                let bytes = form.build_text(text)?;
                parts.extend(bytes.into_iter().map(Part::Code));
            }
            [Token::Text(..)] => {
                return Err("a text consists of bytes, not words".to_string());
            }
            _ => parts.push(Part::Value(kind, Expression::parse(item)?)),
        }
    }
    Ok(Statement::Data(parts))
}

/// Parse `space`.
///
/// # Arguments
/// * `tokens` - Tokens behind the word.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if there are not one or two values.
fn parse_space(tokens: &[Token]) -> Result<Statement, String> {
    match split_list(tokens)[..] {
        [size] => {
            let size = Expression::parse(size)?;
            Ok(Statement::Space(size, Expression::Number(0)))
        }
        [size, value] => Ok(Statement::Space(
            Expression::parse(size)?,
            Expression::parse(value)?,
        )),
        _ => Err("space needs a size, and can have a value".to_string()),
    }
}

/// Parse a list of texts that show where they end.
///
/// # Arguments
/// * `word` - The statement.
/// * `form` - How each text ends.
/// * `tokens` - Tokens behind the word.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if there is anything but texts, or one does not suit the form.
fn parse_texts(
    word: &str,
    form: TextForm,
    tokens: &[Token],
) -> Result<Statement, String> {
    let mut bytes = Vec::new();
    for item in split_list(tokens) {
        match item {
            [Token::Text(None, text)] => bytes.extend(form.build_text(text)?),
            [Token::Text(Some(_), _)] => {
                return Err(format!("{word} needs texts without a prefix"));
            }
            _ => return Err(format!("{word} accepts only texts")),
        }
    }
    if tokens.is_empty() {
        return Err(format!("{word} needs a text in double quotes"));
    }
    let parts = bytes.into_iter().map(Part::Code).collect();
    Ok(Statement::Data(parts))
}

/// Parse the name of a file.
///
/// # Arguments
/// * `word` - The statement.
/// * `tokens` - Tokens behind it.
///
/// # Returns
/// The name.
///
/// # Errors
/// Fails if there is no text.
fn parse_file_name(word: &str, tokens: &[Token]) -> Result<String, String> {
    match tokens {
        [Token::Text(None, name)] => {
            Ok(String::from_utf8_lossy(name).into_owned())
        }
        _ => Err(format!("{word} needs a file name in double quotes")),
    }
}
