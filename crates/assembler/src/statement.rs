//! The meaning of a line.

use crate::expression::{Expression, describe_token};
use crate::instruction::{Part, ValueKind, encode, is_instruction};
use crate::interface::{Interface, is_interface_start};
use crate::lexer::Token;
use crate::messages::{MessageKind, Problem};
use crate::operand::{Operand, is_reserved};
use crate::program::VariableHome;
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
    /// Reserved bytes: how many, and their value if one is given.
    Space(Expression, Option<Expression>),
    /// Continue at the next multiple of a number.
    Align(Expression),
    /// Fill up to an address.
    PadTo(Expression),
    /// Switch to a section. The first line for it has the settings.
    Section(String, Option<SectionSettings>),
    /// The beginning of a routine with its registers.
    Routine(String, Interface),
    /// The beginning of a structure with the offset of its first field.
    Struct(String, Expression),
    /// The beginning of lines that are used only if a value is not 0.
    If(Expression),
    /// The beginning of lines for the opposite case.
    Else,
    /// The end of a block, with the word that began it if that is given.
    End(Option<String>),
    /// A condition that has to be true.
    Assert(Expression),
    /// A routine outside of the program, with its address and registers.
    External(String, Expression, Interface),
    /// A name for other programs, and the statement that defines it if that
    /// is in the same line.
    Export(String, Option<Box<Statement>>),
    /// A new address.
    Origin(Expression),
    /// A constant with its name.
    Constant(String, Expression),
    /// Another source file.
    Include(String),
    /// A jump that becomes `JR` if its target is near enough.
    Jump(Jump),
    /// The place for the texts of instructions such as `LD HL,"Hello"`.
    Strings,
    /// How these texts end in the rest of the file.
    DefaultText(TextForm),
    /// The beginning of a routine that is left out if nothing uses it. Holds
    /// its name and the statement for the routine.
    Optional(String, Box<Statement>),
    /// The beginning of a macro with its name and parameters.
    Macro(String, Vec<String>),
    /// The beginning of lines that are repeated: how often, and the name of
    /// the counter.
    Repeat(Expression, Option<String>),
    /// The place in the source of a compiler: file and line.
    SourcePlace(String, Expression),
    /// A type of a compiler, with its number and its description.
    DebugType(Expression, String),
    /// A variable of a compiler: its name, the number of its type, and where
    /// it is.
    DebugVariable(String, Expression, VariableHome, Expression),
    /// A word that is no statement, with its operands. It can be a macro.
    Unknown(String, Vec<Vec<Token>>),
    /// A file whose contents become data.
    IncludeBinary(String),
}

/// A jump has a short and a long form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Jump {
    /// The code of `JR`, if it exists with this condition.
    pub near: Option<Vec<Part>>,
    /// The code of `JP`.
    pub far: Vec<Part>,
    /// Where it goes.
    pub target: Expression,
}

/// A line consists of a label and a statement.
pub struct Line {
    /// The label, also if the statement is wrong.
    pub label: Option<String>,
    /// The statement, or what is wrong with it.
    pub statement: Result<Statement, Problem>,
}

/// A section setting is what the first line for a section says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionSettings {
    /// The first address.
    pub start: Expression,
    /// The largest size.
    pub size: Expression,
    /// True for variables, which get addresses but no bytes.
    pub is_unloaded: bool,
    /// Name of a file of its own.
    pub file: Option<String>,
}

/// A field is a line in a structure.
pub struct Field {
    /// The name, or nothing for unused bytes.
    pub name: Option<String>,
    /// The number of bytes.
    pub size: Expression,
}

/// Statements that are described in the manual but not implemented yet.
#[rustfmt::skip]
const LATER_STATEMENTS: [&str; 1] = ["RELOCATE"];

/// Statements that begin a block.
const BLOCK_WORDS: [&str; 6] =
    ["IF", "MACRO", "PROC", "RELOCATE", "REPEAT", "STRUCT"];

/// Words that can stand in front of a statement that begins a block.
const BLOCK_PREFIXES: [&str; 2] = ["EXPORT", "OPTIONAL"];

/// Remove the label from a line.
///
/// # Arguments
/// * `tokens` - Tokens of the line.
///
/// # Returns
/// The tokens of the statement.
fn strip_label(tokens: &[Token]) -> &[Token] {
    match tokens {
        [Token::Name(_), Token::Sign(":"), rest @ ..] => rest,
        _ => tokens,
    }
}

/// Get the first word of a statement.
///
/// # Arguments
/// * `tokens` - Tokens of the line.
///
/// # Returns
/// The word in upper case, or an empty text.
pub fn get_statement_word(tokens: &[Token]) -> String {
    match strip_label(tokens) {
        [Token::Name(word), ..] => word.to_ascii_uppercase(),
        _ => String::new(),
    }
}

/// Find the word with which a line begins a block.
///
/// # Arguments
/// * `tokens` - Tokens of the line. The rest of it can be wrong.
///
/// # Returns
/// The word in upper case, or nothing if there is no block.
pub fn find_block_word(tokens: &[Token]) -> Option<String> {
    let mut tokens = strip_label(tokens);
    let mut word = get_statement_word(tokens);
    while BLOCK_PREFIXES.contains(&word.as_str()) {
        tokens = &tokens[1..];
        word = get_statement_word(tokens);
    }
    BLOCK_WORDS.contains(&word.as_str()).then_some(word)
}

/// Find the word behind `end`.
///
/// # Arguments
/// * `tokens` - Tokens of a line with `end`.
///
/// # Returns
/// The word, or nothing if `end` stands alone.
pub fn find_end_word(tokens: &[Token]) -> Option<String> {
    match strip_label(tokens) {
        [_, Token::Name(word), ..] => Some(word.clone()),
        _ => None,
    }
}

/// Find out what a line in a structure means.
///
/// # Arguments
/// * `tokens` - Tokens of the line.
///
/// # Returns
/// The field, or nothing for an empty line.
///
/// # Errors
/// Fails if the line is not a field.
pub fn parse_field(tokens: &[Token]) -> Result<Option<Field>, Problem> {
    let name = match tokens {
        [] => return Ok(None),
        [Token::Name(name), Token::Sign(":"), ..] if !name.contains('.') => {
            Some(name.clone())
        }
        _ => None,
    };
    let size = match strip_label(tokens) {
        [Token::Name(word)] => match word.to_ascii_uppercase().as_str() {
            "BYTE" | "DB" | "DEFB" => Some(Expression::Number(1)),
            "WORD" | "DW" | "DEFW" => Some(Expression::Number(2)),
            _ => None,
        },
        [Token::Name(word), size @ ..]
            if ["SPACE", "DS", "DEFS"]
                .contains(&word.to_ascii_uppercase().as_str()) =>
        {
            Some(Expression::parse(size)?)
        }
        _ => None,
    };
    match size {
        Some(size) => Ok(Some(Field { name, size })),
        None => Err(MessageKind::WrongField.describe(
            "a structure consists of fields such as x: byte, \
             y: word or z: space 5",
        )),
    }
}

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
            Err(problem) => Line {
                label: None,
                statement: Err(problem),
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
fn check_name(name: &str) -> Result<(), Problem> {
    if is_reserved(name) {
        return Err(MessageKind::ReservedName
            .describe(format!("{name} has a meaning and cannot be a name")));
    }
    if name == "." {
        return Err(
            MessageKind::WrongDot.describe("a name is missing behind the dot")
        );
    }
    if name.rfind('.').is_some_and(|position| position > 0) {
        return Err(MessageKind::WrongDot.describe(format!(
            "{name}: a new name can only begin with a dot"
        )));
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
fn parse_constant(name: &str, value: &[Token]) -> Result<Statement, Problem> {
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
fn parse_statement(tokens: &[Token]) -> Result<Statement, Problem> {
    let (word, rest) = match tokens {
        [] => return Ok(Statement::Empty),
        [Token::Name(word), rest @ ..] => (word, rest),
        [token, ..] => {
            return Err(MessageKind::WrongLineStart.describe(format!(
                "a line cannot begin with {}",
                describe_token(token)
            )));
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
            _ => Err(MessageKind::IncompleteStatement
                .describe("const needs a name, = and a value")),
        },
        "ORG" => Expression::parse(rest).map(Statement::Origin),
        "ALIGN" => Expression::parse(rest).map(Statement::Align),
        "PAD_TO" => Expression::parse(rest).map(Statement::PadTo),
        "ASSERT" => Expression::parse(rest).map(Statement::Assert),
        "IF" => Expression::parse(rest).map(Statement::If),
        "ELSE" => check_line_end(word, rest).map(|()| Statement::Else),
        "END" => {
            let end = find_end_word(tokens);
            check_line_end(word, &rest[usize::from(end.is_some())..])?;
            Ok(Statement::End(end))
        }
        "SECTION" => parse_section(rest),
        "STRUCT" => parse_struct(rest),
        "PROC" => {
            let (name, rest) = split_name(word, rest)?;
            Ok(Statement::Routine(name, Interface::parse(rest)?))
        }
        "EXTERN" => parse_external(rest),
        "EXPORT" => parse_export(rest),
        "JUMP" => parse_jump(rest).map(Statement::Jump),
        "STRINGS" => check_line_end(word, rest).map(|()| Statement::Strings),
        "DEFAULT_TEXT" => parse_text_form(rest).map(Statement::DefaultText),
        "OPTIONAL" => match parse_statement(rest)? {
            Statement::Routine(name, interface) => {
                let routine = Statement::Routine(name.clone(), interface);
                Ok(Statement::Optional(name, Box::new(routine)))
            }
            _ => Err(MessageKind::IncompleteStatement
                .describe("optional needs a proc behind it")),
        },
        "MACRO" => parse_macro(rest),
        "REPEAT" => parse_repeat(rest),
        "LINE" => match split_list(rest)[..] {
            [file, line] => Ok(Statement::SourcePlace(
                parse_file_name(word, file)?,
                Expression::parse(line)?,
            )),
            _ => Err(MessageKind::IncompleteStatement
                .describe("line needs a file name and a number")),
        },
        "DEBUG_TYPE" => match split_list(rest)[..] {
            [number, [Token::Text(None, text)]] => Ok(Statement::DebugType(
                Expression::parse(number)?,
                String::from_utf8_lossy(text).into_owned(),
            )),
            _ => Err(MessageKind::IncompleteStatement
                .describe("debug_type needs a number and a text")),
        },
        "DEBUG_VARIABLE" => parse_debug_variable(rest),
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
            Err(MessageKind::NotAvailable
                .describe(format!("{word} is not available yet")))
        }
        _ => {
            let operands = split_list(rest);
            let operands = operands.into_iter().map(<[Token]>::to_vec);
            Ok(Statement::Unknown(word.clone(), operands.collect()))
        }
    }
}

/// Check that nothing follows a word.
///
/// # Arguments
/// * `word` - The word.
/// * `rest` - The tokens behind it.
///
/// # Errors
/// Fails if there are any.
fn check_line_end(word: &str, rest: &[Token]) -> Result<(), Problem> {
    match rest.first() {
        None => Ok(()),
        Some(token) => Err(MessageKind::UnexpectedToken.describe(format!(
            "{} is not expected behind {word}",
            describe_token(token)
        ))),
    }
}

/// Take the name that a statement defines.
///
/// # Arguments
/// * `word` - The statement.
/// * `tokens` - Tokens behind it.
///
/// # Returns
/// The name and the other tokens.
///
/// # Errors
/// Fails if there is no name, or it is local or has another meaning.
fn split_name<'a>(
    word: &str,
    tokens: &'a [Token],
) -> Result<(String, &'a [Token]), Problem> {
    let Some((Token::Name(name), rest)) = tokens.split_first() else {
        return Err(
            MessageKind::MissingName.describe(format!("{word} needs a name"))
        );
    };
    check_name(name)?;
    if name.starts_with('.') {
        return Err(MessageKind::WrongDot
            .describe(format!("{word} needs a name without a dot")));
    }
    Ok((name.clone(), rest))
}

/// Parse `section`.
///
/// # Arguments
/// * `tokens` - Tokens behind the word.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if a setting is wrong or missing.
fn parse_section(tokens: &[Token]) -> Result<Statement, Problem> {
    let mut items = split_list(tokens).into_iter();
    let (name, rest) = split_name("section", items.next().unwrap_or(&[]))?;
    if let Some(token) = rest.first() {
        let token = describe_token(token);
        return Err(MessageKind::UnexpectedToken
            .describe(format!("a comma is expected before {token}")));
    }
    let mut start = None;
    let mut size = None;
    let mut is_unloaded = false;
    let mut file = None;
    let mut has_settings = false;
    for item in items {
        has_settings = true;
        let word = match item {
            [Token::Name(word), ..] => word.to_ascii_lowercase(),
            _ => String::new(),
        };
        let is_repeated = match (word.as_str(), &item[item.len().min(1)..]) {
            ("start", [Token::Sign("="), value @ ..]) => {
                start.replace(Expression::parse(value)?).is_some()
            }
            ("size", [Token::Sign("="), value @ ..]) => {
                size.replace(Expression::parse(value)?).is_some()
            }
            ("file", [Token::Sign("="), value @ ..]) => {
                let name = parse_file_name("file", value)?;
                if name.is_empty() || name.contains(['/', '\\', ':']) {
                    return Err(MessageKind::WrongSection.describe(
                        "the file of a section needs a name without \
                         a directory",
                    ));
                }
                file.replace(name).is_some()
            }
            ("noload", []) => std::mem::replace(&mut is_unloaded, true),
            _ => {
                return Err(MessageKind::WrongSection.describe(
                    "a section has the settings start = ADDRESS, \
                     size = BYTES, noload and file = \"NAME\"",
                ));
            }
        };
        if is_repeated {
            return Err(MessageKind::WrongSection
                .describe(format!("{word} is given twice")));
        }
    }
    if !has_settings {
        return Ok(Statement::Section(name, None));
    }
    if is_unloaded && file.is_some() {
        return Err(MessageKind::WrongSection
            .describe("a section with noload has no bytes for a file"));
    }
    let settings = SectionSettings {
        start: start.ok_or_else(|| {
            MessageKind::WrongSection
                .describe("the section needs start = ADDRESS")
        })?,
        size: size.ok_or_else(|| {
            MessageKind::WrongSection.describe("the section needs size = BYTES")
        })?,
        is_unloaded,
        file,
    };
    Ok(Statement::Section(name, Some(settings)))
}

/// Parse `struct`.
///
/// # Arguments
/// * `tokens` - Tokens behind the word.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if the name or the first offset is wrong.
fn parse_struct(tokens: &[Token]) -> Result<Statement, Problem> {
    let (name, rest) = split_name("struct", tokens)?;
    let start = match rest {
        [] => Expression::Number(0),
        [Token::Sign("="), value @ ..] => Expression::parse(value)?,
        [token, ..] => {
            let token = describe_token(token);
            return Err(MessageKind::UnexpectedToken
                .describe(format!("{token} is not expected here")));
        }
    };
    Ok(Statement::Struct(name, start))
}

/// Parse `debug_variable`.
///
/// # Arguments
/// * `tokens` - Tokens behind the word: the name as a text, the number of the
///   type, a word for the kind of place, and the address or distance.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if a part is missing or wrong.
fn parse_debug_variable(tokens: &[Token]) -> Result<Statement, Problem> {
    let parts = split_list(tokens);
    let problem = || {
        MessageKind::IncompleteStatement.describe(
            "debug_variable needs a name in double quotes, the number of a \
             type, and one of address, frame and reference with a value \
             behind it, or nowhere",
        )
    };
    let [
        [Token::Text(None, name)],
        kind,
        [Token::Name(word)],
        value @ ..,
    ] = &parts[..]
    else {
        return Err(problem());
    };
    let home = match word.to_ascii_lowercase().as_str() {
        "address" => VariableHome::Address,
        "frame" => VariableHome::Frame,
        "reference" => VariableHome::Reference,
        "nowhere" => VariableHome::Nowhere,
        _ => return Err(problem()),
    };
    let value = match (home, value) {
        (VariableHome::Nowhere, []) => Expression::Number(0),
        (VariableHome::Nowhere, _) => return Err(problem()),
        (_, [value]) => Expression::parse(value)?,
        _ => return Err(problem()),
    };
    Ok(Statement::DebugVariable(
        String::from_utf8_lossy(name).into_owned(),
        Expression::parse(kind)?,
        home,
        value,
    ))
}

/// Parse `extern`.
///
/// # Arguments
/// * `tokens` - Tokens behind the word.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if the name, the address or the registers are wrong.
///
/// # Details
/// The address ends before the registers, so it cannot contain brackets
/// itself.
fn parse_external(tokens: &[Token]) -> Result<Statement, Problem> {
    let (name, rest) = split_name("extern", tokens)?;
    let [Token::Sign("="), rest @ ..] = rest else {
        return Err(MessageKind::IncompleteStatement
            .describe("extern needs a name, = and an address"));
    };
    let end = rest
        .iter()
        .position(is_interface_start)
        .unwrap_or(rest.len());
    let (address, interface) = rest.split_at(end);
    let address = Expression::parse(address)?;
    let interface = Interface::parse(interface)?;
    Ok(Statement::External(name, address, interface))
}

/// Parse `jump`.
///
/// # Arguments
/// * `tokens` - Tokens behind the word: a target, perhaps with a condition
///   before it.
///
/// # Returns
/// The jump.
///
/// # Errors
/// Fails if an operand is wrong or there is no such jump.
fn parse_jump(tokens: &[Token]) -> Result<Jump, Problem> {
    let operands = parse_operands(tokens)?;
    match (operands.last(), encode("JP", &operands)) {
        (Some(Operand::Value(target)), Some(far)) => Ok(Jump {
            near: encode("JR", &operands),
            far,
            target: target.clone(),
        }),
        _ => Err(MessageKind::IncompleteStatement.describe(
            "jump needs a target, and can have a condition before it, \
             as in jump NZ,loop",
        )),
    }
}

/// Parse the name of a text form.
///
/// # Arguments
/// * `tokens` - Tokens behind `default_text`.
///
/// # Returns
/// The form.
///
/// # Errors
/// Fails if there is no such form.
fn parse_text_form(tokens: &[Token]) -> Result<TextForm, Problem> {
    match tokens {
        [Token::Name(name)] => TextForm::from_name(name),
        _ => None,
    }
    .ok_or_else(|| {
        MessageKind::IncompleteStatement
            .describe("default_text needs plain, zero, counted or marked")
    })
}

/// Parse the first line of a macro.
///
/// # Arguments
/// * `tokens` - Tokens behind the word.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if the name is taken by a statement, or a parameter is wrong.
fn parse_macro(tokens: &[Token]) -> Result<Statement, Problem> {
    let (name, rest) = split_name("macro", tokens)?;
    let word = [Token::Name(name.clone())];
    if !matches!(parse_statement(&word), Ok(Statement::Unknown(..))) {
        return Err(MessageKind::WrongMacroName.describe(format!(
            "{name} is an instruction or statement and cannot be a macro"
        )));
    }
    let mut parameters = Vec::new();
    for parameter in split_list(rest) {
        let (parameter, rest) = split_name("each parameter", parameter)?;
        check_line_end(&parameter, rest)?;
        if parameters.contains(&parameter) {
            return Err(MessageKind::RepeatedParameter
                .describe(format!("{parameter} is given twice")));
        }
        parameters.push(parameter);
    }
    Ok(Statement::Macro(name, parameters))
}

/// Parse `repeat`.
///
/// # Arguments
/// * `tokens` - Tokens behind the word.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if the number or the name of the counter is wrong.
fn parse_repeat(tokens: &[Token]) -> Result<Statement, Problem> {
    let (count, index) = match split_list(tokens)[..] {
        [count] => (count, None),
        [count, index] => {
            let (index, rest) = split_name("the counter", index)?;
            check_line_end(&index, rest)?;
            (count, Some(index))
        }
        _ => {
            return Err(MessageKind::IncompleteStatement.describe(
                "repeat needs a number, and can have the name of a \
                 counter",
            ));
        }
    };
    Ok(Statement::Repeat(Expression::parse(count)?, index))
}

/// Parse `export`.
///
/// # Arguments
/// * `tokens` - Tokens behind the word: a name, or the definition of a
///   routine or constant.
///
/// # Returns
/// The statement.
///
/// # Errors
/// Fails if anything else is exported.
fn parse_export(tokens: &[Token]) -> Result<Statement, Problem> {
    if let [Token::Name(_)] = tokens {
        let (name, _) = split_name("export", tokens)?;
        return Ok(Statement::Export(name, None));
    }
    let statement = parse_statement(tokens)?;
    match &statement {
        Statement::Routine(name, _)
        | Statement::Optional(name, _)
        | Statement::Constant(name, _)
            if !name.starts_with('.') =>
        {
            Ok(Statement::Export(name.clone(), Some(Box::new(statement))))
        }
        _ => Err(MessageKind::IncompleteStatement
            .describe("export needs a name, a proc or a constant")),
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

/// Parse a list of operands.
///
/// # Arguments
/// * `tokens` - Tokens of the list.
///
/// # Returns
/// The operands.
///
/// # Errors
/// Fails if an operand is wrong.
pub(crate) fn parse_operands(
    tokens: &[Token],
) -> Result<Vec<Operand>, Problem> {
    split_list(tokens).into_iter().map(Operand::parse).collect()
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
) -> Result<Statement, Problem> {
    let operands = parse_operands(tokens)?;
    let is_stack = matches!(name, "PUSH" | "POP");
    let instructions = if is_stack && operands.len() > 1 {
        operands
            .chunks(1)
            .map(|operand| encode(name, operand))
            .collect()
    } else {
        encode(name, &operands).map(|parts| vec![parts])
    };
    let instructions = instructions.ok_or_else(|| {
        MessageKind::UnknownInstruction
            .describe(format!("the Z80 has no {name} with these operands"))
    })?;
    let is_text = |operand: &Operand| {
        matches!(operand, Operand::Value(Expression::Text(..)))
    };
    let is_address = |part: &Part| {
        matches!(part, Part::Value(ValueKind::Word, Expression::Text(..)))
    };
    if operands.iter().any(is_text)
        && !(name == "LD" && instructions.iter().flatten().any(is_address))
    {
        return Err(MessageKind::WrongTextOperand.describe(
            "a text is only possible with LD and 16 bits, as in \
             LD HL,\"text\"; a character has single quotes",
        ));
    }
    Ok(Statement::Code(instructions))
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
fn parse_data(tokens: &[Token], kind: ValueKind) -> Result<Statement, Problem> {
    if tokens.is_empty() {
        return Err(MessageKind::MissingValue.describe("a value is missing"));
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
                return Err(MessageKind::TextInWords
                    .describe("a text consists of bytes, not words"));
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
fn parse_space(tokens: &[Token]) -> Result<Statement, Problem> {
    match split_list(tokens)[..] {
        [size] => {
            let size = Expression::parse(size)?;
            Ok(Statement::Space(size, None))
        }
        [size, value] => Ok(Statement::Space(
            Expression::parse(size)?,
            Some(Expression::parse(value)?),
        )),
        _ => Err(MessageKind::IncompleteStatement
            .describe("space needs a size, and can have a value")),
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
) -> Result<Statement, Problem> {
    let mut bytes = Vec::new();
    for item in split_list(tokens) {
        match item {
            [Token::Text(None, text)] => bytes.extend(form.build_text(text)?),
            [Token::Text(Some(_), _)] => {
                return Err(MessageKind::NotText
                    .describe(format!("{word} needs texts without a prefix")));
            }
            _ => {
                return Err(MessageKind::NotText
                    .describe(format!("{word} accepts only texts")));
            }
        }
    }
    if tokens.is_empty() {
        return Err(MessageKind::IncompleteStatement
            .describe(format!("{word} needs a text in double quotes")));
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
fn parse_file_name(word: &str, tokens: &[Token]) -> Result<String, Problem> {
    match tokens {
        [Token::Text(None, name)] => {
            Ok(String::from_utf8_lossy(name).into_owned())
        }
        _ => Err(MessageKind::IncompleteStatement
            .describe(format!("{word} needs a file name in double quotes"))),
    }
}
