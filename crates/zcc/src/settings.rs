//! The settings of the command line.
//!
//! The options look like those of GCC: `-D DEBUG`, `-DDEBUG` and
//! `-D DEBUG=2` are all possible. Nothing has a default, and environment
//! variables are not used.

use std::path::PathBuf;

use zedex::shell::options::UsageError;

use crate::directives::{DEFAULT_VALUE, Definitions};
use crate::lexer::{TokenKind, read_tokens};
use crate::results::ResultSettings;
use crate::words::Sign;

/// Settings say what to compile, and how.
#[derive(Debug, PartialEq, Eq)]
pub struct Settings {
    /// What to do.
    pub task: Task,
    /// Names from `-D` with their values. They are known in all files.
    pub definitions: Definitions,
    /// Directories from `-L`, in the order in which they are searched.
    pub libraries: Vec<PathBuf>,
    /// For what the libraries have special versions, such as
    /// `z80/spectrum/basic48`.
    pub platform: Option<String>,
    /// The stage whose result is shown.
    pub shown_stage: Option<Stage>,
    /// Calls from `--run`, which are tried on this computer.
    pub calls: Vec<String>,
    /// What is written.
    pub results: ResultSettings,
}

/// A task is what the compiler is asked for.
#[derive(Debug, PartialEq, Eq)]
pub enum Task {
    /// Compile a program. This is its main source file.
    Compile(PathBuf),
    /// Calculate an expression as `#define` does, and show its value.
    Calculate(String),
}

/// A stage is a part of the compiler with a result of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The lexer.
    Tokens,
    /// The parser.
    Tree,
    /// The checker: what the names mean.
    Names,
    /// The checker: all statements with their types.
    Types,
    /// Lowering: the simple steps.
    Intermediate,
    /// The generator: the instructions of the processor.
    Instructions,
    /// The verifier: what the registers hold behind each instruction.
    Contents,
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
    /// source file or `--value`.
    pub fn parse(arguments: &[String]) -> Result<Self, UsageError> {
        let mut task = None;
        let mut definitions = Definitions::new();
        let mut libraries = Vec::new();
        let mut platform = None;
        let mut shown_stage = None;
        let mut calls = Vec::new();
        let mut results = ResultSettings::default();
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
            if let Some(path) = find_result(word, &mut results) {
                if path.replace(take_value(word)?.into()).is_some() {
                    let message = format!("{word} is given twice");
                    return Err(UsageError::new(message));
                }
                continue;
            }
            let new_task = if word == "--value" {
                Task::Calculate(take_value("--value")?.to_string())
            } else if word == "--show" {
                shown_stage = Some(parse_stage(take_value("--show")?)?);
                continue;
            } else if word == "--sizes" {
                results.has_sizes = true;
                continue;
            } else if word == "--truncate" || word == "--no-truncate" {
                // The last one counts, so that one can be added to a command.
                results.is_filled = word == "--no-truncate";
                continue;
            } else if word == "--run" {
                calls.push(take_value("--run")?.to_string());
                continue;
            } else if word.starts_with("-D") {
                let (name, value) = parse_definition(take_value("-D")?)?;
                if definitions.insert(name.clone(), value).is_some() {
                    let message = format!("-D defines {name} twice");
                    return Err(UsageError::new(message));
                }
                continue;
            } else if word == "--platform" {
                let name = take_value("--platform")?.to_string();
                if platform.replace(name).is_some() {
                    let message = "--platform is given twice".to_string();
                    return Err(UsageError::new(message));
                }
                continue;
            } else if word.starts_with("-L") {
                libraries.push(PathBuf::from(take_value("-L")?));
                continue;
            } else if word.starts_with('-') {
                return Err(UsageError::new(format!("unknown option {word}")));
            } else {
                Task::Compile(PathBuf::from(word))
            };
            if task.replace(new_task).is_some() {
                let message = "only one source file or --value is possible; \
                               a file imports the others";
                return Err(UsageError::new(message.to_string()));
            }
        }
        let task = task.ok_or_else(|| {
            UsageError::new("the source file is missing".to_string())
        })?;
        Ok(Self {
            task,
            definitions,
            libraries,
            platform,
            shown_stage,
            calls,
            results,
        })
    }
}

/// Find where the path behind an option goes.
///
/// # Arguments
/// * `option` - The word on the command line.
/// * `results` - The settings for what is written.
///
/// # Returns
/// The path in the settings, or nothing if this is another option.
fn find_result<'a>(
    option: &str,
    results: &'a mut ResultSettings,
) -> Option<&'a mut Option<PathBuf>> {
    match option {
        "--assembly" => Some(&mut results.assembly),
        "--output" => Some(&mut results.paths.output),
        "--tap" => Some(&mut results.paths.tap),
        "--listing" => Some(&mut results.paths.listing),
        "--debug-file" => Some(&mut results.paths.debug_file),
        _ => None,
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
        "names" => Ok(Stage::Names),
        "types" => Ok(Stage::Types),
        "intermediate" => Ok(Stage::Intermediate),
        "instructions" => Ok(Stage::Instructions),
        "contents" => Ok(Stage::Contents),
        _ => {
            let message = format!(
                "--show can be tokens, tree, names, types, intermediate, \
                 instructions or contents, not {name}"
            );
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
#[path = "../tests/unit/test_settings.rs"]
mod tests;
