//! The settings of the command line.
//!
//! The options look like those of GCC: `-D DEBUG`, `-DDEBUG` and
//! `-D DEBUG=2` are all possible. Nothing has a default, and environment
//! variables are not used.

use std::collections::BTreeMap;
use std::path::PathBuf;

use terminal::options::UsageError;

use crate::lexer::{TokenKind, read_tokens};
use crate::words::Sign;

/// The value of a name from `-D` that is given without one.
const DEFAULT_VALUE: i64 = 1;

/// Settings say what to compile, and how.
#[derive(Debug, PartialEq, Eq)]
pub struct Settings {
    /// The main source file.
    pub path: PathBuf,
    /// Names from `-D` with their values. They are known in all files.
    pub definitions: BTreeMap<String, i64>,
    /// Directories from `-L`, in the order in which they are searched.
    pub libraries: Vec<PathBuf>,
    /// The stage whose result is shown.
    pub shown_stage: Option<Stage>,
}

/// A stage is a part of the compiler with a result of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The lexer.
    Tokens,
    /// The parser.
    Tree,
}

impl Settings {
    /// Parse the command line.
    ///
    /// # Arguments
    /// * `arguments` - The words behind the name of the program.
    ///
    /// # Returns
    /// The settings.
    ///
    /// # Errors
    /// Fails if an option is unknown or wrong, or if there is not exactly one
    /// source file.
    pub fn parse(arguments: &[String]) -> Result<Self, UsageError> {
        let mut path = None;
        let mut definitions = BTreeMap::new();
        let mut libraries = Vec::new();
        let mut shown_stage = None;
        let mut words = arguments.iter();
        while let Some(word) = words.next() {
            // The value of a short option can follow without a space.
            let mut take_value = |option: &str| {
                let rest = word.strip_prefix(option).filter(|r| !r.is_empty());
                rest.or_else(|| words.next().map(String::as_str))
                    .ok_or_else(|| {
                        UsageError::new(format!("{option} needs a value"))
                    })
            };
            if word == "--show" {
                shown_stage = Some(parse_stage(take_value("--show")?)?);
            } else if word.starts_with("-D") {
                let (name, value) = parse_definition(take_value("-D")?)?;
                if definitions.insert(name.clone(), value).is_some() {
                    let message = format!("-D defines {name} twice");
                    return Err(UsageError::new(message));
                }
            } else if word.starts_with("-L") {
                libraries.push(PathBuf::from(take_value("-L")?));
            } else if word.starts_with('-') {
                return Err(UsageError::new(format!("unknown option {word}")));
            } else if path.replace(PathBuf::from(word)).is_some() {
                let message = "only one source file is possible; it imports \
                               the others";
                return Err(UsageError::new(message.to_string()));
            }
        }
        let path = path.ok_or_else(|| {
            UsageError::new("the source file is missing".to_string())
        })?;
        Ok(Self {
            path,
            definitions,
            libraries,
            shown_stage,
        })
    }
}

/// Parse the value of `--show`.
///
/// # Arguments
/// * `name` - The value.
///
/// # Returns
/// The stage.
///
/// # Errors
/// Fails if there is no such stage.
fn parse_stage(name: &str) -> Result<Stage, UsageError> {
    match name {
        "tokens" => Ok(Stage::Tokens),
        "tree" => Ok(Stage::Tree),
        _ => {
            let message = format!("--show can be tokens or tree, not {name}");
            Err(UsageError::new(message))
        }
    }
}

/// Parse the value of `-D`.
///
/// # Arguments
/// * `text` - A name, or a name and a number as in `SIZE=0x20`.
///
/// # Returns
/// The name and its value.
///
/// # Errors
/// Fails if this is no name of ZC or no number.
///
/// # Details
/// The lexer reads both parts, so that the rules are the same as in a source.
fn parse_definition(text: &str) -> Result<(String, i64), UsageError> {
    let read_kinds = |text: &str| -> Vec<TokenKind> {
        let (tokens, problems) = read_tokens(text.as_bytes());
        let tokens = if problems.is_empty() { tokens } else { vec![] };
        tokens.into_iter().map(|token| token.kind).collect()
    };
    let (name, value) = match text.split_once('=') {
        Some((name, value)) => (name, Some(value)),
        None => (text, None),
    };
    let [TokenKind::Name(name)] = &read_kinds(name)[..] else {
        return Err(UsageError::new(format!("-D: {name} cannot be a name")));
    };
    let Some(value) = value else {
        return Ok((name.clone(), DEFAULT_VALUE));
    };
    let value = match read_kinds(value)[..] {
        [TokenKind::Number(value)] => value,
        [TokenKind::Sign(Sign::Minus), TokenKind::Number(value)] => -value,
        _ => {
            let message = format!("-D: {value} is not a number");
            return Err(UsageError::new(message));
        }
    };
    Ok((name.clone(), value))
}

#[cfg(test)]
mod tests;
